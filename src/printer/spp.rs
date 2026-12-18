//! Bluetooth über die serielle Linie (RFCOMM/SPP).
//!
//! Der Drucker meldet den Dienst „Serial Port"; darüber laufen dieselben Bytes
//! wie über USB. Der Kernel braucht dafür kein /dev/rfcomm0 – die App öffnet
//! den Bluetooth-Socket selbst. Vor dem ersten Verbinden muss der Drucker
//! einmal gekoppelt sein, zum Beispiel mit `bluetoothctl`.

use super::Verbindung;
use std::io::{Error, ErrorKind};
use std::thread;
use std::time::{Duration, Instant};

// Die libc-Kiste hat die RFCOMM-Adresse nicht; so sieht sie im Kernel aus.
const AF_BLUETOOTH: libc::c_int = 31; // glibc-gezählt, wie Python es auch meldet
const BTPROTO_RFCOMM: libc::c_int = 3;

#[repr(C)]
struct AdresseRc {
    familie: libc::c_ushort,
    adressbyte: [u8; 6],
    kanal: u8,
}

pub struct Spp {
    steckdose: i32,
    adresse: String,
}

// Die Rohsteckdose gehört immer nur einer Seite; die App reicht sie von Hand weiter.
unsafe impl Send for Spp {}

impl Spp {
    /// Verbindet sich mit der Adresse (etwa `11:22:33:44:55:66`) auf Kanal 1.
    pub fn oeffnen(adresse: &str, kanal: u8) -> std::io::Result<Self> {
        let teile: Result<Vec<u8>, _> = adresse
            .split(':')
            .map(|teil| u8::from_str_radix(teil, 16))
            .collect();
        let teile = teile.map_err(|_| {
            Error::new(ErrorKind::InvalidInput, format!("„{adresse}“ ist keine Bluetooth-Adresse"))
        })?;
        if teile.len() != 6 {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                format!("„{adresse}“ ist keine Bluetooth-Adresse"),
            ));
        }

        let fd = unsafe { libc::socket(AF_BLUETOOTH, libc::SOCK_STREAM, BTPROTO_RFCOMM) };
        if fd < 0 {
            return Err(Error::last_os_error());
        }

        // Bluetooth speichert Adressen rückwärts, das letzte Byte zuerst.
        let mut ziel: AdresseRc = unsafe { std::mem::zeroed() };
        ziel.familie = AF_BLUETOOTH as libc::c_ushort;
        ziel.kanal = kanal;
        for (stelle, byte) in teile.iter().rev().enumerate() {
            ziel.adressbyte[stelle] = *byte;
        }

        let angeschlossen = unsafe {
            libc::connect(
                fd,
                &ziel as *const AdresseRc as *const libc::sockaddr,
                std::mem::size_of::<AdresseRc>() as libc::socklen_t,
            )
        };
        if angeschlossen < 0 {
            let fehler = Error::last_os_error();
            unsafe { libc::close(fd) };
            return Err(fehler);
        }

        // Wie bei USB nicht blockierend, damit eine ausbleibende Antwort
        // die Oberfläche nicht festhält.
        unsafe { libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) };

        Ok(Self {
            steckdose: fd,
            adresse: adresse.to_string(),
        })
    }
}

impl Verbindung for Spp {
    fn senden(&mut self, daten: &[u8]) -> std::io::Result<()> {
        // Dasselbe Muster wie bei USB: der Drucker nimmt erst wieder an,
        // wenn sein Puffer leer ist. MSG_NOSIGNAL, damit ein abgebrochener
        // Link die App nicht abbricht.
        let frist = Instant::now()
            + Duration::from_millis(20_000 + (daten.len() as u64 * 10));
        let mut gesamt = 0;
        while gesamt < daten.len() {
            let geschrieben = unsafe {
                libc::send(
                    self.steckdose,
                    daten[gesamt..].as_ptr() as *const libc::c_void,
                    daten.len() - gesamt,
                    libc::MSG_NOSIGNAL,
                )
            };
            if geschrieben > 0 {
                gesamt += geschrieben as usize;
            } else {
                let fehler = Error::last_os_error();
                if fehler.kind() == ErrorKind::WouldBlock {
                    if Instant::now() > frist {
                        return Err(fehler);
                    }
                    thread::sleep(Duration::from_millis(5));
                    continue;
                }
                return Err(fehler);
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
            let n = unsafe {
                libc::recv(
                    self.steckdose,
                    puffer.as_mut_ptr() as *mut libc::c_void,
                    puffer.len(),
                    0,
                )
            };
            if n > 0 {
                antwort.extend_from_slice(&puffer[..n as usize]);
                letzer_brauch = Instant::now();
            } else if n == 0 {
                break;
            } else {
                let fehler = Error::last_os_error();
                if fehler.kind() == ErrorKind::WouldBlock {
                    thread::sleep(Duration::from_millis(10));
                } else {
                    return Err(fehler);
                }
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
        loop {
            let n = unsafe {
                libc::recv(
                    self.steckdose,
                    puffer.as_mut_ptr() as *mut libc::c_void,
                    puffer.len(),
                    0,
                )
            };
            if n <= 0 {
                break;
            }
        }
        Ok(())
    }

    fn bezeichnung(&self) -> String {
        format!("Bluetooth – {}", self.adresse)
    }
}

impl Drop for Spp {
    fn drop(&mut self) {
        unsafe { libc::close(self.steckdose) };
    }
}
