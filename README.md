# Labeldrucker – Etiketten-Editor für den MarkLife P15

Linux-App in Rust und [Slint](https://slint.dev): Etiketten bauen und auf den
Mini-Etikettendrucker **MarkLife P15** (USB `5958:0015`) drucken.

Der Drucker kommt nur mit einer Android-App, und die App kann kein USB. Diese App
spricht das Druckprotokoll selbst — über USB **oder** Bluetooth.

## Das Etikett

50 mm lang × 15 mm breit, 8 Punkt pro mm (203 dpi), also **400 × 120 Punkt**.
Zwischen den Etiketten sitzen 18 mm Lücke; der Drucker sucht sie über einen Sensor.

Der Drucker kann **keinen Text** — auch Schrift wird von der App gerastert und als
Bild gesendet.

## Oberfläche

* **Bild** – legt ein leeres Feld auf das Etikett; die Grafik zieht man aus dem
  Dateimanager hinein. Grafiken kann man auch direkt auf das Etikett fallen lassen.
* **Text** – ein Feld, das mehrere Zeilen tragen kann: im Eingabefeld setzt
  **Enter** eine neue Zeile, der Zeilenabstand kommt von der Schriftgröße.
  Der Knopf daneben stellt die **Ausrichtung** der Zeilen untereinander auf
  **links**, **mittig** oder **rechts**.
  Mit den seitlichen Greifpunkten zieht man die **Breite** des Textes, ohne die
  Buchstabenhöhe anzufassen – so werden zu eng oder zu weit laufende Schriften
  schmaler oder breiter. Der Faktor bleibt am Feld hängen und wandert mit in die
  Vorlage. Hoch zieht man wie bisher die Schriftgröße.
* **QR** und **Barcode** – legen ein Code-Feld auf das Etikett. Den Inhalt tippt
  man in die Zeile oben; beim Barcode kommt dort noch die Art dazu
  (**Code 128** oder **EAN 13**). Bei EAN 13 genügen 12 Ziffern, die Prüfziffer
  rechnet die App dazu, und die Ziffern stehen unter den Strichen.
  Ein Feld mit einem halbfertigen Inhalt bleibt stehen und die Meldung sagt,
  was fehlt.
* **entfernen** – nimmt das angeklickte Feld.
* Alle Felder – Bild, Text und Codes – lassen sich mit der Maus verschieben und an
  acht Greifpunkten skalieren. Bei den Codes bleibt die Modulseite eine
  **ganze Zahl von Punkten**: das Feld
  springt auf die echte Größe des Codes. Ein gedehnter Code druckt ungleiche
  Striche, und Scanner tun sich damit schwer.
* Zoom und „einpassen".
* **Vorlagen** speichern und laden: `~/.config/labeldrucker/vorlagen/`.
* Gewählte **Schrift und Schriftgröße** bleiben über Neustarts erhalten
  (`vorlagen/einstellungen.etikett`).
* **Anzahl** (1–99) für Seriesdruck hintereinander.
* **zum nächsten Etikett schieben** – Vorschub über den Sensor, wenn ein Etikett
  unter dem Kopf stehen geblieben ist.
* **auf Bluetooth umschalten** / **auf USB umschalten**.

## Bauen

    cargo build --release      # -> target/release/labeldrucker

Nötig sind Rust (Ausgabe 1.85 oder neuer, die `Cargo.toml` nutzt Edition 2024) und
die Entwicklungspakete von **Qt 6**. Das Qt-Backend ist Absicht: nur es nimmt
Datei-Übergaben aus anderen Programmen an, das Standard-Backend von Slint nicht.

## Icon und Start

Das Icon liegt fertig im Repo (`icon/labeldrucker-<Seite>.png`). Gebaut hat es
`python3 -I icon/bauen.py` aus einer Gerätezeichnung des Marklife-Handbuches; diese
Zeichnung ist Marklife-Material und liegt nicht im Repo, wer nachbauen will, legt sie
selbst in `icon/` (Herkunft und Lizenz in `icon/HERKUNFT.md`). Installiert liegt es als
`~/.local/share/icons/hicolor/…/apps/labeldrucker.png`, der Menüeintrag heißt
**Labeldrucker** und liegt in `~/.local/share/applications/labeldrucker.desktop`.
Über die Verknüpfung gestartete Bilder landen direkt auf dem Etikett.

## Drucker anschließen

**USB** – der Drucker erscheint als `/dev/usb/lp0`. Der Nutzer muss in der Gruppe
`lp` sein, Root ist nicht nötig.

**Bluetooth** – es tauchen zwei Kennungen auf: `P15_…` und `P15_…_BLE`. Die
BLE-Kennung lehnt das Koppeln ab (`AuthenticationFailed`); zu koppeln ist die
**klassische** Kennung `P15_…`. Gedruckt wird über RFCOMM-Kanal 1 — es sind
dieselben Bytes wie am USB. Die App sucht das gekoppelte Gerät mit `P15` im Namen;
mit `LABELDRUCKER_BT=AA:BB:CC:DD:EE:FF labeldrucker` lässt sich die Adresse setzen.

## Kommandozeile

Ohne Argumente startet die Oberfläche. Außerdem:

    labeldrucker info                        Modell, Firmware, Serie, Akku, Schlafzeit
    labeldrucker status                      bereit / kein Papier / Deckel offen / …
    labeldrucker testdruck [Anzahl] [Stufe]  Probendruck, Stufe 1 bis 3
    labeldrucker drucke <bild.png> [Stufe]   ein Bild auf ein Etikett
    labeldrucker vorschau <bild> <aus.png>   gerastertes Etikett als PNG, ohne Drucker
           [x y breite höhe]             mit --text "<inhalt>" --schrift <datei>
                                          auch Text: --groesse <mm>, --breite
                                          <faktor> (1 = gewachsene Form) und
                                          --ausrichtung 0|1|2 (links, mittig,
                                          rechts); \n im Text trennt die Zeilen
    labeldrucker code <inhalt> [aus.png]     QR, Code 128 oder EAN 13 als PNG
           [qr|code128|ean13]            (ohne Drucker; mit --schrift <datei>
                                          stehen unter dem Barcode die Ziffern)
    labeldrucker marker                      Markierung aller vier Ecken
    labeldrucker kamm                        Messkamm im Millimeterabstand
    labeldrucker rand <Befehl>               Randsetzen zum Ausprobieren

Zusätzlich `--bluetooth` (über Bluetooth statt USB), `LABELDRUCKER_BT=<adresse>` und
`LABELDRUCKER_OHNE_RAND=1` (den Rand-Befehl weglassen).

## Die Druckfolge

Am Gerät verifiziert:

    00 00 00 00 00 00      aufwecken
    1F 70 02 <2|6|10>      Drucktiefe, Stufe 1 / 2 / 3
    10 FF F1 02            Drucker aktivieren  – fehlt er, passiert nichts
    1F 11 51               Positionserkennung an  (einmal pro Serie)
    1D 76 30 00 <w lo,hi> <h lo,hi> <Raster>     Etikett (ESC/POS GS v 0, 1 bit/Pixel)
    1F 12 20 00            nächstes Etikett, sensorgeführt  (nach jedem Etikett)
    1F 11 50               Positionserkennung aus (nach dem letzten Etikett)
    10 FF F1 45            freigeben

Status fragt `10 FF 40` ab; `1F 20 00` antwortet am USB nicht. Abgesehen davon
antworten Modell `10 FF 20 F0`, Firmware `… F1`, Serie `… F2`, Boot `… EF` und
Akku `10 FF 50 F1`.

## Was (noch) nicht geht

* Barcode-Arten über Code 128 und EAN 13 hinaus (Code 39, EAN 8, ITF, UPC,
  Codabar) sind nicht eingebaut.
* Keine Geräteauswahl in der Oberfläche — die Adresse kommt aus der Suche oder aus
  `LABELDRUCKER_BT`.
* Ein Etikett **zurückziehen** kann der P15 nicht. Zwei Sondierungen durch die
  Vorschubbefehle haben kein rückwärts laufendes Kommando gefunden; das Zurückziehen
  bei einer Kalibrierung gehört zur Kantensuche und ist nicht separat auslösbar.
* Linux only: `/dev/usb/lp0`, RFCOMM und das Qt-Backend.
