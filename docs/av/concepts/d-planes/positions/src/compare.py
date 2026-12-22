"""The first-glance sheet: every solution tilted, then flat from both sides, drawn from the same positions as the big mockups."""
from kit import *
from parts import STEEL, STEEL_D
from patch import *
from layouts import SOL
import gen

CW, X0, GAPX = 272, 16, 12
F = CW / gen.VX
NUM = {n: str(i + 1) for i, n in enumerate(PILLARS)}
NOTE = {
    'P1': ('RUNNER-UP', ['Nothing that crosses ever moves', 'Longest wires: every pillar is far from its', 'neighbours, on both planes', 'Costs the rack one row of height']),
    'P2': ('', ['Pillars shift a little: up to one panel', 'Laid out alone, only 2 of 10 pillars land', 'within reach of their other end', 'Costs the rack gaps, and leans to read']),
    'P3': ('RECOMMENDED', ['Pillars never move sideways, only along', 'their post; the bar above stays still', 'Both planes keep short wires', 'Costs the rack small gaps before pillars']),
    'P4': ('', ['Pillars stand still, both planes tidy', 'at once or not at all', 'Costs the rack itself: rails, rows,', 'equal heights, no overlaps by design']),
    'P5': ('', ['Best layout on each plane, shortest wires', 'The pillar you hold stays still; eight move', 'here, 420 px on average, 860 px at most', 'Costs the rack nothing'])}


def poly(pts, fill, st=None, sw=1, op=1):
    return f'<polygon points="{" ".join(f"{a:.1f},{b:.1f}" for a, b in pts)}" fill="{fill}" fill-opacity="{op}"' + (f' stroke="{st}" stroke-width="{sw}" stroke-linejoin="round"' if st else '') + '/>'


def tilt(k, x0, y0):
    """The owner's picture: picture plane above, sound plane below, pillars between."""
    sol = SOL[k]
    S, P_ = gen.rects(sol, 'sound'), gen.rects(sol, 'pict')
    js, ps = gen.sound_jacks(sol, k), gen.pict_sockets(sol, k)
    e = gen.eyelets(sol, k, js, ps)
    yt = {'pict': y0, 'sound': y0 + 116}
    pj = lambda x, y, pl: (x0 + 54 - 54 * (y - 48) / 1673 + x * .0745, yt[pl] + (y - 48) * .053)
    q = lambda r, pl: [pj(r[0], r[1], pl), pj(r[0] + r[2], r[1], pl), pj(r[0] + r[2], r[1] + r[3], pl), pj(r[0], r[1] + r[3], pl)]
    full = (0, 48, gen.VX, 1673)
    o = poly(q(full, 'sound'), '#17130D', SOUND, 1.2)
    o += ''.join(poly(q(r, 'sound'), '#4A3A22', '#17130D', .8) for n, r in S.items() if n not in PILLARS)
    for i, w in enumerate(WIRES):
        a, b = pj(*e['sound'][i], 'sound'), pj(*e['pict'][i], 'pict')
        o += L(*a, *b, LEVEL if w[3] == 'level' else HIT, 1.2, 'opacity=".75"')
    o2 = poly(q(full, 'pict'), '#1D1219', PICT, 1.2, .72) + ''.join(poly(q(r, 'pict'), '#6B3350', '#1D1219', .8) for n, r in P_.items() if n not in PILLARS)
    for n in sorted(PILLARS, key=lambda n: S[n][1]):
        a, b = q(S[n], 'sound'), q(P_[n], 'pict')
        o += poly(a, '#8E949D', '#0B0C0D', .8)
        o += ''.join(poly([a[i], a[j], b[j], b[i]], STEEL, '#DDE0E4', .6, .34) for i, j in ((1, 2), (2, 3)))
    o += o2
    for n in PILLARS:
        b = q(P_[n], 'pict')
        cx, cy = sum(p[0] for p in b) / 4, sum(p[1] for p in b) / 4
        o += poly(b, '#C9CDD3', '#0B0C0D', .8) + T(cx, cy + 3.6, NUM[n], 10, INK, 700, 'c', 'middle')
    return o


def flat(k, plane, x0, y0):
    """One plane from the front. Dashed: where a pillar stands on the other plane, if that is a different spot."""
    sol = SOL[k]
    rr, other = gen.rects(sol, plane), gen.rects(sol, 'pict' if plane == 'sound' else 'sound')
    h = 1673 * F
    f = lambda r: (x0 + r[0] * F, y0 + (r[1] - 48) * F, r[2] * F, r[3] * F)
    o = R(x0, y0, CW, h, '#12100C' if plane == 'sound' else '#150F13', 3, SOUND if plane == 'sound' else PICT, 1)
    o += ''.join(R(*f(r), '#4A3A22' if plane == 'sound' else '#6B3350', 1, '#12100C', .8) for n, r in rr.items() if n not in PILLARS)
    if k == 'P3':
        o += ''.join(L(f(rr[n])[0] + f(rr[n])[2] / 2, y0, f(rr[n])[0] + f(rr[n])[2] / 2, y0 + h, STEEL_D, 1) for n in PILLARS)
    if plane == 'pict':
        for n in PILLARS:
            a, b = f(rr[n]), f(other[n])
            if abs(a[0] - b[0]) + abs(a[1] - b[1]) > 1.2:
                p, q = (a[0] + a[2] / 2, a[1] + a[3] / 2), (b[0] + b[2] / 2, b[1] + b[3] / 2)
                o += R(*b, 'none', 1, STEEL, .9, 'stroke-dasharray="2.5 2"') + L(*q, *p, '#FFFFFF', 1.1, 'opacity=".8"') + C(*q, 1.8, '#fff')
    for n in PILLARS:
        x, y, w, hh = f(rr[n])
        o += R(x, y, w, hh, '#C9CDD3', 1.5, '#0B0C0D', .8) + T(x + w / 2, y + hh / 2 + 4, NUM[n], 11.5, INK, 700, 'c', 'middle')
    return o


def wrap(s, n):
    out = ['']
    for w in s.split():
        if len(out[-1]) + len(w) + 1 > n:
            out.append('')
        out[-1] = (out[-1] + ' ' + w).strip()
    return out


def compare(N):
    W, H = 1440, 900
    o = R(0, 0, W, H, '#0C0D0E')
    o += T(16, 30, 'Where do the pillars stand? One patch, five answers', 19, TX, 600)
    o += T(W - 16, 23, 'Steel, numbered: the same 10 pillars.  Amber: 27 sound modules.  Pink: 12 picture nodes.', 12.5, TX2, a='end')
    o += T(W - 16, 40, 'Dashed outline: where the pillar stands on the sound plane. White line: how far it moves when you flip.', 12.5, TX2, a='end')
    for i, (k, sol) in enumerate(SOL.items()):
        x = X0 + i * (CW + GAPX)
        badge, notes = NOTE[k]
        o += R(x - 6, 54, CW + 12, 838, '#141518', 8, ACC if badge == 'RECOMMENDED' else LINE, 1.6)
        o += T(x + 4, 80, f'{k}  {sol["name"]}', 17, TX, 600)
        if badge:
            o += T(x + CW - 4, 79, badge, 11, ACC if i == 2 else TX2, 700, 'c', 'end', .6)
        for j, l in enumerate(wrap(sol['rule'], 44)):
            o += T(x + 4, 101 + j * 16, l, 12.5, TX2)
        o += tilt(k, x + 1, 178)
        for plane, y, t, c in (('pict', 398, 'Picture plane, from the front', PICT), ('sound', 580, 'Sound plane, from the front', SOUND)):
            o += T(x + 4, y, t, 11.5, c, 600) + flat(k, plane, x, y + 7)
        v, b = N[k], N['P5']
        o += T(x + 4, 768, f'Wire length, P5 = 1: sound {v["s"] / b["s"]:.2f}, picture {(v["p"]) / b["p"]:.2f}', 12, TX, 500)
        for j, l in enumerate(notes):
            o += T(x + 4, 792 + j * 17 + (0 if j < 3 else 0), l, 12.5, TX2)
        o += T(x + 4, 880, f'Large: {k}-sound.png, {k}-picture.png', 11, TX3, f='m')
    gen.save('compare', o, 'kabl study: where the pillars stand')
