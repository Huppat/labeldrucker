//! Der Weg zum Drucker: USB über den Kernel-Treiber oder Bluetooth über
//! die serielle Linie (RFCOMM).

pub mod spp;
pub mod usb;

use std::io;
use std::time::Duration;

/// Eine Verbindung zum Drucker: Bytes hinschicken, Bytes zurückholen.
pub trait Verbindung {
    /// Alle Bytes loswerden, auch wenn der Drucker gerade nicht annehmen kann.
    fn senden(&mut self, daten: &[u8]) -> io::Result<()>;

    /// Antworten einsammeln. Schluss ist, nachdem `ruhe` lang nichts Neues kam
    /// oder nach `gesamt` insgesamt. Eine leere Liste heißt: der Drucker sagt nichts.
    fn empfangen(&mut self, ruhe: Duration, gesamt: Duration) -> io::Result<Vec<u8>>;

    /// Was in der Oberfläche über die Verbindung steht.
    fn bezeichnung(&self) -> String;

    /// Bereitliegende Bytes verwerfen, zum Beispiel vor einer neuen Abfrage.
    fn leeren(&mut self) -> io::Result<()>;
}

/// Befehl schicken und die Antwort abholen.
pub fn anfrage(verbindung: &mut dyn Verbindung, befehl: &[u8]) -> io::Result<Vec<u8>> {
    verbindung.leeren()?;
    verbindung.senden(befehl)?;
    verbindung.empfangen(Duration::from_millis(250), Duration::from_millis(900))
}
