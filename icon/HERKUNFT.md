# Woher das Icon kommt

Die Gerätezeichnung stammt aus dem **Marklife-P15-Handbuch**:
<https://marklife.net/docs/user-manual>, Bild `images/docs/user-manual/p15/03-parts-diagram.webp`
(abgerufen am 18.12.2026). Es zeigt das Gerät in Dreiviertel-Ansicht mit Schnittschlitz,
Öffnungsknopf, Einschaltknopf und Typ-C-Buchse.

`quelle-ausschnitt.png` ist dieses Bild, auf das Gerät beschnitten (770 × 696 Punkt) —
es liegt **nicht im Repository**, weil es Marklife-Material ist. Wer das Icon nachbaut,
legt es selbst in diesen Ordner; `icon/bauen.py` sagt dann, was fehlt.
`icon/bauen.py` holt daraus die dunkle Kontur, lässt die gepunkteten Beschriftungslinien
weg (kleine zusammenhängende Inseln unter 90 Bildpunkten) und setzt ein Etikett mit drei
Textzeilen über den Schnittschlitz. Ergebnis: `labeldrucker-<Seite>.png` in 512, 256, 128,
64, 48, 32, 24 und 16 Punkt.

Installiert werden die Bilder nach `~/.local/share/icons/hicolor/<Seite>x<Seite>/apps/labeldrucker.png`;
der Menüeintrag liegt in `~/.local/share/applications/labeldrucker.desktop`.

**Lizenz:** Die Zeichnung ist Material von Marklife bzw. PRISTAR, nicht von uns. Das
Ausgangsbild liegt deshalb außerhalb des Repos. Die eingecheckten `labeldrucker-<Seite>.png`
sind daraus gebaut – also eine abgeleitete Zeichnung des Geräts, mit eigenem Etikett
darüber und ohne Beschriftung. Falls Marklife oder PRISTAR das nicht wollen: ersetzen
kann man das Icon, indem man die Kontur selbst zeichnet; die Größe der PNGs und die
Installationsorte bleiben gleich.
