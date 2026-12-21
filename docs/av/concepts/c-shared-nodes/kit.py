"""Drawing helpers for the static mockups. gen.py uses these to write plain HTML with inline SVG."""
import math, re

# graphite tokens from docs/design/redesign/g4/mockups/g4-surfaces.html
BAR, SURF, RAISED, INSET = '#17181B', '#1A1B1E', '#232529', '#0F1012'
LINE, LINE2 = '#2A2C31', '#393C42'
TX, TX2, TX3 = '#ECEAE6', '#A29F99', '#7E7B75'
RACK, RAIL, HOLE, PANEL = '#0C0D0E', '#1B1C1F', '#060607', '#111213'
ACC, INK = '#F2A33A', '#1C1206'
SOUND, LEVEL, HIT, NOTE, PICT = '#F59E3B', '#38C6B2', '#A68BFA', '#5BA8F7', '#F472B0'
GOOD, BAD = '#5CCB8A', '#F06A5F'
C_SEQ, C_OSC, C_FLT, C_MOD, C_OUT = '#7CC0EA', '#F0876A', '#8FCFB0', '#ABA2F5', '#E5C76B'

LOGO = re.sub(r'^.*?<g', '<g', open('../../../../crates/ui/assets/logo/kabl-logo.svg').read(), flags=re.S).replace('</svg>', '')


def T(x, y, s, size=12, c=TX, w=400, f='s', a='start', ls=0, extra=''):
    fam = {'s': 'IBM Plex Sans', 'm': 'IBM Plex Mono', 'c': 'IBM Plex Sans Condensed'}[f]
    s = str(s).replace('&', '&amp;').replace('<', '&lt;')
    return (f'<text x="{x:.1f}" y="{y:.1f}" font-family="{fam}" font-size="{size}" font-weight="{w}" fill="{c}" '
            f'text-anchor="{a}"' + (f' letter-spacing="{ls}"' if ls else '') + f' {extra}>{s}</text>')


def R(x, y, w, h, fill='none', r=0, st=None, sw=1, extra=''):
    return (f'<rect x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h:.1f}" rx="{r}" fill="{fill}"'
            + (f' stroke="{st}" stroke-width="{sw}"' if st else '') + f' {extra}/>')


def L(x1, y1, x2, y2, c=LINE, w=1, extra=''):
    return f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" stroke="{c}" stroke-width="{w}" {extra}/>'


def P(d, c='none', w=1, fill='none', extra=''):
    return f'<path d="{d}" fill="{fill}" stroke="{c}" stroke-width="{w}" {extra}/>'


def C(x, y, r, fill='none', st=None, sw=1, extra=''):
    return f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r}" fill="{fill}"' + (f' stroke="{st}" stroke-width="{sw}"' if st else '') + f' {extra}/>'


def G(s, op=None, tr=None, extra=''):
    return '<g' + (f' opacity="{op}"' if op is not None else '') + (f' transform="{tr}"' if tr else '') + f' {extra}>{s}</g>'


def tw(s, size, f='s'):
    """Rough text width, used only to size pills."""
    return len(str(s)) * size * {'s': .54, 'm': .6, 'c': .46}[f]


# ---------------------------------------------------------------- knobs, displays

def pol(cx, cy, r, deg):
    a = math.radians(deg)
    return cx + r * math.cos(a), cy + r * math.sin(a)


def arc(cx, cy, r, a, b, c, w, cap='round', op=1):
    if b - a < .5:
        return ''
    x1, y1 = pol(cx, cy, r, a)
    x2, y2 = pol(cx, cy, r, b)
    return P(f'M{x1:.2f},{y1:.2f}A{r},{r} 0 {int(b - a > 180)} 1 {x2:.2f},{y2:.2f}', c, w, extra=f'stroke-linecap="{cap}" opacity="{op}"')


def knob(cx, cy, r, v, label=None, val=None, mod=None, ls=11, vs=11, dim=False, lw=500):
    a = 135 + 270 * v
    o = arc(cx, cy, r, 135, 405, '#4A4C51', max(2, r * .11)) + arc(cx, cy, r, 135, a, ACC, max(2, r * .11))
    if mod:
        o += arc(cx, cy, r + max(3.5, r * .22), 135 + 270 * mod[0], 135 + 270 * mod[1], mod[2], max(2.5, r * .13))
    o += C(cx, cy, r * .78, 'url(#kn)', '#08090A', 1)
    x1, y1 = pol(cx, cy, r * .28, a)
    x2, y2 = pol(cx, cy, r * .62, a)
    o += L(x1, y1, x2, y2, '#F4F2EE', max(1.6, r * .09), 'stroke-linecap="round"')
    if label:
        o += T(cx, cy - r - (14 if mod else 8), label, ls, TX, lw, a='middle')
    if val:
        o += T(cx, cy + r + vs + 3, val, vs, TX2, f='m', a='middle')
    return G(o, .4) if dim else o


def env_display(x, y, w, h, dot=.55):
    o = R(x, y, w, h, '#0B0C0D', 3, LINE2)
    p = [(.03, .93), (.17, .10), (.46, .42), (.70, .42), (.97, .93)]
    pts = [(x + a * w, y + b * h) for a, b in p]
    d = 'M' + 'L'.join(f'{a:.1f},{b:.1f}' for a, b in pts)
    o += P(d + 'Z', fill='url(#tr)') + P(d, ACC, 1.6, extra='stroke-linejoin="round"')
    dx = x + dot * w
    dy = pts[2][1]
    return o + L(dx, y + 1, dx, y + h - 1, LINE2) + C(dx, dy, 3.6, TX, '#0B0C0D', 1.5)


STEPS = [0, 3, 7, 10, 12, 10, 7, 3]
NOW = 2  # step 3 is sounding in every frame


# ---------------------------------------------------------------- signal language

def sock(x, y, kind, r=5.5, on=True, halo=False):
    """Socket: colour AND shape. level circle, hit diamond, note triangle, sound double ring, picture square."""
    c = {'level': LEVEL, 'hit': HIT, 'note': NOTE, 'sound': SOUND, 'pict': PICT}[kind]
    f = c if on else '#0B0C0D'
    st = f'stroke="{c}" stroke-width="1.8"'
    o = C(x, y, r + 7, c, extra='opacity=".28"') + C(x, y, r + 7, 'none', c, 1.5) if halo else C(x, y, r + 2.6, PANEL)
    if kind == 'level':
        o += f'<circle cx="{x}" cy="{y}" r="{r}" fill="{f}" {st}/>'
    elif kind == 'sound':
        o += f'<circle cx="{x}" cy="{y}" r="{r + .8}" fill="#0B0C0D" {st}/><circle cx="{x}" cy="{y}" r="{r * .42}" fill="{c}"/>'
    elif kind == 'hit':
        q = r + 1.6
        o += f'<path d="M{x},{y - q}L{x + q},{y}L{x},{y + q}L{x - q},{y}Z" fill="{f}" {st} stroke-linejoin="round"/>'
    elif kind == 'note':
        q = r + .6
        o += f'<path d="M{x - q * .8},{y - q}L{x + q},{y}L{x - q * .8},{y + q}Z" fill="{f}" {st} stroke-linejoin="round"/>'
    else:
        o += f'<rect x="{x - r}" y="{y - r}" width="{2 * r}" height="{2 * r}" rx="1.2" fill="{f}" {st}/>'
    return o


def bez(x1, y1, x2, y2, d=None):
    d = d or max(28, abs(x2 - x1) * .5)
    return f'M{x1},{y1}C{x1 + d},{y1} {x2 - d},{y2} {x2},{y2}'


def link(kind, d, op=1, ghost=False):
    """Graph cable: level thin line, hit dotted, note thin dashed, sound heavy double, picture wide ribbon."""
    if kind == 'pict':
        o = P(d, '#08090A', 10) + P(d, PICT, 7) + P(d, '#5B2440', 3.4)
    elif kind == 'level':
        o = P(d, '#08090A', 5.5) + P(d, LEVEL, 2.6, extra='stroke-dasharray="7 5"' if ghost else '')
    elif kind == 'hit':
        o = P(d, '#08090A', 6) + P(d, HIT, 1.2, extra='opacity=".55"') + P(d, HIT, 4.6, extra='stroke-linecap="round" stroke-dasharray="0.1 10"')
    elif kind == 'note':
        o = P(d, '#08090A', 5.5) + P(d, NOTE, 2.6, extra='stroke-dasharray="12 4"')
    else:
        o = P(d, '#08090A', 9) + P(d, SOUND, 6.5) + P(d, '#4A2F10', 2.2)
    return G(o, op)


def sine_glyph(x, y, c=SOUND):
    return P(f'M{x - 5},{y}q2.5,-7 5,0t5,0', c, 1.7, extra='stroke-linecap="round"')


def pict_glyph(x, y, c=PICT):
    return R(x - 5, y - 4.2, 10, 8.4, 'none', 1.5, c, 1.6) + C(x, y, 1.5, c)


def tag(x, y, side, text, hot=False, w=None, anchor='start'):
    """A cable that is drawn in the other view. side: 'pict' (seen in the rack) or 'sound' (seen in the graph)."""
    w = w or 26 + tw(text, 11) + 6
    if anchor == 'middle':
        x -= w / 2
    if anchor == 'end':
        x -= w
    c = PICT if side == 'pict' else SOUND
    o = R(x, y, w, 20, '#26171F' if side == 'pict' else '#251B10', 4, c, 1.6 if hot else 1, f'stroke-opacity="{1 if hot else .55}"')
    o += (pict_glyph if side == 'pict' else sine_glyph)(x + 13, y + 10)
    return o + T(x + 23, y + 14, text, 11, TX, 500)


# ---------------------------------------------------------------- the picture

DEFS = f'''
<radialGradient id="kn" cx=".4" cy=".3" r=".8"><stop offset="0" stop-color="#3A3C41"/><stop offset="1" stop-color="#17181A"/></radialGradient>
<linearGradient id="tr" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{ACC}" stop-opacity=".30"/><stop offset="1" stop-color="{ACC}" stop-opacity="0"/></linearGradient>
<filter id="fld" x="-90" y="-90" width="500" height="360" filterUnits="userSpaceOnUse" color-interpolation-filters="sRGB">
 <feTurbulence type="fractalNoise" baseFrequency=".011 .019" numOctaves="4" seed="7" result="n"/>
 <feTurbulence type="fractalNoise" baseFrequency=".007 .009" numOctaves="2" seed="21" result="w"/>
 <feDisplacementMap in="n" in2="w" scale="120" xChannelSelector="R" yChannelSelector="G"/>
 <feColorMatrix values="2.9 0 0 0 -.98  2.9 0 0 0 -.98  2.9 0 0 0 -.98  0 0 0 0 1"/>
 <feComponentTransfer><feFuncR type="table" tableValues=".01 .04 .10 .34 .84"/><feFuncG type="table" tableValues=".02 .08 .27 .62 .95"/><feFuncB type="table" tableValues=".05 .24 .55 .80 .96"/></feComponentTransfer>
</filter>
<filter id="glow" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="3.2"/></filter>
<filter id="soft" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="1.1"/></filter>
<filter id="sh" x="-20%" y="-20%" width="140%" height="150%" color-interpolation-filters="sRGB"><feDropShadow dx="0" dy="6" stdDeviation="7" flood-color="#000" flood-opacity=".6"/></filter>
<radialGradient id="vig"><stop offset=".45" stop-color="#000" stop-opacity="0"/><stop offset="1" stop-color="#000" stop-opacity=".62"/></radialGradient>
<g id="ring"><circle cx="160" cy="90" r="42" fill="none" stroke="#FF9D7A" stroke-width="7" filter="url(#glow)" opacity=".8"/><circle cx="160" cy="90" r="42" fill="none" stroke="#FFE6D3" stroke-width="3.4"/></g>
<rect id="field" x="-90" y="-90" width="500" height="360" filter="url(#fld)"/>
'''

_n = 0


def picture(x, y, w, what='final', bright=1.0, radius=0):
    """what: field, ring, comp, final (with feedback), black."""
    global _n
    _n += 1
    h = w * 9 / 16
    o = R(0, 0, 320, 180, '#040509')
    fld = '<use href="#field"/>' + R(0, 0, 320, 180, '#040509', extra=f'opacity="{1 - bright:.2f}"')
    if what in ('field', 'comp', 'final'):
        o += fld
    if what == 'final':
        for k in range(1, 7):
            s = 1 + .27 * k
            o += G('<use href="#ring"/>', .60 * .74 ** k, f'translate({160 - 160 * s:.1f},{90 - 90 * s:.1f}) scale({s:.3f}) rotate({k * 2} 160 90)', 'filter="url(#soft)"')
    if what in ('ring', 'comp', 'final'):
        o += '<use href="#ring"/>'
    if what in ('final', 'comp', 'field'):
        o += R(0, 0, 320, 180, 'url(#vig)')
    if what == 'black':
        o = R(0, 0, 320, 180, '#040509')
    cid = f'c{_n}'
    return (f'<clipPath id="{cid}"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}"/></clipPath><g clip-path="url(#{cid})">'
            f'<svg x="{x}" y="{y}" width="{w}" height="{h}" viewBox="0 0 320 180">{o}</svg></g>'
            + R(x, y, w, h, 'none', radius, LINE2))


# ---------------------------------------------------------------- chrome shared by both views

def ic(kind, x, y, c=TX2):
    s = f'stroke="{c}" stroke-width="1.6" fill="none" stroke-linecap="round" stroke-linejoin="round"'
    d = {'undo': 'M-6,-1h9a4,4 0 0 1 0,8h-4M-6,-1l4,-4M-6,-1l4,4', 'redo': 'M6,-1h-9a4,4 0 0 0 0,8h4M6,-1l-4,-4M6,-1l-4,4',
         'minus': 'M-6,0h12', 'plus': 'M-6,0h12M0,-6v12', 'fit': 'M-7,-3v-4h4M3,-7h4v4M7,3v4h-4M-3,7h-4v-4',
         'chev': 'M-4,-2l4,4l4,-4', 'search': 'M4,4l3,3M4.5,-1a5,5 0 1 1 -10,0a5,5 0 1 1 10,0', 'close': 'M-5,-5l10,10M5,-5l-10,10',
         'cable': 'M-5,-5a2,2 0 1 0 .1,0M5,5a2,2 0 1 0 .1,0M-3,-2l6,6', 'focus': 'M0,-7v4M0,3v4M-7,0h4M3,0h4M3,0a3,3 0 1 1 -6,0a3,3 0 1 1 6,0',
         'hide': 'M-6,-6l12,12M-5,5a2,2 0 1 0 .1,0M5,-5a2,2 0 1 0 .1,0', 'gear': 'M3,0a3,3 0 1 1 -6,0a3,3 0 1 1 6,0M7,0a7,7 0 1 1 -14,0a7,7 0 1 1 14,0',
         'screen': 'M-7,-5h14v9h-14zM-3,7h6', 'link': 'M-1,-4h-2a4,4 0 0 0 0,8h2M1,-4h2a4,4 0 0 1 0,8h-2M-2.5,0h5', 'play': 'M-4,-6l10,6l-10,6z',
         'full': 'M-7,-3v-4h5M2,-7h5v4M7,3v4h-5M-2,7h-5v-4', 'inspect': 'M4,4l3,3M4.5,-1a5,5 0 1 1 -10,0a5,5 0 1 1 10,0'}[kind]
    return f'<g transform="translate({x},{y})"><path d="{d}" {s}/></g>'


def topbar(W, active, name='Acid Bloom', cat='BASS', add='Add module', tabs=('Rack', 'Graph', 'Perform', 'Sounds'), zoom='100 %', focus=False):
    o = R(0, 0, W, 48, BAR) + L(0, 47.5, W, 47.5, LINE)
    o += f'<svg x="12" y="8" width="88" height="32" viewBox="0 8 272 92" color="{TX}">{LOGO}</svg>'
    o += R(111, 10, 210, 28, SURF, 7, LINE2) + T(121, 28, cat, 10.5, TX3, 600, 'c', ls=.6) + T(133 + tw(cat, 10.5, 'c') + len(cat) * .6, 28.5, name, 13, TX, 600) + ic('chev', 306, 24)
    tw_ = 78
    sx = W / 2 - tw_ * len(tabs) / 2 - (0 if W > 1300 else 40)
    o += R(sx, 9, tw_ * len(tabs), 30, INSET, 8, LINE)
    for i, t in enumerate(tabs):
        x = sx + i * tw_
        if t == active:
            o += R(x + 2, 11, tw_ - 4, 26, RAISED, 6, LINE2)
        o += T(x + tw_ / 2, 29, t, 13, TX if t == active else TX2, 600, a='middle')
    if add:
        o += R(888, 11, 158, 27, INSET, 7, LINE) + ic('search', 902, 24.5) + T(916, 29, add, 12.5, TX3)
        o += R(1021, 16, 18, 17, RAISED, 4) + T(1030, 28.5, 'A', 11, TX2, f='m', a='middle')
        o += ic('undo', 1070, 23, TX) + ic('redo', 1103, 23, TX3)
        o += R(1124, 9, 92, 30, INSET, 7, LINE2) + R(1156 if focus else 1127, 12, 28, 24, '#4A3416', 5) + ic('cable', 1141, 24, TX2 if focus else ACC) + ic('focus', 1170, 24, ACC if focus else TX2) + ic('hide', 1199, 24)
        o += ic('fit', 1240, 24) + ic('minus', 1270, 24) + T(1306, 28.5, zoom, 11.5, TX2, f='m', a='middle') + ic('plus', 1345, 24)
    o += R(W - 69, 10, 57, 28, ACC, 7) + T(W - 40.5, 28.5, 'Save', 13, INK, 600, a='middle')
    return o


def status(W, H, extra='', pict='Picture live'):
    y = H - 24
    o = R(0, y, W, 24, BAR) + L(0, y + .5, W, y + .5, LINE)
    o += T(12, y + 16, 'Out', 11, TX2) + R(42, y + 6, 76, 4.5, INSET, 2) + R(42, y + 13, 76, 4.5, INSET, 2) + R(42, y + 6, 50, 4.5, GOOD, 2) + R(42, y + 13, 47, 4.5, GOOD, 2)
    o += T(132, y + 16, '48 kHz', 11, TX2, f='m') + T(196, y + 16, 'Voices 1 / 8', 11, TX2, f='m')
    o += pict_glyph(302, y + 12) + T(314, y + 16, pict, 11, TX2, f='m')
    if extra:
        o += T(W / 2 + 60, y + 16, extra, 12, TX2, a='middle')
    return o + T(W - 12, y + 16, '124.0 BPM   17 . 1 . 3', 11, TX, f='m', a='end', extra='xml:space="preserve"')


def rightrail(W, H, on=0):
    o = R(W - 44, 48, 44, H - 72, BAR) + L(W - 43.5, 48, W - 43.5, H - 24, LINE)
    for i, k in enumerate(('screen', 'cable', 'inspect')):
        y = 72 + i * 38
        if i == on:
            o += R(W - 36, y - 15, 29, 30, '#4A3416', 6)
        o += ic(k, W - 21.5, y, ACC if i == on else TX2)
    return o + ic('gear', W - 21.5, H - 46)


def screws(x, y, w, h, r=3.4, m=8):
    o = ''
    for a, b in ((x + m, y + m), (x + w - m, y + m), (x + m, y + h - m), (x + w - m, y + h - m)):
        o += C(a, b, r, '#232528', '#45484E', .8) + L(a - r * .6, b, a + r * .6, b, '#5A5D63', .9)
    return o


def page(W, H, body, title):
    return (f'<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>{title}</title><style>'
            f'html,body{{margin:0;background:{RACK}}}svg{{display:block}}</style></head><body>'
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}"><defs>{DEFS}</defs>{body}</svg></body></html>')
