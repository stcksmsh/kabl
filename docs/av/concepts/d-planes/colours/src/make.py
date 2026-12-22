"""Writes the colour study. Run in this folder: python3 make.py, then render with shoot.sh.
Fronts: the patch and the shared-column layout (P3) of ../../positions. Roles and compare: this study's own sheets."""
import sys
sys.dont_write_bytecode = True
from draw import *
from measure import CVD, closest, simulate
from systems import ALL, KINDS, KNAME

SOLP = SOL['P3']
JS, PS = sound_jacks(SOLP, 'P3'), pict_sockets(SOLP, 'P3')
EY = eyelets(SOLP, 'P3', JS, PS)
RS, RP = rects(SOLP, 'sound'), rects(SOLP, 'pict')
PICK = next(i for i, w in enumerate(WIRES) if (w[0], w[1], w[2]) == ('LFO 1', 'Feedback', 'Zoom'))   # the selected wire
COL_OP = .74   # rack cables let the panels show through

MATRIX = ''.join(f'<filter id="cvd_{k}" x="0" y="0" width="1" height="1"><feColorMatrix type="matrix" values="' + ' '.join(' '.join(map(str, r)) + ' 0 0' for r in m) + ' 0 0 0 1 0"/></filter>' for k, m in CVD.items())


def save(n, w, h, body, title):
    s = page(w, h, f'<defs>{MATRIX}</defs>' + body, title).replace('fill="#0F1012"', 'fill="#0B0C0D"')
    open(f'../{n}.html', 'w').write(s)


# ================================================================ the two fronts

def top(s, view):
    o = R(0, 0, W, 48, BAR) + L(0, 47.5, W, 47.5, LINE) + f'<svg x="12" y="8" width="88" height="32" viewBox="0 8 272 92" color="{TX}">{LOGO}</svg>'
    o += R(111, 10, 190, 28, SURF, 7, LINE2) + T(124, 28.5, 'Night Drive', 13, TX, 600) + ic('chev', 286, 24) + R(330, 9, 234, 30, INSET, 8, LINE) + R(332, 11, 74, 26, RAISED, 6, LINE2)
    o += ''.join(T(369 + i * 78, 29, t, 13, TX if not i else TX2, 600, a='middle') for i, t in enumerate(('Patch', 'Perform', 'Sounds')))
    o += switch(s, 588, 9, view)
    for i, (k, t) in enumerate((('V', 'turn'), ('B', 'split'))):
        o += R(814 + i * 62, 14, 20, 20, RAISED, 4, LINE2) + T(824 + i * 62, 28.5, k, 11.5, TX2, f='m', a='middle') + T(838 + i * 62, 28, t, 11.5, TX2)
    o += R(954, 10, 178, 28, INSET, 7, LINE) + ic('search', 968, 24.5) + T(983, 28.5, 'Add', 12.5, TX2) + R(1108, 15, 18, 18, RAISED, 4) + T(1117, 28, 'A', 11, TX2, f='m', a='middle')
    return o + ic('undo', 1164, 23, TX) + ic('redo', 1194, 23, TX3) + ic('minus', 1240, 24) + T(1273, 28, '50 %', 11.5, TX2, f='m', a='middle') + ic('plus', 1306, 24) + save_button(s, W - 69, 10)


def foot(s):
    y = H - 24
    o = R(0, y, W, 24, BAR) + L(0, y + .5, W, y + .5, LINE) + T(12, y + 16, 'Out', 11, TX2)
    o += ''.join(R(42, y + 6 + q * 7, 76, 4.5, '#0F1012', 2) + R(42, y + 6 + q * 7, 50 - 3 * q, 4.5, s.live, 2) for q in (0, 1))
    o += T(132, y + 16, '48 kHz', 11, TX2, f='m') + T(196, y + 16, 'Voices 1 / 8', 11, TX2, f='m') + play(299, y + 12, s.live, 4.5) + T(309, y + 16, 'Picture live', 11, TX, f='m')
    o += warn_sign(412, y + 12, 6) + T(424, y + 16, 'Display 2 not found', 11, TX)
    o += T(W / 2 + 90, y + 16, f'{s.id}  {s.name}.  Proposal, not built', 12, TX2, a='middle')
    return o + T(W - 12, y + 16, '124.0 BPM   17 . 1 . 3', 11, TX, f='m', a='end', extra='xml:space="preserve"')


def beam(s, side):
    """The bar with the pillar names, and under it the edge that tells the planes apart."""
    o = R(0, 48, VX, 62, '#1B1C1F')
    for n, (l, x) in lanes(SOLP).items():
        o += R(x + 2, 51 + l * 29, PILLARS[n][0] * UN - 4, 27, 'url(#cap)', 4) + t2(x + 12, 72 + l * 29, n, 21, '#17181B', w=700)
    return o + edge(s, side, 0, 110, VX, 1)


def edge(s, side, x, y, w, k):
    c = s.plane.get(side)
    if c:
        return R(x, y - 3 * k, w, 6 * k, c)
    if s.id == 'C3':
        return L(x, y, x + w, y, '#7D838C', 2 * k)
    if side == 'sound':
        return L(x, y - 3 * k, x + w, y - 3 * k, STEEL, 2 * k) + L(x, y + 3 * k, x + w, y + 3 * k, STEEL, 2 * k)
    return L(x + 3, y, x + w, y, STEEL, 5 * k, f'stroke-linecap="round" stroke-dasharray="0.1 {14 * k}"')


def link_path(p, q):
    return bez(p[0], p[1], q[0], q[1], max(40, min(200, abs(q[0] - p[0]) * .5 + (90 if q[0] < p[0] else 0))))


def ghost(s, body, side, r):
    """The far end of what is selected: it stands on the other plane, so it is dim, dashed and signed."""
    x, y, w, h = r
    c = s.plane.get(side, '#8E949D')
    return G(body, .42) + R(x, y, w, h, 'none', 8, c, 3, 'stroke-dasharray="12 8"') + select(s, *r, op=.9)


def front(s, side):
    o = ''
    if side == 'sound':
        for y in sorted({r[1] for r in RS.values()}):
            o += ''.join(R(0, ry, VX, 12, RAIL) + L(0, ry, VX, ry, '#4B4D52', 1.6) for ry in (y - 13, y + PH + 1))
    o += ''.join(R(RS[n][0] + RS[n][2] / 2 - 7, 110, 14, VY - 110, '#3B3F46') for n in PILLARS)
    if side == 'sound':
        o += ghost(s, node(s, 'Feedback', RP['Feedback']), 'pict', RP['Feedback'])
        o += ''.join(pillar(s, n, r, side) if n in PILLARS else module(s, n, r) for n, r in RS.items()) + select(s, *RS['LFO 1'], r=6, m=5)
        cs = ''
        for a, b, c in CABLES:
            (x1, y1, *_), (x2, y2, *_) = JS[a, 'out', b], JS[b, 'in', a]
            my, dx = max(y1, y2) + 46, x2 - x1
            cs += wire(s, c, f'M{x1:.0f},{y1:.0f}C{x1 + dx * .12:.0f},{my:.0f} {x2 - dx * .12:.0f},{my:.0f} {x2:.0f},{y2:.0f}')
        lead = lambda i: (lambda j, e: f'M{j[0]:.0f},{j[1]:.0f}C{j[0]:.0f},{(j[1] + e[1]) / 2 + 10:.0f} {e[0]:.0f},{(j[1] + e[1]) / 2:.0f} {e[0]:.0f},{e[1]}')(JS[WIRES[i][0], 'out' if WIRES[i][4] == 'up' else 'in', i], EY['sound'][i])
        cs += ''.join(wire(s, w[3], lead(i), late=w[4] == 'down') for i, w in enumerate(WIRES) if i != PICK)
        (x, y), q = EY['sound'][PICK], EY['pict'][PICK]
        hot = wire(s, 'level', lead(PICK), sel=True) + P(f'M{x},{y}C{x},{y + 130} {q[0] - 70},{q[1] - 150} {q[0]},{q[1]}', s.sel, 3.4, extra='stroke-dasharray="9 8"')
        o += G(cs, COL_OP) + hot + C(*q, 17, 'none', STEEL, 6) + sock(s, *q, 'level', sel=True)
        pick = JS['LFO 1', 'out', PICK][:2]
        o += ''.join(jack(s, x, y, c, sel=(x, y) == pick) + t2(x, y - 24, lab, 21, TX, 'middle') for x, y, c, lab in sorted(set(JS.values())))
        o += beam(s, side)
        for i, (m, n, t, c, d, j) in enumerate(WIRES):
            o += G(crossing(s, 0, 0, c, 'pict', f'{n} {t}', 64 if d == 'down' else None, i == PICK), tr=f'translate({EY["sound"][i][0]:.0f},{EY["sound"][i][1]:.0f}) scale({1 / Z:.3f})')
    else:
        g = RS['LFO 1']
        o += ghost(s, module(s, 'LFO 1', g) + jack(s, *JS['LFO 1', 'out', PICK][:2], 'level') + t2(g[0] + g[2] / 2, g[1] + 306, 'Out', 21, TX, 'middle'), 'sound', g)
        j, q = JS['LFO 1', 'out', PICK], EY['pict'][PICK]
        o += P(f'M{j[0]:.0f},{j[1]}C{j[0] + 40:.0f},{j[1] + 110} {q[0] - 60},{q[1] - 300} {q[0]},{q[1]}', s.sel, 3.4, extra='stroke-dasharray="9 8"')
        o += ''.join(wire(s, PS[a, x, 'out'][2], link_path(PS[a, x, 'out'], PS[b, y, 'in']), rack=False) for a, x, b, y in LINKS)
        o += ''.join(node(s, n, r) if n in NODES else pillar(s, n, r, side) for n, r in RP.items()) + select(s, *RP['Feedback'], r=18)
        used = {(a, x, 'out') for a, x, _, _ in LINKS} | {(b, x, 'in') for _, _, b, x in LINKS} | {(w[1], w[2], 'in' if w[4] == 'up' else 'out') for w in WIRES}
        o += ''.join(sock(s, x, y, c, on=key in used, sel=key[:2] == ('Feedback', 'Zoom')) for key, (x, y, c) in PS.items())
        o += ''.join(C(*EY['pict'][i], 18, 'none', STEEL, 5) for i in range(12))
        x, y = EY['pict'][1]   # Seq A is on its step now, so Ring Spawn is being hit
        o += C(x, y, 25, 'none', s.live, 4) + play(x + 222, y - 40, s.live, 11) + beam(s, side)
    b = R(0, 48, W, H, s.ground[side]) + (R(0, 48, W, H, 'url(#dots)') if side == 'pict' else '')
    return b + G(o, tr=f'translate(0,{48 - 48 * Z:.2f}) scale({Z})') + top(s, side) + foot(s)


# ================================================================ the role sheet

SHAPES = {'sound': 'double ring, thickest rope', 'level': 'round socket', 'hit': 'diamond socket', 'note': 'triangle socket', 'pict': 'square socket, wide ribbon'}
LINES = {'sound': 'double line, double ring', 'level': 'thin plain line, round', 'hit': 'row of dots, diamond', 'note': 'long dashes, triangle', 'pict': 'wide ribbon, square'}
JACKS = {'sound': ('Out', 'In'), 'level': ('Out', 'CV'), 'hit': ('Gate', 'Gate'), 'note': ('Pitch', 'Pitch'), 'pict': ('Picture', 'Picture')}
CWD, CHT = 274, 196


def strand(s, k, x, y, w=150, sag=34, r=8):
    d = f'M{x},{y}C{x + w * .2},{y + sag} {x + w * .8},{y + sag} {x + w},{y}'
    return wire(s, k, d, .82) + jack(s, x, y, k, r) + jack(s, x + w, y, k, r)


def mini(s, x, y, name, sel):
    o = R(x, y, 92, 96, PANEL, 3, '#45484E', 1) + T(x + 8, y + 17, name, 12.5, FULL, 600, 'c') + R(x + 8, y + 24, 76, 26, INSET, 2, LINE2)
    o += P(f'M{x + 11},{y + 46}q9,-34 18,-10t18,0t18,-8t16,4', s.trace('level'), 1.4) + jack(s, x + 46, y + 78, 'level', 6)
    return o + (select(s, x, y, 92, 96, 5, 5, .7) if sel else '')


def half(s, x, y, side):
    """One side of a pillar at 100 %."""
    o = R(x, y, 112, 104, '#15171A', 3, STEEL, 3.4) + R(x - 1.5, y - 1.5, 115, 23, 'url(#cap)', 3) + pillar_glyph(x + 12, y + 10, s=.75) + T(x + 23, y + 14.5, 'MACROS A', 11.5, '#17181B', 700, 'c')
    o += knob2(s, x + 56, y + 47, 14, .62, 'both') + G(band(s, 0, 0, 2 * 108.6, 30, side, '', 23), tr=f'translate({x + 1.7},{y + 65}) scale(.5)')
    if side == 'sound':
        return o + jack(s, x + 56, y + 92, 'level', 5) + T(x + 40, y + 96, 'M1', 11, TX, 500, 'c', 'end')
    return o + sock(s, x + 112, y + 92, 'level', 5) + T(x + 100, y + 96, 'M1', 11, TX, 500, 'c', 'end')


def cards(s):
    """(role, drawing, colour, what else says it). Drawn in a box of 274 x 118, origin top left."""
    pc, c1, c2, c3 = s.plane, s.id == 'C1', s.id == 'C2', s.id == 'C3'
    val = {'C1': IVORY, 'C2': 'plane’s colour', 'C3': IVORY}[s.id]
    out = []
    for k in KINDS:
        a, b = JACKS[k]
        if k == 'pict':
            d = R(20, 26, 56, 58, CARD, 5, '#4A4D55') + R(198, 26, 56, 58, CARD, 5, '#4A4D55') + T(28, 43, 'Tint', 12.5, TX, 600) + T(205, 43, 'Layers', 12.5, TX, 600)
            d += wire(s, k, 'M76,52C130,52 144,70 198,70', .62, rack=False) + sock(s, 76, 52, k, 6) + sock(s, 198, 70, k, 6) + T(210, 74, 'A', 11, TX, 500, 'c')
        else:
            d = strand(s, k, 62, 52) + T(62, 28, a, 12, TX, 500, a='middle') + T(212, 28, b, 12, TX, 500, a='middle')
        out.append((KNAME[k], d, s.sig[k], (LINES if c3 else SHAPES)[k]))
    out.append(('Knob value', knob2(s, 90, 60, 26, .55, 'sound', 0, 'Cutoff', '1.00 kHz') + knob2(s, 190, 60, 26, .35, 'both', 0, 'Bloom', '35 %'), f'{pc["sound"]}, pillar {STEEL}' if c2 else IVORY, 'inner arc and pointer'))
    out.append(('Modulated by one source', knob2(s, 90, 64, 24, .5, 'sound', 1, 'Cutoff', '1.00 kHz') + T(134, 58, 'from', 11.5, TX2) + T(134, 74, 'ADSR 1', 12.5, s.mod, 600), s.mod, 'second arc, outside the first'))
    out.append(('Modulated by several sources', knob2(s, 90, 64, 24, .45, 'sound', 2, 'Cutoff', '1.00 kHz') + T(134, 50, 'from', 11.5, TX2) + T(134, 66, 'LFO 1', 12.5, s.mod, 600) + T(134, 82, 'Feedback Light', 12.5, s.mod, 600), s.mod, 'one piece per source, and the count'))
    out.append(('Selected', mini(s, 36, 12, 'LFO 1', True) + mini(s, 146, 12, 'LFO 2', False), s.sel, 'frame outside, heavy corners'))
    d = ''
    for i in range(4):
        x, on = 24 + i * 28, i == 2
        d += live_col(s, x - 12, 6, 24, 104, .9) if on else ''
        c = s.live if on else '#8A9099' if c3 else s.sig['hit']
        d += T(x, 36, i + 1, 11, FULL if on else TX2, 600 if on else 400, 'm', 'middle') + R(x - 8, 46, 16, 9, c, 4) + R(x - 2, 64 + 7 * (i % 3), 4, 40 - 7 * (i % 3), c, 2)
    ink = '#17181B'
    d += R(142, 12, 112, 42, s.live, 6) + play(157, 33, ink, 6) + T(170, 37.5, 'Verse', 13, ink, 600) + R(142, 64, 112, 42, '#232529', 6, s.live, 1.4, 'stroke-dasharray="5 4"') + T(170, 83, 'Drop', 13, FULL, 600) + T(170, 98, 'next bar', 11, TX2)
    out.append(('Live now: step, cue', d, s.live, 'lit plate and a play mark'))
    for side in ('sound', 'pict'):
        d = switch(s, 31, 4, side) + R(20, 46, 234, 66, s.ground[side])
        if side == 'pict':
            d += ''.join(C(32 + i * 22, 62 + j * 20, 1, '#3A3D44') for i in range(10) for j in range(3))
        else:
            d += R(20, 52, 234, 6, RAIL) + L(20, 52, 254, 52, '#4B4D52', 1) + R(20, 104, 234, 6, RAIL) + L(20, 104, 254, 104, '#4B4D52', 1)
        d += edge(s, side, 20, 46, 234, .6)
        d += (R(52, 59, 60, 45, PANEL, 2, '#45484E') + T(59, 72, 'LFO 1', 11, FULL, 600, 'c') + R(113, 59, 60, 45, PANEL, 2, '#45484E') + T(120, 72, 'LFO 2', 11, FULL, 600, 'c')) if side == 'sound' else R(52, 58, 66, 46, CARD, 6, '#4A4D55') + T(60, 72, 'Ring', 12.5, TX, 600) + R(142, 64, 66, 40, CARD, 6, '#4A4D55') + T(150, 79, 'Tint', 12.5, TX, 600)
        c = pc.get(side)
        also = {'C1': ('rails, double edge, wave sign', 'dot grid, dotted edge, frame sign'), 'C3': ('rails, darker ground, wave sign', 'dot grid, lighter ground, frame'), 'C2': ('rails, wave sign', 'dot grid, frame sign')}[s.id][side == 'pict']
        out.append(('The sound side' if side == 'sound' else 'The picture side', d, c or ('no colour' if c1 else s.ground[side] + ' ground'), also))
    out.append(('Pillar, from both sides', half(s, 18, 8, 'sound') + half(s, 144, 8, 'pict'), f'{STEEL} steel', 'steel cap, thick frame, sign'))
    d = jack(s, 40, 24, 'level', 8) + T(62, 28, 'ADSR 1 Out', 12, TX, 500) + wire(s, 'level', 'M40,24V84', .82) + jack(s, 40, 24, 'level', 8) + crossing(s, 40, 84, 'level', 'pict', 'Warp Amount')
    out.append(('Wire to the other side', d, pc.get('pict', STEEL), 'steel ring, sign, name of the far end'))
    d = T(62, 28, 'SVF B Cut', 12, TX, 500) + wire(s, 'level', 'M40,84V24', .82, late=True) + jack(s, 40, 24, 'level', 8) + crossing(s, 40, 84, 'level', 'pict', 'Feedback Light', 64)
    out.append(('Wire back, and its delay', d, s.sig['level'], ('one tick per frame' if c3 else 'broken line') + ', clock, number'))
    d = G(mini(s, 56, 12, 'LFO 1', False), .42) + R(56, 12, 92, 96, 'none', 4, pc.get('sound', '#8E949D'), 1.5, 'stroke-dasharray="6 4"') + select(s, 56, 12, 92, 96, 5, 5, .7, .9) + P('M102,90C130,112 170,110 214,84', s.sel, 1.7, extra='stroke-dasharray="5 4"') + C(214, 84, 9, '#050506', STEEL, 2.6) + sock(s, 214, 84, 'level', 4.4, sel=True) + T(228, 88, 'Zoom', 12, TX, 500)
    out.append(('Far end of the selection, behind', d, pc.get('sound', '#8E949D'), 'dim, dashed outline, selected frame'))
    d = R(26, 8, 222, 100, CARD, 7, '#4A4D55') + T(36, 26, 'Ring', 12.5, TX, 600)
    for i, (t, k, v, drv) in enumerate((('Spawn', 'hit', '', 'SEQ A'), ('Size', 'level', '0.55', None))):
        d += G(row(s, 0, 0, 392, t, k, v, drv), tr=f'translate(42,{52 + i * 30}) scale(.51)')
        d += sock(s, 26, 52 + i * 30, k, 5.4, on=not i) + (C(26, 52, 10, 'none', STEEL, 2.6) if not i else '')
    out.append(('Driven, and not driven', d, {'C1': s.sig['hit'], 'C2': pc.get('sound'), 'C3': s.mod}[s.id], 'outline, name in place of the value'))
    out.append(('Main action', save_button(s, 44, 44, 72, 34) + R(134, 44, 92, 34, RAISED, 7, LINE2) + T(180, 65.5, 'Save as...', 13, TX, 500, a='middle'), FULL if c1 else '#E8E4DA', 'fixed place, bright outline' if c1 else 'fixed place, the only filled button'))
    d = R(20, 34, 234, 52, '#232529', 7, TROUBLE, 1.4) + warn_sign(42, 60, 11) + T(62, 56, 'Display 2 not found', 12.5, FULL, 600) + T(62, 73, 'The picture stays in the window', 11.5, TX2)
    out.append(('Warning', d, TROUBLE, 'triangle, outline, words'))
    d = R(20, 34, 234, 52, TROUBLE, 7) + error_sign(42, 60, 11) + T(62, 56, 'Sound stopped', 12.5, '#1A0B0A', 600) + T(62, 73, 'The audio device was unplugged', 11.5, '#1A0B0A', 500)
    out.append(('Error', d, TROUBLE, 'octagon, filled, words'))
    return out


def pal(s):
    p = {'Selected': s.sel, 'Live': s.live, 'Driven': s.mod, 'Trouble': TROUBLE}
    return {**p, **({'Sound side': s.plane['sound'], 'Picture side': s.plane['pict']} if s.plane else {})}


def fringe(s, x, y, w):
    """How the signals look with full colour vision and with the two common deficiencies."""
    o = ''
    cw = (w - 20) / 3
    for i, (k, t) in enumerate((('normal', 'As drawn'), ('deuteranopia', 'Deuteranopia (no green cones), simulated'), ('protanopia', 'Protanopia (no red cones), simulated'))):
        bx = x + i * (cw + 10)
        g = R(0, 0, cw, 184, '#111213', 8)
        for j, q in enumerate(KINDS):
            cx = 24 + j * (cw - 48) / 5
            g += strand(s, q, cx + 14, 54, (cw - 48) / 5 - 34, 30, 6) + T(cx + (cw - 48) / 10 - 3, 30, q.replace('pict', 'picture').title(), 12, TX, 500, a='middle')
        ps = pal(s)
        for j, (n, c) in enumerate(ps.items()):
            cx = 18 + j * (cw - 28) / len(ps)
            g += R(cx, 112, 13, 13, c, 3) + T(cx + 18, 122.5, n, 11.5 if len(ps) < 5 else 11, TX, f='s' if len(ps) < 5 else 'c')
        o += f'<g transform="translate({bx},{y})">' + (f'<g filter="url(#cvd_{k})">{g}</g>' if i else g) + R(0, 0, cw, 184, 'none', 8, LINE2)
        d, a, b = closest(s.sig, k)
        n = {**KNAME}
        word = 'Signals share greys on purpose: read the line and the socket' if s.id == 'C3' else f'Closest two signals: {n[a]} and {n[b]}, distance {d:.0f}'
        o += L(12, 138, cw - 12, 138, LINE) + T(14, 156, t, 12.5, TX, 600) + T(14, 173, word, 12, TX2) + '</g>'
    return o


def roles(s):
    w, h = 1440, 1150
    o = R(0, 0, w, h, '#0C0D0E') + T(20, 34, f'{s.id}  {s.name}', 21, TX, 600) + T(20, 58, s.principle, 14, TX) + T(w - 20, 34, 'Proposal, not built', 13, TX2, a='end') + T(w - 20, 58, 'Under each piece: its colour, then what else says it', 12.5, TX2, a='end')
    cs = cards(s)
    assert len(cs) == 20
    for i, (name, d, col, also) in enumerate(cs):
        x, y = 20 + (i % 5) * (CWD + 7.5), 76 + (i // 5) * (CHT + 8)
        o += R(x, y, CWD, CHT, '#141518', 8, LINE) + T(x + 14, y + 22, name, 13.5, TX, 600) + G(d, tr=f'translate({x},{y + 30})')
        o += L(x + 12, y + 151, x + CWD - 12, y + 151, LINE)
        hx = col[:7] if col.startswith('#') else None
        o += (R(x + 14, y + 158, 11, 11, hx, 2.5, '#5A5D63', .8) if hx else '') + T(x + (31 if hx else 14), y + 168, col, 11.5, TX2, f='m') + T(x + 14, y + 185, also[0].upper() + also[1:], 12, TX)
    y = 76 + 4 * (CHT + 8) + 12
    o += T(20, y + 14, 'Colour vision', 14, TX, 600) + T(120, y + 14, 'Simulated with the Machado 2009 model. Distance is CIEDE2000: under about 10, two thin lines are hard to tell apart by colour.', 12.5, TX2)
    save(f'{s.id}-roles', w, h, o + fringe(s, 20, y + 26, w - 40), f'kabl colour study {s.id}: roles')


# ================================================================ side by side

def compare():
    w, h, cw = 1920, 1200, 620
    k = cw / W
    o = R(0, 0, w, h, '#0C0D0E') + T(20, 34, 'Three colour systems on one patch', 21, TX, 600) + T(w - 20, 34, 'Sound side on top, picture side below. Wire from LFO 1 to Feedback Zoom is selected in all of them. Proposal, not built', 13, TX2, a='end')
    for i, s in enumerate(ALL):
        x = 20 + i * (cw + 10)
        o += T(x, 72, f'{s.id}  {s.name}', 18, TX, 600)
        a, b = s.principle.replace(';', ';|').replace(', so', ',| so').split('|') if s.id != 'C2' else s.principle.replace(';', ';|').split('|')
        o += T(x, 95, a, 14, TX) + T(x, 114, b.strip(), 14, TX)
        for j, side in enumerate(('sound', 'pict')):
            y = 128 + j * (H * k + 10)
            o += f'<svg x="{x}" y="{y:.1f}" width="{cw}" height="{H * k:.1f}" viewBox="0 0 {W} {H}">{front(s, side)}</svg>' + R(x, y, cw, H * k, 'none', 0, LINE2)
        y = 128 + 2 * (H * k + 10) + 4
        cs = {c[0]: c[1] for c in cards(s)}
        o += R(x, y, cw, h - y - 16, '#141518', 8, LINE)
        for j, q in enumerate(KINDS):
            cx = x + 34 + j * 120
            o += T(cx + 36, y + 22, q.replace('pict', 'picture').title(), 12, TX, 500, a='middle') + strand(s, q, cx, y + 44, 72, 22)
        for n, dx in (('Modulated by several sources', 22 - 64 * .9), ('Selected', 182 - 31 * .9), ('Live now: step, cue', 386 - 10 * .9)):
            o += G(cs[n], tr=f'translate({x + dx:.1f},{y + 80}) scale(.9)')
        o += switch(s, x + 14, y + 206, 'sound') + crossing(s, x + 254, y + 221, 'level', 'pict', 'Warp Amount') + delay(s, x + 382, y + 221) + save_button(s, x + cw - 80, y + 206, 64, 30)
    save('compare', w, h, o, 'kabl colour study: three systems')


if __name__ == '__main__':
    for s in ALL:
        for side in ('sound', 'pict'):
            save(f'{s.id}-{side.replace("pict", "picture")}', W, H, front(s, side), f'kabl colour study {s.id}: {side.replace("pict", "picture")} side')
        roles(s)
    compare()
