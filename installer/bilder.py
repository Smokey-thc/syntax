"""Zeichnet Icon und Bilder für den Installer aus dem Logo. Nur nötig, wenn sich Aussehen oder Texte ändern: python installer/bilder.py"""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

HIER = Path(__file__).parent
GRUND, HELL, ORANGE, RAND, DUNKEL = "#1b1512", "#f7f4f1", "#e4521b", "#4a3c34", "#2a211d"
OBEN = [(190, 92), (128, 56), (66, 92), (120, 123.4)]
UNTEN = [(136, 132.6), (190, 164), (128, 200), (66, 164)]


def band(punkte, breite):
    """Linienzug mit spitzen Ecken als Vieleck, wie stroke im SVG."""
    normal = []
    for (x0, y0), (x1, y1) in zip(punkte, punkte[1:]):
        n = ((x1 - x0) ** 2 + (y1 - y0) ** 2) ** 0.5
        normal.append((-(y1 - y0) / n, (x1 - x0) / n))
    seiten = []
    for s in (breite / 2, -breite / 2):
        seite = []
        for i, (x, y) in enumerate(punkte):
            a, b = normal[max(i - 1, 0)], normal[min(i, len(normal) - 1)]
            k = 1 + a[0] * b[0] + a[1] * b[1]
            seite.append((x + s * (a[0] + b[0]) / k, y + s * (a[1] + b[1]) / k))
        seiten.append(seite)
    return seiten[0] + seiten[1][::-1]


def logo(groesse, kachel):
    g = groesse * 8
    bild = Image.new("RGBA", (g, g), (0, 0, 0, 0) if kachel else GRUND)
    d = ImageDraw.Draw(bild)
    if kachel:
        d.rounded_rectangle((0, 0, g - 1, g - 1), g * 58 / 256, fill=GRUND)
        um = lambda p: tuple((v * 0.96 + 5.12) * g / 256 for v in p)
    else:
        um = lambda p: tuple((v - 28) * g / 200 for v in p)
    for punkte, farbe in ((OBEN, HELL), (UNTEN, ORANGE)):
        d.polygon([um(p) for p in band(punkte, 34)], fill=farbe)
    return bild.resize((groesse, groesse), Image.LANCZOS)


def knopf(name, text, breite, voll):
    # doppelte Größe: bleibt auch auf hochauflösenden Bildschirmen scharf
    b, h, f = breite * 2, 44 * 2, 4
    bild = Image.new("RGB", (b * f, h * f), GRUND)
    d = ImageDraw.Draw(bild)
    d.rounded_rectangle((2, 2, b * f - 3, h * f - 3), 10 * 2 * f, fill=ORANGE if voll else DUNKEL, outline=ORANGE if voll else RAND, width=2 * f)
    d.text((b * f / 2, h * f / 2), text, font=ImageFont.truetype("seguisb.ttf", 15 * 2 * f), fill="#ffffff" if voll else HELL, anchor="mm")
    bild.resize((b, h), Image.LANCZOS).save(HIER / "bilder" / name)


groessen = [16, 24, 32, 48, 64, 128, 256]
icons = [logo(g, True) for g in groessen]
icons[-1].save(HIER / "syntax.ico", sizes=[(g, g) for g in groessen], append_images=icons[:-1])
logo(192, False).convert("RGB").save(HIER / "bilder" / "logo.png")
for name, farbe in (("balken.png", ORANGE), ("spur.png", DUNKEL)):
    Image.new("RGB", (8, 8), farbe).save(HIER / "bilder" / name)
for sprache, texte in {"de": ("Installieren", "Syntax starten", "Schließen"), "en": ("Install", "Start Syntax", "Close")}.items():
    knopf(f"installieren-{sprache}.png", texte[0], 220, True)
    knopf(f"starten-{sprache}.png", texte[1], 220, True)
    knopf(f"schliessen-{sprache}.png", texte[2], 130, False)
for name, an in (("haken-an.png", True), ("haken-aus.png", False)):
    bild = Image.new("RGB", (320, 320), GRUND)
    d = ImageDraw.Draw(bild)
    d.rounded_rectangle((8, 8, 311, 311), 72, fill=ORANGE if an else DUNKEL, outline=ORANGE if an else RAND, width=16)
    if an:
        d.line([(88, 164), (140, 216), (236, 110)], fill="#ffffff", width=36, joint="curve")
    bild.resize((40, 40), Image.LANCZOS).save(HIER / "bilder" / name)
