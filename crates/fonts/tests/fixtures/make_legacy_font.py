"""Build the legacy-name test font: Lámina Legacy Semibold (contributor-original, CC0-1.0).

Usage: python make_legacy_font.py legacy-semibold.ttf legacy-regular.ttf legacy-variable.ttf
(needs fontTools)

legacy-semibold.ttf: typographic family "Lámina Legacy", style "Semibold" (name IDs 16/17,
weight 600); Windows family "Lámina Legacy Semibold", style "Regular" (name IDs 1/2), as fonts
like Segoe UI Semibold are named. legacy-regular.ttf: the family's Regular ("Lámina Legacy",
"Regular", weight 400), named only by IDs 1/2 as Segoe UI's regular file is. Glyphs: .notdef and
a square for "A".

legacy-variable.ttf: "Lámina Variable", one weight axis (300 to 700) with the named instances
Light, Regular and Bold.
"""
import sys

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen


def square():
    pen = TTGlyphPen(None)
    pen.moveTo((100, 0))
    pen.lineTo((100, 700))
    pen.lineTo((600, 700))
    pen.lineTo((600, 0))
    pen.closePath()
    return pen.glyph()


def build(path, names, weight, variable=False):
    fb = FontBuilder(1000, isTTF=True)
    fb.setupGlyphOrder([".notdef", "A"])
    fb.setupCharacterMap({ord("A"): "A"})
    fb.setupGlyf({".notdef": TTGlyphPen(None).glyph(), "A": square()})
    fb.setupHorizontalMetrics({".notdef": (500, 0), "A": (700, 100)})
    fb.setupHorizontalHeader(ascent=800, descent=-200)
    fb.setupNameTable(names)
    fb.setupOS2(usWeightClass=weight, sTypoAscender=800, sTypoDescender=-200, usWinAscent=800, usWinDescent=200)
    fb.setupPost()
    if variable:
        fb.setupFvar([("wght", 300, 400, 700, "Weight")],
                     [dict(location={"wght": w}, stylename=n) for n, w in [("Light", 300), ("Regular", 400), ("Bold", 700)]])
    fb.save(path)


build(sys.argv[1], {
    "familyName": "Lámina Legacy Semibold",
    "styleName": "Regular",
    "typographicFamily": "Lámina Legacy",
    "typographicSubfamily": "Semibold",
    "uniqueFontIdentifier": "Lámina Legacy Semibold",
    "fullName": "Lámina Legacy Semibold",
    "psName": "LaminaLegacy-Semibold",
}, 600)
build(sys.argv[2], {
    "familyName": "Lámina Legacy",
    "styleName": "Regular",
    "uniqueFontIdentifier": "Lámina Legacy Regular",
    "fullName": "Lámina Legacy",
    "psName": "LaminaLegacy-Regular",
}, 400)
build(sys.argv[3], {
    "familyName": "Lámina Variable",
    "styleName": "Regular",
    "uniqueFontIdentifier": "Lámina Variable",
    "fullName": "Lámina Variable",
    "psName": "LaminaVariable-Regular",
}, 400, variable=True)
