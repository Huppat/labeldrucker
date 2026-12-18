//! Entwürfe als Datei sichern und wieder laden.
//!
//! Eine Vorlage ist eine Textdatei mit `schlüssel=wert`-Zeilen, eine Datei pro
//! Vorlage. Kein JSON und keine Fremdformate: die Datei soll man ansehen und von
//! Hand ändern können.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::PathBuf;

/// Wo die Vorlagen liegen: `~/.config/labeldrucker/vorlagen`.
pub fn ordner() -> PathBuf {
    ordner_unter("labeldrucker")
}

fn ordner_unter(name: &str) -> PathBuf {
    let zuhause = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let grund = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| zuhause.join(".config"));
    grund.join(name).join("vorlagen")
}

/// Der Ordner hieß bis einschließlich 0.2.0 `labelapp`. Wo es den neuen Namen
/// noch nicht, den alten aber schon gibt, wird er umbenannt – Vorlagen und
/// gemerkte Schrift bleiben erhalten.
pub fn umziehen() {
    let neu = ordner();
    if neu.exists() {
        return;
    }
    let alt = ordner_unter("labelapp");
    if !alt.is_dir() {
        return;
    }
    if let Some(vater) = neu.parent() {
        let _ = fs::create_dir_all(vater);
    }
    if fs::rename(&alt, &neu).is_ok() {
        // Der alte Ordner ist dann leer und bleibt sonst als Rest stehen
        if let Some(vater) = alt.parent() {
            let _ = fs::remove_dir(vater);
        }
    }
}

/// Die Vorlagen mit Namen, sortiert.
pub fn liste() -> Vec<String> {
    let Ok(einträge) = fs::read_dir(ordner()) else {
        return Vec::new();
    };
    let mut namen: Vec<String> = einträge
        .flatten()
        .filter_map(|eintrag| {
            let pfad = eintrag.path();
            if pfad.extension().and_then(|endung| endung.to_str()) != Some("etikett") {
                return None;
            }
            pfad.file_stem()
                .map(|name| name.to_string_lossy().to_string())
                // die Einstellungsdatei wohnt mit im Ordner, ist aber keine Vorlage
                .filter(|name| name != "einstellungen")
        })
        .collect();
    namen.sort();
    namen
}

fn datei(name: &str) -> PathBuf {
    ordner().join(format!("{name}.etikett"))
}

/// Eine Vorlage lesen. Fehlt die Datei, kommt eine leere Sammlung zurück.
pub fn lesen(name: &str) -> io::Result<BTreeMap<String, String>> {
    let text = fs::read_to_string(datei(name))?;
    let mut felder = BTreeMap::new();
    for zeile in text.lines() {
        let Some((schluessel, wert)) = zeile.split_once('=') else {
            continue;
        };
        felder.insert(schluessel.to_string(), wert.to_string());
    }
    Ok(felder)
}

/// Eine Vorlage schreiben. Der Name darf keinen Pfad ergeben.
pub fn speichere(name: &str, felder: &[(String, String)]) -> io::Result<PathBuf> {
    if name.is_empty() || name.contains('/') || name.contains("..") {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "dieser Name taugt nicht als Dateiname".to_string(),
        ));
    }
    fs::create_dir_all(ordner())?;
    let text = felder
        .iter()
        .map(|(schluessel, wert)| format!("{schluessel}={wert}\n"))
        .collect::<String>();
    let pfad = datei(name);
    fs::write(&pfad, text)?;
    Ok(pfad)
}

/// Eine Vorlage wegwerfen.
pub fn loeschen(name: &str) -> io::Result<()> {
    fs::remove_file(datei(name))
}
