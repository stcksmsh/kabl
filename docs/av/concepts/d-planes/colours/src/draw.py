"""The shared drawing: sockets, wires, knobs, modules, nodes, pillars, tags. Sizes are in patch pixels (100 % zoom)."""
import math
from base import *
from measure import over
from systems import IVORY, STEEL, TROUBLE

PANEL, CARD, INSET = '#111213', '#1A1B1E', '#0B0C0D'
FULL = '#ECEAE6'
OUT = {'CLOCK': 'hit', 'SEQ A': 'hit', 'SEQ B': 'hit', 'DRUM GRID': 'hit'}
MODS = {'SVF A': {0: 1}, 'LADDER': {0: 1}, 'SVF B': {0: 2}, 'REVERB': {0: 1, 1: 1}, 'CHORUS': {0: 1}, 'VCA 1': {0: 1}, 'VCA 2': {0: 1}}
PLAY = {'SEQ A': 2, 'SEQ B': 4, 'DRUM GRID': 2}


def nice(n):
    n = n.title()
    for a in ('Adsr', 'Lfo', 'Svf', 'Vca'):
        n = n.replace(a, a.upper())
    return n


def t2(x, y, s, size=22, c=TX2, a='start', w=500, f='c'):
    return T(x, y, s, size, c, w, f, a=a)


# ---------------------------------------------------------------- signs

def wave(x, y, c, k=1.0):
    return P(f'M{x - 6 * k},{y}q{3 * k},{-8 * k} {6 * k},0t{6 * k},0', c, 1.8 * k, extra='stroke-linecap="round"')


def frame(x, y, c, k=1.0):
    return R(x - 5.5 * k, y - 4.5 * k, 11 * k, 9 * k, 'none', 1.5, c, 1.7 * k) + C(x, y, 1.6 * k, c)


def sign(side, x, y, c, k=1.0):
    """Which plane: a wave for sound, a picture frame for picture."""
    return (wave if side == 'sound' else frame)(x, y, c, k)


def play(x, y, c, r=5):
    return P(f'M{x - r * .7},{y - r}L{x + r},{y}L{x - r * .7},{y + r}Z', fill=c)


def warn_sign(x, y, r=8, c=TROUBLE):
    return P(f'M{x},{y - r}L{x + r * 1.05},{y + r * .8}H{x - r * 1.05}Z', c, r * .2, 'none', 'stroke-linejoin="round"') + L(x, y - r * .35, x, y + r * .2, c, r * .22, 'stroke-linecap="round"') + C(x, y + r * .5, r * .13, c)


def error_sign(x, y, r=8, c='#1A0B0A', mark=TROUBLE):
    p = [pol(x, y, r, 22.5 + 45 * i) for i in range(8)]
    q = r * .36
    return P('M' + 'L'.join(f'{a:.1f},{b:.1f}' for a, b in p) + 'Z', fill=c) + P(f'M{x - q},{y - q}L{x + q},{y + q}M{x + q},{y - q}L{x - q},{y + q}', mark, r * .24, extra='stroke-linecap="round"')


# ---------------------------------------------------------------- sockets and wires

def sock(s, x, y, kind, r=9, on=True, sel=False):
    """Colour and shape: sound double ring, level disc, hit diamond, note triangle, picture square."""
    c = s.sig[kind] if not sel or s.id != 'C3' else s.sel
    f, st = (c if on else INSET), f'stroke="{c}" stroke-width="{r * .28:.2f}"'
    if kind == 'sound':
        return C(x, y, r * 1.1, INSET, c, r * .34) + C(x, y, r * .45, c)
    if kind == 'level':
        return f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r * .92:.1f}" fill="{f}" {st}/>'
    if kind == 'hit':
        q = r * 1.28
        return f'<path d="M{x:.1f},{y - q:.1f}l{q:.1f},{q:.1f}l{-q:.1f},{q:.1f}l{-q:.1f},{-q:.1f}Z" fill="{f}" {st} stroke-linejoin="round"/>'
    if kind == 'note':
        q = r * 1.12
        return f'<path d="M{x - q * .8:.1f},{y - q:.1f}L{x + q:.1f},{y:.1f}L{x - q * .8:.1f},{y + q:.1f}Z" fill="{f}" {st} stroke-linejoin="round"/>'
    return f'<rect x="{x - r:.1f}" y="{y - r:.1f}" width="{2 * r}" height="{2 * r}" rx="2" fill="{f}" {st}/>'


def jack(s, x, y, kind, r=9, on=True, sel=False):
    """The same socket in a rack nut."""
    return C(x, y, r * 1.95, '#1E2023', '#45484E', 1.6) + sock(s, x, y, kind, r * .92, on, sel)


def wire(s, kind, d, k=1.0, sel=False, rack=True, late=False, dark='#08090A', op=1):
    """k: width factor. rack: a rope of the sound plane; otherwise a line of the picture graph. late: picture to sound."""
    c = s.sel if sel and s.id == 'C3' else s.sig[kind]
    o = P(d, s.sel, 14 * k) if sel and s.id != 'C3' else ''
    form = s.id == 'C3' or not rack or kind == 'pict' or late
    if not form:
        w = 6.6 if kind == 'sound' else 4.6
        o += P(d, dark, (w + 3) * k) + P(d, c, w * k) + P(d, '#fff', 1.2 * k, extra='opacity=".25"')
    elif kind == 'pict':
        o += P(d, dark, 13 * k) + P(d, c, 10 * k) + P(d, over(c, .28, '#101113'), 5 * k)
    elif kind == 'sound':
        o += P(d, dark, 11 * k) + P(d, c, 8 * k) + P(d, over(c, .2, '#101113'), 2.6 * k)
    elif late and s.id == 'C3':   # one tick for each video frame
        o += P(d, dark, 11 * k) + P(d, c, 2.6 * k) + P(d, c, 10 * k, extra=f'stroke-dasharray="{2.6 * k:.1f} {8.4 * k:.1f}"')
    elif late:
        o += P(d, dark, 8 * k) + P(d, c, 1.4 * k, extra='opacity=".6"') + P(d, c, 6 * k, extra=f'stroke-dasharray="{8 * k:.1f} {6 * k:.1f}"')
    elif kind == 'level':
        o += P(d, dark, 7 * k) + P(d, c, 3.6 * k)
    elif kind == 'hit':
        o += P(d, dark, 9 * k) + P(d, c, 1.8 * k, extra='opacity=".6"') + P(d, c, 7.6 * k, extra=f'stroke-linecap="round" stroke-dasharray="0.1 {17 * k:.1f}"')
    else:
        o += P(d, dark, 8 * k) + P(d, c, 4.4 * k, extra=f'stroke-dasharray="{20 * k:.1f} {8 * k:.1f}"')
    return G(o, op) if op != 1 else o


def select(s, x, y, w, h, r=10, m=8, k=1.0, op=1):
    """Selection: a frame outside the thing with four heavy corners."""
    x, y, w, h = x - m, y - m, w + 2 * m, h + 2 * m
    q = min(26 * k, w / 4)
    o = R(x, y, w, h, 'none', r, s.sel, 3 * k)
    o += P(f'M{x},{y + q}V{y}H{x + q}M{x + w - q},{y}H{x + w}V{y + q}M{x + w},{y + h - q}V{y + h}H{x + w - q}M{x + q},{y + h}H{x}V{y + h - q}', s.sel, 7 * k)
    return G(o, op)


def live_col(s, x, y, w, h, k=1.0):
    """The column that is sounding: a lit plate and a play mark on top."""
    if s.rev:   # filled, never outlined: an outline means selected
        return R(x, y, w, h, s.lit('sound'), 5, extra='opacity=".34"') + R(x, y, w, 19 * k, s.lit('sound'), 5) + play(x + w / 2, y + 9.5 * k, '#17181B', 6 * k)
    return R(x, y, w, h, s.live, 6, extra='opacity=".20"') + R(x, y, w, h, 'none', 6, s.live, 2 * k) + play(x + w / 2, y + 9 * k, s.live, 5.4 * k)


# ---------------------------------------------------------------- knobs

def knob2(s, cx, cy, r, v, owner='sound', mods=0, label=None, val=None, amount=.24):
    a, w = 135 + 270 * v, max(2.4, r * .13)
    o = arc(cx, cy, r, 135, 405, '#4A4C51', w) + arc(cx, cy, r, 135, a, s.value(owner), w)
    if mods:
        rr, b0, b1 = r + max(4.2, r * .27), a, min(405, a + 270 * amount * (1 + .5 * (mods > 1)))
        n = (b1 - b0) / mods
        for i in range(mods):   # one piece for each source
            o += arc(cx, cy, rr, b0 + i * n + (i and 7), b0 + (i + 1) * n - (7 if i < mods - 1 else 0), s.mod, max(3, r * .17), 'butt' if mods > 1 else 'round')
        if mods > 1:
            bx, by, br = cx - r * 1.25, cy - r * 1.05, max(8.5, r * .3)
            o += C(bx, by, br, '#0B1F1C' if s.id != 'C2' else '#0B1F18', s.mod, max(1.4, r * .05)) + T(bx, by + br * .42, mods, br * 1.3, FULL, 600, 'c', 'middle')
    o += C(cx, cy, r * .78, 'url(#kn)', '#08090A', 1)
    (x1, y1), (x2, y2) = pol(cx, cy, r * .28, a), pol(cx, cy, r * .62, a)
    o += L(x1, y1, x2, y2, '#F4F2EE', max(1.6, r * .09), 'stroke-linecap="round"')
    if label:
        o += T(cx, cy - r - (18 if mods else 10), label, 12, TX, 500, a='middle')
    return o + (T(cx, cy + r + 15, val, 12, TX2, f='m', a='middle') if val else '')


# ---------------------------------------------------------------- things on the planes

def disp(a):
    return .15 * math.cos(5 * a + .4) + .10 * math.cos(2 * a - .6) + .035 * math.cos(9 * a + 1)


def loop(s, cx, cy, r, w=4, turn=0):
    """The Shape line: one state, the same on both planes, so it wears neither plane's colour."""
    pt = lambda a: (cx + r * (1 + disp(a)) * math.cos(a + turn), cy + r * (1 + disp(a)) * math.sin(a + turn))
    d = 'M' + 'L'.join('%.1f,%.1f' % pt(i * math.tau / 96) for i in range(96)) + 'Z'
    x, y = pt(5.35)
    return P(d, '#FFF1DC', w * 2.6, extra='opacity=".18"') + P(d, '#FFF1DC', w, extra='stroke-linejoin="round"') + L(cx, cy, x, y, s.lit('both'), 2, 'opacity=".7"') + C(x, y, w * 1.4, s.lit('both'), '#0B0C0D', 1.4)


def dots(s, x, y, w, h, n=22, seed=3):
    o = R(x, y, w, h, '#07080A', 5, LINE2, 1.6)
    for i in range(n):
        a, b = (i * .618 + seed * .13) % 1, (i * .382 * 1.7 + seed * .29) % 1
        q = 3 + (i % 3) * 1.6
        o += C(x + 10 + a * (w - 20), y + 10 + b * (h - 20), q, '#B9B4AA' if i % 5 else s.lit('both')) + ('' if i % 5 else C(x + 10 + a * (w - 20), y + 10 + b * (h - 20), q + 4, 'none', s.lit('both'), 1.4))
    return o


def band(s, x, y, w, h, side, right='', size=21):
    """The strip on a pillar that says which side this is: sign and word always, colour only if the plane has one."""
    c = s.plane.get(side)
    o = R(x, y, w, h, over(c, .16, PANEL) if c else '#24262A')
    o += sign(side, x + h * .62, y + h / 2, c or FULL, size / 14) + t2(x + h * 1.15, y + h / 2 + size * .34, 'SOUND' if side == 'sound' else 'PICTURE', size, c or FULL, w=600)
    return o + (t2(x + w - 10, y + h / 2 + size * .34, right, size, TX2, 'end') if right else '')


def cap(x, y, w, n):
    return R(x - 3, y - 3, w + 6, 47, 'url(#cap)', 6) + pillar_glyph(x + 22, y + 21, s=1.4) + t2(x + 40, y + 29, n, 23, '#17181B', w=700)


def meters(s, x, y, w, h, gap):
    return ''.join(R(x + q * gap, y, w, h, INSET) + R(x + q * gap, y + h * (.28 + q * .06), w, h * (.72 - q * .06), s.lit('sound')) for q in range(2))


def pillar(s, n, r, side):
    x, y, w, h = r
    u, kind, ins, outs = PILLARS[n]
    o = R(x, y, w, h, '#15171A', 6, STEEL, 7) + cap(x, y, w, n)
    seed = ord(n[-1])
    if kind == 'macro':
        o += knob2(s, x + w / 2, y + 116, 38, .62 if n[-1] == 'A' else .35, 'both') + t2(x + w / 2, y + 190, 'Bloom' if n[-1] == 'A' else 'Space', 23, TX, 'middle')
    elif kind == 'shape':
        o += R(x + 16, y + 56, 150, 146, INSET, 5) + loop(s, x + 91, y + 129, 50, turn=(seed - 65) * .82)
        o += ''.join(knob2(s, x + 218, y + 92 + q * 74, 24, .3 + .13 * ((seed + q * 2) % 5), 'both') for q in range(2))
    elif kind == 'scan':
        o += picture(x + 14, y + 56, w - 28, 'field' if n[-1] == 'A' else 'out') + L(x + 14, y + 128, x + w - 14, y + (104 if n[-1] == 'A' else 140), '#FFF1DC', 4)
    elif kind == 'dots':
        o += dots(s, x + 14, y + 56, w - 28, 146, seed=seed)
    else:
        o += picture(x + 14, y + 54, 272) + meters(s, x + 302, y + 54, 14, 153, 22)
    if side == 'sound':
        to = [b for a, _, b, _ in LINKS if a == n] or ['Scanner B']
    else:
        to = [b for a, b, _ in CABLES if a == n] or ['MIX B']
    word = ('from ' if n == 'OUTPUT' else 'to ' if len(to[0]) < 9 or w > 240 else '') + nice(to[0])
    o += band(s, x + 3.5, y + 216, w - 7, 30, side, word if w > 200 else '')
    if side == 'sound':
        return o
    for i, (t, c, v) in enumerate(ins):
        drv = 'Field' if (n, t) == ('SHAPE A', 'Push') else None
        o += row(s, x + 16, y + 272 + 32 * i, w - 32, t, c, v, drv, 'pict')
    if kind == 'macro':
        o += ''.join(t2(x + w - 20, y + 279 + 32 * i, t, 22, TX if not i else TX3, 'end') for i, t in enumerate(outs))
    return o


def row(s, x, sy, w, name, kind, v, drv=None, src='sound', cross=False):
    """One socket row of the picture plane. drv: what drives it, src: the plane that comes from."""
    if kind == 'pict':
        return t2(x + 4, sy + 7, name, 22, TX)
    line = None if not drv else s.mod if s.id == 'C3' else s.sig[kind]
    o = R(x, sy - 13, w, 27, INSET, 5, line, 1.8)
    try:   # the value as a bar along the bottom of the row
        f = float(v.strip('°% ')) / {'°': 360, '%': 100}.get(v[-1], 3 if float(v.strip('°% ')) > 1 else 1)
        o += '' if drv else R(x + 3, sy + 10, max(3, (w - 6) * min(1, f)), 4, s.value('pict'), 2)
    except (ValueError, IndexError):
        pass
    o += t2(x + 10, sy + 7, name, 22, TX)
    if not drv:
        return o + t2(x + w - 10, sy + 7, v, 21, TX2, 'end')
    if s.rev and cross:   # a ring stands on the socket, and the row names the source
        room = w - 36 - len(name) * 9.4
        fit = min(21, room / len('from ' + drv) / .43)
        return o + t2(x + w - 10, sy + 7, 'from ' + nice(drv), round(fit, 1), s.plane[src], 'end') + ('' if room < tw('from ' + drv, 21, 'c') + 22 else sign(src, x + w - 26 - tw('from ' + drv, 21, 'c'), sy, s.plane[src], 1.2))
    if s.rev:
        return o + t2(x + w - 10, sy + 7, nice(drv), 21, FULL, 'end')
    o += t2(x + w - 10, sy + 7, nice(drv), 21, {'C1': FULL, 'C2': s.plane.get(src), 'C3': s.mod}[s.id], 'end')
    return o + (sign('sound', x + w - 24 - tw(drv, 21, 'c') * 1.08, sy, {'C2': s.plane.get(src)}.get(s.id, TX2), 1.3) if src == 'sound' and w - tw(drv + name, 22, 'c') * 1.05 > 58 else '')


def module(s, n, r):
    x, y, w, h = r
    u = SOUND_MODS[n][0]
    o = R(x, y, w, h, PANEL, 3, '#45484E', 1.8) + t2(x + 14, y + 32, n, 24, FULL, w=600) + L(x + 10, y + 262, x + w - 10, y + 262, LINE, 1.6)
    if u >= 15:
        for q in range(8):
            kx, on = x + 34 + q * (w - 68) / 7, PLAY[n] == q
            c = s.lit('sound') if on else s.sig['hit'] if s.id != 'C3' else '#8A9099'
            o += live_col(s, kx - 25, y + 44, 50, 212) if on else ''
            o += knob2(s, kx, y + 96, 18, .3 + .08 * ((q * 5) % 7)) + R(kx - 13, y + 140, 26, 15, c, 7)
            o += R(kx - 3.5, y + 168 + 11 * ((q * 3) % 4), 7, 74 - 11 * ((q * 3) % 4), c, 3)
        return o
    kind = OUT.get(n) or ('level' if n.startswith(('LFO', 'ADSR')) else 'sound')
    o += R(x + 14, y + 46, w - 28, 70, INSET, 3, LINE2)
    o += P(f'M{x + 18},{y + 110}' + ''.join(f'L{x + 18 + (w - 36) * q / 8:.0f},{y + 110 - 52 * abs(math.sin(q * (u + len(n)) * .9)):.0f}' for q in range(1, 9)), s.trace(kind), 2.6)
    cnt = max(1, int(w - 20) // 78)
    return o + ''.join(knob2(s, x + w * (q + .5) / cnt, y + 181, 27, .25 + .13 * ((q * 3 + u) % 5), mods=MODS.get(n, {}).get(q, 0)) for q in range(cnt))


def node(s, n, r):
    x, y, w, h = r
    still, ins, two = NODES[n]
    o = R(x, y, w, h, CARD, 14, '#4A4D55', 2) + T(x + 14, y + 30, n, 23, TX, 600) + picture(x + 1, y + 44, w - 2, still)
    drv = {(q[1], q[2]): q[0] for q in WIRES}
    drv.update({('Field', 'Scale'): 'MACROS A', ('Tint', 'Mix'): 'MACROS B'})
    if two and s.rev:
        far = {'Field': 'Reverb Size', 'Mask': 'Chorus Depth', 'Feedback': 'SVF B Cut'}[n]
        long = len(far) > 11
        o += R(x + 16, y + 188, w - 30, 27, INSET, 5) + ('' if long else sign('sound', x + 28, y + 201, s.plane['sound'], 1.2)) + t2(x + (24 if long else 42), y + 208, f'to {far}', 20, s.plane['sound']) + t2(x + w - 24, y + 208, two, 21, TX, 'end')
    elif two:
        far = {'Field': 'REVERB', 'Mask': 'CHORUS', 'Feedback': 'SVF B'}[n]
        o += t2(x + w - 27, y + 208, two, 22, TX, 'end')
        c = {'C2': s.plane.get('sound')}.get(s.id, TX2)
        o += sign('sound', x + 20, y + 201, c, 1.3) + t2(x + 34, y + 208, f'{nice(far)}', 21, c if s.id == 'C2' else FULL) + t2(x + 42 + tw(far, 21, 'c') * 1.02, y + 208, '+64 ms', 18, TX2)
    for i, (t, c, v) in enumerate(ins):
        o += row(s, x + 16, y + 201 + (32 if two else 0) + 32 * i, w - 30, t, c, v, drv.get((n, t)), 'sound', cross=any(q[1:3] == (n, t) for q in WIRES))
    return o


# ---------------------------------------------------------------- crossing wires

def eyelet(s, x, y, kind, k=1.0, sel=False):
    return (C(x, y, 17 * k, s.sel, extra='opacity=".35"') if sel else '') + C(x, y, 11 * k, '#050506', STEEL, 3.4 * k) + sock(s, x, y, kind, 4.6 * k, sel=sel)


def delay(s, x, y, ms=64, k=1.0):
    c = s.sig['level']
    text = f'{ms} ms late' if s.rev else f'+{ms} ms'
    w = 13 + tw(text, 10.5, 'm') + (13 if s.rev else 8)
    return R(x, y - 9, w, 18, '#101214', 9, c, 1.2) + C(x + 10, y, 3.8, 'none', c, 1.3) + P(f'M{x + 10},{y - 2.3}V{y}H{x + 12}', c, 1.2) + T(x + 17, y + 3.8, text, 10.5, FULL, f='m')


def tag(s, x, y, far, text, sel=False):
    """The name of the far end. far: the plane it is on."""
    c = s.plane.get(far)
    w = 25 + tw(text, 11.5) + 8
    o = R(x, y - 11, w, 22, over(c, .13, '#0F1012') if c else '#1E2024', 4, s.sel if sel else c or '#6B7079', 1.8 if sel else 1)
    return o + sign(far, x + 13, y, c or FULL) + T(x + 24, y + 4, text, 11.5, FULL, 500), w


def crossing(s, x, y, kind, far, text, ms=None, sel=False, side='right'):
    t, w = tag(s, 0, 0, far, text, sel)
    tx = x + 17 if side == 'right' else x - 17 - w
    o = eyelet(s, x, y, kind, sel=sel) + G(t, tr=f'translate({tx},{y})')
    return o + (delay(s, tx + w + 6, y, ms) if ms else '')


# ---------------------------------------------------------------- buttons

def save_button(s, x, y, w=57, h=28, text='Save'):
    if s.save == 'outline':   # a filled white block means "playing" here, so Save is an outline
        return R(x, y, w, h, '#2B2E33', 7, FULL, 1.8) + T(x + w / 2, y + h / 2 + 4.5, text, 13, FULL, 600, a='middle')
    return R(x, y, w, h, '#E8E4DA', 7) + T(x + w / 2, y + h / 2 + 4.5, text, 13, '#17181B', 600, a='middle')


def switch(s, x, y, view):
    o = R(x, y, 212, 30, INSET, 8, LINE)
    for i, (k, t) in enumerate((('sound', 'Sound'), ('pict', 'Picture'))):
        on, c = k == view, s.plane.get(k)
        if on:
            o += R(x + 2 + i * 104, y + 2, 104, 26, over(c, .2, RAISED) if c else '#34373D', 6, c or FULL, 1.5)
        o += sign(k, x + 24 + i * 104, y + 15, (c or FULL) if on else TX2, 1.1) + T(x + 40 + i * 104, y + 19.5, t, 13, TX if on else TX2, 600)
    return o
