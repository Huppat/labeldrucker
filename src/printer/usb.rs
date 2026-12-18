//! USB über den Kernel-Druckertreiber: /dev/usb/lp0.
//!
//! Der Nutzer muss in der Gruppe `lp` sein, dann reicht Dateirecht. Root ist
//! nicht nötig. Der Zugriff läuft nicht blockierend, damit eine Antwort, die der
//! Drucker nicht schickt, die Oberfläche nicht festhält.

use super::Verbindung;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::thread;
use std::time::{Duration, Instant};

/// Standardpfad des Kernel-Treibers für den ersten Drucker.
pub const PFAD: &str = "/dev/usb/lp0";

pub struct Usb {
    datei: File,
    pfad: String,
}

impl Usb {
    pub fn oeffnen(pfad: &str) -> std::io::Result<Self> {
        let datei = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(pfad)?;
        Ok(Self {
            datei,
            pfad: pfad.to_string(),
        })
    }
}

impl Verbindung for Usb {
    fn senden(&mut self, daten: &[u8]) -> std::io::Result<()> {
        // Der Drucker nimmt kein Raster mehr an, solange sein Puffer voll ist.
        // Bei mehreren Etiketten in einem Auftrag kann das eine Weile dauern, also
        // richtet sich die Frist nach der Datenmenge: 20 Sekunden plus 10 Millisekunden
        // je Byte.
        let frist = Instant::now()
            + Duration::from_millis(20_000 + (daten.len() as u64 * 10));
        let mut gesamt = 0;
        while gesamt < daten.len() {
            match self.datei.write(&daten[gesamt..]) {
                Ok(0) => return Err(ErrorKind::WriteZero.into()),
                Ok(n) => gesamt += n,
                Err(fehler) if fehler.kind() == ErrorKind::WouldBlock => {
                    if Instant::now() > frist {
                        return Err(fehler);
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                Err(fehler) => return Err(fehler),
            }
        }
        Ok(())
    }

    fn empfangen(&mut self, ruhe: Duration, gesamt: Duration) -> std::io::Result<Vec<u8>> {
        let start = Instant::now();
        let mut letzer_brauch = start;
        let mut antwort = Vec::new();
        let mut puffer = [0u8; 4096];
        loop {
            match self.datei.read(&mut puffer) {
                Ok(0) => break,
                Ok(n) => {
                    antwort.extend_from_slice(&puffer[..n]);
                    letzer_brauch = Instant::now();
                }
                Err(fehler) if fehler.kind() == ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(fehler) => return Err(fehler),
            }
            let jetzt = Instant::now();
            if jetzt - letzer_brauch >= ruhe || jetzt - start >= gesamt {
                break;
            }
        }
        Ok(antwort)
    }

    fn leeren(&mut self) -> std::io::Result<()> {
        let mut puffer = [0u8; 4096];
        while let Ok(n) = self.datei.read(&mut puffer) {
            if n == 0 {
                break;
            }
        }
        Ok(())
    }

    fn bezeichnung(&self) -> String {
        format!("USB – {}", self.pfad)
    }
}
