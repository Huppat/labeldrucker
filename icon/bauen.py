#!/usr/bin/env python3
"""Das App-Icon aus der Gerätezeichnung bauen.

    python3 -I icon/bauen.py

Grundlage ist `quelle-ausschnitt.png`: die Dreiviertel-Ansicht des P15 aus dem
Marklife-Handbuch (siehe HERKUNFT.md), freigestellt auf 770 × 696 Punkt. Daraus
wird die dunkle Kontur genommen, die gepunkteten Beschriftungslinien fallen weg,
und über dem Schnittschlitz sitzt ein Etikett mit drei Textzeilen.

Die Zeichnung ist Material von Marklife bzw. PRISTAR und liegt **nicht** im
Repository. Wer das Icon nachbauen will, holt sie sich selbst in diesen Ordner –
die fertigen `labeldrucker-<Seite>.png` sind eingecheckt.
"""

import os
import sys
from PIL import Image, ImageDraw

GRUND = os.path.dirname(os.path.abspath(__file__))
KANVAS = 512
TINTE = (38, 51, 63)
GRAU = (110, 122, 133, 255)
SEITEN = (512, 256, 128, 64, 48, 32, 24, 16)
QUELLE = os.path.join(GRUND, 'quelle-ausschnitt.png')

if not os.path.exists(QUELLE):
    sys.exit(
        "quelle-ausschnitt.png fehlt in icon/ – die Gerätezeichnung aus dem "
        "Marklife-Handbuch dort ablegen (Adresse in HERKUNFT.md), dann noch mal."
    )


def kontur():
    """Nur die Linien des Geräts: dunkle Pixel, ohne die Punktlinien der Beschriftung."""
    umriss = Image.open(QUELLE).convert('L')
    punkte = {(y, x) for y in range(umriss.height) for x in range(umriss.width)
              if umriss.getpixel((x, y)) < 150}
    gruppen = []
    unerledigt = set(punkte)
    while unerledigt:
        start = unerledigt.pop()
        stapel, gruppe = [start], []
        while stapel:
            y, x = stapel.pop()
            gruppe.append((y, x))
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    nachbar = (y + dy, x + dx)
                    if nachbar in unerledigt:
                        unerledigt.remove(nachbar)
                        stapel.append(nachbar)
        gruppen.append(gruppe)
    # Die Punkte der Beschriftung sind kleine Inseln, die Kontur ist ein großes Ganzes
    maske = Image.new('L', umriss.size, 0)
    gesetzt = maske.load()
    for gruppe in gruppen:
        if len(gruppe) < 90:
            continue
        for y, x in gruppe:
            gesetzt[x, y] = 255
    return maske


def bauen():
    karte = Image.new('RGBA', (KANVAS, KANVAS), (0, 0, 0, 0))
    zeiger = ImageDraw.Draw(karte)
    zeiger.rounded_rectangle([8, 8, KANVAS - 8, KANVAS - 8], radius=110,
                             fill=(238, 242, 247, 255), outline=(185, 194, 203, 255), width=9)

    maske = kontur()
    gerat = Image.merge('RGBA', [Image.new('L', maske.size, wert) for wert in TINTE] + [maske])
    massstab = 330.0 / maske.width
    breite, hoehe = int(maske.width * massstab), int(maske.height * massstab)
    px, py = (KANVAS - breite) // 2 + 10, KANVAS - 40 - hoehe
    gerat = gerat.resize((breite, hoehe), Image.LANCZOS)

    # Das Etikett, das aus dem Schlitz kommt
    a = (px + int(288 * massstab), py + int(124 * massstab))
    b = (px + int(482 * massstab), py + int(80 * massstab))
    richtung = (b[0] - a[0], b[1] - a[1])
    laenge = (richtung[0] ** 2 + richtung[1] ** 2) ** 0.5
    senkrecht = (-richtung[1] / laenge, richtung[0] / laenge)
    if senkrecht[1] > 0:
        senkrecht = (-senkrecht[0], -senkrecht[1])
    hoch = 118
    ecken = [a, b,
             (int(b[0] + hoch * senkrecht[0]), int(b[1] + hoch * senkrecht[1])),
             (int(a[0] + hoch * senkrecht[0]), int(a[1] + hoch * senkrecht[1]))]
    zeiger.polygon(ecken, fill=(255, 255, 255, 255), outline=TINTE, width=7)
    for anteil in (0.40, 0.64, 0.88):
        anfang = (int(a[0] + (ecken[3][0] - a[0]) * anteil + 0.18 * richtung[0] + 10 * senkrecht[0]),
                  int(a[1] + (ecken[3][1] - a[1]) * anteil + 0.18 * richtung[1] + 10 * senkrecht[1]))
        ende = (int(anfang[0] + richtung[0] * 0.52), int(anfang[1] + richtung[1] * 0.52))
        zeiger.line([anfang, ende], fill=GRAU, width=9)

    karte.alpha_composite(gerat, (px, py))
    for seite in SEITEN:
        karte.resize((seite, seite), Image.LANCZOS).save(os.path.join(GRUND, f'labeldrucker-{seite}.png'))
    print('geschrieben: ' + ', '.join(f'labeldrucker-{s}.png' for s in SEITEN))


if __name__ == '__main__':
    bauen()
