"""Second round: C2 refined in three ways. Run in this folder: python3 make2.py, then render with shoot.sh.
The patch and the places are those of make.py. Bars, tags and the shelf follow ../../concept-v2.md."""
import re
import sys
sys.dont_write_bytecode = True
from draw import *
from make import CWD, CHT, COL_OP, EY, JS, KINDS, KNAME, PICK, PS, RP, RS, SOLP, beam, cards, edge, half, link_path, mini, save, strand
from measure import MIXED, closest
from systems import PAPER, ROUND2

INK = '#17181B'
PAPER_OP = .95   # on paper the rack cables need almost full strength
NAMEIT = {'level': 'Green, like a level meter', 'hit': 'Violet, like an electric spark', 'note': 'Blue, a blue note'}


def why(s, k):
    return NAMEIT.get(k) or (('Amber' if k == 'sound' else 'Pink') + ', its own side’s colour' if s.own_trace else 'White, all of what you ' + ('hear' if k == 'sound' else 'see'))


# ================================================================ small parts

def die(x, y, n, r=8, c=STEEL, ink=INK):
    """A part group: a die with one to four pips. No colour: these stand beside signals, sides and states."""
    q = r * .46
    spots = {1: [(0, 0)], 2: [(-q, -q), (q, q)], 3: [(-q, -q), (0, 0), (q, q)], 4: [(-q, -q), (q, -q), (-q, q), (q, q)]}[n]
    return R(x - r, y - r, 2 * r, 2 * r, c, r * .35) + ''.join(C(x + a, y + b, r * .2, ink) for a, b in spots)


def fill(s, x, y, w, h, side, r=7):
    """The filled plate of something that plays. A thing that plays on both sides is filled with both."""
    a, b = s.lit('sound'), s.lit('pict')
    if side != 'both' or a == b:
        return R(x, y, w, h, s.lit('sound' if side == 'both' else side), r)
    m = x + w * .56
    return R(x, y, w, h, a, r) + P(f'M{m + 9},{y}H{x + w - r}Q{x + w},{y} {x + w},{y + r}V{y + h - r}Q{x + w},{y + h} {x + w - r},{y + h}H{m - 9}Z', fill=b)


def pad(s, x, y, w, h, name, state='', side='both', sub='', groups=(), selected=False, no=''):
    """A cue pad. Playing: filled. Waiting: a strip at the foot that fills up until it starts. Selected: a frame outside."""
    on = state == 'play'
    o = fill(s, x, y, w, h, side) if on else R(x, y, w, h, '#232529', 7)
    ink, ink2 = (INK, INK) if on else (TX, TX2)
    o += (play(x + 17, y + 21, ink, 6) if on else '') + T(x + (30 if on else 12), y + 25.5, name, 14, ink, 600) + (T(x + w - 10, y + 25, no, 11, ink2, f='m', a='end') if no and state != 'wait' else '')
    if state == 'wait':
        o += R(x + 4, y + h - 9, w - 8, 5, INSET, 2.5) + G(fill(s, x + 4, y + h - 9, (w - 8) * .62, 5, side, 2.5))
        t = sub or 'in 3 beats'
        cx = x + w - 21 - len(t) * 5.3
        if cx - 5 > x + 16 + len(name) * 8.2:   # a narrow pad has the strip and the words, not the clock
            o += C(cx, y + 20.5, 5, 'none', TX, 1.4) + P(f'M{cx},{y + 17.5}V{y + 20.5}H{cx + 2.5}', TX, 1.3)
        o += T(x + w - 10, y + 24.5, t, 11.5, TX, a='end')
    elif groups:
        for i, (g, k) in enumerate(groups):
            o += die(x + 18 + i * 32, y + h - 16, g, 6.5, INK if on else STEEL, '#D9D6D0' if on else INK) + T(x + 28 + i * 32, y + h - 12, k, 11, ink2, f='m')
    elif sub:
        o += T(x + 12, y + h - 13, sub, 11.5, ink2)
    return o + (select(s, x, y, w, h, 10, 5, .7) if selected else '')


def card(s, x, y, name, sock_name, kind, val, side, still=None, shows='level'):
    """The far end of what is selected: a small solid card on the shelf at the edge of the canvas."""
    c = s.plane[side]
    o = R(x - 4, y - 3, 176, 70, '#050506', 9, extra='opacity=".7"') + R(x, y, 168, 64, '#232529', 7, c, 1.4)
    if still:
        o += picture(x + 7, y + 8, 64, still)
    else:
        o += R(x + 7, y + 8, 64, 36, INSET, 2, LINE2) + P(f'M{x + 10},{y + 38}q8,-38 18,-14t18,2t22,-12', s.trace(shows), 1.6)
    o += T(x + 79, y + 21, name, 12.5, TX, 600) + sock(s, x + 85, y + 35, kind, 4.4) + T(x + 95, y + 39, sock_name, 11.5, TX)
    return o + sign(side, x + 15, y + 55, c, .8) + T(x + 26, y + 58.5, 'Sound side' if side == 'sound' else 'Picture side', 10.5, c, 600, 'c') + T(x + 160, y + 58.5, val, 11, TX2, f='m', a='end')


# ================================================================ fronts

def top2(s, w, tab, view=None):
    o = R(0, 0, w, 48, BAR) + L(0, 47.5, w, 47.5, LINE) + f'<svg x="12" y="8" width="88" height="32" viewBox="0 8 272 92" color="{TX}">{LOGO}</svg>'
    o += R(111, 10, 190, 28, SURF, 7, LINE2) + T(124, 28.5, 'Night Drive', 13, TX, 600) + ic('chev', 286, 24) + R(330, 9, 234, 30, INSET, 8, LINE)
    for i, t in enumerate(('Patch', 'Perform', 'Library')):
        o += (R(332 + i * 78, 11, 74, 26, RAISED, 6, LINE2) if t == tab else '') + T(369 + i * 78, 29, t, 13, TX if t == tab else TX2, 600, a='middle')
    if view:
        o += switch(s, 588, 9, view) + R(808, 9, 34, 30, INSET, 8, LINE) + R(817, 16, 16, 16, 'none', 2, TX2, 1.5) + L(817, 24, 833, 24, TX2, 1.5)
        o += R(954, 10, 210, 28, INSET, 7, LINE) + ic('search', 968, 24.5) + T(983, 28.5, 'Add', 12.5, TX2) + R(1140, 15, 18, 18, RAISED, 4) + T(1149, 28, 'A', 11, TX2, f='m', a='middle')
        o += ic('undo', 1200, 23, TX) + ic('redo', 1232, 23, TX3)
    return o + save_button(s, w - 69, 10)


def foot2(s, w, h):
    y = h - 24
    o = R(0, y, w, 24, BAR) + L(0, y + .5, w, y + .5, LINE) + T(12, y + 16, 'Out', 11, TX2)
    o += ''.join(R(42, y + 6 + q * 7, 76, 4.5, '#0F1012', 2) + R(42, y + 6 + q * 7, 50 - 3 * q, 4.5, s.lit('sound'), 2) for q in (0, 1))
    o += T(130, y + 16, 'Why no sound?', 11, TX2) + play(229, y + 12, s.lit('pict'), 4.5) + T(239, y + 16, 'Picture live', 11, TX, f='m') + warn_sign(340, y + 12, 6) + T(352, y + 16, 'Display 2 not found', 11, TX)
    o += T(w / 2 + 100, y + 16, f'{s.key}  {s.name}.  Proposal, not built', 12, TX2, a='middle')
    return o + T(w - 12, y + 16, '124.0 BPM   17 . 1 . 3', 11, TX, f='m', a='end', extra='xml:space="preserve"')


def corner():
    """Zoom, fit and cable view, at the corner of the canvas."""
    x, y = 1256, 90
    return R(x, y, 172, 28, '#17181B', 7, LINE2) + ic('cable', x + 18, y + 14) + ic('fit', x + 46, y + 14) + ic('minus', x + 78, y + 14) + T(x + 112, y + 18.5, '50 %', 11.5, TX2, f='m', a='middle') + ic('plus', x + 148, y + 14)


def far(i):
    m, n, t, c, d, j = WIRES[i]
    return ('from ' if d == 'down' else 'to ') + f'{n} {t}'


def strip_tags():
    """One strip on the rail for each rack row: every jack that crosses has its own tag there, side by side, as near its jack as they fit. Screen pixels."""
    out = {}
    for y in sorted({EY['sound'][i][1] for i in range(len(WIRES))}):
        ids = sorted((i for i in range(len(WIRES)) if EY['sound'][i][1] == y), key=lambda i: JS[WIRES[i][0], 'out' if WIRES[i][4] == 'up' else 'in', i][0])
        want = [JS[WIRES[i][0], 'out' if WIRES[i][4] == 'up' else 'in', i][0] * Z for i in ids]
        wid = [17 + 25 + tw(far(i), 11.5) + 8 + 17 + (92 if WIRES[i][4] == 'down' else 0) for i in ids]
        off = [sum(wid[:k]) for k in range(len(ids))]   # packed: equal shifts inside a block, blocks merge when they touch
        blocks = []
        for k in range(len(ids)):
            blocks.append([[k], want[k] - off[k]])
            while len(blocks) > 1 and blocks[-2][1] > blocks[-1][1]:
                b = blocks.pop()
                a = blocks[-1]
                a[1] = (a[1] * len(a[0]) + b[1] * len(b[0])) / (len(a[0]) + len(b[0]))
                a[0] += b[0]
        for ks, sh in blocks:
            sh = min(sh, W - 6 - off[ks[-1]] - wid[ks[-1]] + 17)
            for k in ks:
                out[ids[k]] = (max(16, sh + off[k]) / Z, y)
    return out


STRIP = strip_tags()


def front2(s, side):
    o = ''
    if side == 'sound':
        for y in sorted({r[1] for r in RS.values()}):
            o += ''.join(R(0, ry, VX, 12, RAIL) + L(0, ry, VX, ry, '#4B4D52', 1.6) for ry in (y - 13, y + PH + 1))
    o += ''.join(R(RS[n][0] + RS[n][2] / 2 - 7, 110, 14, VY - 110, '#3B3F46') for n in PILLARS)
    if side == 'sound':
        o += ''.join(pillar(s, n, r, side) if n in PILLARS else module(s, n, r) for n, r in RS.items()) + select(s, *RS['LFO 1'], r=6, m=5)
        cs = ''
        for a, b, c in CABLES:
            (x1, y1, *_), (x2, y2, *_) = JS[a, 'out', b], JS[b, 'in', a]
            my, dx = max(y1, y2) + 46, x2 - x1
            cs += wire(s, c, f'M{x1:.0f},{y1:.0f}C{x1 + dx * .12:.0f},{my:.0f} {x2 - dx * .12:.0f},{my:.0f} {x2:.0f},{y2:.0f}')

        def lead(i):
            j, e = JS[WIRES[i][0], 'out' if WIRES[i][4] == 'up' else 'in', i], STRIP[i]
            return f'M{j[0]:.0f},{j[1]:.0f}C{j[0]:.0f},{(j[1] + e[1]) / 2 + 14:.0f} {e[0]:.0f},{(j[1] + e[1]) / 2 - 4:.0f} {e[0]:.0f},{e[1]}'
        cs += ''.join(wire(s, w[3], lead(i), late=w[4] == 'down') for i, w in enumerate(WIRES) if i != PICK)
        o += G(cs, COL_OP) + wire(s, 'level', lead(PICK), sel=True)
        o += ''.join(jack(s, x, y, c) + t2(x, y - 24, lab, 21, TX, 'middle') for x, y, c, lab in sorted(set(JS.values()))) + beam(s, side)
        for i, w in enumerate(WIRES):
            o += G(crossing(s, 0, 0, w[3], 'pict', far(i), 64 if w[4] == 'down' else None, i == PICK), tr=f'translate({STRIP[i][0]:.0f},{STRIP[i][1]:.0f}) scale({1 / Z:.3f})')
    else:
        o += ''.join(wire(s, PS[a, x, 'out'][2], link_path(PS[a, x, 'out'], PS[b, y, 'in']), rack=False) for a, x, b, y in LINKS)
        o += ''.join(node(s, n, r) if n in NODES else pillar(s, n, r, side) for n, r in RP.items()) + select(s, *RP['Feedback'], r=18)
        used = {(a, x, 'out') for a, x, _, _ in LINKS} | {(b, x, 'in') for _, _, b, x in LINKS} | {(w[1], w[2], 'in' if w[4] == 'up' else 'out') for w in WIRES}
        o += ''.join(sock(s, x, y, c, on=key in used) for key, (x, y, c) in PS.items()) + ''.join(C(*EY['pict'][i], 18, 'none', STEEL, 5) for i in range(len(WIRES)))
        x, y = EY['pict'][1]   # Seq A is on its step now, so Ring is being hit
        o += R(x + 198, y - 62, 38, 38, s.lit('pict'), 8) + play(x + 217, y - 43, INK, 11) + beam(s, side)
    b = R(0, 48, W, H, s.ground[side]) + (R(0, 48, W, H, 'url(#dots)') if side == 'pict' else '') + G(o, tr=f'translate(0,{48 - 48 * Z:.2f}) scale({Z})') + corner()
    if side == 'sound':
        b += card(s, 1034, 806, 'Feedback', 'Zoom', 'level', '1.08', 'pict', 'out')
    else:
        b += card(s, 899, 806, 'LFO 1', 'Out', 'level', '0.3 Hz', 'sound') + card(s, 632, 806, 'SVF B', 'Cut', 'level', '64 ms late', 'sound', shows='sound')
    return b + top2(s, W, 'Patch', 'sound' if side == 'sound' else 'pict') + foot2(s, W, H)


# ================================================================ Perform

def steel(x, y, w, h, n, right=''):
    o = R(x, y, w, h, '#15171A', 5, STEEL, 3.4) + R(x - 1.5, y - 1.5, w + 3, 31, 'url(#cap)', 5) + pillar_glyph(x + 18, y + 14, s=.95) + T(x + 34, y + 19.5, n, 14.5, INK, 700, 'c', ls=.4)
    return o + (T(x + w - 10, y + 19, right, 12, INK, 500, a='end') if right else '')


def toggle(x, y, on):
    return R(x, y, 40, 22, '#D9D6D0' if on else INSET, 11, None if on else '#6B7079', 1.4) + C(x + (29 if on else 11), y + 11, 7.5, INK if on else '#8E949D')


GROUPS = [(1, 'Drums', 'sound', ['Half time', 'Full', 'Fill'], 1, None), (2, 'Bass', 'sound', ['Hold', 'Walk', 'Acid'], 0, 2),
          (3, 'Lead', 'sound', ['Off', 'Arp', 'Solo'], 1, None), (4, 'Looks', 'pict', ['Rings', 'Smoke', 'Mirror'], 0, None)]


def perform(s):
    w, h = 1280, 800
    o = R(0, 0, w, h, '#0E0F11') + top2(s, w, 'Perform')
    o += R(590, 9, 130, 30, INSET, 8, LINE) + R(594, 13, 30, 22, s.lit('both') if s.lights is None else '#EEF0F2', 5) + play(609, 24, INK, 6) + T(636, 28.5, '17 . 1 . 3', 12.5, TX, f='m')
    # pillars: the big controls
    for i, (n, name, v, a, b) in enumerate((('MACROS A', 'Bloom', .62, 'SVF A CV', 'Field Scale'), ('MACROS B', 'Space', .35, 'Reverb CV', 'Tint Mix'))):
        x = 12 + i * 176
        o += steel(x, 60, 166, 330, n) + T(x + 83, 128, name, 17, TX, 600, a='middle') + knob2(s, x + 83, 208, 56, v, 'both') + T(x + 83, 292, f'{round(v * 100)} %', 15, TX, f='m', a='middle')
        for j, (sd, t) in enumerate((('sound', a), ('pict', b))):
            o += sign(sd, x + 22, 330 + j * 28, s.plane[sd], 1.1) + T(x + 38, 334.5 + j * 28, 'to ' + t, 12.5, TX)
    o += steel(364, 60, 400, 330, 'SHAPE A', 'heard and seen') + R(376, 102, 288, 276, INSET, 5, LINE2) + T(388, 122, 'Drag the line', 12.5, TX, 600) + loop(s, 520, 248, 92, 4)
    o += ''.join(knob2(s, 714, 151 + q * 90, 22, v, 'both', m, t, vv) for q, (t, v, vv, m) in enumerate((('Push', .44, '0.44', 1), ('Size', .5, '0.50', 0), ('Hue', .18, '32°', 0))))
    o += steel(776, 60, 492, 330, 'OUTPUT', 'Picture in this window') + picture(788, 102, 432)
    o += ''.join(R(1230 + q * 15, 102, 11, 243, INSET, 2) + R(1230 + q * 15, 102 + 60 + q * 14, 11, 183 - q * 14, s.lit('sound'), 2) for q in range(2))
    o += T(790, 372, 'Fade', 13, TX, 600) + R(830, 365, 150, 6, '#4A4C51', 3) + R(830, 365, 142, 6, s.value('both'), 3) + C(972, 368, 8, '#F4F2EE') + T(990, 372, '95 %', 12, TX2, f='m')
    for x, t, k in ((1046, 'Freeze', 'F9'), (1146, 'Black out', 'F10')):
        o += R(x, 354, 94 if x < 1100 else 110, 27, RAISED, 6, LINE2) + T(x + 10, 372, t, 12.5, TX, 600) + T(x + (86 if x < 1100 else 102), 372, k, 11, TX2, f='m', a='end')
    # cues
    o += R(12, 402, 752, 366, '#141518', 8, LINE) + T(26, 424, 'CUES', 12.5, TX2, 600, 'c', ls=.8) + T(752, 424, 'start on the next bar', 12, TX2, a='end')
    y = 434
    o += T(28, y + 34, 'Sections', 14, TX, 600)
    secs = [('Intro', '', ((1, 1), (2, 1), (4, 1))), ('Verse', 'play', ((1, 2), (2, 1), (3, 2), (4, 1))), ('Drop', 'wait', ()), ('Outro', '', ((1, 1), (2, 3), (3, 1)))]
    for i, (t, st, g) in enumerate(secs):
        o += pad(s, 124 + i * 158, y, 150, 62, t, st, 'both', '', g, no=str(i + 1))
    for r, (n, t, sd, cues, on, wait) in enumerate(GROUPS):
        yy = y + 74 + r * 64
        o += L(26, yy - 6, 752, yy - 6, LINE) + die(38, yy + 26, n, 9) + T(56, yy + 31, t, 14, TX, 600)
        for i, c in enumerate(cues):
            st = 'play' if i == on else 'wait' if i == wait else ''
            o += pad(s, 124 + i * 158, yy, 150, 52, c, st, sd, 'in 1 beat' if st == 'wait' else '', selected=(n, i) == (1, 2), no=str(i + 1))
        o += R(124 + 3 * 158, yy, 150, 52, 'none', 7, '#3B3F46', 1.2) + T(124 + 3 * 158 + 75, yy + 30, 'Free', 12, TX3, a='middle')
    # the sequencer and the crossing wires
    o += R(776, 402, 492, 140, '#141518', 8, LINE) + T(790, 424, 'SEQ A', 12.5, TX2, 600, 'c', ls=.8) + crossing(s, 1120, 420, 'hit', 'pict', 'to Ring Spawn')
    for i in range(8):
        x, on, hh = 790 + i * 59, i == 2, 22 + 9 * ((i * 3) % 6)
        o += R(x, 442, 51, 88, s.lit('sound') if on else INSET, 5) + R(x + 6, 524 - hh, 39, hh, INK if on else s.sig['hit'], 3) + T(x + 9, 457, i + 1, 11, INK if on else TX2, 600 if on else 400, 'm') + (play(x + 41, 453, INK, 5.5) if on else '')
    o += R(776, 552, 492, 216, '#141518', 8, LINE) + T(790, 574, 'CROSSING WIRES', 12.5, TX2, 600, 'c', ls=.8)
    for i, (k, a, b, up, on) in enumerate((('level', 'LFO 1 Out', 'Feedback Zoom', 1, 1), ('hit', 'Seq A Step', 'Ring Spawn', 1, 1), ('level', 'Feedback Light', 'SVF B Cut', 0, 0))):
        yy = 586 + i * 60
        o += R(788, yy, 468, 52, '#1E2024', 7) + eyelet(s, 812, yy + 26, k) + sign('sound' if up else 'pict', 844, yy + 17, s.plane['sound' if up else 'pict']) + T(860, yy + 21.5, 'from ' + a, 13, TX, 600)
        o += sign('pict' if up else 'sound', 844, yy + 36, s.plane['pict' if up else 'sound']) + T(860, yy + 40.5, 'to ' + b, 13, TX) + ('' if up else delay(s, 1082, yy + 26)) + T(1192, yy + 30.5, 'On' if on else 'Off', 12, TX if on else TX2, a='end') + toggle(1202, yy + 15, on)
    return o + foot2(s, w, h)


# ================================================================ roles

def states(s, x, y):
    """The same pad and the same module in every state."""
    o = ''
    for i, (t, st, sel) in enumerate((('At rest', '', 0), ('Selected', '', 1), ('Playing', 'play', 0), ('Playing and selected', 'play', 1), ('Waiting', 'wait', 0))):
        o += T(x + i * 158, y, t, 12, TX2) + pad(s, x + i * 158, y + 14, 138, 54, 'Verse', st, 'both', selected=bool(sel))
        o += pad(s, x + i * 158, y + 94, 138, 38, 'Walk', '' if st == 'wait' else st, 'sound', selected=bool(sel)) if st != 'wait' else ''
    return o


def cue_editor(s, x, y):
    o = ''
    for r, (n, t, sd, cues, on, wait) in enumerate(GROUPS):
        yy = y + r * 34
        o += die(x + 9, yy + 13, n, 9) + T(x + 26, yy + 18, t, 13, TX, 600)
        for i, c in enumerate(cues):
            xx = x + 84 + i * 104
            o += (fill(s, xx, yy, 96, 26, sd, 5) if i == on else R(xx, yy, 96, 26, '#232529', 5)) + (play(xx + 11, yy + 13, INK, 4.5) if i == on else '') + T(xx + (20 if i == on else 9), yy + 17.5, c, 12, INK if i == on else TX, 600)
            o += R(xx + 3, yy + 21, 90, 3, INSET, 1.5) + R(xx + 3, yy + 21, 56, 3, s.lit(sd), 1.5) if i == wait else ''
    return o


def cards2(s):
    out = []
    for name, d, col, also in cards(s):
        if name in KNAME.values():
            k = next(q for q, v in KNAME.items() if v == name)
            also = why(s, k)
        if name.startswith('Live now'):
            name, also = 'Playing now', 'filled plate, play mark, no outline'
            d = ''
            for i in range(4):
                xx, on = 60 + i * 50, i == 2
                c = s.lit('sound') if on else s.sig['hit']
                d += live_col(s, xx - 18, 6, 36, 104) if on else ''
                d += T(xx, 40, i + 1, 11.5, FULL if on else TX2, 600 if on else 400, 'm', 'middle') + R(xx - 11, 49, 22, 10, c, 4) + R(xx - 2.5, 66 + 7 * (i % 3), 5, 38 - 7 * (i % 3), c, 2)
            col = s.lit('sound') + (f' and {s.lit("pict")}' if s.lights else '')
        if name == 'Main action' and s.save == 'outline':
            col, also = FULL, 'fixed place, bright outline'
        if name == 'Knob value':
            col, also = (IVORY, also) if not s.own_value else (col, also)
        if name.startswith('Far end'):
            name, d, col, also = 'Far end of the selection', G(card(s, 53, 26, 'Feedback', 'Zoom', 'level', '1.08', 'pict', 'out')), s.plane['pict'], 'solid card on the shelf, side sign'
        if name.startswith('Wire back'):
            t = crossing(s, 40, 70, 'level', 'pict', 'from Feedback Light') + delay(s, 57, 98)
            d = T(62, 28, 'SVF B Cut', 12, TX, 500) + wire(s, 'level', 'M40,70V24', .82, late=True) + jack(s, 40, 24, 'level', 8) + t
            also = 'broken line, clock, “late”'
        if name.startswith('Wire to'):
            d = jack(s, 40, 24, 'level', 8) + T(62, 28, 'ADSR 1 Out', 12, TX, 500) + wire(s, 'level', 'M40,24V84', .82) + jack(s, 40, 24, 'level', 8) + crossing(s, 40, 84, 'level', 'pict', 'to Warp Amount')
        if name.startswith('Driven'):
            d = R(26, 8, 222, 100, CARD, 7, '#4A4D55') + T(36, 26, 'Ring', 12.5, TX, 600)
            for i, (t, k, v, drv) in enumerate((('Spawn', 'hit', '', 'SEQ A'), ('Size', 'level', '0.55', None))):
                d += G(row(s, 0, 0, 392, t, k, v, drv, cross=True), tr=f'translate(42,{52 + i * 30}) scale(.51)') + sock(s, 26, 52 + i * 30, k, 5.4, on=not i) + (C(26, 52, 10, 'none', STEEL, 2.6) if not i else '')
        out.append((name, d, col, also))
    return out


def crossing_pal(s):
    """Every colour that means something, once. Steel is left out: it is always a frame or a ring."""
    p = {'Level': s.sig['level'], 'Hit': s.sig['hit'], 'Note': s.sig['note'], 'Sound side': s.plane['sound'], 'Picture side': s.plane['pict'], 'Selected': s.sel, 'Playing': s.live, 'Trouble': TROUBLE}
    if s.sig['sound'] not in p.values():
        p['Sound and picture wires'] = s.sig['sound']
    if s.lights:
        del p['Playing']   # it is the side's colour
    return p


def roles2(s):
    w, h = 1440, 1362
    o = R(0, 0, w, h, '#0C0D0E') + T(20, 34, f'{s.key}  {s.name}', 21, TX, 600) + T(20, 58, s.principle, 14, TX) + T(w - 20, 34, 'Proposal, not built', 13, TX2, a='end') + T(w - 20, 58, 'Under each piece: its colour, then what else says it', 12.5, TX2, a='end')
    cs = cards2(s)
    for i, (name, d, col, also) in enumerate(cs):
        x, y = 20 + (i % 5) * (CWD + 7.5), 76 + (i // 5) * (CHT + 8)
        o += R(x, y, CWD, CHT, '#141518', 8, LINE) + T(x + 14, y + 22, name, 13.5, TX, 600) + G(d, tr=f'translate({x},{y + 30})') + L(x + 12, y + 151, x + CWD - 12, y + 151, LINE)
        o += R(x + 14, y + 158, 11, 11, col[:7], 2.5, '#5A5D63', .8) + T(x + 31, y + 168, col, 11.5, TX2, f='m') + T(x + 14, y + 185, also[0].upper() + also[1:], 12, TX)
    y = 76 + 4 * (CHT + 8)
    o += R(20, y, 836, 200, '#141518', 8, LINE) + T(34, y + 22, 'One thing in every state', 13.5, TX, 600) + T(842, y + 22, 'Filled is playing. Framed is selected. Never the other way round.', 12, TX2, a='end') + states(s, 44, y + 48)
    o += R(863.5, y, 556.5, 200, '#141518', 8, LINE) + T(877.5, y + 22, 'Part groups in the cue editor', 13.5, TX, 600) + T(1406, y + 22, 'A die with 1 to 4 pips, no colour', 12, TX2, a='end') + cue_editor(s, 884, y + 44)
    o += T(1306, y + 62, 'In a section:', 11.5, TX2) + ''.join(die(1314 + (g - 1) % 2 * 44, y + 84 + (g - 1) // 2 * 26, g, 7) + T(1326 + (g - 1) % 2 * 44, y + 88 + (g - 1) // 2 * 26, k, 11.5, TX, f='m') for g, k in ((1, 2), (2, 1), (3, 2), (4, 1)))
    y += 212
    o += T(20, y + 14, 'Colour vision', 14, TX, 600) + T(120, y + 14, 'Simulated with the Machado 2009 model. Distance is CIEDE2000: under about 10, two thin lines are hard to tell apart by colour.', 12.5, TX2)
    save(f'{s.key}-roles', w, h, o + vision(s, 20, y + 26, w - 40), f'kabl colour study {s.key}: roles')


def vision(s, x, y, w):
    o, cw = '', (w - 20) / 3
    for i, (k, t) in enumerate((('normal', 'As drawn'), ('deuteranopia', 'Deuteranopia (no green cones), simulated'), ('protanopia', 'Protanopia (no red cones), simulated'))):
        g = R(0, 0, cw, 196, '#111213', 8)
        for j, q in enumerate(KINDS):
            cx = 24 + j * (cw - 48) / 5
            g += strand(s, q, cx + 14, 50, (cw - 48) / 5 - 34, 30, 6) + T(cx + (cw - 48) / 10 - 3, 26, q.replace('pict', 'picture').title(), 12, TX, 500, a='middle')
        g += pad(s, 20, 96, 122, 44, 'Playing', 'play', 'both') + pad(s, 162, 96, 122, 44, 'Selected', '', 'both', selected=True) + switch(s, 0, 0, 'sound').join(('<g transform="translate(304,102) scale(.66)">', '</g>'))
        d, a, b = closest(crossing_pal(s), k)
        o += f'<g transform="translate({x + i * (cw + 10)},{y})">' + (f'<g filter="url(#cvd_{k})">{g}</g>' if i else g) + R(0, 0, cw, 196, 'none', 8, LINE2)
        o += L(12, 152, cw - 12, 152, LINE) + T(14, 169, t, 12.5, TX, 600) + T(14, 186, f'Closest two of all its colours: {a} and {b}, distance {d:.0f}', 12, TX2) + '</g>'
    return o


# ================================================================ side by side, and the light theme

def compare2():
    w, h, cw = 1920, 1606, 620
    o = R(0, 0, w, h, '#0C0D0E') + T(20, 34, 'C2 in three ways: what plays, and what is selected', 21, TX, 600) + T(w - 20, 34, 'Sound side, picture side, Perform. Same patch and places in all of them. Proposal, not built', 13, TX2, a='end')
    for i, s in enumerate(ROUND2):
        x = 20 + i * (cw + 10)
        a, b = s.principle.split('; ', 1)
        o += T(x, 72, f'{s.key}  {s.name}', 18, TX, 600) + T(x, 95, a + ';', 14, TX) + T(x, 114, b, 14, TX)
        for j, (body, ww, hh) in enumerate(((front2(s, 'sound'), W, H), (front2(s, 'pict'), W, H), (perform(s), 1280, 800))):
            y = 128 + j * 397.5
            o += f'<svg x="{x}" y="{y:.1f}" width="{cw}" height="387.5" viewBox="0 0 {ww} {hh}">{body}</svg>' + R(x, y, cw, 387.5, 'none', 0, LINE2)
        y = 128 + 3 * 397.5 + 4
        o += R(x, y, cw, h - y - 16, '#141518', 8, LINE)
        for j, q in enumerate(KINDS):
            cx = x + 34 + j * 120
            o += T(cx + 36, y + 22, q.replace('pict', 'picture').title(), 12, TX, 500, a='middle') + strand(s, q, cx, y + 44, 72, 22)
        c = {c[0]: c[1] for c in cards2(s)}
        o += G(c['Modulated by one source'], tr=f'translate({x - 40},{y + 82}) scale(.9)') + G(c['Playing now'], tr=f'translate({x + 104},{y + 82}) scale(.9)')
        o += pad(s, x + 336, y + 88, 122, 44, 'Verse', 'play') + pad(s, x + 478, y + 88, 122, 44, 'Outro', '', selected=True) + pad(s, x + 336, y + 150, 122, 44, 'Drop', 'wait') + pad(s, x + 478, y + 150, 122, 44, 'Full', 'play', 'sound', selected=True)
        o += switch(s, x + 14, y + 206, 'sound') + crossing(s, x + 256, y + 221, 'level', 'pict', 'to Warp Amount') + delay(s, x + 408, y + 221) + save_button(s, x + cw - 80, y + 206, 64, 30)
    save('c2-compare', w, h, o, 'kabl colour study: C2 in three ways')


def light(name):
    """Writes `name`-light: the same drawing with every colour taken from the paper table."""
    def turn(c):
        c = c.upper()
        if c in PAPER:
            return PAPER[c]
        top, op, back = MIXED[c]   # a KeyError here is a colour without a light partner
        return over(turn(top), op, turn(back))
    t = open(f'../{name}.html').read()
    todo = {c: turn(c) for c in set(re.findall('#[0-9A-Fa-f]{6}(?![0-9A-Za-z])', t))}
    open(f'../{name}-light.html', 'w').write(re.sub('#[0-9A-Fa-f]{6}(?![0-9A-Za-z])', lambda m: todo[m[0]], t).replace(f'opacity="{COL_OP}"', f'opacity="{PAPER_OP}"').replace('side</title>', 'side, light theme</title>'))


if __name__ == '__main__':
    for s in ROUND2:
        for side in ('sound', 'pict'):
            save(f'{s.key}-{side.replace("pict", "picture")}', W, H, front2(s, side), f'kabl colour study {s.key}: {side.replace("pict", "picture")} side')
        save(f'{s.key}-perform', 1280, 800, perform(s), f'kabl colour study {s.key}: Perform')
        roles2(s)
    compare2()
    light('C2c-sound')
