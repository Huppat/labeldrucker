mod codes;
mod commands;
mod device;
mod printer;
mod render;
mod schriften;
mod vorlagen;

slint::include_modules!();

use slint::{Model, VecModel};
use printer::Verbindung;
use printer::usb::Usb;
use std::error::Error;
use std::path::{Path, PathBuf};

/// Das Etikett, mit dem die App momentan arbeitet: 50 mm lang, 15 mm breit.
const ETIKETT_LAENGE_MM: u32 = 50;
const ETIKETT_BREITE_MM: u32 = 15;

fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    vorlagen::umziehen();
    let argumente: Vec<String> = std::env::args().skip(1).collect();
    match argumente.first().map(String::as_str) {
        Some("vorschau") | Some("code") => punktbild(&argumente),
        Some("info") | Some("status") | Some("testdruck") | Some("drucke")
        | Some("marker") | Some("rand") | Some("kamm") => befehl(&argumente),
        _ => oberflaeche(&argumente).map_err(Into::into),
    }
}

// ---------- Kommandozeile ----------

fn usb_pfad() -> String {
    std::env::var("LABELDRUCKER_USB").unwrap_or_else(|_| printer::usb::PFAD.to_string())
}

/// Bytes als Hexfolge, für Meldungen in der Kommandozeile.
fn hex(daten: &[u8]) -> String {
    daten
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Der Wert einer Option wie `--text TEXT` in der Argumentliste, sonst nichts.
fn flag(argumente: &[String], name: &str) -> Option<String> {
    argumente
        .iter()
        .position(|argument| argument == name)
        .and_then(|stelle| argumente.get(stelle + 1))
        .cloned()
}

/// Die Etikettmaße in Punkt, so wie sie auf dem Schirm liegen:
/// 50 mm nebeneinander, 15 mm untereinander.
fn schirmmaße() -> (u16, u16) {
    (
        (ETIKETT_LAENGE_MM * commands::PUNKTE_PRO_MM) as u16,
        (ETIKETT_BREITE_MM * commands::PUNKTE_PRO_MM) as u16,
    )
}

/// Punktbild in helle und dunkle Pixel umwandeln, für Vorschau-Bilder.
fn punkte_zu_pixels(daten: &[u8]) -> Vec<u8> {
    daten
        .iter()
        .flat_map(|byte| (0..8u32).map(move |bit| if byte & (0x80 >> bit) != 0 { 0 } else { 255 }))
        .collect()
}

/// An, wenn der Drucker über Bluetooth gesprochen wird; sonst USB.
static UEBER_BLUETOOTH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Die Adresse des gekoppelten Druckers: eine gesetzte LABELDRUCKER_BT zuerst,
/// sonst der gemerkte Rechner mit P15 im Namen (ohne den „_BLE"-Zusatz –
/// über den läuft die serielle Linie nicht).
fn bluetooth_adresse() -> Result<String, String> {
    if let Some(adresse) = std::env::var_os("LABELDRUCKER_BT") {
        return Ok(adresse.to_string_lossy().to_string());
    }
    let lauf = std::process::Command::new("bluetoothctl")
        .arg("devices")
        .output()
        .map_err(|_| "bluetoothctl konnte nicht gestartet werden".to_string())?;
    for zeile in String::from_utf8_lossy(&lauf.stdout).lines() {
        let teile: Vec<&str> = zeile.splitn(3, ' ').collect();
        if teile.len() == 3
            && teile[0] == "Device"
            && teile[2].contains("P15")
            && !teile[2].contains("_BLE")
        {
            return Ok(teile[1].to_string());
        }
    }
    Err("kein gekoppelter P15 gefunden – erst koppeln: bluetoothctl, dann scan on und pair <Adresse>".into())
}

fn verbindung_offnen() -> Result<Box<dyn Verbindung + Send>, Box<dyn Error + Send + Sync>> {
    if UEBER_BLUETOOTH.load(std::sync::atomic::Ordering::Relaxed) {
        let adresse = bluetooth_adresse()?;
        Ok(Box::new(printer::spp::Spp::oeffnen(&adresse, 1)?))
    } else {
        Ok(Box::new(Usb::oeffnen(&usb_pfad())?))
    }
}

fn befehl(argumente: &[String]) -> Result<(), Box<dyn Error + Send + Sync>> {
    if argumente.iter().any(|a| a == "--bluetooth") {
        UEBER_BLUETOOTH.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let mut verbindung = verbindung_offnen()?;
    match argumente[0].as_str() {
        "info" => {
            let info = device::info(&mut *verbindung)?;
            println!("Modell       {}", leere_fallback(&info.modell));
            println!("Firmware     {}", leere_fallback(&info.firmware));
            println!("Boot         {}", leere_fallback(&info.boot));
            println!("Seriennummer {}", leere_fallback(&info.serie));
            println!(
                "Akku         {}",
                match info.akku {
                    Some(prozent) => format!("{prozent} %"),
                    None => "keine Antwort".to_string(),
                }
            );
            println!(
                "Schlafzeit   {}",
                match info.schlafzeit {
                    Some(minuten) => format!("{minuten} Minuten"),
                    None => "keine Antwort".to_string(),
                }
            );
        }
        "status" => {
            let status = device::zustand(&mut *verbindung)?;
            println!("{}  (Roh: {})", status.zustand.text(), status.roh());
        }
        "testdruck" => {
            let anzahl = argumente.get(1).and_then(|a| a.parse().ok()).unwrap_or(1);
            let stufe = argumente.get(2).and_then(|a| a.parse().ok()).unwrap_or(2);
            let (breite, hoehe) = commands::etikett_punkte(ETIKETT_LAENGE_MM, ETIKETT_BREITE_MM);
            let karte = render::test_karte(breite, hoehe);
            drucken(&mut *verbindung, &karte.daten, anzahl, stufe)?;
            println!(
                "{anzahl} Etikett(en) {breite} x {hoehe} Punkt Testkarte, Stufe {stufe}, {}",
                verbindung.bezeichnung()
            );
        }
        "drucke" => {
            let Some(pfad) = argumente.get(1) else {
                eprintln!("brauch ein Bild: labeldrucker drucke <bild.png> [Stufe 1-3]");
                return Ok(());
            };
            let stufe = argumente.get(2).and_then(|a| a.parse().ok()).unwrap_or(2);
            let (breite, hoehe) = commands::etikett_punkte(ETIKETT_LAENGE_MM, ETIKETT_BREITE_MM);
            let mut raster = render::etikett(breite, hoehe);
            render::bild_auf_etikett(
                &mut raster,
                &render::Bildplatz {
                    pfad: PathBuf::from(pfad),
                    x_mm: 0.0,
                    y_mm: 0.0,
                    breite_mm: ETIKETT_BREITE_MM as f32,
                    hoehe_mm: ETIKETT_LAENGE_MM as f32,
                },
            )
            .map_err(|meldung| -> Box<dyn Error + Send + Sync> { meldung.into() })?;
            drucken(&mut *verbindung, &raster.daten, 1, stufe)?;
            println!(
                "1 Etikett {breite} x {hoehe} Punkt mit {pfad}, Stufe {stufe}, {}",
                verbindung.bezeichnung()
            );
        }
        "marker" => {
            // Ein Merkblatt, um die Drehrichtung am Papier festzustellen:
            // dicker Balken am oberen und am linken Rand der Schirmdarstellung.
            let (schirm_breite, schirm_hoehe) = schirmmaße();
            let mut schirm = render::etikett(schirm_breite, schirm_hoehe);
            schirm.waagerecht(0, schirm_breite, 0, 12);
            schirm.senkrecht(0, 0, schirm_hoehe, 12);
            let nach_rechts = argumente.get(1).map(|a| a != "links").unwrap_or(true);
            let druck = schirm.gedreht(nach_rechts);
            drucken(&mut *verbindung, &druck.daten, 1, 2)?;
            println!(
                "Merkblatt gedruckt (Drehung {}), Stufe 2",
                if nach_rechts { "nach rechts" } else { "nach links" }
            );
        }
        "rand" => {
            // Rahmen messscharf am Papier: wie weit druckt der Kopf wirklich?
            // Gedruckt wird in Drucklage, also ohne Drehung: 120 Punkt quer,
            // 400 Punkt in Vorschubrichtung.
            let (breite, hoehe) = commands::etikett_punkte(ETIKETT_LAENGE_MM, ETIKETT_BREITE_MM);
            let mut karte = render::Raster::neu(breite, hoehe);
            // drei Rahmen: 1 Punkt direkt am Rand, 2 Punkt bei 0,5 mm, 3 Punkt bei 1 mm
            for (abstand, stark) in [(0u16, 1u16), (4, 2), (8, 3)] {
                karte.waagerecht(0, breite, abstand, stark);
                karte.waagerecht(0, breite, hoehe - abstand - stark, stark);
                karte.senkrecht(abstand, 0, hoehe, stark);
                karte.senkrecht(breite - abstand - stark, 0, hoehe, stark);
            }
            // Marke oben links, damit die Lage auf dem Papier eindeutig ist
            karte.waagerecht(16, 40, 16, 24);
            // Vor dem Raster darf ein eigener Befehl stehen, zum Messen von
            // Randsetzen: `labeldrucker rand 1D 40 00 00`. Mit `--anzahl 2` gehen
            // mehrere Etiketten in einem Auftrag raus, am laufenden Band.
            let mut anzahl = 1usize;
            let mut vorspann: Vec<u8> = Vec::new();
            let mut stelle = 1;
            while stelle < argumente.len() {
                if argumente[stelle] == "--anzahl" {
                    anzahl = argumente
                        .get(stelle + 1)
                        .map(|text| text.parse::<usize>().map_err(|fehler| -> Box<dyn Error + Send + Sync> { format!("„{text}“ ist keine Anzahl: {fehler}").into() }))
                        .transpose()?
                        .unwrap_or(1);
                    stelle += 2;
                    continue;
                }
                vorspann.push(
                    u8::from_str_radix(&argumente[stelle], 16).map_err(|fehler| -> Box<dyn Error + Send + Sync> {
                        format!("„{}“ ist kein Byte: {fehler}", argumente[stelle]).into()
                    })?,
                );
                stelle += 1;
            }
            if vorspann.is_empty() {
                drucken(&mut *verbindung, &karte.daten, anzahl, 2)?;
            } else {
                // dieselbe Folge wie device::drucke, nur mit dem Zusatzbefehl
                verbindung.leeren()?;
                verbindung.senden(&commands::aufwecken())?;
                verbindung.senden(&commands::dichte(2))?;
                verbindung.senden(&commands::aktivieren())?;
                verbindung.senden(&vorspann)?;
                verbindung.senden(&commands::positionserkennung(true))?;
                for _ in 0..anzahl {
                    verbindung.senden(&commands::raster(breite, hoehe, &karte.daten))?;
                    verbindung.senden(&commands::naechstes_etikett())?;
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                verbindung.senden(&commands::positionserkennung(false))?;
                verbindung.senden(&commands::freigeben())?;
            }
            println!(
                "{anzahl} Rahmen gedruckt in Drucklage {breite} x {hoehe} Punkt: \
                 1 Punkt am Rand, 2 Punkt bei 0,5 mm, 3 Punkt bei 1 mm, Block oben links{}",
                if vorspann.is_empty() {
                    String::new()
                } else {
                    format!(" (Vor-Befehl {})", hex(&vorspann))
                }
            );
        }
        "kamm" => {
            // Messkamm an allen vier Kanten: vier Linien im Millimeterabstand,
            // die äußerste drei Punkt dick. Wie viele Linien an einer Kante fehlen,
            // sagt auf Anhieb, wie weit der Kopf dort nicht hinkommt.
            let (breite, hoehe) = commands::etikett_punkte(ETIKETT_LAENGE_MM, ETIKETT_BREITE_MM);
            let mut kamm = render::Raster::neu(breite, hoehe);
            for mm in 0..4u16 {
                let dick = if mm == 0 { 3 } else { 1 };
                kamm.senkrecht(mm * 8, 0, hoehe, dick);
                kamm.senkrecht(breite - mm * 8 - dick, 0, hoehe, dick);
                kamm.waagerecht(0, breite, mm * 8, dick);
                kamm.waagerecht(0, breite, hoehe - mm * 8 - dick, dick);
            }
            drucken(&mut *verbindung, &kamm.daten, 1, 2)?;
            println!(
                "Kamm gedruckt {breite} x {hoehe} Punkt: je vier Linien im Millimeterabstand                  an allen vier Kanten, die äußerste drei Punkt dick"
            );
        }
        anderers => {
            eprintln!("unbekannter Befehl: {anderers}");
            eprintln!("möglich: info, status, testdruck [Anzahl] [Stufe 1-3], drucke <bild> [Stufe]");
        }
    }
    Ok(())
}

/// Sendet denselben Raster mehrfach in der verifizierten Reihenfolge.
/// Die Befehle, die nur ein Punktbild rechnen: `vorschau` und `code`. Sie
/// brauchen keinen Drucker, gehen also auch ohne angeschlossenen.
fn punktbild(argumente: &[String]) -> Result<(), Box<dyn Error + Send + Sync>> {
    match argumente[0].as_str() {
        "vorschau" => {
            // Das fertige Punktbild als PNG schreiben, ohne zu drucken.
            // `labeldrucker vorschau <bild> <aus.png> [x y breite höhe in mm auf dem Schirm]`
            let Some(pfad) = argumente.get(1) else {
                eprintln!("brauch ein Bild: labeldrucker vorschau <bild> <aus.png> [x y breite höhe]");
                return Ok(());
            };
            let ausgang = argumente.get(2).cloned().unwrap_or_else(|| "vorschau.png".to_string());
            let (schirm_breite, schirm_hoehe) = schirmmaße();
            // Die vier Stellen hinter dem Bild sind nur Zahlen; sonst fängt hier
            // schon der erste Schalter an und das Bild füllt das ganze Etikett.
            let platz = match (argumente.get(3), argumente.get(4), argumente.get(5), argumente.get(6)) {
                (Some(x), Some(y), Some(b), Some(h))
                    if x.parse::<f32>().is_ok()
                        && y.parse::<f32>().is_ok()
                        && b.parse::<f32>().is_ok()
                        && h.parse::<f32>().is_ok() =>
                {
                    render::Bildplatz {
                        pfad: PathBuf::from(pfad),
                        x_mm: x.parse()?,
                        y_mm: y.parse()?,
                        breite_mm: b.parse()?,
                        hoehe_mm: h.parse()?,
                    }
                }
                _ => render::Bildplatz {
                    pfad: PathBuf::from(pfad),
                    x_mm: 0.0,
                    y_mm: 0.0,
                    breite_mm: ETIKETT_LAENGE_MM as f32,
                    hoehe_mm: ETIKETT_BREITE_MM as f32,
                },
            };
            let mut schirm = render::etikett(schirm_breite, schirm_hoehe);
            render::bild_auf_etikett(&mut schirm, &platz)
                .map_err(|meldung| -> Box<dyn Error + Send + Sync> { meldung.into() })?;
            if let Some(text) = flag(&argumente, "--text") {
                let schrift = flag(&argumente, "--schrift")
                    .ok_or("zu --text gehört auch --schrift <datei>")?;
                let groesse: f32 = flag(&argumente, "--groesse")
                    .unwrap_or("6".into())
                    .parse()?;
                // Ein geschriebener Backslash-n in der Shell wird zum Umbruch
                let text = text.replace("\\n", "\n");
                let faktor: f32 = flag(&argumente, "--breite")
                    .unwrap_or("1".into())
                    .parse()?;
                let ausrichtung: i32 = flag(&argumente, "--ausrichtung")
                    .unwrap_or("0".into())
                    .parse()?;
                render::text_auf_etikett(
                    &mut schirm,
                    &render::Textplatz {
                        pfad: PathBuf::from(schrift),
                        inhalt: text,
                        x_mm: 2.0,
                        y_mm: 2.0,
                        hoehe_mm: groesse,
                        breite_faktor: faktor,
                        ausrichtung,
                    },
                    commands::PUNKTE_PRO_MM as f32,
                )
                .map_err(|meldung| -> Box<dyn Error + Send + Sync> { meldung.into() })?;
            }
            let druck = schirm.gedreht(true);
            let (breite, hoehe) = commands::etikett_punkte(ETIKETT_LAENGE_MM, ETIKETT_BREITE_MM);
            let bild = image::GrayImage::from_vec(
                breite as u32,
                hoehe as u32,
                punkte_zu_pixels(&druck.daten),
            )
            .ok_or("Punktbild passt nicht in die Etikettmaße")?;
            bild.save(&ausgang)?;
            println!("{ausgang} geschrieben: {breite} x {hoehe} Punkt");
        }
        "code" => {
            // Einen Code als Etikett als PNG schreiben – ohne Drucker und ohne
            // Fenster, damit sich das Kodieren nachprüfen lässt.
            // `labeldrucker code <inhalt> [aus.png] [qr|code128|ean13]`
            let Some(inhalt) = argumente.get(1) else {
                eprintln!("brauch einen Inhalt: labeldrucker code <inhalt> [aus.png] [qr|code128|ean13]");
                return Ok(());
            };
            let ausgang = argumente.get(2).cloned().unwrap_or_else(|| "code.png".to_string());
            let (typ, symbologie) = match argumente.get(3).map(String::as_str).unwrap_or("qr") {
                "qr" => (2, 0),
                "code128" => (3, 0),
                "ean13" => (3, 1),
                anders => {
                    eprintln!("unbekannte Art „{anders}“: qr, code128 oder ean13");
                    return Ok(());
                }
            };
            let code = codes::bauen(inhalt, typ, symbologie)
                .map_err(|meldung| -> Box<dyn Error + Send + Sync> { meldung.into() })?;
            let (schirm_breite, schirm_hoehe) = schirmmaße();
            let modul = codes::modul_punkte(
                &code,
                ETIKETT_LAENGE_MM as f32 - 4.0,
                ETIKETT_BREITE_MM as f32 - 2.0,
                commands::PUNKTE_PRO_MM,
            );
            let mut schirm = render::etikett(schirm_breite, schirm_hoehe);
            // Mit --schrift <datei> wächst die lesbare Zeile unter den Strichcode
            let schrift = flag(&argumente, "--schrift").unwrap_or_default();
            codes::setzen(
                &mut schirm,
                &code,
                2.0,
                1.0,
                ETIKETT_BREITE_MM as f32 - 2.0,
                modul,
                commands::PUNKTE_PRO_MM,
                &schrift,
            )
            .map_err(|meldung| -> Box<dyn Error + Send + Sync> { meldung.into() })?;
            let druck = schirm.gedreht(true);
            let (breite, hoehe) = commands::etikett_punkte(ETIKETT_LAENGE_MM, ETIKETT_BREITE_MM);
            let bild = image::GrayImage::from_vec(
                breite as u32,
                hoehe as u32,
                punkte_zu_pixels(&druck.daten),
            )
            .ok_or("Punktbild passt nicht in die Etikettmaße")?;
            bild.save(&ausgang)?;
            println!(
                "{ausgang} geschrieben: {breite} x {hoehe} Punkt, {modul} Punkt pro Modul"
            );
        }
        _ => {}
    }
    Ok(())
}

fn drucken(
    verbindung: &mut dyn Verbindung,
    raster: &[u8],
    anzahl: usize,
    stufe: u8,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let (breite, hoehe) = commands::etikett_punkte(ETIKETT_LAENGE_MM, ETIKETT_BREITE_MM);
    let auftrag = device::Auftrag {
        quer_punkte: breite,
        vorschub_punkte: hoehe,
        stufe,
    };
    device::drucke(verbindung, &auftrag, &vec![raster.to_vec(); anzahl])?;
    Ok(())
}

fn leere_fallback(text: &str) -> String {
    if text.is_empty() {
        "keine Antwort".to_string()
    } else {
        text.to_string()
    }
}

// ---------- Oberfläche ----------

/// Die Objekte der Oberfläche als Sammlung holen und wieder setzen.
fn objekte_holen(fenster: &LabelApp) -> Vec<EtikettObjekt> {
    fenster.get_objekte().iter().collect()
}

fn objekte_setzen(fenster: &LabelApp, objekte: &[EtikettObjekt]) {
    let modell = std::rc::Rc::new(VecModel::from(objekte.to_vec()));
    fenster.set_objekte(modell.into());
}

/// Nur eine Zeile der Objektliste ändern. Die Vierecke auf dem Schirm bleiben
/// dabei erhalten – bei einer neuen Liste würde Slint sie neu bauen und die
/// gerade gehaltene Maus loslassen.
fn objekt_zeile_aendern(
    fenster: &LabelApp,
    stelle: usize,
    neu: impl FnOnce(&mut EtikettObjekt),
) {
    let liste = fenster.get_objekte();
    if let Some(modell) = liste.as_any().downcast_ref::<VecModel<EtikettObjekt>>() {
        let Some(mut objekt) = liste.row_data(stelle) else {
            return;
        };
        neu(&mut objekt);
        modell.set_row_data(stelle, objekt);
    } else {
        // Ausweichweg: ganze Liste neu setzen
        let mut objekte = objekte_holen(fenster);
        if let Some(objekt) = objekte.get_mut(stelle) {
            neu(objekt);
        }
        objekte_setzen(fenster, &objekte);
    }
}

/// Die Vorschau wird feiner gerastert als der Druck, damit sie auf dem Schirm
/// scharf aussieht; die Millimeter daraus sind später die Druckmaße.
const VORSCHAU_PUNKTE_PRO_MM: f32 = 24.0;

/// Ein Text in Bild und Maß (Millimeter auf dem Schirm) umwandeln.
fn text_bild(
    inhalt: &str,
    schrift_datei: &str,
    groesse_mm: f32,
    breite_faktor: f32,
    ausrichtung: i32,
) -> (slint::Image, f32, f32) {
    if inhalt.is_empty() || schrift_datei.is_empty() {
        return (slint::Image::default(), 0.0, groesse_mm);
    }
    let platz = render::Textplatz {
        pfad: PathBuf::from(schrift_datei),
        inhalt: inhalt.to_string(),
        x_mm: 0.0,
        y_mm: 0.0,
        hoehe_mm: groesse_mm,
        breite_faktor,
        ausrichtung,
    };
    match render::text_vorschau(&platz, VORSCHAU_PUNKTE_PRO_MM) {
        Ok(vorschau) => {
            let puffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                &vorschau.rgba,
                vorschau.breite,
                vorschau.hoehe,
            );
            (
                slint::Image::from_rgba8(puffer),
                vorschau.breite as f32 / VORSCHAU_PUNKTE_PRO_MM,
                vorschau.hoehe as f32 / VORSCHAU_PUNKTE_PRO_MM,
            )
        }
        Err(_) => (slint::Image::default(), 0.0, groesse_mm),
    }
}

/// Ein Textfeld neu zeichnen: Bild, Breite und Höhe aus Inhalt, Schrifthöhe,
/// Breitenfaktor und Ausrichtung.
fn text_zeichnen(objekt: &mut EtikettObjekt) {
    let (bild, breite, hoehe) = text_bild(
        &objekt.inhalt.to_string(),
        &objekt.datei.to_string(),
        objekt.hoehe_mm,
        objekt.breite_faktor,
        objekt.ausrichtung,
    );
    objekt.bild = bild;
    objekt.w = breite;
    objekt.h = hoehe;
}

/// Die Breite, die der Inhalt bei der eingestellten Schrifthöhe von der Schrift
/// her hätte – der Nenner für den Breitenfaktor.
fn naturliche_breite(objekt: &EtikettObjekt) -> Option<f32> {
    let platz = render::Textplatz {
        pfad: PathBuf::from(objekt.datei.to_string()),
        inhalt: objekt.inhalt.to_string(),
        x_mm: 0.0,
        y_mm: 0.0,
        hoehe_mm: objekt.hoehe_mm,
        breite_faktor: 1.0,
        ausrichtung: 0,
    };
    // Gemessen wird bei derselben Feinheit wie die Anzeige sonst auch – sonst
    // stimmen Nenner und Zähler des Faktors nicht miteinander.
    render::text_mass(&platz, VORSCHAU_PUNKTE_PRO_MM)
        .map(|(breite, _)| breite)
        .ok()
}

/// Ein Punktraster als Bild für den Schirm: schwarz auf weiß.
fn raster_bild(raster: &render::Raster) -> slint::Image {
    let (breite, hoehe) = (raster.breite as usize, raster.hoehe as usize);
    let mut rgba = vec![255u8; breite * hoehe * 4];
    for y in 0..raster.hoehe {
        for x in 0..raster.breite {
            if raster.punkt(x, y) {
                let stelle = (y as usize * breite + x as usize) * 4;
                rgba[stelle] = 0;
                rgba[stelle + 1] = 0;
                rgba[stelle + 2] = 0;
            }
        }
    }
    let puffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        &rgba,
        raster.breite as u32,
        raster.hoehe as u32,
    );
    slint::Image::from_rgba8(puffer)
}

/// Das Anzeigebild eines Codes samt echtem Maß in Millimetern. `modul` ist die
/// Modulseite im Druckraster; die Vorschau hat das Dreifache davon, weil sie 24
/// statt 8 Punkte pro Millimeter rechnet – dadurch sieht sie aus wie der Druck.
fn code_bild(
    code: &codes::Code,
    modul: u32,
    hoehe_mm: f32,
    schrift_datei: &str,
) -> Result<(slint::Image, f32, f32), String> {
    let (breite_mm, hoehe_mm) = codes::masse(code, modul, hoehe_mm, commands::PUNKTE_PRO_MM);
    let skalar = (VORSCHAU_PUNKTE_PRO_MM / commands::PUNKTE_PRO_MM as f32) as u32;
    let breite_punkte = (breite_mm * VORSCHAU_PUNKTE_PRO_MM).round().max(1.0) as u16;
    let hoehe_punkte = (hoehe_mm * VORSCHAU_PUNKTE_PRO_MM).round().max(1.0) as u16;
    let mut raster = render::Raster::neu(breite_punkte, hoehe_punkte);
    codes::setzen(
        &mut raster,
        code,
        0.0,
        0.0,
        hoehe_mm,
        modul * skalar,
        VORSCHAU_PUNKTE_PRO_MM as u32,
        schrift_datei,
    )?;
    Ok((raster_bild(&raster), breite_mm, hoehe_mm))
}

/// Ein Code-Feld neu zeichnen: Matrix bauen, größte ganzzahlige Modulgröße zum
/// Feld suchen und das Feld auf die echte Größe des Codes stellen.
fn code_zeichnen(objekt: &mut EtikettObjekt) -> Result<(), String> {
    let code = codes::bauen(&objekt.inhalt.to_string(), objekt.typ, objekt.symbole)?;
    let modul = codes::modul_punkte(
        &code,
        objekt.w,
        objekt.h,
        commands::PUNKTE_PRO_MM,
    );
    let (bild, breite, hoehe) = code_bild(&code, modul, objekt.h, &objekt.datei.to_string())?;
    objekt.bild = bild;
    objekt.w = breite;
    objekt.h = hoehe;
    Ok(())
}

/// Ein QR-Code-Feld (typ 2) oder ein Barcode-Feld (typ 3) dazu.
fn code_neu(fenster: &LabelApp, typ: i32) {
    let symbologie = fenster.get_zeile_symbole().max(0);
    let inhalt = if typ == 2 { "Neuer Code" } else { "400123456789" }.to_string();
    let schrift_datei = fenster.get_schrift_datei().to_string();
    let code = match codes::bauen(&inhalt, typ, symbologie) {
        Ok(code) => code,
        Err(meldung) => {
            fenster.set_hinweis(meldung.as_str().into());
            return;
        }
    };
    // Anfangsfeld: der QR quadratisch, der Barcode breit und zehn Millimeter hoch
    let (feld_breite, feld_hoehe) = if typ == 2 { (13.0, 13.0) } else { (34.0, 10.0) };
    let modul = codes::modul_punkte(&code, feld_breite, feld_hoehe, commands::PUNKTE_PRO_MM);
    let (bild, breite, hoehe) = match code_bild(&code, modul, feld_hoehe, &schrift_datei) {
        Ok(ergebnis) => ergebnis,
        Err(meldung) => {
            fenster.set_hinweis(meldung.as_str().into());
            return;
        }
    };
    let mut objekte = objekte_holen(fenster);
    let (x, y) = neuer_ort(&objekte);
    objekte.push(EtikettObjekt {
        typ,
        x,
        y,
        w: breite,
        h: hoehe,
        datei: schrift_datei.into(),
        schrift_name: fenster.get_schrift_name().to_string().into(),
        inhalt: inhalt.into(),
        hoehe_mm: feld_hoehe,
        symbole: symbologie,
        breite_faktor: 1.0,
        ausrichtung: 0,
        bild,
    });
    let stelle = objekte.len() as i32 - 1;
    objekte_setzen(fenster, &objekte);
    fenster.set_gewaehlt(stelle);
    fenster.set_hinweis(if modul <= 1 {
        "Code ist klein – für einen scannbaren Druck das Feld größer ziehen"
    } else {
        "Inhalt oben ändern, Feld mit den Griffen größer oder kleiner ziehen"
    }
    .into());
}

/// Ein Bilddatei laden und als Anzeigebild samt Seitenverhältnis zurückgeben.
fn bild_geometrie(pfad: &Path) -> Result<(slint::Image, f32), String> {
    let geladen = (|| -> Result<(slint::Image, f32), image::ImageError> {
        let bild = image::ImageReader::open(pfad)?.decode()?.to_rgba8();
        let (breite, hoehe) = (bild.width(), bild.height());
        let puffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
            &bild.into_raw(),
            breite,
            hoehe,
        );
        Ok((slint::Image::from_rgba8(puffer), breite as f32 / hoehe as f32))
    })();
    geladen.map_err(|fehler| format!("{}: {fehler}", pfad.display()))
}

/// Der Ort, an dem das nächste neue Objekt hingelegt wird: versetzt, damit
/// keines genau auf dem vorigen landet.
fn neuer_ort(objekte: &[EtikettObjekt]) -> (f32, f32) {
    let n = objekte.len() as f32;
    (2.0 + (n % 8.0) * 2.5, 1.0 + (n % 5.0) * 1.5)
}

/// Ein leeres Bildviereck dazu: die Grafik zieht man hinein.
fn objekt_bild_neu(fenster: &LabelApp) {
    let mut objekte = objekte_holen(fenster);
    let (x, y) = neuer_ort(&objekte);
    objekte.push(EtikettObjekt {
        typ: 0,
        x,
        y,
        w: 20.0,
        h: 13.0,
        datei: "".into(),
        schrift_name: "".into(),
        inhalt: "".into(),
        hoehe_mm: 0.0,
        symbole: 0,
        breite_faktor: 1.0,
        ausrichtung: 0,
        bild: slint::Image::default(),
    });
    let stelle = objekte.len() as i32 - 1;
    objekte_setzen(fenster, &objekte);
    fenster.set_gewaehlt(stelle);
    fenster.set_hinweis("Grafik auf das leere Viereck ziehen".into());
}

/// Ein Textfeld dazu; Umbrüche im Inhalt setzen weitere Zeilen untereinander.
fn objekt_text_neu(fenster: &LabelApp) {
    let schrift_datei = fenster.get_schrift_datei().to_string();
    let schrift_name = fenster.get_schrift_name().to_string();
    let groesse = fenster.get_zeile_hoehe() as f32;
    let inhalt = "Neuer Text".to_string();
    let (bild, breite, hoehe) = text_bild(
        &inhalt,
        &schrift_datei,
        groesse,
        1.0,
        fenster.get_zeile_ausrichtung(),
    );
    let mut objekte = objekte_holen(fenster);
    let (x, y) = neuer_ort(&objekte);
    objekte.push(EtikettObjekt {
        typ: 1,
        x,
        y,
        w: breite,
        h: hoehe,
        datei: schrift_datei.into(),
        schrift_name: schrift_name.into(),
        inhalt: inhalt.into(),
        hoehe_mm: groesse,
        symbole: 0,
        breite_faktor: 1.0,
        ausrichtung: 0,
        bild,
    });
    let stelle = objekte.len() as i32 - 1;
    objekte_setzen(fenster, &objekte);
    fenster.set_gewaehlt(stelle);
}

/// Das gewählte Objekt wegnehmen.
fn objekt_loeschen(fenster: &LabelApp) {
    let stelle = fenster.get_gewaehlt();
    if stelle < 0 {
        return;
    }
    let mut objekte = objekte_holen(fenster);
    if (stelle as usize) < objekte.len() {
        objekte.remove(stelle as usize);
        objekte_setzen(fenster, &objekte);
        fenster.set_gewaehlt(if objekte.is_empty() {
            -1
        } else {
            stelle.min(objekte.len() as i32 - 1)
        });
    }
}

/// Die Inhaltszeile oben auf das gewählte Textfeld oder den gewählten Code anwenden.
fn text_zeile_neu(fenster: &LabelApp) {
    let stelle = fenster.get_gewaehlt();
    if stelle < 0 {
        return;
    }
    let inhalt = fenster.get_zeile_inhalt().to_string();
    objekt_zeile_aendern(fenster, stelle as usize, |objekt| {
        match objekt.typ {
            1 => {
                objekt.inhalt = inhalt.as_str().into();
                text_zeichnen(objekt);
            }
            2 | 3 => {
                // Auch ein Inhalt, der gerade keinen Code ergibt, bleibt stehen:
                // sonst wäre das Feld beim ersten halbfertigen Tipp weg.
                objekt.inhalt = inhalt.as_str().into();
                if let Err(meldung) = code_zeichnen(objekt) {
                    fenster.set_hinweis(meldung.as_str().into());
                }
            }
            _ => {}
        }
    });
}

/// Die Höhe aus der Zeile oben auf das gewählte Textfeld oder den Code anwenden.
fn groesse_zeile_neu(fenster: &LabelApp) {
    let stelle = fenster.get_gewaehlt();
    let groesse = fenster.get_zeile_hoehe() as f32;
    einstellungen_speichern(fenster);
    if stelle < 0 {
        return;
    }
    objekt_zeile_aendern(fenster, stelle as usize, |objekt| {
        match objekt.typ {
            1 => {
                objekt.hoehe_mm = groesse;
                text_zeichnen(objekt);
            }
            2 | 3 => {
                objekt.hoehe_mm = groesse;
                if objekt.typ == 2 {
                    // Ein QR-Code bleibt quadratisch
                    objekt.w = groesse;
                }
                if let Err(meldung) = code_zeichnen(objekt) {
                    fenster.set_hinweis(meldung.as_str().into());
                }
            }
            _ => {}
        }
    });
}

/// Die Zeilenausrichtung durchschalten: links, mittig, rechts.
fn ausrichtung_zeile_neu(fenster: &LabelApp) {
    let neu = (fenster.get_zeile_ausrichtung() + 1) % 3;
    fenster.set_zeile_ausrichtung(neu);
    einstellungen_speichern(fenster);
    let stelle = fenster.get_gewaehlt();
    if stelle < 0 {
        return;
    }
    objekt_zeile_aendern(fenster, stelle as usize, |objekt| {
        if objekt.typ != 1 {
            return;
        }
        objekt.ausrichtung = neu;
        text_zeichnen(objekt);
    });
}

/// Die Barcode-Art aus der Zeile oben auf den gewählten Barcode anwenden.
fn symbologie_zeile_neu(fenster: &LabelApp) {
    let symbologie = fenster.get_zeile_symbole().max(0);
    einstellungen_speichern(fenster);
    let stelle = fenster.get_gewaehlt();
    if stelle < 0 {
        return;
    }
    objekt_zeile_aendern(fenster, stelle as usize, |objekt| {
        if objekt.typ != 3 {
            return;
        }
        objekt.symbole = symbologie;
        if let Err(meldung) = code_zeichnen(objekt) {
            fenster.set_hinweis(meldung.as_str().into());
        }
    });
}

/// Wohin ein Drop gehört: trifft er ein Bildviereck, füllt er es; sonst kommt
/// ein neues Viereck an die Drop-Stelle, in echter Proportion und so groß wie
/// es bis zum Etikettenrand passt.
fn bild_ablegen(fenster: &LabelApp, pfad: &Path, x_mm: f32, y_mm: f32) {
    let mut objekte = objekte_holen(fenster);
    let treffer = objekte.iter().position(|objekt| {
        objekt.typ == 0
            && x_mm >= objekt.x
            && x_mm <= objekt.x + objekt.w
            && y_mm >= objekt.y
            && y_mm <= objekt.y + objekt.h
    });
    match treffer {
        Some(stelle) => match bild_geometrie(pfad) {
            Ok((bild, _)) => {
                let datei = pfad.to_string_lossy().to_string();
                objekt_zeile_aendern(fenster, stelle, |objekt| {
                    objekt.datei = datei.as_str().into();
                    objekt.bild = bild;
                });
                fenster.set_gewaehlt(stelle as i32);
                let name = pfad.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                fenster.set_hinweis(format!("{name} liegt im Viereck").as_str().into());
            }
            Err(meldung) => fenster.set_hinweis(meldung.as_str().into()),
        },
        None => {
            let (bild, verhaeltnis) = match bild_geometrie(pfad) {
                Ok(ergebnis) => ergebnis,
                Err(meldung) => {
                    fenster.set_hinweis(meldung.as_str().into());
                    return;
                }
            };
            let mut breite = (50.0 - x_mm).min(40.0);
            let mut hoehe = breite / verhaeltnis;
            if hoehe > 15.0 - y_mm {
                hoehe = 15.0 - y_mm;
                breite = hoehe * verhaeltnis;
            }
            objekte.push(EtikettObjekt {
                typ: 0,
                x: x_mm,
                y: y_mm,
                w: breite,
                h: hoehe,
                datei: pfad.to_string_lossy().as_ref().into(),
                schrift_name: "".into(),
                inhalt: "".into(),
                hoehe_mm: 0.0,
                symbole: 0,
                breite_faktor: 1.0,
                ausrichtung: 0,
                bild,
            });
            let stelle = objekte.len() as i32 - 1;
            objekte_setzen(fenster, &objekte);
            fenster.set_gewaehlt(stelle);
            let name = pfad.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            fenster.set_hinweis(format!("{name} liegt auf dem Etikett").as_str().into());
        }
    }
}

fn oberflaeche(argumente: &[String]) -> Result<(), slint::PlatformError> {
    let fenster = LabelApp::new()?;
    fenster.show()?;
    verdrahten(&fenster);
    einstellungen_laden(&fenster);
    anfangs_objekte(&fenster);

    // Ein Dateipfad als Argument legt ein neues Bildviereck aufs Etikett.
    if let Some(pfad) = argumente.first() {
        bild_ablegen(&fenster, Path::new(pfad), 12.0, 0.5);
    }
    fenster.set_verbindung(usb_pfad().as_str().into());
    vorlagen_zeigen(&fenster);
    gerat_abfragen(fenster.as_weak());

    slint::run_event_loop()
}

/// Beim Start gleich ein Textfeld, damit nicht eine leere Fläche zu sehen ist.
fn anfangs_objekte(fenster: &LabelApp) {
    if objekte_holen(fenster).is_empty() {
        objekt_text_neu(fenster);
        let mut objekte = objekte_holen(fenster);
        if let Some(objekt) = objekte.first_mut() {
            objekt.inhalt = "Etikett".into();
            objekt.x = 16.0;
            objekt.y = 4.0;
            text_zeichnen(objekt);
        }
        objekte_setzen(fenster, &objekte);
        fenster.set_gewaehlt(0);
    }
}

fn verdrahten(fenster: &LabelApp) {
    // Die Barcode-Arten für das Auswahlfeld in der Inhaltszeile
    let arten: Vec<slint::SharedString> = codes::SYMBOLE
        .iter()
        .map(|art| slint::SharedString::from(*art))
        .collect();
    fenster.set_symbole_liste(std::rc::Rc::new(VecModel::from(arten)).into());

    let schwach = fenster.as_weak();
    fenster.on_neu_abfragen(move || gerat_abfragen(schwach.clone()));

    let schwach = fenster.as_weak();
    fenster.on_verbindung_umschalten(move || verbindung_umschalten(schwach.clone()));

    let schwach = fenster.as_weak();
    fenster.on_drucken(move || drucken_aus_der_flaeche(schwach.clone()));

    let schwach = fenster.as_weak();
    fenster.on_kalibrieren(move || kalibrieren(schwach.clone()));

    let schwach = fenster.as_weak();
    fenster.on_bild_drop(move |daten, x_mm, y_mm| {
        let Some(fenster) = schwach.upgrade() else { return };
        let pfad = daten
            .file_paths()
            .ok()
            .and_then(|mut wege| wege.next().map(|weg| weg.to_path_buf()));
        match pfad {
            Some(pfad) => bild_ablegen(&fenster, &pfad, x_mm, y_mm),
            None => fenster.set_hinweis("Der Drop enthielt keine Datei".into()),
        }
    });

    let schwach = fenster.as_weak();
    fenster.on_schrift_waehlen(move || schrift_waehlen(schwach.clone()));

    let schwach = fenster.as_weak();
    fenster.on_vorlage_speichern(move || vorlage_speichern(schwach.clone()));

    let schwach = fenster.as_weak();
    fenster.on_vorlage_laden(move || vorlage_laden(schwach.clone()));

    let schwach = fenster.as_weak();
    fenster.on_vorlage_loeschen(move || vorlage_loeschen(schwach.clone()));

    let schwach = fenster.as_weak();
    fenster.on_objekt_bild_neu(move || {
        if let Some(fenster) = schwach.upgrade() {
            objekt_bild_neu(&fenster);
        }
    });

    let schwach = fenster.as_weak();
    fenster.on_objekt_text_neu(move || {
        if let Some(fenster) = schwach.upgrade() {
            objekt_text_neu(&fenster);
        }
    });

    let schwach = fenster.as_weak();
    fenster.on_objekt_qr_neu(move || {
        if let Some(fenster) = schwach.upgrade() {
            code_neu(&fenster, 2);
        }
    });

    let schwach = fenster.as_weak();
    fenster.on_objekt_barcode_neu(move || {
        if let Some(fenster) = schwach.upgrade() {
            code_neu(&fenster, 3);
        }
    });

    let schwach = fenster.as_weak();
    fenster.on_symbologie_zeile(move || {
        if let Some(fenster) = schwach.upgrade() {
            symbologie_zeile_neu(&fenster);
        }
    });

    let schwach = fenster.as_weak();
    fenster.on_ausrichtung_zeile(move || {
        if let Some(fenster) = schwach.upgrade() {
            ausrichtung_zeile_neu(&fenster);
        }
    });

    let schwach = fenster.as_weak();
    fenster.on_objekt_loeschen(move || {
        if let Some(fenster) = schwach.upgrade() {
            objekt_loeschen(&fenster);
        }
    });

    let schwach = fenster.as_weak();
    fenster.on_text_zeile(move || {
        if let Some(fenster) = schwach.upgrade() {
            text_zeile_neu(&fenster);
        }
    });

    let schwach = fenster.as_weak();
    fenster.on_groesse_zeile(move || {
        if let Some(fenster) = schwach.upgrade() {
            groesse_zeile_neu(&fenster);
        }
    });

    let schwach = fenster.as_weak();
    fenster.on_objekt_aendern(move |stelle, x, y, breite, hoehe| {
        let Some(fenster) = schwach.upgrade() else { return };
        if stelle < 0 {
            return;
        }
        objekt_zeile_aendern(&fenster, stelle as usize, |objekt| {
            // Die alten Maße braucht der Text, ehe sie überschrieben werden:
            // daraus rechnet er Schrifthöhe und Breitenfaktor zurück.
            let (alt_breite, alt_hoehe) = (objekt.w, objekt.h);
            objekt.x = x;
            objekt.y = y;
            objekt.w = breite;
            objekt.h = hoehe;
            // Bei einem Code folgt die Größe der Modulraster: das Feld springt
            // auf die echte Größe, damit die Modulseite ganzzahlig bleibt.
            if objekt.typ == 2 || objekt.typ == 3 {
                if let Err(meldung) = code_zeichnen(objekt) {
                    fenster.set_hinweis(meldung.as_str().into());
                }
            }
            // Beim Textfeld zieht der seitliche Griff die Breite, ohne die
            // Buchstabenhöhe zu ändern: gemerkt wird das Verhältnis zur
            // gewachsenen Breite. Der obere und untere Griff skaliert die
            // Schrifthöhe, die Ecke beides.
            if objekt.typ == 1 {
                // Nur ein wirklicher Maßzug rechnet neu; ein Zug am Verschieben
                // lässt Bild, Schrifthöhe und Faktor unangetastet.
                let höhe_gezogen = (hoehe - alt_hoehe).abs() > 0.01;
                let breite_gezogen = (breite - alt_breite).abs() > 0.01;
                if !höhe_gezogen && !breite_gezogen {
                    return;
                }
                // Erst die Schrifthöhe, dann der Breitenfaktor: der Faktor rechnet
                // gegen die natürliche Breite der neuen Schrifthöhe.
                if höhe_gezogen && alt_hoehe > 0.5 && hoehe > 0.5 {
                    objekt.hoehe_mm = (objekt.hoehe_mm * (hoehe / alt_hoehe)).clamp(1.0, 20.0);
                }
                if breite_gezogen {
                    if let Some(natuerlich) = naturliche_breite(objekt) {
                        if natuerlich > 0.1 && breite > 0.5 {
                            objekt.breite_faktor = (breite / natuerlich).clamp(0.2, 5.0);
                        }
                    }
                }
                text_zeichnen(objekt);
            }
        });
    });
}

/// Den Datei-Dialog im Schriftordner öffnen. Die gewählte Schrift gilt für
/// neue Textfelder und für das gerade gewählte Textfeld.
fn schrift_waehlen(schwach: slint::Weak<LabelApp>) {
    let Some(fenster) = schwach.upgrade() else { return };
    match schriften::waehle_schrift() {
        Ok(Some(gewaehlt)) => {
            fenster.set_schrift_datei(gewaehlt.pfad.to_string_lossy().as_ref().into());
            fenster.set_schrift_name(gewaehlt.familie.as_str().into());
            fenster.set_hinweis(format!("Schrift: {}", gewaehlt.familie).as_str().into());
            einstellungen_speichern(&fenster);
            // das gewählte Textfeld sofort umstellen
            let stelle = fenster.get_gewaehlt();
            if stelle >= 0 {
                let pfad = gewaehlt.pfad.to_string_lossy().to_string();
                let familie = gewaehlt.familie.clone();
                objekt_zeile_aendern(&fenster, stelle as usize, |objekt| {
                    match objekt.typ {
                        1 => {
                            objekt.datei = pfad.as_str().into();
                            objekt.schrift_name = familie.as_str().into();
                            text_zeichnen(objekt);
                        }
                        // Ein Barcode braucht die Schrift für seine lesbare Zeile
                        3 => {
                            objekt.datei = pfad.as_str().into();
                            objekt.schrift_name = familie.as_str().into();
                            if let Err(meldung) = code_zeichnen(objekt) {
                                fenster.set_hinweis(meldung.as_str().into());
                            }
                        }
                        _ => {}
                    }
                });
            }
        }
        Ok(None) => {}
        Err(meldung) => fenster.set_hinweis(meldung.as_str().into()),
    }
}

/// Was die App sich über den Start hinaus merkt: Schrift, Schriftgröße,
/// Drucktiefe und ob Bluetooth gebraucht wird. Beim Start wieder einsetzen;
/// fehlt die Datei oder die gemerkte Schrift, gilt der Rechnerstandard.
fn einstellungen_laden(fenster: &LabelApp) {
    let gemerkt = vorlagen::lesen("einstellungen").unwrap_or_default();
    if let Some(stufe) = gemerkt.get("dichte").and_then(|d| d.parse::<f32>().ok()) {
        fenster.set_dichte(stufe);
    }
    if let Some(hoehe) = gemerkt.get("zeile_hoehe").and_then(|h| h.parse::<i32>().ok()) {
        fenster.set_zeile_hoehe(hoehe);
    }
    if let Some(art) = gemerkt.get("symbologie").and_then(|s| s.parse::<i32>().ok()) {
        fenster.set_zeile_symbole(art);
    }
    if let Some(art) = gemerkt.get("ausrichtung").and_then(|a| a.parse::<i32>().ok()) {
        fenster.set_zeile_ausrichtung(art);
    }
    let bluetooth = gemerkt.get("ueber_bluetooth").map(|b| b == "ja").unwrap_or(false);
    UEBER_BLUETOOTH.store(bluetooth, std::sync::atomic::Ordering::Relaxed);
    fenster.set_ueber_bluetooth(bluetooth);

    let datei = PathBuf::from(gemerkt.get("schrift_datei").cloned().unwrap_or_default());
    let schrift = if datei.is_file() {
        Some(schriften::AusgewaehlteSchrift {
            familie: schriften::familienname(&datei),
            pfad: datei,
        })
    } else {
        schriften::standard_schrift()
    };
    match schrift {
        Some(schrift) => {
            fenster.set_schrift_datei(schrift.pfad.to_string_lossy().as_ref().into());
            fenster.set_schrift_name(schrift.familie.as_str().into());
        }
        None => fenster.set_hinweis("keine Schrift auf diesem Rechner gefunden".into()),
    }
}

/// Die Einstellungen neu aufschreiben – nach jeder Änderung, die eine ist.
fn einstellungen_speichern(fenster: &LabelApp) {
    let felder: Vec<(String, String)> = vec![
        ("schrift_datei".to_string(), fenster.get_schrift_datei().to_string()),
        ("schrift_name".to_string(), fenster.get_schrift_name().to_string()),
        ("zeile_hoehe".to_string(), fenster.get_zeile_hoehe().to_string()),
        ("symbologie".to_string(), fenster.get_zeile_symbole().to_string()),
        ("ausrichtung".to_string(), fenster.get_zeile_ausrichtung().to_string()),
        ("dichte".to_string(), fenster.get_dichte().to_string()),
        (
            "ueber_bluetooth".to_string(),
            if UEBER_BLUETOOTH.load(std::sync::atomic::Ordering::Relaxed) {
                "ja".to_string()
            } else {
                "nein".to_string()
            },
        ),
    ];
    let _ = vorlagen::speichere("einstellungen", &felder);
}

/// Zwischen USB und Bluetooth umschalten und den Drucker neu abfragen.
fn verbindung_umschalten(schwach: slint::Weak<LabelApp>) {
    let Some(fenster) = schwach.upgrade() else { return };
    let neu = !UEBER_BLUETOOTH.load(std::sync::atomic::Ordering::Relaxed);
    UEBER_BLUETOOTH.store(neu, std::sync::atomic::Ordering::Relaxed);
    fenster.set_ueber_bluetooth(neu);
    if neu {
        match bluetooth_adresse() {
            Ok(adresse) => fenster.set_hinweis(
                format!("Bluetooth aktiv: {adresse}").as_str().into(),
            ),
            Err(meldung) => fenster.set_hinweis(meldung.as_str().into()),
        }
    } else {
        fenster.set_hinweis(format!("USB wieder aktiv: {}", usb_pfad()).as_str().into());
    }
    einstellungen_speichern(&fenster);
    gerat_abfragen(schwach.clone());
}

fn gerat_abfragen(schwach: slint::Weak<LabelApp>) {
    std::thread::spawn(move || {
        let ergebnis = (|| -> Result<_, Box<dyn Error + Send + Sync>> {
            let mut verbindung = verbindung_offnen()?;
            let info = device::info(&mut *verbindung)?;
            let status = device::zustand(&mut *verbindung)?;
            Ok((verbindung.bezeichnung(), info, status))
        })();
        let schwach = schwach.clone();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(fenster) = schwach.upgrade() else { return };
            match ergebnis {
                Ok((bezeichnung, info, status)) => {
                    fenster.set_verbindung(bezeichnung.as_str().into());
                    fenster.set_modell(leere_fallback(&info.modell).as_str().into());
                    fenster.set_firmware(
                        format!(
                            "Firmware {} · Boot {}",
                            leere_fallback(&info.firmware),
                            leere_fallback(&info.boot)
                        )
                        .as_str()
                        .into(),
                    );
                    fenster.set_serie(leere_fallback(&info.serie).as_str().into());
                    fenster.set_akku(
                        info.akku
                            .map(|p| format!("Akku {p} %"))
                            .unwrap_or_else(|| "Akku: keine Antwort".to_string())
                            .as_str()
                            .into(),
                    );
                    fenster.set_schlafzeit(
                        info.schlafzeit
                            .map(|m| format!("Schlafzeit {m} Minuten"))
                            .unwrap_or_else(|| "Schlafzeit: keine Antwort".to_string())
                            .as_str()
                            .into(),
                    );
                    fenster.set_zustand(status.zustand.text().as_str().into());
                    fenster.set_stoerung(status.zustand.stoerung());
                }
                Err(fehler) => {
                    fenster.set_verbindung(format!("USB: {fehler}").as_str().into());
                    fenster.set_zustand("kein Drucker erreicht".into());
                    fenster.set_stoerung(true);
                }
            }
        });
    });
}

/// Das Etikett so, wie es auf dem Schirm liegt, in Punkte umrechnen und drucken.
fn drucken_aus_der_flaeche(schwach: slint::Weak<LabelApp>) {
    let Some(fenster) = schwach.upgrade() else { return };
    let stufe = fenster.get_dichte() as u8;
    let anzahl = fenster.get_anzahl().max(1) as usize;
    let objekte = objekte_holen(&fenster);

    // Was über das Etikett hinausragt, fehlt auf dem Druck; das sagen wir dazu.
    let ragt_hinaus = |x: f32, y: f32, breite: f32, hoehe: f32| {
        x < 0.0
            || y < 0.0
            || x + breite > ETIKETT_LAENGE_MM as f32
            || y + hoehe > ETIKETT_BREITE_MM as f32
    };
    let warnung = if objekte
        .iter()
        .any(|objekt| ragt_hinaus(objekt.x, objekt.y, objekt.w, objekt.h))
    {
        " · Objekt ragt über das Etikett, der Rand fehlt"
    } else {
        ""
    };
    let warnung = warnung.to_string();

    let (breite, hoehe) = commands::etikett_punkte(ETIKETT_LAENGE_MM, ETIKETT_BREITE_MM);
    // Der Schirm zeigt das Etikett liegend: 50 mm nebeneinander, 15 mm untereinander.
    // Der Drucker will es hoch. Also erst in Schirlage rechnen, dann drehen.
    let schirm_breite = (ETIKETT_LAENGE_MM * commands::PUNKTE_PRO_MM) as u16;
    let schirm_hoehe = (ETIKETT_BREITE_MM * commands::PUNKTE_PRO_MM) as u16;
    let gerendert = (|| -> Result<Vec<u8>, String> {
        let mut schirm = render::etikett(schirm_breite, schirm_hoehe);
        for objekt in &objekte {
            match objekt.typ {
                0 if !objekt.datei.is_empty() => render::bild_auf_etikett(
                    &mut schirm,
                    &render::Bildplatz {
                        pfad: PathBuf::from(objekt.datei.to_string()),
                        x_mm: objekt.x,
                        y_mm: objekt.y,
                        breite_mm: objekt.w,
                        hoehe_mm: objekt.h,
                    },
                )?,
                1 if !objekt.inhalt.is_empty() && !objekt.datei.is_empty() => render::text_auf_etikett(
                    &mut schirm,
                    &render::Textplatz {
                        pfad: PathBuf::from(objekt.datei.to_string()),
                        inhalt: objekt.inhalt.to_string(),
                        x_mm: objekt.x,
                        y_mm: objekt.y,
                        hoehe_mm: objekt.hoehe_mm,
                        breite_faktor: objekt.breite_faktor,
                        ausrichtung: objekt.ausrichtung,
                    },
                    commands::PUNKTE_PRO_MM as f32,
                )?,
                2 | 3 if !objekt.inhalt.is_empty() => {
                    let code = codes::bauen(&objekt.inhalt.to_string(), objekt.typ, objekt.symbole)?;
                    let modul = codes::modul_punkte(
                        &code,
                        objekt.w,
                        objekt.h,
                        commands::PUNKTE_PRO_MM,
                    );
                    codes::setzen(
                        &mut schirm,
                        &code,
                        objekt.x,
                        objekt.y,
                        objekt.h,
                        modul,
                        commands::PUNKTE_PRO_MM,
                        &objekt.datei.to_string(),
                    )?;
                }
                _ => {}
            }
        }
        Ok(schirm
            .gedreht(true)
            .verschoben(
                -commands::VERSATZ_TIEFER_MM * commands::PUNKTE_PRO_MM as i32,
                commands::VERSATZ_RECHTS_MM * commands::PUNKTE_PRO_MM as i32,
            )
            .daten)
    })();

    let raster = match gerendert {
        Ok(raster) => raster,
        Err(meldung) => {
            fenster.set_hinweis(meldung.as_str().into());
            return;
        }
    };
    einstellungen_speichern(&fenster);

    let raster_kopie = raster.clone();
    std::thread::spawn(move || {
        let ergebnis = (|| -> Result<_, Box<dyn Error + Send + Sync>> {
            let mut verbindung = verbindung_offnen()?;
            let auftrag = device::Auftrag {
                quer_punkte: breite,
                vorschub_punkte: hoehe,
                stufe,
            };
            device::drucke(&mut *verbindung, &auftrag, &vec![raster_kopie; anzahl])
                .map_err(Into::into)
        })();
        let meldung = match ergebnis {
            Ok(anzahl) => format!(
                "{anzahl} Etikett(en) {breite} x {hoehe} Punkt gedruckt, Stufe {stufe}{warnung}"
            ),
            Err(fehler) => format!("Drucken fehlgeschlagen: {fehler}{warnung}"),
        };
        let schwach = schwach.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(fenster) = schwach.upgrade() {
                fenster.set_hinweis(meldung.as_str().into());
            }
        });
    });
}

fn kalibrieren(schwach: slint::Weak<LabelApp>) {
    std::thread::spawn(move || {
        let ergebnis = (|| -> Result<_, Box<dyn Error + Send + Sync>> {
            let mut verbindung = verbindung_offnen()?;
            device::kalibrieren(&mut *verbindung).map_err(Into::into)
        })();
        let meldung = match ergebnis {
            Ok(()) => "Zum nächsten Etikett vorgeschoben".to_string(),
            Err(fehler) => format!("Vorschub fehlgeschlagen: {fehler}"),
        };
        let schwach = schwach.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(fenster) = schwach.upgrade() {
                fenster.set_hinweis(meldung.as_str().into());
            }
        });
    });
}

// ---------- Vorlagen ----------

/// Die Liste der gespeicherten Vorlagen in die Oberfläche schreiben.
fn vorlagen_zeigen(fenster: &LabelApp) {
    let namen: Vec<slint::SharedString> = vorlagen::liste()
        .into_iter()
        .map(slint::SharedString::from)
        .collect();
    fenster.set_vorlagen_liste(namen.as_slice().into());
}

/// Der Name der am Auswahlkasten gewählten Vorlage.
fn gewaehlte_vorlage(fenster: &LabelApp) -> Option<String> {
    let stelle = fenster.get_vorlage_index();
    if stelle < 0 {
        return None;
    }
    fenster
        .get_vorlagen_liste()
        .row_data(stelle as usize)
        .map(|name| name.to_string())
}

/// Die Zahlenwerte aus einer Vorlage.
fn dezimal(felder: &std::collections::BTreeMap<String, String>, name: &str) -> Option<f32> {
    felder.get(name)?.parse().ok()
}

fn vorlage_speichern(schwach: slint::Weak<LabelApp>) {
    let Some(fenster) = schwach.upgrade() else { return };
    let name = fenster.get_vorlage_name().trim().to_string();
    if name.is_empty() {
        fenster.set_hinweis("Vorlage braucht einen Namen".into());
        return;
    }
    let objekte = objekte_holen(&fenster);
    let mut felder: Vec<(String, String)> = vec![
        (
            "schrift_datei".to_string(),
            fenster.get_schrift_datei().to_string(),
        ),
        ("schrift_name".to_string(), fenster.get_schrift_name().to_string()),
        ("dichte".to_string(), fenster.get_dichte().to_string()),
        ("objekt_anzahl".to_string(), objekte.len().to_string()),
    ];
    for (n, objekt) in objekte.iter().enumerate() {
        let stelle = n + 1;
        felder.extend([
            (format!("objekt{stelle}_typ"), objekt.typ.to_string()),
            (format!("objekt{stelle}_x"), objekt.x.to_string()),
            (format!("objekt{stelle}_y"), objekt.y.to_string()),
            (format!("objekt{stelle}_w"), objekt.w.to_string()),
            (format!("objekt{stelle}_h"), objekt.h.to_string()),
            (format!("objekt{stelle}_datei"), objekt.datei.to_string()),
            (format!("objekt{stelle}_schrift_name"), objekt.schrift_name.to_string()),
            (format!("objekt{stelle}_inhalt"), objekt.inhalt.to_string()),
            (format!("objekt{stelle}_hoehe"), objekt.hoehe_mm.to_string()),
            (format!("objekt{stelle}_symbole"), objekt.symbole.to_string()),
            (format!("objekt{stelle}_breite"), objekt.breite_faktor.to_string()),
            (format!("objekt{stelle}_ausrichtung"), objekt.ausrichtung.to_string()),
        ]);
    }
    match vorlagen::speichere(&name, &felder) {
        Ok(pfad) => {
            fenster.set_hinweis(
                format!("Vorlage „{name}“ gespeichert in {}", pfad.display()).as_str().into(),
            );
            vorlagen_zeigen(&fenster);
        }
        Err(fehler) => fenster
            .set_hinweis(format!("Speichern fehlgeschlagen: {fehler}").as_str().into()),
    }
}

fn vorlage_laden(schwach: slint::Weak<LabelApp>) {
    let Some(fenster) = schwach.upgrade() else { return };
    let Some(name) = gewaehlte_vorlage(&fenster) else {
        fenster.set_hinweis("erst eine Vorlage in der Liste wählen".into());
        return;
    };
    match vorlagen::lesen(&name) {
        Ok(felder) => {
            if let Some(wert) = felder.get("schrift_datei") {
                fenster.set_schrift_datei(wert.as_str().into());
            }
            if let Some(wert) = felder.get("schrift_name") {
                fenster.set_schrift_name(wert.as_str().into());
            }
            if let Some(wert) = dezimal(&felder, "dichte") {
                fenster.set_dichte(wert);
            }

            let anzahl = felder
                .get("objekt_anzahl")
                .and_then(|a| a.parse::<usize>().ok());
            let mut objekte: Vec<EtikettObjekt> = Vec::new();
            match anzahl {
                // neue Vorlagen: alle Objekte einzeln
                Some(anzahl) => {
                    for stelle in 1..=anzahl {
                        let hol = |feld: &str| {
                            felder
                                .get(&format!("objekt{stelle}_{feld}"))
                                .cloned()
                                .unwrap_or_default()
                        };
                        let typ: i32 = hol("typ").parse().unwrap_or(1);
                        let x: f32 = hol("x").parse().unwrap_or(2.0);
                        let y: f32 = hol("y").parse().unwrap_or(1.0);
                        let w: f32 = hol("w").parse().unwrap_or(20.0);
                        let h: f32 = hol("h").parse().unwrap_or(13.0);
                        let datei = hol("datei");
                        let schrift_name = hol("schrift_name");
                        let inhalt = hol("inhalt");
                        let hoehe_mm: f32 = hol("hoehe").parse().unwrap_or(5.0);
                        let symbologie: i32 = hol("symbole").parse().unwrap_or(0);
                        let breite_faktor: f32 = hol("breite").parse().unwrap_or(1.0);
                        let ausrichtung: i32 = hol("ausrichtung").parse().unwrap_or(0);
                        let (bild, w, h) = if typ == 0 {
                            match bild_geometrie(Path::new(&datei)) {
                                Ok((bild, _)) => (bild, w, h),
                                Err(_) => (slint::Image::default(), w, h),
                            }
                        } else if typ == 1 {
                            text_bild(&inhalt, &datei, hoehe_mm, breite_faktor, ausrichtung)
                        } else {
                            // Der Code wird gleich aus seinem Inhalt gezeichnet
                            (slint::Image::default(), w, h)
                        };
                        objekte.push(EtikettObjekt {
                            typ,
                            x,
                            y,
                            w,
                            h,
                            datei: datei.into(),
                            schrift_name: schrift_name.into(),
                            inhalt: inhalt.into(),
                            hoehe_mm,
                            symbole: symbologie,
                            breite_faktor,
                            ausrichtung,
                            bild,
                        });
                        if typ == 2 || typ == 3 {
                            if let Some(objekt) = objekte.last_mut() {
                                if let Err(meldung) = code_zeichnen(objekt) {
                                    fenster.set_hinweis(meldung.as_str().into());
                                }
                            }
                        }
                    }
                }
                // alte Vorlagen: ein Bild und ein Text in den alten Feldern
                None => {
                    if let Some(pfad) = felder.get("bild") {
                        if !pfad.is_empty() {
                            if let Ok((bild, _)) = bild_geometrie(Path::new(pfad)) {
                                let x = dezimal(&felder, "bild_x").unwrap_or(3.0);
                                let y = dezimal(&felder, "bild_y").unwrap_or(1.0);
                                let w = dezimal(&felder, "bild_breite").unwrap_or(20.0);
                                let h = dezimal(&felder, "bild_hoehe").unwrap_or(13.0);
                                objekte.push(EtikettObjekt {
                                    typ: 0,
                                    x,
                                    y,
                                    w,
                                    h,
                                    datei: pfad.as_str().into(),
                                    schrift_name: "".into(),
                                    inhalt: "".into(),
                                    hoehe_mm: 0.0,
                                    symbole: 0,
                                    breite_faktor: 1.0,
                                    ausrichtung: 0,
                                    bild,
                                });
                            }
                        }
                    }
                    let inhalt = felder.get("text").cloned().unwrap_or_default();
                    if !inhalt.is_empty() {
                        let datei = felder
                            .get("schrift_datei")
                            .cloned()
                            .unwrap_or_else(|| fenster.get_schrift_datei().to_string());
                        let schrift_name = felder
                            .get("schrift_name")
                            .cloned()
                            .unwrap_or_else(|| fenster.get_schrift_name().to_string());
                        let hoehe_mm = dezimal(&felder, "text_hoehe").unwrap_or(5.0);
                        let (bild, w, h) = text_bild(&inhalt, &datei, hoehe_mm, 1.0, 0);
                        objekte.push(EtikettObjekt {
                            typ: 1,
                            x: dezimal(&felder, "text_x").unwrap_or(16.0),
                            y: dezimal(&felder, "text_y").unwrap_or(4.0),
                            w,
                            h,
                            datei: datei.into(),
                            schrift_name: schrift_name.into(),
                            inhalt: inhalt.into(),
                            hoehe_mm,
                            symbole: 0,
                            breite_faktor: 1.0,
                            ausrichtung: 0,
                            bild,
                        });
                    }
                }
            }
            objekte_setzen(&fenster, &objekte);
            fenster.set_gewaehlt(-1);
            fenster.set_vorlage_name(name.as_str().into());
            fenster.set_hinweis(format!("Vorlage „{name}“ geladen").as_str().into());
        }
        Err(fehler) => fenster
            .set_hinweis(format!("„{name}“ ließ sich nicht lesen: {fehler}").as_str().into()),
    }
}

fn vorlage_loeschen(schwach: slint::Weak<LabelApp>) {
    let Some(fenster) = schwach.upgrade() else { return };
    let Some(name) = gewaehlte_vorlage(&fenster) else {
        fenster.set_hinweis("erst eine Vorlage in der Liste wählen".into());
        return;
    };
    match vorlagen::loeschen(&name) {
        Ok(()) => {
            fenster.set_vorlage_index(-1);
            vorlagen_zeigen(&fenster);
            fenster.set_hinweis(format!("Vorlage „{name}“ gelöscht").as_str().into());
        }
        Err(fehler) => fenster
            .set_hinweis(format!("Löschen fehlgeschlagen: {fehler}").as_str().into()),
    }
}
