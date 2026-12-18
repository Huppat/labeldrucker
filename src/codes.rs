//! QR-Code und Strichcode: Matrix bauen, Modulgröße wählen, aufs Etikett setzen.
//!
//! Beide werden in Modulen gerechnet und **nie gedehnt**: die Modulseite ist
//! immer eine ganze Zahl von Punkten. Ein gedehnter Code hat auf dem Ausdruck
//! ungleiche Strichbreiten, und Scanner tun sich damit schwer.

use qrcode::{Color, EcLevel, QrCode};

use crate::render::{self, Raster};

/// Die Barcode-Arten, in der Reihenfolge des Auswahlfeldes.
pub const SYMBOLE: [&str; 2] = ["Code 128", "EAN 13"];

/// Ruhezone in Modulen: beim QR-Code 4 (vorgeschrieben), beim EAN 13
/// mindestens 11 – hier 12 auf beiden Seiten.
const RUHE_QR: usize = 4;
const RUHE_STRICH: usize = 12;

/// Ein fertiger Code als Modulraster, ohne Ruhezone.
pub enum Code {
    /// QR-Code: quadratisch, Zeile für Zeile, `true` = dunkel.
    Quadrat { reihen: Vec<Vec<bool>> },
    /// Strichcode: eine Folge von Spalten, `true` = Strich.
    /// `text` ist der lesbare Text unter den Strichen, leer wenn es ihn nicht gibt.
    Strich { spalten: Vec<bool>, text: String },
}

impl Code {
    fn spalten(&self) -> usize {
        match self {
            Code::Quadrat { reihen } => reihen.len(),
            Code::Strich { spalten, .. } => spalten.len(),
        }
    }

    fn reihen(&self) -> usize {
        match self {
            Code::Quadrat { reihen } => reihen.len(),
            // Beim Strichcode bestimmt das Feld die Höhe, nicht das Raster.
            Code::Strich { .. } => 0,
        }
    }

    fn ruhe(&self) -> usize {
        match self {
            Code::Quadrat { .. } => RUHE_QR,
            Code::Strich { .. } => RUHE_STRICH,
        }
    }
}

/// Der Code aus dem Inhalt bauen. `typ` ist 2 für QR-Code und 3 für Strichcode,
/// `symbologie` der Zeiger in [`SYMBOLE`].
pub fn bauen(inhalt: &str, typ: i32, symbologie: i32) -> Result<Code, String> {
    let inhalt = inhalt.trim();
    if inhalt.is_empty() {
        return Err("Code braucht Inhalt".to_string());
    }
    if typ == 2 {
        let code = QrCode::with_error_correction_level(inhalt.as_bytes(), EcLevel::M)
            .map_err(|fehler| format!("QR-Code: {fehler}"))?;
        let seiten = code.width();
        let farben = code.to_colors();
        let reihen = (0..seiten)
            .map(|reihe| {
                (0..seiten)
                    .map(|spalte| farben[reihe * seiten + spalte] == Color::Dark)
                    .collect()
            })
            .collect();
        return Ok(Code::Quadrat { reihen });
    }
    if symbologie == 1 {
        let (spalten, ziffern) = ean13(inhalt)?;
        return Ok(Code::Strich {
            spalten,
            text: ziffern.iter().map(|z| char::from(b'0' + z)).collect(),
        });
    }
    if inhalt.chars().count() < 2 {
        return Err("Code 128 braucht mindestens zwei Zeichen".to_string());
    }
    // Die Kiste will den Startzeichen vorangestellt haben: „Ɓ“ für Satz B
    // (alle druckbaren ASCII-Zeichen), „Ɔ“ für Satz C (Ziffernpaare, gedrängt).
    let anfang = if inhalt.chars().all(|zeichen| zeichen.is_ascii_digit())
        && inhalt.chars().count() % 2 == 0
    {
        'Ɔ'
    } else {
        'Ɓ'
    };
    let code = barcoders::sym::code128::Code128::new(format!("{anfang}{inhalt}"))
        .map_err(|fehler| format!("Code 128: {fehler}"))?;
    Ok(Code::Strich {
        spalten: code.encode().iter().map(|modul| *modul == 1).collect(),
        text: String::new(),
    })
}

/// EAN 13: 12 Ziffern (die Prüfziffer kommt dazu) oder 13 Ziffern.
/// Gibt die Modulfolgen und die dreizehn Ziffern für die lesbare Zeile zurück.
fn ean13(inhalt: &str) -> Result<(Vec<bool>, Vec<u8>), String> {
    let ziffern: Vec<u8> = inhalt
        .chars()
        .map(|zeichen| zeichen.to_digit(10).map(|wert| wert as u8).ok_or_else(|| format!("EAN 13 braucht Ziffern, „{zeichen}“ ist keine")))
        .collect::<Result<Vec<_>, _>>()?;
    let voll = match ziffern.len() {
        12 => {
            let mut v = ziffern.clone();
            v.push(pruefziffer(&v));
            v
        }
        13 => ziffern.clone(),
        anzahl => return Err(format!("EAN 13 braucht 12 oder 13 Ziffern, es sind {anzahl}")),
    };
    let text = voll.iter().map(|z| char::from(b'0' + z)).collect::<String>();
    let code = barcoders::sym::ean13::EAN13::new(&text)
        .map_err(|fehler| format!("EAN 13: {fehler}"))?;
    Ok((code.encode().iter().map(|modul| *modul == 1).collect(), voll))
}

/// Die EAN-Prüfziffer: die gerade Stelle zählt dreifach.
fn pruefziffer(ziffern: &[u8]) -> u8 {
    let summe: u32 = ziffern
        .iter()
        .enumerate()
        .map(|(stelle, ziffer)| if stelle % 2 == 0 { *ziffer as u32 } else { *ziffer as u32 * 3 })
        .sum();
    ((10 - summe % 10) % 10) as u8
}

/// Die größte ganzzahlige Modulseite in Punkten, die in das Feld passt.
/// Punkte sind die des Druckrasters (8 pro Millimeter).
pub fn modul_punkte(code: &Code, breite_mm: f32, hoehe_mm: f32, punkte_pro_mm: u32) -> u32 {
    let spalten = (code.spalten() + 2 * code.ruhe()) as f32;
    let modul = (breite_mm * punkte_pro_mm as f32 / spalten).floor().max(1.0) as u32;
    if code.reihen() > 0 {
        let reihen = (code.reihen() + 2 * code.ruhe()) as f32;
        modul.min((hoehe_mm * punkte_pro_mm as f32 / reihen).floor().max(1.0) as u32)
    } else {
        modul
    }
}

/// Das echte Maß des Codes in Millimetern: Breite aus den Modulen, Höhe beim
/// Strichcode die vom Feld, beim QR-Code quadratisch nach den Modulen.
pub fn masse(code: &Code, modul: u32, hoehe_mm: f32, punkte_pro_mm: u32) -> (f32, f32) {
    let breite = (code.spalten() + 2 * code.ruhe()) as f32 * modul as f32 / punkte_pro_mm as f32;
    let hoehe = if code.reihen() > 0 {
        (code.reihen() + 2 * code.ruhe()) as f32 * modul as f32 / punkte_pro_mm as f32
    } else {
        hoehe_mm
    };
    (breite, hoehe)
}

/// Den Code aufs Raster setzen. `modul` ist die Modulseite in Punkten dieses
/// Rasters; bei der Vorschau (24 Punkte pro Millimeter) ist sie das Dreifache
/// vom Druck, damit beide gleich aussehen.
pub fn setzen(
    raster: &mut Raster,
    code: &Code,
    x_mm: f32,
    y_mm: f32,
    hoehe_mm: f32,
    modul: u32,
    punkte_pro_mm: u32,
    schrift_datei: &str,
) -> Result<(), String> {
    let ruhe = code.ruhe() as i32;
    let modul = modul as i32;
    let x0 = (x_mm * punkte_pro_mm as f32).round() as i32 + ruhe * modul;
    let y0 = (y_mm * punkte_pro_mm as f32).round() as i32;

    // Beim Strichcode ist die Höhe das Feld; die lesbare Zeile zweigt davon ab.
    let text_mm = match code {
        Code::Strich { text, .. } if !text.is_empty() && !schrift_datei.is_empty() => {
            (hoehe_mm * 0.22).clamp(1.5, 3.0)
        }
        _ => 0.0,
    };
    let stab_hoehe = ((hoehe_mm - text_mm) * punkte_pro_mm as f32).round().max(1.0) as i32;

    match code {
        Code::Quadrat { reihen } => {
            for (reihe, werte) in reihen.iter().enumerate() {
                let reihe = reihe as i32;
                let mut spalte = 0;
                while spalte < werte.len() {
                    if !werte[spalte] {
                        spalte += 1;
                        continue;
                    }
                    let anfang = spalte as i32;
                    while spalte < werte.len() && werte[spalte] {
                        spalte += 1;
                    }
                    raster.waagerecht(
                        (x0 + anfang * modul) as u16,
                        (x0 + spalte as i32 * modul) as u16,
                        (y0 + (ruhe + reihe) * modul) as u16,
                        modul as u16,
                    );
                }
            }
        }
        Code::Strich { spalten, text } => {
            for (spalte, dunkel) in spalten.iter().enumerate() {
                if !*dunkel {
                    continue;
                }
                raster.senkrecht(
                    (x0 + spalte as i32 * modul) as u16,
                    y0.max(0) as u16,
                    (y0 + stab_hoehe) as u16,
                    modul as u16,
                );
            }
            if text_mm > 0.0 {
                let groesse = text_mm * punkte_pro_mm as f32;
                let platz = render::Textplatz {
                    pfad: std::path::PathBuf::from(schrift_datei),
                    inhalt: text.clone(),
                    x_mm: 0.0,
                    y_mm: 0.0,
                    hoehe_mm: text_mm,
                    breite_faktor: 1.0,
                    ausrichtung: 0,
                };
                // Die Zeile mittig unter die Striche: vorher ausmessen.
                let breite_text = render::text_vorschau(&platz, punkte_pro_mm as f32)
                    .map(|v| v.breite as f32 / punkte_pro_mm as f32)
                    .unwrap_or(0.0);
                let gesamt = code.spalten() as f32 * modul as f32 / punkte_pro_mm as f32;
                let text_x = x_mm + code.ruhe() as f32 * modul as f32 / punkte_pro_mm as f32
                    + ((gesamt - breite_text) / 2.0).max(0.0);
                let platz = render::Textplatz {
                    pfad: std::path::PathBuf::from(schrift_datei),
                    inhalt: text.clone(),
                    x_mm: text_x,
                    y_mm: y_mm + (stab_hoehe as f32 / punkte_pro_mm as f32),
                    hoehe_mm: groesse / punkte_pro_mm as f32,
                    breite_faktor: 1.0,
                    ausrichtung: 0,
                };
                render::text_auf_etikett(raster, &platz, punkte_pro_mm as f32)?;
            }
        }
    }
    Ok(())
}
