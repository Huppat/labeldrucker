# Woher das Icon kommt

Die Gerätezeichnung stammt aus dem **Marklife-P15-Handbuch**:
<https://marklife.net/docs/user-manual>, Bild `images/docs/user-manual/p15/03-parts-diagram.webp`
(abgerufen am 18.12.2026). Es zeigt das Gerät in Dreiviertel-Ansicht mit Schnittschlitz,
Öffnungsknopf, Einschaltknopf und Typ-C-Buchse.

`quelle-ausschnitt.png` ist dieses Bild, auf das Gerät beschnitten (770 × 696 Punkt).
`icon/bauen.py` holt daraus die dunkle Kontur, lässt die gepunkteten Beschriftungslinien
weg (kleine zusammenhängende Inseln unter 90 Bildpunkten) und setzt ein Etikett mit drei
Textzeilen über den Schnittschlitz. Ergebnis: `labeldrucker-<Seite>.png` in 512, 256, 128,
64, 48, 32, 24 und 16 Punkt.

Installiert werden die Bilder nach `~/.local/share/icons/hicolor/<Seite>x<Seite>/apps/labeldrucker.png`;
der Menüeintrag liegt in `~/.local/share/applications/labeldrucker.desktop`.

**Lizenz:** Die Zeichnung ist Material von Marklife bzw. PRISTAR, nicht von uns. Das
Repository ist privat, der Nachbau für den eigenen Schreibtisch ist damit unproblematisch.
Vor einer Veröffentlichung des Repos wäre zu klären, ob `quelle-ausschnitt.png` und das
daraus gebaute Icon drinbleiben dürfen – oder ob ein eigenes Bild her muss.
