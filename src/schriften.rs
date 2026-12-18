//! Schriften vom Rechner holen: eine aussuchen und ihren Namen lesen.
//!
//! Es gibt keinen Riesen-Zettel mit allen Schriften, sondern den üblichen
//! Datei-Dialog des Desktops, der im Schriftordner anfängt.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Wo die Systeme ihren Schriftordner haben.
pub const SCHRIFT_ORDNER: &str = "/usr/share/fonts";

pub struct AusgewaehlteSchrift {
    pub pfad: PathBuf,
    pub familie: String,
}

fn zu_helfen(name: &str) -> Option<PathBuf> {
    let wege = std::env::var_os("PATH")?;
    std::env::split_paths(&wege)
        .map(|ordner| ordner.join(name))
        .find(|weg| weg.is_file())
}

/// Den Datei-Dialog des Desktops öffnen. `None` heißt: der Nutzer hat abgebrochen.
pub fn waehle_schrift() -> Result<Option<AusgewaehlteSchrift>, String> {
    let (helfer, befehle): (PathBuf, Vec<String>) = if let Some(zenity) = zu_helfen("zenity") {
        (
            zenity,
            vec![
                "--file-selection".into(),
                "--title=Schrift wählen".into(),
                format!("--filename={SCHRIFT_ORDNER}/"),
            ],
        )
    } else if let Some(kdialog) = zu_helfen("kdialog") {
        (
            kdialog,
            vec![
                "--getopenfilename".into(),
                SCHRIFT_ORDNER.into(),
                "Schriften (*.ttf *.otf *.ttc)".into(),
            ],
        )
    } else {
        return Err("kein Datei-Dialog gefunden (zenity oder kdialog)".into());
    };

    let lauf = Command::new(&helfer).args(&befehle).output().map_err(|fehler| {
        format!("{} ließ sich nicht starten: {fehler}", helfer.display())
    })?;

    if !lauf.status.success() {
        return Ok(None); // abgebrochen
    }
    let pfad = String::from_utf8_lossy(&lauf.stdout).trim().to_string();
    if pfad.is_empty() {
        return Ok(None);
    }
    let pfad = PathBuf::from(pfad);
    Ok(Some(AusgewaehlteSchrift {
        familie: familienname(&pfad),
        pfad,
    }))
}

/// Die Schrift, mit die App anfängt: die Standard-Sans des Rechners.
/// Ohne sie steht kein Text auf dem Etikett, bevor jemand eine wählt.
pub fn standard_schrift() -> Option<AusgewaehlteSchrift> {
    let mut kandidaten: Vec<PathBuf> = Vec::new();
    if let Some(fc_match) = zu_helfen("fc-match") {
        if let Ok(lauf) = Command::new(fc_match).args(["-f", "%{file}", "sans"]).output() {
            if lauf.status.success() {
                let pfad = String::from_utf8_lossy(&lauf.stdout).trim().to_string();
                if !pfad.is_empty() {
                    kandidaten.push(PathBuf::from(pfad));
                }
            }
        }
    }
    for pfad in [
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    ] {
        kandidaten.push(PathBuf::from(pfad));
    }
    let pfad = kandidaten.into_iter().find(|pfad| pfad.is_file())?;
    Some(AusgewaehlteSchrift {
        familie: familienname(&pfad),
        pfad,
    })
}

/// Der Name, der in der Schriftdatei steht. Ohne ihn bleibt der Dateiname stehen.
pub fn familienname(pfad: &Path) -> String {
    let ohne_name = || {
        pfad.file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| pfad.display().to_string())
    };
    let Ok(daten) = std::fs::read(pfad) else {
        return ohne_name();
    };
    let Ok(schrift) = ttf_parser::Face::parse(&daten, 0) else {
        return ohne_name();
    };
    let mut familienname = None;
    let mut vollstaendiger_name = None;
    for eintrag in schrift.names() {
        let Some(text) = eintrag.to_string() else { continue };
        match u16::from(eintrag.name_id) {
            1 => {
                familienname.get_or_insert_with(|| text.clone());
            }
            16 => familienname = Some(text),
            4 => {
                vollstaendiger_name.get_or_insert_with(|| text);
            }
            _ => {}
        }
    }
    familienname
        .or(vollstaendiger_name)
        .unwrap_or_else(ohne_name)
}

/// Schriftdatei in den Speicher holen, damit daraus Punkte gerastert werden können.
pub fn lade_schrift(pfad: &Path) -> Result<ab_glyph::FontArc, String> {
    let mut datei = std::fs::File::open(pfad).map_err(|fehler| format!("{}: {fehler}", pfad.display()))?;
    let mut daten = Vec::new();
    datei
        .read_to_end(&mut daten)
        .map_err(|fehler| format!("{}: {fehler}", pfad.display()))?;
    ab_glyph::FontArc::try_from_vec(daten)
        .map_err(|_| format!("{} ist keine Schrift, die wir lesen können", pfad.display()))
}
