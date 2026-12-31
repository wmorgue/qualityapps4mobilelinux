"""Draws the app's icon for each day of the month from the app's own font:
python3 icons.py Inter.ttf <folder>. Needs fontTools, which the build
container has."""

import sys

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

SIDE = 256
TALL = 104  # of a figure
MIDDLE = 116
DOTS = ("#7A6CF5", "#4F9DF7", "#F78C54")

font = TTFont(sys.argv[1])
axes = {axis.axisTag: axis.defaultValue for axis in font["fvar"].axes}
axes["wght"] = 400
if "opsz" in axes:
    axes["opsz"] = next(a.maxValue for a in font["fvar"].axes if a.axisTag == "opsz")
font = instantiateVariableFont(font, axes)
glyphs, names = font.getGlyphSet(), font.getBestCmap()


def bounds(name):
    pen = BoundsPen(glyphs)
    glyphs[name].draw(pen)
    return pen.bounds


height = bounds(names[ord("1")])[3]
scale = TALL / height
for day in range(1, 32):
    x, placed = 0, []
    for figure in str(day):
        name = names[ord(figure)]
        placed.append((name, x))
        x += glyphs[name].width
    # Centred by what is drawn, not by the room around it.
    left = placed[0][1] + bounds(placed[0][0])[0]
    right = placed[-1][1] + bounds(placed[-1][0])[2]
    pen = SVGPathPen(glyphs, ntos=lambda v: f"{v:.1f}".rstrip("0").rstrip("."))
    for name, at in placed:
        dx = SIDE / 2 + (at - (left + right) / 2) * scale
        glyphs[name].draw(TransformPen(pen, (scale, 0, 0, -scale, dx, MIDDLE + TALL / 2)))
    dots = "".join(
        f'<circle cx="{SIDE / 2 + (i - 1) * 32:g}" cy="204" r="9" fill="{color}"/>'
        for i, color in enumerate(DOTS)
    )
    with open(f"{sys.argv[2]}/notboring.Calendar-{day}.svg", "w") as out:
        out.write(
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {SIDE} {SIDE}">'
            f'<rect width="{SIDE}" height="{SIDE}" rx="56" fill="#121212"/>'
            f'<path d="{pen.getCommands()}" fill="#F5F5F5"/>{dots}</svg>\n'
        )
