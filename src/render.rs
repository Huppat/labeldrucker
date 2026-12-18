//! Etikett in Punkte umrechnen.
//!
//! Der P15 will ein Bit je Punkt: dunkel = 1, Bit 7 ist der linke Punkt einer
//! Zeile, jede Zeile auf ganze Bytes aufgerundet.

use ab_glyph::{Font as _, ScaleFont as _};
use crate::commands::PUNKTE_PRO_MM;

pub struct Raster {
    pub breite: u16,
    pub hoehe: u16,
    pub daten: Vec<u8>,
}

impl Raster {
    pub fn neu(breite: u16, hoehe: u16) -> Self {
        let bytes_pro_zeile = (breite as usize + 7) / 8;
        Self {
            breite,
            hoehe,
            daten: vec![0; bytes_pro_zeile * hoehe as usize],
        }
    }

    fn bytes_pro_zeile(&self) -> usize {
        (self.breite as usize + 7) / 8
    }

    pub fn schwarz(&mut self, x: u16, y: u16) {
        if x >= self.breite || y >= self.hoehe {
            return;
        }
        let zeile = y as usize * self.bytes_pro_zeile();
        let stelle = self.daten[zeile + x as usize / 8].clone();
        self.daten[zeile + x as usize / 8] = stelle | 0x80 >> (x as usize % 8);
    }

    pub fn waagerecht(&mut self, von: u16, bis: u16, y: u16, stark: u16) {
        for dicke in 0..stark {
            for x in von..bis {
                self.schwarz(x, y + dicke);
            }
        }
    }

    pub fn senkrecht(&mut self, x: u16, von: u16, bis: u16, stark: u16) {
        for dicke in 0..stark {
            for y in von..bis {
                self.schwarz(x + dicke, y);
            }
        }
    }

    /// Ist dieser Punkt dunkel?
    pub fn punkt(&self, x: u16, y: u16) -> bool {
        if x >= self.breite || y >= self.hoehe {
            return false;
        }
        let zeile = y as usize * self.bytes_pro_zeile();
        self.daten[zeile + x as usize / 8] & (0x80 >> (x as usize % 8)) != 0
    }

    /// Um 90 Grad drehen. Der Schirm zeigt das Etikett liegend (50 mm nebeneinander),
    /// der Drucker will es hoch (120 Punkt quer zum Kopf, 400 Punkt in Transportrichtung).
    pub fn gedreht(&self, nach_rechts: bool) -> Raster {
        let mut neu = Raster::neu(self.hoehe, self.breite);
        for y in 0..self.hoehe {
            for x in 0..self.breite {
                if !self.punkt(x, y) {
                    continue;
                }
                let (px, py) = if nach_rechts {
                    (self.hoehe - 1 - y, x)
                } else {
                    (y, self.breite - 1 - x)
                };
                neu.schwarz(px, py);
            }
        }
        neu
    }

    /// Das ganze Bild verschieben: `quer` in Punkten quer zum Kopf (wachsend zur
    /// oberen Etikettkante), `laengs` in Punkten in Vorschubrichtung (wachsend nach
    /// rechts). Was über eine Kante fällt, fällt weg.
    pub fn verschoben(&self, quer: i32, laengs: i32) -> Raster {
        let mut neu = Raster::neu(self.breite, self.hoehe);
        for y in 0..self.hoehe as i32 {
            for x in 0..self.breite as i32 {
                if !self.punkt(x as u16, y as u16) {
                    continue;
                }
                let (px, py) = (x + quer, y + laengs);
                if px >= 0 && py >= 0 && px < self.breite as i32 && py < self.hoehe as i32 {
                    neu.schwarz(px as u16, py as u16);
                }
            }
        }
        neu
    }
}

/// Ein Bild, das auf dem Etikett liegt: Ort und Maß in Millimetern.
pub struct Bildplatz {
    pub pfad: std::path::PathBuf,
    pub x_mm: f32,
    pub y_mm: f32,
    pub breite_mm: f32,
    pub hoehe_mm: f32,
}

/// Leeres Etikett: lauter helle Punkte.
pub fn etikett(breite: u16, hoehe: u16) -> Raster {
    Raster::neu(breite, hoehe)
}

/// Ein Bild als Graustufen auf das Punktraster setzen.
/// Dunkel unter der Hälfte wird gedruckt, hell bleibt frei.
pub fn bild_auf_etikett(raster: &mut Raster, platz: &Bildplatz) -> Result<(), String> {
    let bild = image::ImageReader::open(&platz.pfad)
        .map_err(|fehler| format!("{} ließ sich nicht öffnen: {fehler}", platz.pfad.display()))?
        .decode()
        .map_err(|fehler| format!("{} ist kein Bild: {fehler}", platz.pfad.display()))?;
    let grau = bild.to_luma8();

    let zielbreite = (platz.breite_mm * PUNKTE_PRO_MM as f32).round().max(1.0) as u32;
    let zielhoehe = (platz.hoehe_mm * PUNKTE_PRO_MM as f32).round().max(1.0) as u32;
    let skaliert = image::imageops::resize(
        &grau,
        zielbreite,
        zielhoehe,
        image::imageops::FilterType::Lanczos3,
    );

    let x0 = (platz.x_mm * PUNKTE_PRO_MM as f32).round() as i32;
    let y0 = (platz.y_mm * PUNKTE_PRO_MM as f32).round() as i32;
    let spalten = skaliert.width() as usize;
    for (nummer, pixel) in skaliert.pixels().enumerate() {
        if pixel.0[0] >= 128 {
            continue;
        }
        let dx = (nummer % spalten) as i32;
        let dy = (nummer / spalten) as i32;
        if dx < 0 || dy < 0 {
            continue;
        }
        raster.schwarz((x0 + dx).max(0) as u16, (y0 + dy).max(0) as u16);
    }
    Ok(())
}

/// Schrift auf dem Etikett: Datei, Text, Ort und Schrifthöhe in Millimetern.
///
/// Umbrüche im Inhalt setzen neue Zeilen. `breite_faktor` zieht die Zeilen in der
/// Waagerechten zusammen oder auseinander (1,0 = gewachsene Schriftform), ohne die
/// Buchstabenhöhe anzufassen. `ausrichtung` steht 0 = links, 1 = mittig, 2 = rechts,
/// bezogen auf die längste Zeile.
pub struct Textplatz {
    pub pfad: std::path::PathBuf,
    pub inhalt: String,
    pub x_mm: f32,
    pub y_mm: f32,
    pub hoehe_mm: f32,
    pub breite_faktor: f32,
    pub ausrichtung: i32,
}

/// Zeilenhöhe im Verhältnis zur Schrifthöhe.
const ZEILEN_HOEHE: f32 = 1.15;
/// Platz für Unterlängen (g, p, q, …) unter der Grundlinie.
const UNTER_LAENGE: f32 = 0.35;

/// Eine Zeile Schrift in Abdeckungsgrade von 0,0 bis 1,0 wandeln – in der
/// gewachsenen Breite der Schrift.
fn zeile_abdecken(schrift: &ab_glyph::FontArc, text: &str, groesse: f32) -> (u32, u32, Vec<f32>) {
    let skaliert = schrift.as_scaled(groesse);
    let breite = text
        .chars()
        .map(|buchstabe| skaliert.h_advance(skaliert.glyph_id(buchstabe)))
        .sum::<f32>()
        .ceil()
        .max(1.0) as u32
        + 2;
    let hoehe = (groesse * (1.0 + UNTER_LAENGE)).ceil().max(1.0) as u32 + 2;
    let mut feld = vec![0f32; (breite * hoehe) as usize];
    let mut x = 1.0f32;
    let grundlinie = groesse + 1.0;
    for buchstabe in text.chars() {
        let kennung = schrift.glyph_id(buchstabe);
        let glyph = kennung.with_scale_and_position(groesse, ab_glyph::point(x, grundlinie));
        x += skaliert.h_advance(kennung);
        if let Some(umriss) = schrift.outline_glyph(glyph) {
            // `draw` meldet Pixel innerhalb des Glyphenkastens; dessen Lage im
            // Gesamtbild kommt erst von `px_bounds`.
            let kasten = umriss.px_bounds();
            let (links, oben) = (kasten.min.x.floor() as i32, kasten.min.y.floor() as i32);
            umriss.draw(|px, py, deckkraft| {
                let (x, y) = (links + px as i32, oben + py as i32);
                if x < 0 || y < 0 || x as u32 >= breite || y as u32 >= hoehe || deckkraft <= 0.0 {
                    return;
                }
                let stelle = (y as u32 * breite + x as u32) as usize;
                feld[stelle] = feld[stelle].max(deckkraft);
            });
        }
    }
    (breite, hoehe, feld)
}

/// Das Zeilenbild in der Waagerechten auf `faktor` seiner Breite ziehen. Linear
/// abgetastet, damit dünne Striche beim Stauchen nicht verschwinden und beim
/// Strecken keine Lücken reißen.
fn breite_ziehen(breite: u32, hoehe: u32, feld: &[f32], faktor: f32) -> (u32, Vec<f32>) {
    let faktor = if faktor.is_finite() { faktor.clamp(0.2, 5.0) } else { 1.0 };
    if (faktor - 1.0).abs() < 0.001 {
        return (breite, feld.to_vec());
    }
    let ziel = ((breite as f32 * faktor).round() as u32).max(1);
    let mut neu = vec![0f32; (ziel * hoehe) as usize];
    for y in 0..hoehe {
        for x in 0..ziel {
            let quelle = x as f32 / faktor;
            let links = quelle.floor() as usize;
            let rechts = (links + 1).min(breite as usize - 1);
            let anteil = quelle - links as f32;
            let unten = (y * breite) as usize;
            neu[(y * ziel) as usize + x as usize] = feld[unten + links] * (1.0 - anteil)
                + feld[unten + rechts] * anteil;
        }
    }
    (ziel, neu)
}

/// Alle Zeilen des Inhalts gerastert und in der Breite gezogen. Gibt die Bilder,
/// ihr gemeinsames Maß in Punkten und die Zeilenhöhe in Punkten zurück.
fn text_bilder(
    schrift: &ab_glyph::FontArc,
    platz: &Textplatz,
    punkte_pro_mm: f32,
) -> (u32, u32, u32, Vec<(u32, u32, Vec<f32>)>) {
    let groesse = (platz.hoehe_mm * punkte_pro_mm).max(1.0);
    let zeilen_hoehe = (groesse * ZEILEN_HOEHE).round().max(1.0) as u32;
    let zeilen: Vec<(u32, u32, Vec<f32>)> = platz
        .inhalt
        .split('\n')
        .map(|zeile| {
            let (breite, hoehe, feld) = zeile_abdecken(schrift, zeile, groesse);
            let (breite, feld) = breite_ziehen(breite, hoehe, &feld, platz.breite_faktor);
            (breite, hoehe, feld)
        })
        .collect();
    let breite = zeilen.iter().map(|zeile| zeile.0).max().unwrap_or(1);
    let hoehe = zeilen_hoehe * (zeilen.len() as u32 - 1)
        + zeilen.iter().map(|zeile| zeile.1).max().unwrap_or(1);
    (breite, hoehe, zeilen_hoehe, zeilen)
}

/// Das Maß eines Textbildes in Millimetern – für die Feldgröße auf dem Schirm.
pub fn text_mass(platz: &Textplatz, punkte_pro_mm: f32) -> Result<(f32, f32), String> {
    let schrift = crate::schriften::lade_schrift(&platz.pfad)?;
    let (breite, hoehe, _, _) = text_bilder(&schrift, platz, punkte_pro_mm);
    Ok((
        breite as f32 / punkte_pro_mm,
        hoehe as f32 / punkte_pro_mm,
    ))
}

/// Schrift in Punkte umwandeln und aufs Raster setzen. `punkte_pro_mm` ist 8 für
/// den Druck; für die Vorschau auf dem Schirm nimmt man den Zoom.
pub fn text_auf_etikett(
    raster: &mut Raster,
    platz: &Textplatz,
    punkte_pro_mm: f32,
) -> Result<(), String> {
    let schrift = crate::schriften::lade_schrift(&platz.pfad)?;
    let (gesamt_breite, _, zeilen_hoehe, zeilen) = text_bilder(&schrift, platz, punkte_pro_mm);
    let x0 = (platz.x_mm * punkte_pro_mm).round() as i32;
    let y0 = (platz.y_mm * punkte_pro_mm).round() as i32;
    for (nummer, (breite, hoehe, feld)) in zeilen.iter().enumerate() {
        let versatz = match platz.ausrichtung {
            1 => (gesamt_breite - breite) / 2,
            2 => gesamt_breite - breite,
            _ => 0,
        };
        let basis = y0 + (nummer as u32 * zeilen_hoehe) as i32;
        for y in 0..*hoehe {
            for x in 0..*breite {
                if feld[(y * breite + x) as usize] <= 0.5 {
                    continue;
                }
                let (px, py) = (x0 + versatz as i32 + x as i32, basis + y as i32);
                if px < 0 || py < 0 {
                    continue;
                }
                raster.schwarz(px as u16, py as u16);
            }
        }
    }
    Ok(())
}

/// Ein fertiges Bild des Textes, für die Vorschau auf dem Schirm.
pub struct Vorschau {
    pub breite: u32,
    pub hoehe: u32,
    pub rgba: Vec<u8>,
}

pub fn text_vorschau(platz: &Textplatz, punkte_pro_mm: f32) -> Result<Vorschau, String> {
    let schrift = crate::schriften::lade_schrift(&platz.pfad)?;
    let (gesamt_breite, gesamt_hoehe, zeilen_hoehe, zeilen) =
        text_bilder(&schrift, platz, punkte_pro_mm);
    let mut rgba = vec![0u8; (gesamt_breite * gesamt_hoehe * 4) as usize];
    for (nummer, (breite, hoehe, feld)) in zeilen.iter().enumerate() {
        let versatz = match platz.ausrichtung {
            1 => (gesamt_breite - breite) / 2,
            2 => gesamt_breite - breite,
            _ => 0,
        };
        let basis = nummer as u32 * zeilen_hoehe;
        for y in 0..*hoehe {
            for x in 0..*breite {
                if feld[(y * breite + x) as usize] <= 0.5 {
                    continue;
                }
                let px = versatz + x;
                let py = basis + y;
                if py >= gesamt_hoehe || px >= gesamt_breite {
                    continue;
                }
                let stelle = ((py * gesamt_breite + px) * 4) as usize;
                rgba[stelle] = 0;
                rgba[stelle + 1] = 0;
                rgba[stelle + 2] = 0;
                rgba[stelle + 3] = 255;
            }
        }
    }
    Ok(Vorschau {
        breite: gesamt_breite,
        hoehe: gesamt_hoehe,
        rgba,
    })
}

/// Testkarte wie im Versuchswerkzeug: Rahmen und Millimeter-Teilung, alle zehn
/// Millimeter eine durchgehende Marke. Für die Nachprüfung von Vorschub und
/// Maßstab reicht die Teilung.
pub fn test_karte(breite: u16, hoehe: u16) -> Raster {
    let mut raster = Raster::neu(breite, hoehe);

    raster.waagerecht(0, breite, 0, 2);
    raster.waagerecht(0, breite, hoehe.saturating_sub(2), 2);
    raster.senkrecht(0, 0, hoehe, 2);
    raster.senkrecht(breite.saturating_sub(2), 0, hoehe, 2);

    for mm in 0..=(hoehe as u32 / PUNKTE_PRO_MM) {
        let y = (mm * PUNKTE_PRO_MM) as u16;
        if y >= hoehe {
            break;
        }
        if mm % 10 == 0 {
            raster.waagerecht(0, breite, y, 2);
        } else {
            raster.waagerecht(breite / 2, breite, y, 1);
        }
    }

    raster
}
