"""Draws docs/readme/hero.svg: the name, the sound bars from the icon, and a shelf of tapes. The letters are
outlines of Archivo (SIL Open Font License), so the picture needs no font. Needs fonttools and brotli."""
import io

from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

W, H = 1280, 560


def face(weight, width):
    font = TTFont("web/static/fonts/Archivo-latin.woff2")
    font.flavor = None
    raw = io.BytesIO()
    font.save(raw)
    raw.seek(0)
    return instantiateVariableFont(TTFont(raw), dict(wght=weight, wdth=width))


def words(font, text, size, tight=0.0):
    """The outline of some words, and how wide they are."""
    glyphs, names, scale = font.getGlyphSet(), font.getBestCmap(), size / font["head"].unitsPerEm
    x, out = 0, []
    for c in text:
        g = glyphs[names[ord(c)]]
        pen = SVGPathPen(glyphs, ntos=lambda v: ("%.1f" % v).rstrip("0").rstrip("."))
        g.draw(TransformPen(pen, (scale, 0, 0, -scale, x, 0)))
        out.append(pen.getCommands())
        x += g.width * scale + tight * size
    return "".join(out), x - tight * size


WIDE, SLIM, FAT = face(900, 125), face(900, 70), face(900, 100)
LOOKS = [("#f2542d", "#fff4dc"), ("#14213d", "#ffc53a"), ("#f5dfbb", "#1b0d08"), ("#0e9594", "#fdf6e3"), ("#7b2cbf", "#ffe066"), ("#1b0d08", "#ff8a5b"), ("#e9c46a", "#3a1405"), ("#c1121f", "#fdf0d5"), ("#264653", "#f4a261"), ("#ff8fab", "#2b0714"), ("#22251d", "#c8f169")]
TAPES = ["Movies", "TV shows", "Audiobooks", "Video store", "Drive-in night", "Horror hosts", "Commentary", "Radio plays", "Siskel & Ebert", "Taped off TV", "Saturday serials", "Screenplays", "Old games", "Coming soon", "For you", "Pressbooks", "Live concerts", "VHS covers", "Read-alongs", "Silent films", "Film noir", "Cartoons"]
css = """
.bar{transform-origin:center;transform-box:fill-box;animation:hum 1.8s ease-in-out infinite}
@keyframes hum{50%{transform:scaleY(.45)}}
.out{animation:out 22s cubic-bezier(.3,1.3,.5,1) infinite}
@keyframes out{0%,1.5%,8%,100%{transform:translateY(0)}2.8%,6.6%{transform:translateY(-34px)}}
.glow{animation:glow 5s ease-in-out infinite}
@keyframes glow{50%{opacity:.72}}
@media(prefers-reduced-motion:reduce){*{animation:none!important}}"""
out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" role="img" aria-label="Request"><title>Request</title><style>{css}</style>',
       '<defs><radialGradient id="g" cx=".5" cy=".42" r=".75"><stop stop-color="#7a2c12"/><stop offset=".55" stop-color="#2c0f07"/><stop offset="1" stop-color="#120503"/></radialGradient>',
       '<linearGradient id="s"><stop stop-color="#000" stop-opacity=".38"/><stop offset=".16" stop-color="#fff" stop-opacity=".2"/><stop offset=".4" stop-color="#fff" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".34"/></linearGradient>',
       '<linearGradient id="p" x2="0" y2="1"><stop stop-color="#8a4a24"/><stop offset=".2" stop-color="#5b2c14"/><stop offset="1" stop-color="#1d0b05"/></linearGradient></defs>',
       f'<rect width="{W}" height="{H}" fill="#120503"/><rect class="glow" width="{W}" height="{H}" fill="url(#g)"/>']
name, wide = words(WIDE, "Request", 168, -.03)
bars = [(52, 0), (180, .25), (324, .5), (116, .75), (240, 1), (72, 1.25)]
left = (W - wide - 176) / 2
for n, (tall, late) in enumerate(bars):
    h = tall * .44
    out.append(f'<rect class="bar" style="animation-delay:-{late}s" x="{left + n * 24:.1f}" y="{132 - h / 2:.1f}" width="12" height="{h:.1f}" rx="6" fill="#ff8a5b"/>')
out.append(f'<path transform="translate({left + 168:.1f} 190)" d="{name}" fill="#fff4e0"/>')
floor, x, n, first = 512, 9, 0, len(out)
while x < W - 30:
    text, (back, ink) = TAPES[n % len(TAPES)].upper(), LOOKS[n * 7 % len(LOOKS)]
    tall, thick = 218 + n * 17 % 37, 56 + n * 31 % 11
    if x + thick > W - 8:
        break
    font = (SLIM, FAT, WIDE)[n * 5 % 3]
    size = thick * .62
    d, long = words(font, text, size)
    fit = min(1, (tall - 74) / long)
    d, long = words(font, text, size * fit)
    top = floor - tall
    out.append(f'<g class="out" style="animation-delay:{(n * 9 % 22)}s"><rect x="{x}" y="{top}" width="{thick}" height="{tall}" fill="{back}"/>'
               f'<rect x="{x}" y="{top + 15}" width="{thick}" height="5" fill="{ink}" opacity=".85"/><rect x="{x}" y="{floor - 30}" width="{thick}" height="12" fill="{ink}" opacity=".85"/>'
               f'<path transform="translate({x + thick / 2 - size * fit * .345:.1f} {top + 32}) rotate(90)" d="{d}" fill="{ink}"/>'
               f'<rect x="{x}" y="{top}" width="{thick}" height="{tall}" fill="url(#s)"/></g>')
    x += thick + 3
    n += 1
# In the middle of the shelf, whatever room is left.
out.insert(first, f'<g transform="translate({(W - x - 6) / 2:.1f})">')
out.append("</g>")
out.append(f'<rect y="{floor}" width="{W}" height="{H - floor}" fill="url(#p)"/><rect y="{floor}" width="{W}" height="3" fill="#d58a55" opacity=".6"/></svg>')
open("docs/readme/hero.svg", "w").write("".join(out))
print(n, "tapes")
