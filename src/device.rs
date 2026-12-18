//! Was der Drucker über sich sagt und wie ein Auftrag abläuft.

use crate::commands;
use crate::printer::{Verbindung, anfrage};
use std::io;
use std::thread;
use std::time::Duration;

#[derive(Debug, Default)]
pub struct GerateInfo {
    pub modell: String,
    pub firmware: String,
    pub serie: String,
    pub boot: String,
    pub akku: Option<u8>,
    pub schlafzeit: Option<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Zustand {
    PapierAus,
    Bereit,
    /// Der Drucker hat auf keine der beiden Abfragen geantwortet.
    KeineAntwort,
    /// Der Drucker hat geantwortet, aber mit einem Wert, dessen Bedeutung wir
    /// noch nicht am Gerät gesehen haben.
    Unbekannt(u8),
}

impl Zustand {
    pub fn text(&self) -> String {
        match self {
            Zustand::PapierAus => "kein Etikett im Drucker".into(),
            Zustand::Bereit => "bereit".into(),
            Zustand::KeineAntwort => "antwortet nicht".into(),
            Zustand::Unbekannt(code) => {
                format!("Status {code:02X} – Wert noch nicht zugeordnet")
            }
        }
    }

    pub fn stoerung(&self) -> bool {
        matches!(self, Zustand::PapierAus | Zustand::Unbekannt(_))
    }
}

/// Ein Zustand zusammen mit den Bytes, wie der Drucker sie geschickt hat.
pub struct Status {
    pub zustand: Zustand,
    pub bytes: Vec<u8>,
}

impl Status {
    pub fn roh(&self) -> String {
        if self.bytes.is_empty() {
            return "keine".into();
        }
        self.bytes
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Druckbare Bytes erhalten, der Rest wird zu Punkten.
fn lesbar(antwort: &[u8]) -> String {
    antwort
        .iter()
        .map(|&b| {
            if (0x20..0x7F).contains(&b) {
                b as char
            } else {
                ' '
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn info(verbindung: &mut dyn Verbindung) -> io::Result<GerateInfo> {
    let mut ergebnis = GerateInfo::default();

    ergebnis.modell = lesbar(&anfrage(verbindung, &commands::ABFRAGE_MODELL)?);
    ergebnis.firmware = lesbar(&anfrage(verbindung, &commands::ABFRAGE_FIRMWARE)?);
    ergebnis.serie = lesbar(&anfrage(verbindung, &commands::ABFRAGE_SERIE)?);
    ergebnis.boot = lesbar(&anfrage(verbindung, &commands::ABFRAGE_BOOT)?);

    let akku = anfrage(verbindung, &commands::ABFRAGE_AKKU)?;
    ergebnis.akku = akku.last().map(|&b| b as u8);

    let schlaf = anfrage(verbindung, &commands::ABFRAGE_SCHLAFZEIT)?;
    ergebnis.schlafzeit = schlaf.last().map(|&b| b as u8);

    Ok(ergebnis)
}

pub fn zustand(verbindung: &mut dyn Verbindung) -> io::Result<Status> {
    let bytes = anfrage(verbindung, &commands::ABFRAGE_STATUS)?;
    let bytes = if bytes.is_empty() {
        anfrage(verbindung, &commands::ABFRAGE_STATUS_ALTK)?
    } else {
        bytes
    };
    let zustand = if bytes.is_empty() {
        Zustand::KeineAntwort
    } else {
        deuten(*bytes.last().unwrap_or(&0))
    };
    Ok(Status { zustand, bytes })
}

/// Zugeordnet ist nur, was am eigenen Gerät gemessen wurde (18.12.2026):
/// `00` = bereit, `04` = Rolle herausgenommen. Alles andere bleibt ein Wert
/// ohne Bedeutung, damit wir nichts Falsches behaupten.
///
/// Die Liste aus der Android-App (1=Papier aus, 2=Deckel offen, 3=Überhitzung,
/// 4=Spannung niedrig, 5=Deckel zu) passt zu dieser Messung nicht: der P15 meldet
/// bei fehlender Rolle `4`, und er hängt am USB-Kabel. Sie gehört vermutlich zur
/// anderen Statusabfrage `1F 20 00`, die am USB nicht antwortet. Ob die Bytes
/// Bitmasken sind (mehrere Meldung gleichzeitig), ist noch offen.
fn deuten(code: u8) -> Zustand {
    match code {
        0x00 => Zustand::Bereit,
        0x04 => Zustand::PapierAus,
        _ => Zustand::Unbekannt(code),
    }
}

pub struct Auftrag {
    /// Punkt quer zur Kopfbreite – bei den 15-mm-Etiketten 120 Punkt.
    pub quer_punkte: u16,
    /// Punkt in Vorschubrichtung – bei den 50-mm-Etiketten 400 Punkt.
    pub vorschub_punkte: u16,
    /// Stufe 1 bis 3.
    pub stufe: u8,
}

/// Eine Serie Etiketten in der am Gerät verifizierten Reihenfolge.
/// `raster` ist je Etikett ein fertiges 1-Bit-Raster in Zeilenlänge des Auftrags.
pub fn drucke(
    verbindung: &mut dyn Verbindung,
    auftrag: &Auftrag,
    rasters: &[Vec<u8>],
) -> io::Result<usize> {
    if auftrag.quer_punkte as u32 > commands::KOPF_MAX_PUNKTE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} Punkt sind breiter als der Kopf ({})",
                auftrag.quer_punkte, commands::KOPF_MAX_PUNKTE
            ),
        ));
    }
    let bytes_pro_zeile = (auftrag.quer_punkte as usize + 7) / 8;
    for (nummer, raster) in rasters.iter().enumerate() {
        if raster.len() != bytes_pro_zeile * auftrag.vorschub_punkte as usize {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "Etikett {}: {} Bytes Raster, erwartet {}",
                    nummer + 1,
                    raster.len(),
                    bytes_pro_zeile * auftrag.vorschub_punkte as usize
                ),
            ));
        }
    }

    verbindung.leeren()?;
    verbindung.senden(&commands::aufwecken())?;
    verbindung.senden(&commands::dichte(auftrag.stufe))?;
    verbindung.senden(&commands::aktivieren())?;
    // Am Gerät gemessen: ohne diesen Befehl setzt der Kopf 16 Punkt innerhalb an.
    // Mit LABELDRUCKER_OHNE_RAND=1 weglassen, um zu prüfen, ob dieser Befehl die
    // Etikettenerkennung stört.
    if std::env::var_os("LABELDRUCKER_OHNE_RAND").is_none() {
        verbindung.senden(&commands::rand_links(0))?;
    }
    verbindung.senden(&commands::positionserkennung(true))?;

    for raster in rasters {
        verbindung.senden(&commands::raster(auftrag.quer_punkte, auftrag.vorschub_punkte, raster))?;
        verbindung.senden(&commands::naechstes_etikett())?;
        // Der Drucker braucht nach dem Etikett einen Moment für den Vorschub.
        thread::sleep(Duration::from_millis(200));
    }
    // Nach dem letzten Etikett druckt der Kopf noch eine Weile, erst dann läuft
    // der sensorgeführte Vorschub. Die Erkennung darf erst ausgehen, wenn der
    // Vorschub durch ist – sonst bricht er ab und der Drucker stehen. Die Frist
    // richtet sich nach der Etikettgröße: rund 6 ms je Punkt Druckhöhe plus
    // 1,2 Sekunden Vorschub. Am 50-mm-Etikett sind das etwa 3,6 Sekunden.
    thread::sleep(Duration::from_millis(auftrag.vorschub_punkte as u64 * 6 + 1200));
    verbindung.senden(&commands::positionserkennung(false))?;
    verbindung.senden(&commands::freigeben())?;

    Ok(rasters.len())
}

/// Zum nächsten Etikett vorschieben: der Sensor sucht die Lücke und der
/// Drucker schiebt bis zum Anfang des nächsten Etiketts. Am Gerät verifiziert
/// als Teil der Druckserie (`1F 12 20 00` nach jedem Etikett).
pub fn kalibrieren(verbindung: &mut dyn Verbindung) -> io::Result<()> {
    verbindung.leeren()?;
    verbindung.senden(&commands::aufwecken())?;
    verbindung.senden(&commands::aktivieren())?;
    verbindung.senden(&commands::positionserkennung(true))?;
    thread::sleep(Duration::from_millis(200));
    verbindung.senden(&commands::naechstes_etikett())?;
    // Der Vorschub läuft, bis der Kopf wieder auf Papier steht.
    thread::sleep(Duration::from_millis(1500));
    verbindung.senden(&commands::positionserkennung(false))?;
    verbindung.senden(&commands::freigeben())?;
    Ok(())
}
