"""Writes the mockups of the position study. Run in this folder: python3 gen.py
Needs the JPEG stills in ../../src (made by ../../src/picture.py). Render with shoot.sh."""
import math, sys
import kit
from kit import *
from parts import *
from patch import *
from layouts import SOL, PH

Z, NW = .495, 240          # zoom of every front view; width of a picture node
VX, VY = W / Z, (876 - 48) / Z + 48   # what fits on screen, in patch pixels
COL = {'level': LEVEL, 'hit': HIT, 'note': NOTE, 'sound': SOUND, 'pict': PICT}


def scr(y):
    return 48 + (y - 48) * Z


def node_h(n):
    _, ins, two = NODES[n]
    return 187 + (32 if two else 0) + 32 * len(ins) + 8


def size(sol, plane, n):
    if n in PILLARS:
        return PILLARS[n][0] * UN, PH
    if n in NODES:
        return NW, node_h(n)
    return SOUND_MODS[n][0] * UN, (free_h(n) if sol.get('free') else PH)


def free_h(n):
    """P4 only: without rails a sound module is as tall as its jacks need."""
    ins = sum(c[1] == n for c in CABLES) + sum(w[0] == n and w[4] == 'down' for w in WIRES)
    outs = len({c[2] for c in CABLES if c[0] == n} | {w[5] for w in WIRES if w[0] == n and w[5] == 'Step'})
    return (140 if SOUND_MODS[n][0] >= 15 else 160) + 32 * max(ins, outs, 1)


def rects(sol, plane):
    return {n: (x, y, *size(sol, plane, n)) for n, (x, y) in sol[plane].items()}


def hit(a, b, m=0):
    return a[0] < b[0] + b[2] + m and b[0] < a[0] + a[2] + m and a[1] < b[1] + b[3] + m and b[1] < a[1] + a[3] + m


# ================================================================ sockets

def sound_jacks(sol, k):
    """(module, 'in'|'out', other end) -> (x, y, kind, label). Racks: along the bottom edge. No rack: inputs left, outputs right."""
    use = {}
    for a, b, c in CABLES:
        use.setdefault(b, []).append(('in', a, c)), use.setdefault(a, []).append(('out', b, c))
    for i, (m, n, s, c, d, j) in enumerate(WIRES):
        use.setdefault(m, []).append(('out' if d == 'up' else 'in', i, c))
    names = {('in', 'hit'): 'Gate', ('out', 'hit'): 'Hit', ('in', 'note'): 'Pitch', ('out', 'note'): 'Pitch', ('in', 'level'): 'CV', ('out', 'level'): 'Out', ('in', 'sound'): 'In', ('out', 'sound'): 'Out'}
    out = {}
    for m, lst in use.items():
        x, y, w, h = rects(sol, 'sound')[m]
        lst.sort(key=lambda t: t[0] == 'out')
        slots, seen = [], {}
        for d, o, c in lst:   # one output jack can feed several cables
            lab = WIRES[o][5] if isinstance(o, int) else names[d, c]
            key = (d, c, lab == 'Step') if d == 'out' else (d, o, c)
            if key not in seen:
                seen[key] = len(slots)
                lab = 'Cut' if lab == 'Cutoff' else lab
                if m.startswith('SEQ') and lab == 'Hit' or m == 'CLOCK':
                    lab = 'Gate'
                if m.startswith('SEQ') and d == 'in':
                    lab = 'Clock'
                if m.startswith('MACROS'):
                    lab = 'M1'
                if m.startswith('MIX') and d == 'in':
                    lab = str(len(slots) + 1)
                if m.startswith('COLLIDE'):
                    lab = 'Throw' if d == 'in' else 'Note'
                slots.append((d, c, lab))
            out[m, d, o] = seen[key]
        for key, i in list(out.items()):
            if key[0] == m and isinstance(i, int):
                d, c, lab = slots[i]
                if sol.get('free') and m not in PILLARS:
                    same = [q for q, s in enumerate(slots) if s[0] == d]
                    out[key] = (x if d == 'in' else x + w, y + h - 24 - 32 * (len(same) - 1 - same.index(i)), c, lab)
                else:
                    out[key] = (x + w * (i + .5) / len(slots), y + PH - 32, c, lab)
    return out


def pict_sockets(sol, k):
    """(thing, socket name) -> (x, y, kind)"""
    o = {}
    for n, (x, y, w, h) in rects(sol, 'pict').items():
        if n in NODES:
            _, ins, two = NODES[n]
            y0 = y + 187 + (32 if two else 0)
            o[n, 'Picture', 'out'] = (x + w, y + 112, 'pict')
            if two:
                o[n, two, 'out'] = (x + w, y + 201, 'level')
            for i, (s, c, _) in enumerate(ins):
                o[n, s, 'in'] = (x, y0 + 14 + 32 * i, c)
        else:
            _, _, ins, outs = PILLARS[n]
            if k == 'P1':   # everything plugs in from below, as on the sound side
                al = [(s, c, 'in') for s, c, _ in ins] + [(s, 'level' if s != 'Picture' else 'pict', 'out') for s in outs]
                for i, (s, c, d) in enumerate(al):
                    o[n, s, d] = (x + w * (i + .5) / len(al), y + PH - 32, c)
            else:
                for i, (s, c, _) in enumerate(ins):
                    o[n, s, 'in'] = (x, y + 272 + 32 * i, c)
                for i, s in enumerate(outs):
                    o[n, s, 'out'] = (x + w, y + (150 if s == 'Picture' else 272 + 32 * i), 'pict' if s == 'Picture' else 'level')
    return o


# ================================================================ eyelets: found by search, not by hand

def tagw(i):
    m, n, s, c, d, j = WIRES[i]
    return (17 + 33 + max(tw(f'{n} {s}', 11.5), tw(f'{m.title()} {j}', 11.5)) + (76 if d == 'down' else 6)) / Z


SEEN = {}


def eyelets(sol, k, js, ps):
    if k not in SEEN:
        SEEN[k] = find(sol, k, js, ps)
    return SEEN[k]


def find(sol, k, js, ps):
    """Returns {plane: [(x, y)]}. P1: cells in the strip under the pillar row. P2, P4: one spot for both planes. P3, P5: on the rail under the jack, and on the socket itself."""
    sj = [js[w[0], 'out' if w[4] == 'up' else 'in', i] for i, w in enumerate(WIRES)]
    pj = [ps[w[1], w[2], 'in' if w[4] == 'up' else 'out'] for w in WIRES]
    ds = lambda i, x, y: math.hypot(x - sj[i][0], y - sj[i][1])
    dp = lambda i, x, y: math.hypot(x - pj[i][0], y - pj[i][1])
    if k == 'P1':
        order = list(range(12))
        wd = lambda i: 285 if WIRES[i][4] == 'down' else 225

        def place(o):
            x, r = 16, {}
            for i in o:
                r[i], x = (x + 24, 486), x + wd(i)
            return r
        cost = lambda o: sum(ds(i, *p) + dp(i, *p) for i, p in place(o).items())
        go = True
        while go:
            go = False
            for a in range(12):
                for b in range(a):
                    q = order[:]
                    q[a], q[b] = q[b], q[a]
                    if cost(q) < cost(order) - 1:
                        order, go = q, True
        r = place(order)
        return {'sound': [r[i] for i in range(12)], 'pict': [r[i] for i in range(12)]}
    rs, rp = list(rects(sol, 'sound').values()), list(rects(sol, 'pict').values())
    box = lambda i, x, y: (x - 24, y - 21, tagw(i) + 12, 42)
    ok = lambda b, rr: b[0] > 4 and b[0] + b[2] < VX - 4 and b[1] + b[3] < VY and not any(hit(b, r, -4) for r in rr)
    S, P = [None] * 12, [None] * 12
    for i in sorted(range(12), key=lambda i: sj[i][0]):
        takS = [box(j, *S[j]) for j in range(12) if S[j]]
        x, y, w, h = rects(sol, 'sound')[WIRES[i][0]]
        gap = 17 if k == 'P3' else 22
        if k == 'P4':
            cand = [(a, b) for a in range(40, int(VX), 12) for b in range(72, int(VY), 12)]
            S[i] = P[i] = next(c for c in sorted(cand, key=lambda c: ds(i, *c) + dp(i, *c)) if ok(box(i, *c), rs + rp + takS))
        elif k == 'P2':
            cand = [(a, y + PH + gap) for a in range(40, int(VX), 6)]
            S[i] = P[i] = min((c for c in cand if ok(box(i, *c), rp + takS)), key=lambda c: 2 * ds(i, *c) + dp(i, *c))
        else:
            cand = [(a, y + PH + gap) for a in range(40, int(VX), 6) if ok(box(i, a, y + PH + gap), takS)]
            S[i], P[i] = min(cand, key=lambda c: ds(i, *c)), pj[i][:2]
    return {'sound': S, 'pict': P}


# ================================================================ drawing

def t2(x, y, s, size=22, c=TX2, a='start', w=500, f='c'):
    return T(x, y, s, size, c, w, f, a=a)


def dots(x, y, w, h, n=22, seed=3):
    o = R(x, y, w, h, '#07080A', 5, LINE2, 1.6)
    for i in range(n):
        a, b = (i * .618 + seed * .13) % 1, (i * .382 * 1.7 + seed * .29) % 1
        o += C(x + 10 + a * (w - 20), y + 10 + b * (h - 20), 3 + (i % 3) * 1.6, '#FFF1DC' if i % 4 else ACC)
    return o


def pillar_big(n, r, side, k, sel=False):
    """A pillar at half zoom: steel frame, cap and core are the same on both planes; the lower part is this plane's own."""
    x, y, w, h = r
    u, kind, ins, outs = PILLARS[n]
    o = R(x, y, w, h, '#15171A', 6, STEEL, 7) + R(x - 3, y - 3, w + 6, 47, 'url(#cap)', 6)
    o += pillar_glyph(x + 22, y + 21, s=1.4) + t2(x + 40, y + 29, n, 23, '#17181B', w=700)
    seed = ord(n[-1])
    if kind == 'macro':
        o += knob(x + w / 2, y + 116, 38, .62 if n[-1] == 'A' else .35) + t2(x + w / 2, y + 190, 'Bloom' if n[-1] == 'A' else 'Space', 23, TX, 'middle')
    elif kind == 'shape':
        o += R(x + 16, y + 56, 150, 146, '#0B0C0D', 5) + G(shape_line(0, 0, 50, w=4), tr=f'translate({x + 91},{y + 129}) rotate({(seed - 65) * 47})')
        o += ''.join(knob(x + 218, y + 92 + q * 74, 24, .3 + .13 * ((seed + q * 2) % 5)) for q in range(2))
    elif kind == 'scan':
        o += picture(x + 14, y + 56, w - 28, 'field' if n[-1] == 'A' else 'out') + L(x + 14, y + 128, x + w - 14, y + (104 if n[-1] == 'A' else 140), '#FFF1DC', 4) + knob(x + w - 44, y + 200, 0.1, 0) * 0
    elif kind == 'dots':
        o += dots(x + 14, y + 56, w - 28, 146, seed=seed)
    else:
        o += picture(x + 14, y + 54, 272) + ''.join(R(x + 302 + q * 22, y + 54, 14, 153, INSET) + R(x + 302 + q * 22, y + 98 + q * 9, 14, 109 - q * 9, GOOD) for q in range(2))
    snd = side == 'sound'
    c = SOUND if snd else PICT
    o += R(x + 3.5, y + 216, w - 7, 30, '#2A1E11' if snd else '#2A1822') + t2(x + 14, y + 238, 'SOUND' if snd else 'PICTURE', 21, c, w=600)
    if snd:   # what the picture side is plugged into
        to = [b for a, _, b, _ in LINKS if a == n] or ['Scanner B']
    else:
        to = [b.title() for a, b, _ in CABLES if a == n] or ['Mix B']
    if w > 200:
        t = ('from ' if n == 'OUTPUT' else 'to ') + (to[0].title() if to[0] in PILLARS else to[0]).replace('Svf', 'SVF')
        o += t2(x + w - 12, y + 238, t, 21, TX2, 'end')
    if snd or k == 'P1':
        return o + (R(x - 9, y - 9, w + 18, h + 18, 'none', 10, ACC, 6) if sel else '')
    for i, (s, c, v) in enumerate(ins):
        sy = y + 272 + 32 * i
        if c == 'pict':
            o += t2(x + 20, sy + 7, s, 22, TX)
        else:
            o += R(x + 16, sy - 13, w - 32, 27, INSET, 5) + t2(x + 26, sy + 7, s, 22, TX) + t2(x + w - 26, sy + 7, 'Field' if (n, s) == ('SHAPE A', 'Push') else v, 21, TX2, 'end')
    if kind == 'macro':
        o += ''.join(t2(x + w - 20, y + 279 + 32 * i, s, 22, TX if not i else TX3, 'end') for i, s in enumerate(outs))
    return o + (R(x - 9, y - 9, w + 18, h + 18, 'none', 10, ACC, 6) if sel else '')


def module(n, r, free):
    x, y, w, h = r
    u, c = SOUND_MODS[n]
    o = R(x, y, w, h, PANEL if not free else '#15161A', 12 if free else 3, '#45484E', 1.8) + t2(x + 14, y + 32, n, 24, c, w=600)
    big = u >= 15
    if big:
        for q in range(8):
            kx = x + 34 + q * (w - 68) / 7
            o += knob(kx, y + (74 if free else 96), 18, .3 + .08 * ((q * 5) % 7)) + R(kx - 13, y + (108 if free else 140), 26, 15, HIT, 7)
            o += '' if free else R(kx - 3.5, y + 168 + 11 * ((q * 3) % 4), 7, 74 - 11 * ((q * 3) % 4), HIT, 3)
        return o if free else o + L(x + 10, y + 262, x + w - 10, y + 262, LINE, 1.6)
    dh = 40 if free else 70
    o += R(x + 14, y + 46, w - 28, dh, '#0B0C0D', 3, LINE2)
    o += P(f'M{x + 18},{y + 40 + dh}' + ''.join(f'L{x + 18 + (w - 36) * q / 8:.0f},{y + 40 + dh - (dh - 18) * abs(math.sin(q * (u + len(n)) * .9)):.0f}' for q in range(1, 9)), ACC, 2.4)
    cnt = max(1, int(w - 20) // 78)
    rr = 20 if free else 27
    return o + ''.join(knob(x + w * (q + .5) / cnt, y + 46 + dh + rr + (16 if free else 38), rr, .25 + .13 * ((q * 3 + u) % 6)) for q in range(cnt)) + ('' if free else L(x + 10, y + 262, x + w - 10, y + 262, LINE, 1.6))


def pnode(n, r, k):
    x, y, w, h = r
    still, ins, two = NODES[n]
    o = R(x, y, w, h, SURF, 14, '#4A4D55', 2) + T(x + 14, y + 30, n, 23, TX, 600) + picture(x + 1, y + 44, w - 2, still)
    drv = {(q[1], q[2]): q for q in WIRES}
    if two:
        o += t2(x + w - 18, y + 208, two, 22, TX, 'end')
        if k in ('P3', 'P5'):
            m = drv[n, two][0] if n != 'Field' else 'REVERB'
            o += sine_glyph(x + 20, y + 201) + t2(x + 32, y + 208, m.title().replace('Svf', 'SVF') + ' +64 ms', 21, '#9BE5DA')
    y0 = y + 187 + (32 if two else 0)
    for i, (s, c, v) in enumerate(ins):
        sy = y0 + 14 + 32 * i
        if c == 'pict':
            o += t2(x + 18, sy + 7, s, 22, TX)
            continue
        d = drv.get((n, s))
        mac = {('Field', 'Scale'): 'Macros A', ('Tint', 'Mix'): 'Macros B'}.get((n, s))
        o += R(x + 16, sy - 13, w - 30, 27, INSET, 5, COL[c] if d or mac else None, 1.6) + t2(x + 26, sy + 7, s, 22, TX)
        o += t2(x + w - 24, sy + 7, d[0].title().replace('Adsr', 'ADSR').replace('Lfo', 'LFO') if d else mac or v, 21, '#F3C27F' if d else TX if mac else TX2, 'end')
    return o


def ring(x, y):
    return C(x, y, 17, 'none', STEEL, 6)


def tag2(i, x, y, side):
    m, n, s, c, d, j = WIRES[i]
    far = f'{n} {s}' if side == 'sound' else f'{m.title().replace("Adsr", "ADSR").replace("Lfo", "LFO").replace("Svf", "SVF")} {j}'
    return G(hole(0, 0, c, 'pict' if side == 'sound' else 'sound', far, ms=64 if d == 'down' else None), tr=f'translate({x:.0f},{y:.0f}) scale({1 / Z:.3f})')


def strip(e, side):
    """P1: one cell per through-wire, word for word the same on both planes."""
    o = R(0, 446, VX, 80, '#1F2125') + L(0, 446, VX, 446, STEEL, 3) + L(0, 526, VX, 526, STEEL, 3)
    for i, (m, n, s, c, d, j) in enumerate(WIRES):
        x, y = e[side][i]
        nm = m.title().replace('Adsr', 'ADSR').replace('Lfo', 'LFO').replace('Svf', 'SVF') + ' ' + j
        a, b = (nm, f'{n} {s}') if d == 'up' else (f'{n} {s}', nm)
        o += C(x, y, 17, '#050506', STEEL, 6) + C(x, y, 8, COL[c]) + t2(x + 28, y - 6, a, 23, TX, w=600) + t2(x + 28, y + 22, 'to ' + b, 22, TX2)
        if d == 'down':
            o += t2(x + 252, y - 6, '+64 ms', 21, '#9BE5DA', 'end')
        o += L(x - 24, 452, x - 24, 520, LINE2, 2) if x > 60 else ''
    return o


def cable(a, b, c, free):
    if not free:
        return rc(a[0], a[1], b[0], b[1], c, 46)
    d = bez(a[0], a[1], b[0], b[1], max(50, min(260, abs(b[0] - a[0]) * .5 + (80 if b[0] < a[0] else 0))))
    return P(d, '#000', 8, extra='opacity=".45"') + P(d, c, 5)


def drop(x1, y1, x2, y2):
    """P1, picture side: straight down through the strip, then across."""
    b = 540
    return f'M{x1:.0f},{y1:.0f}V{b}C{x1:.0f},{b + 130} {x2 - 130:.0f},{y2:.0f} {x2:.0f},{y2:.0f}'


def leans(rr, other, dy):
    """P2: a steel line from a pillar's frame to a ring at the same corner of its other end."""
    o = ''
    for n in PILLARS:
        (x, y, w, h), (a, b, *_) = rr[n], other[n]
        if (x, y) != (a, b):
            f = 0 if a < x else w
            p, q = (x + f, y + dy), (a + f, b + dy)
            o += L(*p, *q, '#0B0C0D', 13) + L(*p, *q, STEEL, 7) + C(*q, 11, '#0B0C0D', STEEL, 6) + C(*p, 9, STEEL)
    return o


def view(k, side):
    sol = SOL[k]
    js, ps = sound_jacks(sol, k), pict_sockets(sol, k)
    e = eyelets(sol, k, js, ps)
    rr, other = rects(sol, side), rects(sol, 'pict' if side == 'sound' else 'sound')
    free = k == 'P4'
    o = ''
    if side == 'sound' and not free:
        for y in sorted({r[1] for r in rr.values()}):
            for ry in (y - 13, y + PH + 1):
                o += R(0, ry, VX, 12, RAIL) + L(0, ry, VX, ry, '#4B4D52', 1.6)
    if k == 'P1':
        o += R(0, 48, VX, 398, '#17191C') + R(16 + 69 * UN + 14, 84, 15 * UN - 28, 330, 'none', 10, STEEL_D, 3, 'stroke-dasharray="12 9"')
        o += t2(16 + 76.5 * UN, 236, 'Add a pillar', 26, TX, 'middle', 600) + t2(16 + 76.5 * UN, 270, 'or drop a wire here to take it through', 22, TX2, 'middle')
    if k == 'P3':
        for i, n in enumerate(PILLARS):
            x, y, w, h = rr[n]
            o += R(x + w / 2 - 7, 110, 14, VY - 110, '#3B3F46')
    if k == 'P2' and side == 'pict':
        for n in PILLARS:
            (x, y, w, h), (a, b, *_) = rr[n], other[n]
            if (x, y) != (a, b):
                o += poly([(a, b), (x, y), (x, y + h), (a, b + h)], '#3B3F46') + poly([(a, b), (a + w, b), (x + w, y), (x, y)], '#4A4F57') + poly([(a + w, b), (a + w, b + h), (x + w, y + h), (x + w, y)], '#3B3F46') + R(a, b, w, h, '#15171A', 6, STEEL_D, 3, 'stroke-dasharray="10 8"')
    if k == 'P2' and side == 'pict':
        o += leans(rr, other, 22)
    if side == 'pict':
        lk = ''
        for a, oa, b, ib in LINKS:
            p, q = ps[a, oa, 'out'], ps[b, ib, 'in']
            if k == 'P1' and (a in PILLARS or b in PILLARS):
                if a in PILLARS and b in PILLARS:
                    d = f'M{p[0]:.0f},{p[1]}V540C{p[0]:.0f},640 {q[0]:.0f},640 {q[0]:.0f},540V{q[1]}'
                elif a in PILLARS:
                    d = drop(p[0], p[1], q[0], q[1])
                else:
                    d = f'M{p[0]},{p[1]}C{p[0] + 110},{p[1]} {q[0]:.0f},670 {q[0]:.0f},540V{q[1]}'
            else:
                d = bez(p[0], p[1], q[0], q[1], max(40, min(200, abs(q[0] - p[0]) * .5 + (90 if q[0] < p[0] else 0))))
            lk += G(link(p[2], d), 1 if p[2] == 'pict' else .95)
        if k not in ('P3', 'P5'):
            for i, w in enumerate(WIRES):
                (x, y), q = e['pict'][i], ps[w[1], w[2], 'in' if w[4] == 'up' else 'out']
                if k == 'P1':
                    d = drop(x, 520, q[0], q[1]) if w[4] == 'up' else f'M{q[0]},{q[1]}C{q[0] + 120},{q[1]} {x},690 {x},530'
                elif w[4] == 'up':
                    d = f'M{x},{y}C{x},{y + (60 if q[1] > y else -60)} {q[0] - 90},{q[1]} {q[0]},{q[1]}'
                else:
                    d = f'M{q[0]},{q[1]}C{q[0] + 90},{q[1]} {x},{y + (60 if q[1] > y else -60)} {x},{y}'
                lk += beads(d) if w[4] == 'down' else link(w[3], d)
        body = ''.join(pnode(n, r, k) if n in NODES else pillar_big(n, r, side, k, k == 'P5' and n == 'SHAPE A') for n, r in rr.items())
        so = ''
        used = {(a, x, 'out') for a, x, _, _ in LINKS} | {(b, x, 'in') for _, _, b, x in LINKS} | {(w[1], w[2], 'in' if w[4] == 'up' else 'out') for w in WIRES}
        for key, (x, y, c) in ps.items():
            so += sock(x, y, c, 9, key in used)
            if k == 'P1' and key[0] in PILLARS:
                so += t2(x, y - 24, 'Out' if key[1:] == ('Picture', 'out') else 'Pict' if key[1] == 'Picture' else 'Size' if key[1] == 'Dot size' else key[1], 21, TX, 'middle')
        if k in ('P3', 'P5'):
            so += ''.join(ring(*e['pict'][i]) for i in range(12))
        if k == 'P1':   # wires go down behind the pillar faces' edge and the strip
            o += lk + body + strip(e, side) + so
        else:
            o += lk + body + so
    else:
        o += ''.join(module(n, r, free) if n in SOUND_MODS else pillar_big(n, r, side, k, k == 'P5' and n == 'SHAPE A') for n, r in rr.items())
        cs = ''.join(cable(js[a, 'out', b], js[b, 'in', a], COL[c], free) for a, b, c in CABLES)
        for i, w in enumerate(WIRES):
            j, (x, y) = js[w[0], 'out' if w[4] == 'up' else 'in', i], e['sound'][i]
            y = 520 if k == 'P1' else y
            if k == 'P1':
                d = f'M{j[0]:.0f},{j[1]:.0f}C{j[0]:.0f},{j[1] - 170:.0f} {x:.0f},{y + 170} {x:.0f},{y}'
            else:
                d = f'M{j[0]:.0f},{j[1]:.0f}C{j[0]:.0f},{(j[1] + y) / 2 + 10:.0f} {x:.0f},{(j[1] + y) / 2:.0f} {x:.0f},{y}'
            cs += P(d, '#08090A', 8) + (beads(d) if w[4] == 'down' else P(d, COL[w[3]], 5))
        jk = ''
        for (x, y, c, lab) in sorted(set(js.values())):
            jk += C(x, y, 14, '#1E2023', '#45484E', 1.6) + C(x, y, 9, COL[c]) + C(x, y, 3.6, '#000', extra='opacity=".4"')
        for key, (x, y, c, lab) in js.items():
            if free and key[0] not in PILLARS:
                jk += t2(x + (20 if key[1] == 'in' else -20), y + 7, lab, 21, TX, 'start' if key[1] == 'in' else 'end')
            else:
                jk += t2(x, y - 24, lab, 21, TX, 'middle')
        o += jk + G(cs, .62) + (strip(e, side) if k == 'P1' else '')
    if k == 'P2' and side == 'sound':
        o += leans(rr, other, 262)
    if k == 'P3':
        o += beam(sol, e, side)
    if k in ('P2', 'P4') or (k in ('P3', 'P5') and side == 'sound'):
        o += ''.join(tag2(i, *e[side][i], side) for i in range(12))
    back = RACK if side == 'sound' and not free else '#0E0F11'
    s = R(0, 48, W, H, back) + (R(0, 48, W, H, 'url(#dots)') if side == 'pict' or free else '')
    s += G(o, tr=f'translate(0,{48 - 48 * Z:.2f}) scale({Z})')
    msg = {'P1': 'The steel row is the same on both planes', 'P2': 'Ring: where the pillar stands on the other plane', 'P3': 'The bar and the posts are the same on both planes',
           'P4': 'Steel stands at the same spot on both planes', 'P5': 'Held: Shape A. It is at the same spot on both planes, the rest are not'}[k]
    s += top(W, side, title='Night Drive').replace('100 %', '50 %') + foot(W, H, msg)
    save(f'{k}-{side.replace("pict", "picture")}', s, f'kabl study {k}, {side}')


def poly(pts, fill='none', st=None, sw=1, extra=''):
    return f'<polygon points="{" ".join(f"{a:.1f},{b:.1f}" for a, b in pts)}" fill="{fill}"' + (f' stroke="{st}" stroke-width="{sw}" stroke-linejoin="round"' if st else '') + f' {extra}/>'


def lanes(sol):
    """P3: pillar names on the bar, two lines where columns overlap."""
    end, r = [-9, -9], {}
    for n, (x, y) in sorted(((n, sol['sound'][n]) for n in PILLARS), key=lambda t: t[1][0]):
        l = 0 if end[0] <= x else 1
        assert end[l] <= x, n
        r[n], end[l] = (l, x), x + PILLARS[n][0] * UN
    return r


def beam(sol, e, side):
    o = R(0, 48, VX, 62, '#1B1C1F') + L(0, 110, VX, 110, STEEL_D, 2)
    for n, (l, x) in lanes(sol).items():
        o += R(x + 2, 51 + l * 29, PILLARS[n][0] * UN - 4, 27, 'url(#cap)', 4) + t2(x + 12, 72 + l * 29, n, 21, '#17181B', w=700)
    return o


def save(n, body, title):
    s = page(W, H, body, title)
    open(f'../{n}.html', 'w').write(s)
    assert len(s) < 300_000, len(s)


# ================================================================ numbers

def check(k):
    sol = SOL[k]
    for plane in ('sound', 'pict'):
        rr = rects(sol, plane)
        want = set(PILLARS) | set(SOUND_MODS if plane == 'sound' else NODES)
        assert set(rr) == want, (k, plane, want ^ set(rr))
        ns = list(rr)
        for i, a in enumerate(ns):
            x, y, w, h = rr[a]
            if x + w > VX or y + h > VY:
                print(k, plane, a, 'off screen', x + w - VX, y + h - VY)
            for b in ns[:i]:
                if hit(rr[a], rr[b], 0 if plane == 'sound' and k != 'P4' or a in PILLARS and b in PILLARS else 12):
                    print(k, plane, a, 'on', b)


def numbers(k):
    sol = SOL[k]
    js, ps = sound_jacks(sol, k), pict_sockets(sol, k)
    e = eyelets(sol, k, js, ps)
    dist = lambda a, b: math.hypot(a[0] - b[0], a[1] - b[1])
    s = sum(dist(js[a, 'out', b], js[b, 'in', a]) for a, b, _ in CABLES) + sum(dist(js[w[0], 'out' if w[4] == 'up' else 'in', i], e['sound'][i]) for i, w in enumerate(WIRES))
    p = sum(dist(ps[a, x, 'out'], ps[b, y, 'in']) for a, x, b, y in LINKS)
    t = sum(dist(ps[w[1], w[2], 'in' if w[4] == 'up' else 'out'], e['pict'][i]) for i, w in enumerate(WIRES))
    mv = [dist(sol['sound'][n], sol['pict'][n]) * Z for n in PILLARS]
    return dict(s=s, p=p, t=t, moved=sum(m > 1 for m in mv), mean=sum(mv) / 10, most=max(mv), mv={n: round(m) for n, m in zip(PILLARS, mv)})


if __name__ == '__main__':
    from compare import compare
    for k in SOL:
        check(k)
    N = {k: numbers(k) for k in SOL}
    for k, v in N.items():
        print(k, f"sound {v['s'] / N['P5']['s']:.2f} picture {v['p'] / N['P5']['p']:.2f}, through-wires on the picture side {v['t'] / N['P5']['p']:.2f}, pillars that move {v['moved']}, mean {v['mean']:.0f} px, most {v['most']:.0f} px", v['mv'] if v['moved'] else '')
        view(k, 'sound'), view(k, 'pict')
    compare(N)
