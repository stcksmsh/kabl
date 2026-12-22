"""Drawing helpers: a trimmed copy of ../../src/kit.py plus the pillar parts of ../../src/gen.py."""
import base64, math, re

TEXT = [2]  # 2 draws all text, 1 only module titles, 0 none (ghost and tilted planes)

# graphite tokens from docs/design/redesign/g4/mockups/g4-surfaces.html
BAR, SURF, RAISED, INSET = '#17181B', '#1A1B1E', '#232529', '#0F1012'
LINE, LINE2 = '#2A2C31', '#393C42'
TX, TX2, TX3 = '#ECEAE6', '#A29F99', '#7E7B75'
RACK, RAIL, HOLE, PANEL = '#0C0D0E', '#1B1C1F', '#060607', '#111213'
ACC, INK = '#F2A33A', '#1C1206'
SOUND, LEVEL, HIT, NOTE, PICT = '#F59E3B', '#38C6B2', '#A68BFA', '#5BA8F7', '#F472B0'
GOOD, BAD = '#5CCB8A', '#F06A5F'
C_SEQ, C_OSC, C_FLT, C_MOD, C_OUT = '#7CC0EA', '#F0876A', '#8FCFB0', '#ABA2F5', '#E5C76B'


def T(x, y, s, size=12, c=TX, w=400, f='s', a='start', ls=0, extra='', title=False):
    if TEXT[0] < (1 if title else 2):
        return ''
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


# ---------------------------------------------------------------- the picture (stills from stills.py)

DEFS = f'''
<radialGradient id="kn" cx=".4" cy=".3" r=".8"><stop offset="0" stop-color="#3A3C41"/><stop offset="1" stop-color="#17181A"/></radialGradient>
<linearGradient id="tr" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{ACC}" stop-opacity=".30"/><stop offset="1" stop-color="{ACC}" stop-opacity="0"/></linearGradient>
<linearGradient id="cap" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#DADDE1"/><stop offset="1" stop-color="#A2A8B1"/></linearGradient>
<filter id="sh" x="-20%" y="-20%" width="140%" height="150%" color-interpolation-filters="sRGB"><feDropShadow dx="0" dy="6" stdDeviation="7" flood-color="#000" flood-opacity=".6"/></filter>
<filter id="gl" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="2.4"/></filter>
'''


def picture(x, y, w, what, op=1):
    h = w * 9 / 16
    return R(x, y, w, h, '#040509') + f'<use href="#im_{what}" transform="translate({x:.1f},{y:.1f}) scale({w / 320:.4f})" opacity="{op}"/>' + R(x, y, w, h, 'none', 0, LINE2)


def images(*names):
    """Only the stills a sheet uses, so each file stays small."""
    return ''.join(f'<image id="im_{n}" width="320" height="180" preserveAspectRatio="none" href="data:image/jpeg;base64,{base64.b64encode(open(n + ".jpg", "rb").read()).decode()}"/>' for n in names)


STEEL = '#B4BAC3'


def pillar_glyph(x, y, c='#17181B', s=1.0):
    """Two planes and the post between them."""
    if TEXT[0] < 2:
        return ''
    return G(P('M-7,-4.5L-1,-7.5L7,-5.5L1,-2.5Z M-7,5L-1,2L7,4L1,7Z', c, 1.3, extra='stroke-linejoin="round"') + L(0, -4.6, 0, 4.4, c, 2.6), tr=f'translate({x},{y}) scale({s})')


def late(x, y, ms, anchor='start'):
    """What a picture signal costs on its way to the sound: said in milliseconds, where the wire arrives."""
    w = 13 + tw(f'+{ms} ms', 10.5, 'm') + 7
    if anchor == 'end':
        x -= w
    return R(x, y - 9, w, 18, '#0F2320', 9, LEVEL, 1, 'stroke-opacity=".6"') + C(x + 10, y, 3.8, 'none', LEVEL, 1.2) + P(f'M{x + 10},{y - 2.3}V{y}H{x + 12}', LEVEL, 1.1) + T(x + 17, y + 3.8, f'+{ms} ms', 10.5, '#9BE5DA', f='m')


def page(W, H, body, title, stills=()):
    return (f'<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>{title}</title><style>'
            f'html,body{{margin:0;background:{RACK}}}svg{{display:block}}</style></head><body>'
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}"><defs>{DEFS}{images(*stills)}</defs>{body}</svg></body></html>')
