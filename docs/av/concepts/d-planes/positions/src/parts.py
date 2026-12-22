"""Parts copied from ../../src/gen.py: pillar sign, cables, eyelets, the Shape line, top bar."""
import kit
from kit import *

W, H = 1440, 900
STEEL, STEEL_D = '#B4BAC3', '#7D838C'


def pillar_glyph(x, y, c='#17181B', s=1.0):
    """Two planes and the post between them."""
    if kit.TEXT[0] < 2:
        return ''
    return G(P('M-7,-4.5L-1,-7.5L7,-5.5L1,-2.5Z M-7,5L-1,2L7,4L1,7Z', c, 1.3, extra='stroke-linejoin="round"') + L(0, -4.6, 0, 4.4, c, 2.6), tr=f'translate({x},{y}) scale({s})')


def late(x, y, ms, anchor='start'):
    """What a picture signal costs on its way to the sound: said in milliseconds, where the wire arrives."""
    w = 13 + tw(f'+{ms} ms', 10.5, 'm') + 7
    if anchor == 'end':
        x -= w
    return R(x, y - 9, w, 18, '#0F2320', 9, LEVEL, 1, 'stroke-opacity=".6"') + C(x + 10, y, 3.8, 'none', LEVEL, 1.2) + P(f'M{x + 10},{y - 2.3}V{y}H{x + 12}', LEVEL, 1.1) + T(x + 17, y + 3.8, f'+{ms} ms', 10.5, '#9BE5DA', f='m')

def rc(x1, y1, x2, y2, c, sag=60, d=None, op=1):
    my, dx = max(y1, y2) + sag, x2 - x1
    d = d or f'M{x1},{y1}C{x1 + dx * .12},{my} {x2 - dx * .12},{my} {x2},{y2}'
    return G(P(d, '#000', 8, extra='opacity=".45"') + P(d, c, 5) + P(d, '#fff', 1.3, extra='opacity=".28"'), op)


def beads(d, c=LEVEL, op=1):
    """A wire from picture to sound: one bead per video frame instead of a solid line."""
    return G(P(d, '#08090A', 8) + P(d, c, 1.4, extra='opacity=".6"') + P(d, c, 5, extra='stroke-linecap="butt" stroke-dasharray="7 5"'), op)

def hole(x, y, kind, goes, text, side='right', ms=None, hot=False, label=True):
    """Where a wire passes through both planes: a steel eyelet at the same spot on each. goes: which plane the other end is on."""
    c = {'level': LEVEL, 'hit': HIT, 'sound': SOUND, 'note': NOTE}[kind]
    o = C(x, y, 17, c, extra='opacity=".28"') if hot else ''
    o += C(x, y, 11, '#050506', STEEL, 3.4) + C(x, y, 5, c)
    if not label:
        return o
    w = 25 + tw(text, 11.5) + 8
    lx = x + 17 if side == 'right' else x - 17 - w
    pc = PICT if goes == 'pict' else SOUND
    o += R(lx, y - 11, w, 22, '#26171F' if goes == 'pict' else '#251B10', 5, pc, 1, 'stroke-opacity=".7"') + (pict_glyph if goes == 'pict' else sine_glyph)(lx + 13, y) + T(lx + 23, y + 4, text, 11.5, TX, 500)
    if ms:
        o += late(lx + w + 6 if side == 'right' else lx - 6, y, ms, 'start' if side == 'right' else 'end')
    return o


# ================================================================ the Shape line: one state, used by every drawing of it

def disp(a):
    return .15 * math.cos(5 * a + .4) + .10 * math.cos(2 * a - .6) + .035 * math.cos(9 * a + 1)


DOT = 5.35  # where the reading point is, radians


def shape_pt(cx, cy, r, a):
    q = r * (1 + disp(a))
    return cx + q * math.cos(a), cy + q * math.sin(a)


def shape_line(cx, cy, r, c='#FFF1DC', w=2.2, glow=True, rest=True, dot=True):
    d = 'M' + 'L'.join('%.1f,%.1f' % shape_pt(cx, cy, r, i * math.tau / 128) for i in range(128)) + 'Z'
    o = C(cx, cy, r, 'none', '#4A4C51', 1, 'stroke-dasharray="3 4"') if rest else ''
    if glow:
        o += P(d, ACC, w * 3, extra='opacity=".28" stroke-linejoin="round"')
    o += P(d, c, w, extra='stroke-linejoin="round"')
    if dot:
        x, y = shape_pt(cx, cy, r, DOT)
        o += L(cx, cy, x, y, ACC, 1, 'opacity=".6"') + C(x, y, max(3, r * .06), ACC, '#0B0C0D', 1.4)
    return o

def layers_icon(x, y, on, c):
    """on: which of the two planes is in front. Upper plate is the picture, lower plate is the sound."""
    a = 'M-9,-3L-2,-7.5L9,-4.5L2,0Z'
    b = 'M-9,4L-2,-.5L9,2.5L2,7Z'
    o = P(b, c, 1.4, c if on in ('sound', 'both') else 'none', 'stroke-linejoin="round"') + P(a, c, 1.4, c if on in ('pict', 'both') else BAR, 'stroke-linejoin="round"')
    return G(o + (L(0, -3, 0, 4, BAR, 2) if on == 'both' else ''), tr=f'translate({x},{y})')


def top(w, view=None, scene='Patch', title='Slow Bloom'):
    o = R(0, 0, w, 48, BAR) + L(0, 47.5, w, 47.5, LINE)
    o += f'<svg x="12" y="8" width="88" height="32" viewBox="0 8 272 92" color="{TX}">{LOGO}</svg>'
    o += R(111, 10, 190, 28, SURF, 7, LINE2) + T(124, 28.5, title, 13, TX, 600) + ic('chev', 286, 24)
    x0 = 330 if view else w / 2 - 117
    o += R(x0, 9, 234, 30, INSET, 8, LINE)
    for i, t in enumerate(('Patch', 'Perform', 'Sounds')):
        if t == scene:
            o += R(x0 + 2 + i * 78, 11, 74, 26, RAISED, 6, LINE2)
        o += T(x0 + 39 + i * 78, 29, t, 13, TX if t == scene else TX2, 600, a='middle')
    if view:
        x = 588
        o += R(x, 9, 318, 30, INSET, 8, LINE)
        for i, (k, t, c) in enumerate((('sound', 'Sound', SOUND), ('both', 'Both', TX), ('pict', 'Picture', PICT))):
            on = k == view
            if on:
                o += R(x + 2 + i * 106, 11, 102, 26, RAISED, 6, c, 1.4)
            o += layers_icon(x + 26 + i * 106, 24, k, c if on else TX2) + T(x + 44 + i * 106, 28.5, t, 13, TX if on else TX2, 600)
        o += R(x + 326, 14, 20, 20, RAISED, 4, LINE2) + T(x + 336, 28.5, 'V', 11.5, TX2, f='m', a='middle')
        o += R(w - 486, 10, 128, 28, INSET, 7, LINE) + ic('search', w - 472, 24.5) + T(w - 457, 28.5, 'Add', 12.5, TX3) + R(w - 381, 15, 18, 18, RAISED, 4) + T(w - 372, 28, 'A', 11, TX2, f='m', a='middle')
        o += ic('undo', w - 336, 23, TX) + ic('redo', w - 306, 23, TX3)
        o += T(w - 283, 28, 'Behind', 11.5, TX2) + R(w - 240, 21, 60, 6, INSET, 3, LINE) + R(w - 240, 21, 2, 6, ACC, 3) + C(w - 236, 24, 6.5, TX)
        o += ic('minus', w - 160, 24) + T(w - 127, 28, '100 %', 11.5, TX2, f='m', a='middle') + ic('plus', w - 94, 24)
    return o + R(w - 69, 10, 57, 28, ACC, 7) + T(w - 40.5, 28.5, 'Save', 13, INK, 600, a='middle')


def foot(w, h, extra=''):
    return status(w, h, '') + (T(w / 2, h - 8, extra, 12, TX2, a='middle', extra='xml:space="preserve"') if extra else '')

