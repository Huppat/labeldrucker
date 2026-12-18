//! Die Befehle des MarkLife P15.
//!
//! Alle Folgen stammen aus der Analyse der Android-App und sind am Gerät
//! nachgeprüft (siehe ../ANALYSE.md). Was am USB keine Antwort liefert, ist
//! mit `// keine Antwort am USB` vermerkt und bleibt als Versuch erhalten.

/// Der P15 setzt 8 Punkt je Millimeter um (203 dpi).
pub const PUNKTE_PRO_MM: u32 = 8;

/// Der Druckkopf fasst höchstens 48 mm quer = 384 Punkt.
pub const KOPF_MAX_PUNKTE: u32 = 384;

/// Sechs Nullbytes: holt den Drucker aus dem Schlaf.
pub fn aufwecken() -> [u8; 6] {
    [0; 6]
}

/// Drucktiefe. Die App bietet drei Stufen, der Drucker will 2, 6 oder 10.
pub fn dichte(stufe: u8) -> [u8; 4] {
    let wert = match stufe {
        1 => 2,
        3 => 10,
        _ => 6,
    };
    [0x1F, 0x70, 0x02, wert]
}

/// Ohne diesen Befehl bleibt ein Auftrag liegen (zwei Versuche am Gerät).
pub fn aktivieren() -> [u8; 4] {
    [0x10, 0xFF, 0xF1, 0x02]
}

/// Gibt den Drucker wieder frei.
pub fn freigeben() -> [u8; 4] {
    [0x10, 0xFF, 0xF1, 0x45]
}

/// Positionserkennung: einmal vor dem ersten Etikett an, nach dem letzten aus.
pub fn positionserkennung(an: bool) -> [u8; 3] {
    [0x1F, 0x11, if an { 0x51 } else { 0x50 }]
}

/// So weit rutscht das Druckbild auf dem Etikett, am Ausdruck abgestimmt:
/// 1 mm zur Unterkante des lesbaren Etiketts hin, 1 mm nach rechts.
pub const VERSATZ_TIEFER_MM: i32 = 1;
pub const VERSATZ_RECHTS_MM: i32 = -1;

/// Linken Rand setzen (ESC/POS GS L). Am Gerät gemessen: mit `0` setzt der Kopf
/// am Papier an; ohne den Befehl bleiben 16 Punkt frei.
pub fn rand_links(punkte: u16) -> [u8; 4] {
    [0x1D, 0x40, (punkte % 256) as u8, (punkte / 256) as u8]
}

/// Zum nächsten Etikett vorschubsen, sensorgeführt.
pub fn naechstes_etikett() -> [u8; 4] {
    [0x1F, 0x12, 0x20, 0x00]
}

/// ESC/POS `GS v 0`: Rasterbild, ein Bit je Punkt, Bit 7 ist der linke Punkt.
/// `daten` hat je Zeile `(breite + 7) / 8` Bytes.
pub fn raster(breite_punkte: u16, hoehe_punkte: u16, daten: &[u8]) -> Vec<u8> {
    let bytes_pro_zeile = (breite_punkte as usize + 7) / 8;
    let mut befehl = Vec::with_capacity(8 + daten.len());
    befehl.extend_from_slice(&[
        0x1D,
        0x76,
        0x30,
        0x00,
        (bytes_pro_zeile % 256) as u8,
        (bytes_pro_zeile / 256) as u8,
        (hoehe_punkte % 256) as u8,
        (hoehe_punkte / 256) as u8,
    ]);
    befehl.extend_from_slice(daten);
    befehl
}

// ---------- Abfragen, die am USB antworten ----------

pub const ABFRAGE_MODELL: [u8; 4] = [0x10, 0xFF, 0x20, 0xF0];
pub const ABFRAGE_FIRMWARE: [u8; 4] = [0x10, 0xFF, 0x20, 0xF1];
pub const ABFRAGE_SERIE: [u8; 4] = [0x10, 0xFF, 0x20, 0xF2];
pub const ABFRAGE_BOOT: [u8; 4] = [0x10, 0xFF, 0x20, 0xEF];
pub const ABFRAGE_AKKU: [u8; 4] = [0x10, 0xFF, 0x50, 0xF1];
pub const ABFRAGE_SCHLAFZEIT: [u8; 3] = [0x10, 0xFF, 0x13];

/// Statusabfrage der P15-Protokollklasse. Am USB noch nicht gemessen.
pub const ABFRAGE_STATUS: [u8; 3] = [0x10, 0xFF, 0x40];

/// Ältere Statusabfrage des SDK. Am USB kam keine Antwort.
pub const ABFRAGE_STATUS_ALTK: [u8; 3] = [0x1F, 0x20, 0x00];

/// Das Etikettmaß, so wie die App es schreibt: Länge mal Breite in Millimetern.
/// Heraus kommt (quer zur Kopfbreite, in Transportrichtung) in Punkt.
pub fn etikett_punkte(laenge_mm: u32, breite_mm: u32) -> (u16, u16) {
    (
        (breite_mm * PUNKTE_PRO_MM) as u16,
        (laenge_mm * PUNKTE_PRO_MM) as u16,
    )
}
