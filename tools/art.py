#!/usr/bin/env python3
"""art.py: draws the program's icon (crates/hogs-host/assets) and the four pictures for a launcher (docs/art): a gold frame, army green, a round sight over camouflage and the
initials in orange, cut like the letters on a crate. Everything is drawn here; no picture was taken over from anywhere. The letters are outlines of Open Sans and
Noto Sans (both SIL Open Font License 1.1), so no font has to go along.

usage: art.py OpenSans-CondensedExtraBold.ttf NotoSans-Regular.ttf. Needs fontTools, Pillow and rsvg-convert."""
import math, os, random, subprocess, sys

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from PIL import Image

STENCIL, PLAIN = (TTFont(f) for f in sys.argv[1:3])
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
ASSETS, ART = os.path.join(ROOT, 'crates', 'hogs-host', 'assets'), os.path.join(ROOT, 'docs', 'art')
NOTE = '<!-- Drawn by tools/art.py. The letters are outlines of Open Sans and Noto Sans (SIL Open Font License 1.1). -->'
TAG = 'NATIVE PORT · BUILT FROM YOUR OWN COPY'
# Where a letter is cut, as a share of its width.
CUTS = {'R': .5, 'S': .5, 'A': .5, 'U': .5}


def gradient(name, first, last, x2=0, y2=1):
    return f'<linearGradient id="{name}" x1="0" y1="0" x2="{x2}" y2="{y2}"><stop offset="0" stop-color="{first}"/><stop offset="1" stop-color="{last}"/></linearGradient>'


DEFS = ('<defs><radialGradient id="ground" cx="50%" cy="42%" r="65%"><stop offset="0" stop-color="#50592f"/><stop offset="1" stop-color="#14180c"/></radialGradient>'
        + gradient('gold', '#f3c65a', '#c8902a') + gradient('orange', '#ffb347', '#f07a1a') + gradient('metal', '#c4cc9c', '#66713f', 1)
        + '<filter id="glow" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="4" result="b"/><feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge></filter></defs>')


def letters(text, size, x, y, font, apart=0.0, cut=0.0):
    """The outlines of a line of text from x on, the cuts through it as rectangles, and where it ends."""
    glyphs, names, k = font.getGlyphSet(), font.getBestCmap(), size / font['head'].unitsPerEm
    path, gaps = [], ''
    for c in text:
        glyph, pen = glyphs[names[ord(c)]], SVGPathPen(glyphs, lambda v: f'{v:.1f}')
        glyph.draw(TransformPen(pen, (k, 0, 0, -k, x, y)))
        path.append(pen.getCommands())
        if cut and c in CUTS:
            gaps += f'<rect x="{x + glyph.width * k * CUTS[c] - size * cut / 2:.1f}" y="{y - size:.1f}" width="{size * cut:.1f}" height="{size * 1.3:.1f}"/>'
        x += glyph.width * k + apart
    return ' '.join(path), gaps, x - apart


def stencil(name, parts, x, y, mid=False):
    """Words in stencil letters, each (text, size, colour), one behind the other on one line."""
    cut, end, bodies, holes = .045, x, '', ''
    if mid:
        for text, size, _ in parts: end = letters(text, size, end, y, STENCIL)[2]
        x -= (end - x) / 2
    for text, size, colour in parts:
        path, gaps, x = letters(text, size, x, y, STENCIL, 0, cut)
        bodies += f'<path d="{path}" fill="url(#{colour})"/>'
        holes += gaps
    return (f'<mask id="{name}" maskUnits="userSpaceOnUse" x="-200" y="-200" width="2400" height="1400"><rect x="-200" y="-200" width="2400" height="1400" fill="#fff"/><g fill="#000">{holes}</g></mask>'
            f'<g filter="url(#glow)"><g mask="url(#{name})">{bodies}</g></g>'), x


def at(radius, angle):
    return 512 + radius * math.sin(math.radians(angle)), 512 - radius * math.cos(math.radians(angle))


def blob(some, x, y, size):
    """A smooth closed patch."""
    n = 9
    p = [(x + size * some.uniform(.7, 1.2) * 1.35 * math.cos(i * math.tau / n), y + size * some.uniform(.7, 1.2) * .8 * math.sin(i * math.tau / n)) for i in range(n)]
    out = f'M{p[0][0]:.0f} {p[0][1]:.0f}'
    for i in range(n):
        a, b, c, d = (p[(i + j) % n] for j in (-1, 0, 1, 2))
        out += ' C' + ' '.join(f'{v:.0f}' for v in (b[0] + (c[0] - a[0]) / 6, b[1] + (c[1] - a[1]) / 6, c[0] - (d[0] - b[0]) / 6, c[1] - (d[1] - b[1]) / 6, *c))
    return out + 'Z'


def ticks(inner, outer, wide, colour, angles):
    return ''.join('<path d="M{:.1f} {:.1f}L{:.1f} {:.1f}" stroke="{}" stroke-width="{}" stroke-linecap="round"/>'.format(*at(inner, a), *at(outer, a), colour, wide) for a in angles)


def sight():
    """Camouflage in a ring of metal, darker towards the middle for the letters' sake, with the four marks of a sight."""
    some, quarters = random.Random(11), (0, 90, 180, 270)
    patches = ''.join(f'<path d="{blob(some, some.randint(170, 850), some.randint(170, 850), some.randint(60, 105))}" fill="{colour}"/>'
                      for colour, count in (('#5f6e35', 9), ('#2a3118', 9), ('#8a7d45', 5)) for _ in range(count))
    return ('<clipPath id="round"><circle cx="512" cy="512" r="330"/></clipPath><radialGradient id="dark" gradientUnits="userSpaceOnUse" cx="512" cy="512" r="330">'
            '<stop offset="0" stop-color="#0c0f06" stop-opacity=".72"/><stop offset=".6" stop-color="#0c0f06" stop-opacity=".45"/><stop offset="1" stop-color="#0c0f06" stop-opacity=".1"/></radialGradient>'
            f'<circle cx="512" cy="512" r="330" fill="#3e4a26"/><g clip-path="url(#round)">{patches}</g><circle cx="512" cy="512" r="330" fill="url(#dark)"/>'
            '<circle cx="512" cy="512" r="352" fill="none" stroke="#14180c" stroke-width="58"/><circle cx="512" cy="512" r="352" fill="none" stroke="url(#metal)" stroke-width="40"/>'
            + ticks(286, 400, 26, '#14180c', quarters) + ticks(292, 394, 16, '#f3c65a', quarters))


def wheel(x, y, radius, initials=True):
    """The sight around a point; `radius`: to its outer edge."""
    k = radius / 400
    text = stencil('cut-initials', [('RS', 400, 'orange')], 512, 655, True)[0] if initials else ''
    return f'<g transform="translate({x - 512 * k:.1f} {y - 512 * k:.1f}) scale({k:.4f})">{sight()}{text}</g>'


def svg(w, h, body): return f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">{NOTE}{DEFS}{body}</svg>\n'
def ground(w, h): return f'<rect width="{w}" height="{h}" fill="url(#ground)"/>'
def title(x, y, size, mid=False): return stencil('cut-title', [('RE', size * .8, 'gold'), ('S', size, 'orange'), ('AUSTRALASIA', size * .8, 'orange')], x, y, mid)[0]


def tagline(x, y, size, mid=False):
    if mid: x -= letters(TAG, size, 0, 0, PLAIN, 1.5)[2] / 2
    return f'<path d="{letters(TAG, size, x, y, PLAIN, 1.5)[0]}" fill="#e2e4d2" opacity=".85"/>'


def dust(w, h, count, seed):
    some = random.Random(seed)
    return ''.join(f'<circle cx="{some.randint(0, w)}" cy="{some.randint(0, h)}" r="{some.choice((1, 1.5, 2, 2.5))}" fill="{some.choice(("#ffe9b0", "#e6ead2"))}" opacity="{some.uniform(.3, .8):.2f}"/>' for _ in range(count))


def write(folder, name, w, h, body, picture=None):
    os.makedirs(folder, exist_ok=True)
    path = os.path.join(folder, name)
    with open(path + '.svg', 'w') as f: f.write(svg(w, h, body))
    subprocess.run(['rsvg-convert', '-w', str(picture or w), '-o', path + '.png', path + '.svg'], check=True)


def icon(folder):
    write(folder, 'icon', 1024, 1024, '<rect x="40" y="40" width="944" height="944" rx="190" fill="url(#ground)" stroke="url(#gold)" stroke-width="36"/>' + wheel(512, 512, 400), 256)
    Image.open(os.path.join(folder, 'icon.png')).save(os.path.join(folder, 'icon.ico'), sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])


icon(ASSETS)
write(ART, 'cover-600x900', 600, 900, ground(600, 900) + dust(600, 900, 110, 3) + wheel(300, 330, 236) + title(300, 680, 84, True) + tagline(300, 740, 18, True))
write(ART, 'header-920x430', 920, 430, ground(920, 430) + dust(920, 430, 70, 1) + wheel(205, 215, 165) + title(405, 225, 82) + tagline(409, 275, 16))
write(ART, 'background-1920x620', 1920, 620, ground(1920, 620) + dust(1920, 620, 220, 2) + '<g opacity=".32">' + wheel(1520, 310, 285, False) + '</g>')
write(ART, 'logo-1120x360', 1120, 360, wheel(175, 180, 148) + title(345, 214, 124))
