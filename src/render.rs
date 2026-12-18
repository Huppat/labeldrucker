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
pub struct Textplatz {
    pub pfad: std::path::PathBuf,
    pub inhalt: String,
    pub x_mm: f32,
    pub y_mm: f32,
    pub hoehe_mm: f32,
}

/// Schrift in Punkte umwandeln. `punkte_pro_mm` ist 8 für den Druck; für die
/// Vorschau auf dem Schirm nimmt man den Zoom.
pub fn text_auf_etikett(
    raster: &mut Raster,
    platz: &Textplatz,
    punkte_pro_mm: f32,
) -> Result<(), String> {
    let schrift = crate::schriften::lade_schrift(&platz.pfad)?;
    let groesse = (platz.hoehe_mm * punkte_pro_mm).max(1.0);
    let skaliert = schrift.as_scaled(groesse);

    let mut x = platz.x_mm * punkte_pro_mm;
    let grundlinie = platz.y_mm * punkte_pro_mm + groesse;
    for buchstabe in platz.inhalt.chars() {
        let kennung = schrift.glyph_id(buchstabe);
        let glyph = kennung.with_scale_and_position(groesse, ab_glyph::point(x, grundlinie));
        x += skaliert.h_advance(kennung);
        if let Some(umriss) = schrift.outline_glyph(glyph) {
            // `draw` meldet Pixel innerhalb des Glyphenkastens; dessen Lage im
            // Gesamtbild kommt erst von `px_bounds`.
            let kasten = umriss.px_bounds();
            let (links, oben) = (kasten.min.x.floor() as i32, kasten.min.y.floor() as i32);
            umriss.draw(|px, py, deckkraft| {
                if deckkraft <= 0.5 {
                    return;
                }
                let x = links + px as i32;
                let y = oben + py as i32;
                if x >= 0 && y >= 0 {
                    raster.schwarz(x as u16, y as u16);
                }
            });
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
    let groesse = (platz.hoehe_mm * punkte_pro_mm).max(1.0);
    let skaliert = schrift.as_scaled(groesse);

    let breite = platz
        .inhalt
        .chars()
        .map(|buchstabe| skaliert.h_advance(skaliert.glyph_id(buchstabe)))
        .sum::<f32>()
        .ceil()
        .max(1.0) as u32
        + 2;
    let hoehe = (groesse * 1.4).ceil().max(1.0) as u32 + 2;
    let mut rgba = vec![0u8; (breite * hoehe * 4) as usize];

    let mut x = 1.0f32;
    let grundlinie = groesse + 1.0;
    for buchstabe in platz.inhalt.chars() {
        let kennung = schrift.glyph_id(buchstabe);
        let glyph = kennung.with_scale_and_position(groesse, ab_glyph::point(x, grundlinie));
        x += skaliert.h_advance(kennung);
        if let Some(umriss) = schrift.outline_glyph(glyph) {
            let kasten = umriss.px_bounds();
            let (links, oben) = (kasten.min.x.floor() as i32, kasten.min.y.floor() as i32);
            umriss.draw(|px, py, deckkraft| {
                if deckkraft <= 0.5 {
                    return;
                }
                let x = links + px as i32;
                let y = oben + py as i32;
                if x < 0 || y < 0 || x as u32 >= breite || y as u32 >= hoehe {
                    return;
                }
                let stelle = ((y as u32 * breite + x as u32) * 4) as usize;
                rgba[stelle] = 0;
                rgba[stelle + 1] = 0;
                rgba[stelle + 2] = 0;
                rgba[stelle + 3] = 255;
            });
        }
    }

    Ok(Vorschau {
        breite,
        hoehe,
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
