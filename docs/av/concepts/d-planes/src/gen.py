"""Writes the static mockups of concept D. Run in this folder: python3 gen.py
The JPEG stills it embeds are git-ignored: make them here first with `python3 <path to d-planes/src>/picture.py`."""
import kit
from kit import *

W, H = 1440, 900
STEEL, STEEL_D = '#B4BAC3', '#7D838C'
Y1, Y2, PH = 70, 476, 362          # the two rack rows; pillars stand in the same rows on both planes
GAP, LOW = 454, 857                # y of the rail strips where holes sit
MAC, SHP, OUT = (16, Y1, 150), (436, Y1, 270), (1156, Y2, 270)   # pillars: the same numbers feed every view


# ================================================================ small parts

def cursor(x, y):
    return f'<path transform="translate({x},{y})" d="M0,0V19L5,14.5L8.2,21.5L11.5,20L8.4,13.2H15Z" fill="#fff" stroke="#000" stroke-width="1.3"/>'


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


def jack(x, y, c, label, used=False):
    o = T(x, y - 19, label, 11, TX, 500, a='middle') + C(x, y, 11.5, '#1E2023', '#45484E')
    return o + (C(x, y, 7.5, c, '#0B0C0D', 1.5) + C(x, y, 3, '#000', extra='opacity=".35"') if used else C(x, y, 6.5, '#060607', c, 2))


def rc(x1, y1, x2, y2, c, sag=60, d=None, op=1):
    my, dx = max(y1, y2) + sag, x2 - x1
    d = d or f'M{x1},{y1}C{x1 + dx * .12},{my} {x2 - dx * .12},{my} {x2},{y2}'
    return G(P(d, '#000', 8, extra='opacity=".45"') + P(d, c, 5) + P(d, '#fff', 1.3, extra='opacity=".28"'), op)


def beads(d, c=LEVEL, op=1):
    """A wire from picture to sound: one bead per video frame instead of a solid line."""
    return G(P(d, '#08090A', 8) + P(d, c, 1.4, extra='opacity=".6"') + P(d, c, 5, extra='stroke-linecap="butt" stroke-dasharray="7 5"'), op)


def seg(x, y, opts, on, w=34):
    o = R(x, y, w * len(opts), 19, INSET, 4)
    for i, t in enumerate(opts):
        if i == on:
            o += R(x + i * w, y, w, 19, ACC, 4)
        o += T(x + i * w + w / 2, y + 13.5, t, 11, INK if i == on else TX2, 600 if i == on else 400, 'm', a='middle')
    return o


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


def scope(x, y, w, h, cycles=2, dot=True, lw=1.7):
    """The same line, unrolled: its distance from rest, read round and round."""
    o = R(x, y, w, h, '#0B0C0D', 3, LINE2) + L(x + 1, y + h / 2, x + w - 1, y + h / 2, LINE2)
    pts = [(x + 2 + (w - 4) * i / 240, y + h / 2 - disp(i * math.tau * cycles / 240) * h * 1.55) for i in range(241)]
    o += P('M' + 'L'.join(f'{a:.1f},{b:.1f}' for a, b in pts), ACC, lw, extra='stroke-linejoin="round"')
    if dot:
        i = DOT / math.tau * 240 / cycles
        px, py = x + 2 + (w - 4) * i / 240, y + h / 2 - disp(DOT) * h * 1.55
        o += L(px, y + 1, px, y + h - 1, ACC, 1, 'opacity=".5"') + C(px, py, max(3, h * .06), ACC, '#0B0C0D', 1.4)
    return o


# ================================================================ pillars

def pillar(x, y, w, name, kind, h=PH, sel=False):
    """Body shared by both faces: steel frame, steel cap."""
    o = R(x - 1, y - 1, w + 2, h + 2, '#000', 5) + R(x, y, w, h, '#15171A', 4, STEEL, 3.4)
    o += R(x, y, w, 29, 'url(#cap)', 4) + R(x, y + 24, w, 5, '#A2A8B1') + L(x, y + 29.5, x + w, y + 29.5, '#0B0C0D', 1.4)
    o += pillar_glyph(x + 17, y + 14.5) + T(x + 32, y + 19.5, name, 14, '#17181B', 700, 'm', ls=.8, title=True)
    if kind:
        o += T(x + w - 10, y + 19, kind, 11, '#3A3E45', 500, 'm', a='end')
    if sel:
        o += R(x - 5, y - 5, w + 10, h + 10, 'none', 7, ACC, 2.4)
    return o


def band(x, y, w, side, other):
    """Which face this is, and what the other face is plugged into."""
    snd = side == 'sound'
    c = SOUND if snd else PICT
    o = R(x + 1.7, y, w - 3.4, 21, '#2A1E11' if snd else '#2A1822') + T(x + 11, y + 14.5, 'SOUND SIDE' if snd else 'PICTURE SIDE', 11, c, 600, 'c', ls=.8)
    if other:
        tx = x + w - 10
        o += (pict_glyph if snd else sine_glyph)(tx - tw(other, 11) * .97 - 12, y + 10.5) + T(tx, y + 14.5, other, 11, TX2, a='end')
    return o


def core_macros(x, y):
    o = T(x + 75, y + 47, 'Bloom', 12.5, TX, 600, a='middle') + knob(x + 75, y + 84, 27, .62) + T(x + 75, y + 129, '62 %', 12, TX2, f='m', a='middle')
    for i, n in enumerate(('M2', 'M3', 'M4')):
        o += knob(x + 31 + i * 44, y + 168, 11, 0, n, ls=11, dim=True)
    return o


def core_shape(x, y):
    o = R(x + 12, y + 40, 138, 138, '#0B0C0D', 4, LINE2) + shape_line(x + 81, y + 109, 46)
    for i, (n, v, t) in enumerate((('Tension', .62, '0.62'), ('Damping', .24, '0.24'), ('Force', .55, '0.55'), ('Corners', .4, '5'))):
        o += knob(x + 180 + (i % 2) * 56, y + 72 + (i // 2) * 69, 15, v, n, t, ls=11, vs=11)
    return o


def core_output(x, y):
    o = picture(x + 10, y + 38, 230)
    for i, v in enumerate((.74, .69)):
        o += R(x + 247 + i * 8, y + 38, 5.5, 129, INSET, 1) + ''.join(R(x + 247 + i * 8, y + 38 + 129 - 5.4 * (k + 1), 5.5, 4, GOOD if k < 17 else ACC, .5) for k in range(int(24 * v)))
    o += T(x + 12, y + 189, 'Fade', 12, TX, 600) + R(x + 50, y + 182, 150, 6, INSET, 3, LINE) + R(x + 50, y + 182, 150, 6, ACC, 3) + C(x + 200, y + 185, 7.5, TX) + T(x + 260, y + 189, '100 %', 11, TX2, f='m', a='end')
    return o


def moves(x, y):
    o = T(x + 11, y, 'Bloom moves', 11, TX2)
    for i, (g, t) in enumerate(((sine_glyph, 'Filter Cutoff'), (pict_glyph, 'Field Scale'))):
        o += g(x + 18, y + 17 + i * 20) + T(x + 31, y + 21 + i * 20, t, 11.5, TX, 500)
    return o


S = {}  # socket and jack positions, filled while drawing


def p_macros(side, sel=False):
    x, y, w = MAC
    o = pillar(x, y, w, 'MACROS', '', sel=sel) + core_macros(x, y)
    o += band(x, y + 192, w, side, None)
    if side == 'sound':
        o += moves(x, y + 232) + L(x + 8, y + 289, x + w - 8, y + 289)
        for i, n in enumerate(('Bloom', 'M2', 'M3', 'M4')):
            S['mac.' + n] = (x + 24 + i * 34, y + 328)
            o += jack(*S['mac.' + n], LEVEL, n, i == 0)
        return o
    for i, n in enumerate(('Bloom', 'M2', 'M3', 'M4')):
        sy = y + 232 + i * 27
        S['macp.' + n] = (x + w, sy)
        o += T(x + w - 17, sy + 4, n, 12, TX if i == 0 else TX2, 600 if i == 0 else 400, a='end') + sock(x + w, sy, 'level', 5.5, i == 0)
    return o + G(moves(x, y + 232), 0) + sine_glyph(x + 18, y + 338) + T(x + 31, y + 342, 'Filter Cutoff', 11.5, TX2)


def bar(x, y, w, label, v, txt, kind='level', driven=None, halo=False, used=None):
    c = {'level': LEVEL, 'hit': HIT}[kind]
    o = R(x + 13, y - 11, w - 13, 22, INSET, 4, c if (driven or halo) else LINE, 1.6 if halo else 1)
    if kind == 'level':
        if driven:
            o += R(x + 14 + driven[0] * (w - 15), y - 10, (driven[1] - driven[0]) * (w - 15), 20, c, 3, extra='opacity=".30"') + R(x + 13 + v * (w - 15), y - 10, 2.5, 20, c)
        else:
            o += R(x + 14, y - 10, v * (w - 15), 20, '#30333A', 3)
    o += T(x + 21, y + 4, label, 12, TX, 500) + T(x + w - 7, y + 4, txt, 11, TX if driven else TX2, f='m', a='end')
    return o + sock(x, y, kind, 5, bool(driven) if used is None else used, halo)


def p_shape(side, sel=False, halo=False):
    x, y, w = SHP
    o = pillar(x, y, w, 'SHAPE', 'shape', sel=sel) + core_shape(x, y)
    if side == 'sound':
        o += band(x, y + 192, w, side, 'to Composite')
        o += scope(x + 12, y + 221, 138, 56) + knob(x + 180, y + 249, 14, .5, 'Tune', '+0 st', ls=11, vs=10.5) + knob(x + 236, y + 249, 14, .7, 'Level', '-3 dB', ls=11, vs=10.5)
        o += L(x + 8, y + 289, x + w - 8, y + 289) + L(x + 190, y + 296, x + 190, y + 350, LINE2)
        for n, dx, c, u in (('Pitch', 30, NOTE, 1), ('Pluck', 82, HIT, 1), ('Push', 134, LEVEL, 0), ('Out', 228, SOUND, 1)):
            S['shp.' + n] = (x + dx, y + 328)
            o += jack(*S['shp.' + n], c, n, u)
        return o
    o += band(x, y + 192, w, side, 'to Mixer')
    rows = (('Push', .44, '0.44', (.1, .7)), ('Push at', .94, '340°', None), ('Size', .5, '0.50', None), ('Width', .2, '0.05', None), ('Hue', .1, '32°', None))
    for i, (n, v, t, dr) in enumerate(rows):
        S['shpp.' + n] = (x, y + 231 + i * 27)
        o += bar(x, y + 231 + i * 27, 146, n, v, t, driven=dr, halo=halo and not dr)
    o += picture(x + 156, y + 221, 104, 'shape') + T(x + w - 18, y + 308, 'Picture', 12, TX, 500, a='end') + sock(x + w, y + 304, 'pict', 5.5)
    S['shpp.Picture'] = (x + w, y + 304)
    return o + late(x + w - 10, y + 340, 64, 'end') + T(x + 197 - 9, y + 344, 'Push', 11, TX2, a='end')


def p_output(side, sel=False, note=None):
    x, y, w = OUT
    o = pillar(x, y, w, 'OUTPUT', 'out', sel=sel) + core_output(x, y)
    if note:
        o += R(x + 16, y + 44, tw(note, 11.5) + 18, 22, '#08090A', 5, LEVEL) + T(x + 25, y + 59, note, 11.5, TX, 600)
    o += band(x, y + 204, w, side, 'from Feedback' if side == 'sound' else 'from VCA')

    def btn(bx, by, bw, t, icon=None):
        return R(bx, by, bw, 26, RAISED, 6, LINE2) + (ic(icon, bx + 16, by + 13, TX) if icon else '') + T(bx + (30 if icon else bw / 2), by + 17.5, t, 12, TX, 500, a='start' if icon else 'middle')
    if side == 'sound':
        o += knob(x + 60, y + 278, 19, .7, 'Level', '-3.0 dB', ls=11.5, vs=11) + btn(x + 28, y + 322, 64, 'Mute')
        S['out.In'] = (x + 200, y + 318)
        return o + L(x + 130, y + 236, x + 130, y + 352, LINE2) + jack(*S['out.In'], SOUND, 'In', True)
    S['outp.In'] = (x, y + 250)
    o += T(x + 17, y + 254, 'Picture', 12, TX, 500) + sock(x, y + 250, 'pict', 5.5)
    o += bar(x, y + 280, 122, 'Dim', 0, '0.00', used=False)
    return o + btn(x + 136, y + 236, 124, 'Display 2', 'screen') + btn(x + 136, y + 268, 124, 'Full screen', 'full') + btn(x + 13, y + 322, 118, 'Freeze') + btn(x + 141, y + 322, 119, 'Black out')


# ================================================================ sound plane

def screwed(x, y, w, h=PH):
    return R(x, y, w, h, PANEL, 2, '#45484E') + screws(x, y, w, h)


def name(x, y, t, kind, c):
    return T(x + 13, y + 27, t, 14, c, 600, 'm', ls=.8, title=True) + T(x + 13, y + 45, kind, 11.5, TX2, f='m')


MODS = [(166, Y1, 240), (16, Y2, 450), (466, Y2, 210), (676, Y2, 120), (796, Y2, 210), (1006, Y2, 150)]


def rails(w=W, rows=2, x0=0):
    o = ''
    for i in range(rows):
        y = Y1 + i * 406
        for ry in (y - 13, y + PH + 1):
            o += R(x0, ry, w, 12, RAIL) + L(x0, ry, x0 + w, ry, '#4B4D52', 1) + ''.join(C(x0 + 31 + 30 * k, ry + 6.5, 2.1, HOLE) for k in range(int(w / 30)))
    return o


def rack_adsr():
    x, y = 166, Y1
    o = name(x, y, 'ADSR ENVELOPE', 'env.adsr', C_MOD) + env_display(x + 12, y + 56, 216, 62)
    for i, (n, v, t) in enumerate((('Attack', .22, '8 ms'), ('Decay', .45, '240 ms'), ('Sustain', .6, '0.60'), ('Release', .5, '420 ms'))):
        o += knob(x + 35 + i * 57, y + 174, 20, v, n, t)
    o += L(x + 8, y + 262, x + 232, y + 262)
    o += jack(246, y + 293, HIT, 'Gate', True) + jack(190, y + 340, LEVEL, 'Out', True)
    S['adsr.Gate'], S['adsr.Out'] = (246, y + 293), (190, y + 340)
    return o


def rack_fronts():
    o = rack_adsr()
    x, y = 16, Y2
    o += name(x, y, 'SEQUENCER', 'seq · A', C_SEQ) + T(x + 236, y + 27, 'PLAY', 11, TX2, f='m')
    o += ''.join((R(x + 274 + i * 26, y + 14, 20, 18, ACC if i == 0 else 'none', 9) + T(x + 284 + i * 26, y + 27, t, 11, INK if i == 0 else TX2, 600, 'm', a='middle')) for i, t in enumerate('ABCD'))
    for i, st in enumerate(STEPS):
        cx, on = x + 36 + i * 54, i == NOW
        o += T(cx, y + 78, i + 1, 11, TX if on else TX2, 600 if on else 400, 'm', a='middle') + knob(cx, y + 112, 18, .5 + st / 48, None, f'+{st} st', vs=10.5)
        o += R(cx - 13, y + 160, 26, 14, HIT, 7) + R(cx - 3, y + 186, 6, 66, INSET, 3) + R(cx - 3, y + 186 + (0 if i % 4 == 0 else 16), 6, 66 - (0 if i % 4 == 0 else 16), HIT, 3)
        if on:
            o += R(cx - 24, y + 58, 48, 204, 'none', 6, HIT, 1.2, 'opacity=".6"')
    o += L(x + 8, y + 284, x + 442, y + 284) + L(x + 284, y + 294, x + 284, y + 350, LINE2)
    for n, jx, c, u in (('Clock', 48, HIT, 0), ('Reset', 98, HIT, 0), ('Step', 330, HIT, 1), ('Gate', 368, HIT, 1), ('Pitch', 406, NOTE, 1), ('Vel', 443, LEVEL, 0)):
        o += jack(jx, y + 328, c, n, u)
        S['seq.' + n] = (jx, y + 328)
    x = 466
    o += name(x, y, 'VA OSCILLATOR', 'osc.va', C_OSC) + R(x + 12, y + 56, 186, 62, '#0B0C0D', 3, LINE2) + P(f'M{x + 18},{y + 112}L{x + 104},{y + 62}V{y + 112}L{x + 190},{y + 62}V{y + 112}', ACC, 1.8)
    o += knob(x + 44, y + 170, 23, .40, 'Frequency', '262 Hz') + knob(x + 108, y + 174, 16, .5, 'Fine', '+0 ct') + knob(x + 166, y + 174, 16, .5, 'Width', '50 %') + seg(x + 37, y + 226, ('SIN', 'TRI', 'SAW', 'SQR'), 2)
    o += L(x + 8, y + 262, x + 202, y + 262)
    x = 676
    o += name(x, y, 'MIXER', 'mixer', C_OUT) + R(x + 12, y + 56, 96, 62, '#0B0C0D', 3, LINE2)
    for i, v in enumerate((8, 6)):
        o += ''.join(R(x + 30 + i * 38, y + 111 - k * 6, 20, 4.2, (ACC if k > 6 else GOOD) if k < v else '#26282C', 1) for k in range(9))
    o += knob(x + 34, y + 174, 17, .7, 'Osc', '0.80') + knob(x + 86, y + 174, 17, .55, 'Shape', '0.65') + L(x + 8, y + 262, x + 112, y + 262)
    x = 796
    o += name(x, y, 'SVF FILTER', 'filter.svf', C_FLT) + R(x + 12, y + 56, 186, 62, '#0B0C0D', 3, LINE2)
    d = f'M{x + 15},{y + 82}H{x + 90}C{x + 112},{y + 82} {x + 118},{y + 62} {x + 130},{y + 74}S{x + 150},{y + 113} {x + 166},{y + 114}H{x + 194}'
    o += P(d + f'V{y + 118}H{x + 15}Z', fill='url(#tr)') + P(d, ACC, 1.8)
    o += knob(x + 56, y + 174, 25, .46, 'Cutoff', '1.00 kHz', (.46, .62, LEVEL)) + knob(x + 152, y + 174, 23, .3, 'Resonance', '0.30', (.3, .55, LEVEL)) + L(x + 8, y + 262, x + 202, y + 262)
    x = 1006
    o += name(x, y, 'VCA', 'vca', C_OUT) + knob(x + 75, y + 142, 29, .8, 'Gain', '0.85', ls=11.5, vs=12) + seg(x + 41, y + 226, ('LIN', 'EXP'), 0) + L(x + 8, y + 262, x + 142, y + 262)
    for mod, jy, js in (('osc', 293, (('Pitch', 494, NOTE, 1), ('Sync', 550, HIT, 0))), ('osc', 340, (('Out', 494, SOUND, 1), ('Stereo', 550, SOUND, 0))),
                        ('mix', 293, (('In 1', 706, SOUND, 1), ('In 2', 766, SOUND, 1))), ('mix', 340, (('Out', 706, SOUND, 1),)),
                        ('flt', 293, (('In', 824, SOUND, 1), ('Cut CV', 880, LEVEL, 1), ('Res CV', 936, LEVEL, 1))), ('flt', 340, (('LP', 824, SOUND, 1), ('BP', 870, SOUND, 0), ('HP', 976, SOUND, 0))),
                        ('vca', 293, (('In', 1040, SOUND, 1), ('CV', 1110, LEVEL, 1))), ('vca', 340, (('Out', 1040, SOUND, 1),))):
        for n, jx, c, u in js:
            o += jack(jx, y + jy, c, n, u)
            S[f'{mod}.{n}'] = (jx, y + jy)
    return o


H_ADSR, H_STEP, H_LIGHT = (190, GAP), (330, LOW), (936, LOW)


def rack_cables(op=.86, adsr=True):
    s = S
    o = rc(*s['mac.Bloom'], *s['flt.Cut CV'], LEVEL, d=f"M{s['mac.Bloom'][0]},{s['mac.Bloom'][1]}C60,500 300,440 560,446S880,560 880,{s['flt.Cut CV'][1]}")
    o += rc(*s['adsr.Out'], *s['vca.CV'], LEVEL, d=f"M190,410C230,480 420,452 640,456S1110,560 1110,{s['vca.CV'][1]}")
    o += rc(*s['seq.Gate'], *s['adsr.Gate'], HIT, d=f"M368,804C364,640 270,560 246,363")
    o += rc(*s['seq.Gate'], *s['shp.Pluck'], HIT, d=f"M368,804C400,640 500,560 {s['shp.Pluck'][0]},{s['shp.Pluck'][1]}")
    o += rc(*s['seq.Pitch'], *s['shp.Pitch'], NOTE, d=f"M406,804C430,640 460,520 {s['shp.Pitch'][0]},{s['shp.Pitch'][1]}")
    o += rc(*s['seq.Pitch'], *s['osc.Pitch'], NOTE, 34) + rc(*s['osc.Out'], *s['mix.In 1'], SOUND, 40)
    o += rc(*s['shp.Out'], *s['mix.In 2'], SOUND, d=f"M{s['shp.Out'][0]},{s['shp.Out'][1]}C690,470 780,560 766,769")
    o += rc(*s['mix.Out'], *s['flt.In'], SOUND, 34) + rc(*s['flt.LP'], *s['vca.In'], SOUND, 40) + rc(*s['vca.Out'], *s['out.In'], SOUND, 44)
    o = G(o, op)
    o += rc(190, 410, 190, GAP, LEVEL, d='M190,410V454') + rc(330, 804, 330, LOW, HIT, d='M330,804V857') + beads(f'M936,857V769')
    return o


def sound_front(ghost, sel=None):
    o = R(0, 48, W, H, RACK) + rails()
    o += ghost
    o += ''.join(screwed(*m) for m in MODS)
    o += rack_fronts() + p_macros('sound') + p_shape('sound') + p_output('sound')
    return o


# ================================================================ picture plane

FLD, RNG, CMP, FBK = (208, 106, 180), (208, 494, 180), (772, 226, 160), (966, 160, 160)


def node(key, geo, title, kind, pic, rows, outs, dim=False, sel=False):
    x, y, w = geo
    ph = w * 9 / 16
    h = 30 + ph + 6 + 27 * (len(rows) + len(outs)) + 4
    o = G(R(x, y, w, h, SURF, 9, '#3E4148'), extra='filter="url(#sh)"' if kit.TEXT[0] == 2 else '')
    if sel:
        o += R(x - 2.5, y - 2.5, w + 5, h + 5, 'none', 11, LEVEL, 2.2)
    o += T(x + 13, y + 20, title, 13.5, TX, 600, title=True) + T(x + w - 13, y + 20, kind, 11, TX3, f='m', a='end') + picture(x + 1, y + 30, w - 2, pic)
    ry = y + 30 + ph + 6 + 14
    for n, k, on in outs:
        S[f'{key}.{n}'] = (x + w, ry)
        o += T(x + w - 17, ry + 4, n, 12, TX, 500, a='end') + sock(x + w, ry, k, 5.5, on)
        ry += 27
    for n, v, t, k, dr, halo in rows:
        S[f'{key}.{n}'] = (x, ry)
        if k == 'pict':
            o += T(x + 17, ry + 4, n, 12, TX, 500) + sock(x, ry, k, 5.5, bool(dr))
        else:
            o += bar(x, ry, w - 12, n, v, t, k, dr, halo)
        ry += 27
    return G(o, .4) if dim else o


def nodes(linking=False):
    k = linking
    o = node('fld', FLD, 'Field', 'noise', 'field', [('Scale', .62, '2.6', 'level', (.4, .8), 0), ('Brightness', .62, '62 %', 'level', (.2, .9), k), ('Drift', .3, '0.30', 'level', None, k)], [('Picture', 'pict', 1), ('Light', 'level', 1)], sel=k)
    o += node('rng', RNG, 'Ring', 'shape', 'ring', [('Spawn', 0, 'each step', 'hit', (0, 1), 0), ('Size', .55, '0.55', 'level', None, k), ('Width', .16, '0.03', 'level', None, k)], [('Picture', 'pict', 1)])
    o += node('cmp', CMP, 'Composite', 'add', 'comp', [('A', 0, '', 'pict', 1, 0), ('B', 0, '', 'pict', 1, 0), ('C', 0, '', 'pict', 1, 0), ('Mix', 1, '100 %', 'level', None, k)], [('Picture', 'pict', 1)])
    o += node('fbk', FBK, 'Feedback', 'trail', 'out', [('Picture ', 0, '', 'pict', 1, 0), ('Amount', .74, '0.74', 'level', None, k), ('Zoom', .4, '1.08', 'level', None, k)], [('Picture', 'pict', 1), ('Light', 'level', 1)])
    return o


def b2(a, b, d=None):
    return bez(*S[a], *S[b], d)


def pict_wires(op=1, adsr=True):
    s = S
    fx, fy = s['fld.Picture']
    cx, cy = s['cmp.B']
    o = link('pict', f'M{fx},{fy}C{fx + 22},{fy} {fx + 14},{GAP - 2} {fx + 60},{GAP - 2}H690C726,{GAP - 2} 736,{cy} {cx},{cy}')
    rx, ry = s['rng.Picture']
    cx, cy = s['cmp.C']
    o += link('pict', f'M{rx},{ry}C{rx + 190},{ry} 640,{cy + 6} {cx},{cy}')
    o += link('pict', b2('shpp.Picture', 'cmp.A', 24)) + link('pict', b2('cmp.Picture', 'fbk.Picture ', 16))
    fx, fy = s['fbk.Picture']
    ox, oy = s['outp.In']
    o += link('pict', f'M{fx},{fy}C{fx + 34},{fy} {fx + 8},{fy + 110} {fx + 6},{fy + 200}S{ox - 34},{oy} {ox},{oy}')
    o += link('level', b2('macp.Bloom', 'fld.Scale', 22)) + link('level', b2('fld.Light', 'shpp.Push', 24))
    if adsr:
        bx, by = s['fld.Brightness']
        o += link('level', f'M190,{GAP}C186,410 172,{by} {bx},{by}')
    sx, sy = s['rng.Spawn']
    o += link('hit', f'M330,{LOW}C250,{LOW} 150,{LOW} 150,{sy + 90}S170,{sy} {sx},{sy}')
    lx, ly = s['fbk.Light']
    o += beads(f'M{lx},{ly}C{lx + 26},{ly} {lx + 6},{ly + 130} {lx - 60},{ly + 230}S936,740 936,{LOW}')
    return G(o, op)


def measure():
    """Fill S once so wires can be drawn before the things they plug into."""
    rack_fronts(), nodes()
    for f in (p_macros, p_shape, p_output):
        f('sound'), f('pict')


def ghost_picture(op=.42):
    return G(pict_wires() + nodes(), op)


def ghost_rack(op=.30, lit=()):
    kit.TEXT[0] = 1
    o = rails() + ''.join(screwed(*m) for m in MODS) + rack_fronts() + rack_cables(.8)
    kit.TEXT[0] = 2
    return G(o, op)


# ================================================================ chrome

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
        o += T(w - 283, 28, 'Behind', 11.5, TX2) + R(w - 240, 21, 60, 6, INSET, 3, LINE) + R(w - 240, 21, 28, 6, ACC, 3) + C(w - 212, 24, 6.5, TX)
        o += ic('minus', w - 160, 24) + T(w - 127, 28, '100 %', 11.5, TX2, f='m', a='middle') + ic('plus', w - 94, 24)
    return o + R(w - 69, 10, 57, 28, ACC, 7) + T(w - 40.5, 28.5, 'Save', 13, INK, 600, a='middle')


def foot(w, h, extra=''):
    return status(w, h, '') + (T(w / 2, h - 8, extra, 12, TX2, a='middle', extra='xml:space="preserve"') if extra else '')


def save(n, w, h, body, title):
    s = page(w, h, body, title)
    open(f'../{n}.html', 'w').write(s)
    print(n, len(s) // 1024, 'KB')


def holes(side, adsr=True):
    if side == 'sound':
        return hole(*H_ADSR, 'level', 'pict', 'Field Brightness') + hole(*H_STEP, 'hit', 'pict', 'Ring Spawn', 'left') + hole(*H_LIGHT, 'level', 'pict', 'Feedback Light', ms=64)
    return (hole(*H_ADSR, 'level', 'sound', 'ADSR Out') if adsr else '') + hole(*H_STEP, 'hit', 'sound', 'Sequencer Step') + hole(*H_LIGHT, 'level', 'sound', 'Filter Res CV', ms=64)


# ================================================================ 1, 2: the two flat views

def flat_sound():
    o = sound_front(ghost_picture()) + rack_cables() + holes('sound')
    save('1-audio-front', W, H, o + top(W, 'sound') + foot(W, H), 'kabl, sound plane in front')


def canvas(y=48):
    return R(0, y, W, H, '#0E0F11') + R(0, y, W, H, 'url(#dots)')


def flat_picture():
    o = canvas() + ghost_rack() + pict_wires() + nodes() + p_macros('pict') + p_shape('pict') + p_output('pict') + holes('pict')
    save('2-visual-front', W, H, o + top(W, 'pict') + foot(W, H), 'kabl, picture plane in front')


# ================================================================ 3: both planes, tilted

SX, SH, SY, OX = .84, .12, .37, 78
TOPS = {'pict': 64, 'sound': 550}


def pj(x, y, plane):
    return OX + SX * x + SH * (876 - y), TOPS[plane] + SY * (y - 48)


def mat(plane):
    return f'matrix({SX} 0 {-SH} {SY} {OX + SH * 876:.2f} {TOPS[plane] - SY * 48:.2f})'


def poly(pts, fill='none', st=None, sw=1, extra=''):
    return P('M' + 'L'.join(f'{a:.1f},{b:.1f}' for a, b in pts) + 'Z', st or 'none', sw, fill, extra + ' stroke-linejoin="round"')


def slab(plane, fill, edge, op=1):
    a, b, c, d = pj(0, 48, plane), pj(W, 48, plane), pj(W, 876, plane), pj(0, 876, plane)
    t = 9
    o = poly([d, c, (c[0], c[1] + t), (d[0], d[1] + t)], edge, extra='opacity=".85"') + poly([b, c, (c[0], c[1] + t), (b[0], b[1] + t)], edge, extra='opacity=".45"')
    return o + poly([a, b, c, d], fill, edge, 1.6, f'fill-opacity="{op}"')


def upright(x, y, plane, text, c=TX, w=600, f='s', size=12):
    px, py = pj(x, y, plane)
    ww = tw(text, size, f) + 12
    return R(px, py - 9, ww, 18, '#0B0C0D', 4, extra='opacity=".86"') + T(px + 6, py + 4.4, text, size, c, w, f)


def column(geo, name, inner, i):
    """A pillar seen from the side: one body from its footprint on the sound plane to its footprint on the picture plane."""
    x, y, w = geo
    A, B = pj(x, y + PH, 'sound'), pj(x + w, y + PH, 'sound')
    C_, D = pj(x + w, y, 'sound'), pj(x, y, 'sound')
    up = TOPS['sound'] - TOPS['pict']
    top_ = [(p[0], p[1] - up) for p in (A, B, C_, D)]
    g0, g1 = TOPS['pict'] + SY * 828, TOPS['sound']
    ya, yb = A[1], A[1] - up

    def st(yv):
        return (ya - yv) / (ya - yb)
    o = f'<linearGradient id="col{i}" x1="0" y1="1" x2="0" y2="0"><stop offset="0" stop-color="{STEEL}" stop-opacity=".10"/><stop offset="{max(0, st(g1) - .02):.3f}" stop-color="{STEEL}" stop-opacity=".30"/><stop offset="{st(g1) + .03:.3f}" stop-color="#8E949D" stop-opacity=".62"/><stop offset="{st(g0):.3f}" stop-color="#A9AFB8" stop-opacity=".72"/><stop offset="1" stop-color="{STEEL}" stop-opacity=".5"/></linearGradient>'
    o += poly([D, C_, top_[2], top_[3]], '#0A0B0C', extra='opacity=".30"')
    o += poly([B, C_, top_[2], top_[1]], '#5E646D', STEEL_D, 1.4, 'fill-opacity=".55"')
    o += poly([A, B, top_[1], top_[0]], f'url(#col{i})', STEEL, 2.6)
    o += poly([A, B, C_, D], 'none', STEEL, 2.2)
    fx, fw = A[0], B[0] - A[0]
    py = g0 + 24
    o += R(fx + 7, py, fw - 14, g1 - py - 10, '#101114', 5, '#3A3E45') + R(fx + 7, py, fw - 14, 25, 'url(#cap)', 4)
    o += pillar_glyph(fx + 23, py + 12.5) + T(fx + 38, py + 17.5, name, 14, '#17181B', 700, 'm', ls=.8)
    return o + inner(fx + 7, py + 25, fw - 14, g1 - py - 35)


def riser(xy, kind, up, text, sub=None):
    """A through-wire between its two holes."""
    x, y1 = pj(*xy, 'sound')
    y0 = pj(*xy, 'pict')[1]
    c = {'level': LEVEL, 'hit': HIT}[kind]
    d = f'M{x:.1f},{y1:.1f}V{y0:.1f}'
    o = beads(d) if not up else link(kind, d)
    g0, g1 = TOPS['pict'] + SY * 828 + 9, TOPS['sound']
    m = (g0 + g1) / 2
    for k in (-1, 1):
        yy = m + k * 56
        o += P(f'M{x - 6},{yy + (4 if up else -4)}L{x},{yy + (-5 if up else 5)}L{x + 6},{yy + (4 if up else -4)}Z', '#08090A', 1.4, c)
    o += T(x + 13, m - 2, text[0], 12.5, TX, 600) + T(x + 13, m + 14, text[1], 12, TX2)
    return o + (late(x + 13, m + 31, sub) if sub else '')


def both():
    kit.TEXT[0] = 0
    low = rails() + ''.join(screwed(*m) for m in MODS) + rack_fronts() + p_macros('sound') + p_shape('sound') + p_output('sound') + rack_cables(.9)
    low += ''.join(hole(*h, k, 'pict', '', label=False) for h, k in ((H_ADSR, 'level'), (H_STEP, 'hit'), (H_LIGHT, 'level')))
    upw = pict_wires() + nodes() + ''.join(hole(*h, k, 'pict', '', label=False) for h, k in ((H_ADSR, 'level'), (H_STEP, 'hit'), (H_LIGHT, 'level')))
    uph = p_macros('pict') + p_shape('pict') + p_output('pict')
    kit.TEXT[0] = 2
    o = R(0, 48, W, H, '#08090A')
    o += slab('sound', '#121110', '#B9782B') + G(low, tr=mat('sound'))

    def c_mac(x, y, w, h):
        return knob(x + w / 2, y + 45, 24, .62) + T(x + w / 2, y + 86, 'Bloom', 12.5, TX, 600, a='middle') + T(x + w / 2, y + 103, '62 %', 12, TX2, f='m', a='middle')

    def c_shp(x, y, w, h):
        return shape_line(x + w / 2, y + h / 2, h * .37)

    def c_out(x, y, w, h):
        pw = (h - 14) * 16 / 9
        return picture(x + (w - pw) / 2 - 6, y + 7, pw) + ''.join(R(x + (w + pw) / 2 + 2 + k * 7, y + 7 + (h - 14) * (1 - v), 5, (h - 14) * v, GOOD) for k, v in enumerate((.74, .69)))
    o += column(MAC, 'MACROS', c_mac, 1) + column(SHP, 'SHAPE', c_shp, 2)
    o += riser(H_ADSR, 'level', True, ('ADSR', 'Out'))
    o += column(OUT, 'OUTPUT', c_out, 3)
    o += riser(H_STEP, 'hit', True, ('Sequencer', 'Step')) + riser(H_LIGHT, 'level', False, ('Feedback', 'Light'), 64)
    o += slab('pict', '#17131A', '#C25C8D', .66) + G(upw + uph, tr=mat('pict'))
    # upright names
    for x, y, t, c in ((178, 92, 'ADSR ENVELOPE', C_MOD), (28, 498, 'SEQUENCER', C_SEQ), (478, 498, 'VA OSCILLATOR', C_OSC), (686, 498, 'MIXER', C_OUT), (808, 498, 'SVF FILTER', C_FLT), (1018, 498, 'VCA', C_OUT)):
        o += upright(x, y, 'sound', t, c, f='m')
    for g, t in ((FLD, 'Field'), (RNG, 'Ring'), (CMP, 'Composite'), (FBK, 'Feedback')):
        o += upright(g[0] + 6, g[1] + 14, 'pict', t)
    for g, t in ((MAC, 'MACROS'), (SHP, 'SHAPE'), (OUT, 'OUTPUT')):
        px, py = pj(g[0] + 4, g[1] + 15, 'pict')
        o += R(px, py - 9, tw(t, 12.5, 'm') + 18, 18, 'url(#cap)', 4) + T(px + 7, py + 4.5, t, 12.5, '#17181B', 700, 'm', ls=.6)
    for pl, t, c in (('pict', 'PICTURE', PICT), ('sound', 'SOUND', SOUND)):
        x, y = pj(W, 48, pl)
        o += T(x - 14, y + 24, t, 17, c, 700, 'c', a='end', ls=2)
    save('3-tilted', W, H, o + top(W, 'both') + foot(W, H, 'Drag from one plane to the other to connect. Click a wire to follow it.'), 'kabl, both planes')


# ================================================================ 4: one pillar, unfolded

def head(x, y, w, t, sub, c, bg):
    return R(x, y, w, 30, bg, 5) + T(x + 14, y + 20.5, t, 13, c, 700, 'c', ls=1) + T(x + w - 14, y + 20, sub, 12, TX2, a='end')


def open_pillar():
    o = G(sound_front(ghost_picture()) + rack_cables(), .22)
    X, Y, WW, HH = 40, 82, 1360, 760
    o += G(R(X, Y, WW, HH, '#141518', 8, STEEL, 4), extra='filter="url(#sh)"') + R(X, Y, WW, 44, 'url(#cap)', 8) + R(X, Y + 36, WW, 8, '#A2A8B1') + L(X, Y + 44.5, X + WW, Y + 44.5, '#0B0C0D', 1.5)
    o += pillar_glyph(X + 30, Y + 22, s=1.35) + T(X + 52, Y + 28.5, 'SHAPE', 20, '#17181B', 700, 'm', ls=1) + T(X + 134, Y + 28, 'both sides open', 14, '#3A3E45', 500) + ic('close', X + WW - 26, Y + 22, '#17181B')
    lx, cx, rx, cw, sw = X + 20, X + 464, X + 920, 432, 420
    y = Y + 62
    o += head(lx, y, sw, 'SOUND SIDE', 'only here', SOUND, '#2A1E11') + head(cx, y, cw, 'ONE LINE, ON BOTH SIDES', '', '#E4E6E9', '#30343A') + head(rx, y, sw, 'PICTURE SIDE', 'only here', PICT, '#2A1822')
    # the shared line
    o += R(cx, y + 42, cw, 636, '#1B1D21', 8, STEEL, 1.6)
    ccx, ccy, r = cx + cw / 2, y + 252, 132
    o += R(cx + 16, y + 58, cw - 32, 388, '#0B0C0D', 6, LINE2)
    o += shape_line(ccx, ccy, r, w=4)
    # a pluck lands lower left, the push lands upper right
    b = math.radians(145)
    ux, uy = shape_pt(ccx, ccy, r, b)
    o += L(ux + 62 * math.cos(b), uy + 62 * math.sin(b), ux + 13 * math.cos(b), uy + 13 * math.sin(b), HIT, 3, 'stroke-linecap="round"') + G(P('M0,0L-11,-6V6Z', fill=HIT), tr=f'translate({ux + 7 * math.cos(b):.1f},{uy + 7 * math.sin(b):.1f}) rotate({math.degrees(b) + 180})')
    o += T(cx + 32, uy + 78, 'Pluck', 14, TX, 600) + T(cx + 32, uy + 96, 'from the sound', 12, TX2)
    c2 = math.radians(20)
    vx, vy = shape_pt(ccx, ccy, r, c2)
    o += L(vx + 58 * math.cos(c2), vy + 58 * math.sin(c2), vx + 13 * math.cos(c2), vy + 13 * math.sin(c2), LEVEL, 3, 'stroke-linecap="round"') + G(P('M0,0L-11,-6V6Z', fill=LEVEL), tr=f'translate({vx + 7 * math.cos(c2):.1f},{vy + 7 * math.sin(c2):.1f}) rotate({math.degrees(c2) + 180})')
    o += T(cx + cw - 32, uy + 78, 'Push', 14, TX, 600, a='end') + T(cx + cw - 32, uy + 96, 'from the picture', 12, TX2, a='end')
    o += T(cx + 30, y + 82, 'Dashed: the line at rest', 12, TX2)
    for i, (n, v, t) in enumerate((('Tension', .62, '0.62'), ('Damping', .24, '0.24'), ('Force', .55, '0.55'), ('Corners', .4, '5'))):
        o += knob(cx + 62 + i * 103, y + 516, 29, v, n, t, ls=13.5, vs=13)
    o += L(cx + 16, y + 586, cx + cw - 16, y + 586) + T(ccx, y + 615, 'Turn a knob or drag the line on either side.', 13, TX, 500, a='middle') + T(ccx, y + 638, 'It is the same line, so sound and picture both change.', 13, TX2, a='middle')
    # sound side
    sy = y + 58
    o += scope(lx, sy, sw, 168, lw=2.6) + T(lx + 2, sy + 190, 'What you hear: the line, read round and round at the note\'s pitch', 12.5, TX2)
    for i, (n, v, t) in enumerate((('Tune', .5, '+0 st'), ('Fine', .5, '+0 ct'), ('Level', .7, '-3.0 dB'))):
        o += knob(lx + 74 + i * 136, y + 324, 26, v, n, t, ls=13.5, vs=12.5)

    def jrow(ry, kind, n, to, on, out=False, note='in time'):
        c = {'level': LEVEL, 'hit': HIT, 'note': NOTE, 'sound': SOUND}[kind]
        q = R(lx, ry, sw, 46, SURF if on else '#16171A', 6, LINE) + C(lx + 28, ry + 23, 13, '#1E2023', '#45484E') + (C(lx + 28, ry + 23, 8.5, c, '#0B0C0D', 1.5) + C(lx + 28, ry + 23, 3.4, '#000', extra='opacity=".35"') if on else C(lx + 28, ry + 23, 7.4, '#060607', c, 2.2))
        return q + T(lx + 54, ry + 28, n, 14.5, TX, 600) + T(lx + 122, ry + 28, ('→ ' if out else '← ') + to if on else to, 13, TX2) + T(lx + sw - 14, ry + 27.5, note, 12, TX3, a='end')
    o += T(lx + 2, y + 404, 'IN', 12, TX3, 600, 'c', ls=1)
    o += jrow(y + 412, 'note', 'Pitch', 'Sequencer Pitch', True) + jrow(y + 464, 'hit', 'Pluck', 'Sequencer Gate', True) + jrow(y + 516, 'level', 'Push', 'free', False, note='')
    o += T(lx + 2, y + 588, 'OUT', 12, TX3, 600, 'c', ls=1) + jrow(y + 596, 'sound', 'Out', 'Mixer In 2', True, True)
    # picture side
    pw = 298
    o += picture(rx, sy, pw, 'shape') + T(rx + 2, sy + 190, 'What you see: the same line, drawn', 12.5, TX2)
    for i, (n, v, t) in enumerate((('Size', .5, '0.50'), ('Width', .2, '0.05'))):
        o += knob(rx + 362, y + 104 + i * 92, 23, v, n, t, ls=13, vs=12)

    def prow(ry, kind, n, val, to, on, chip=None, out=False):
        q = R(rx, ry, sw, 46, SURF if on else '#16171A', 6, LINE) + sock(rx + 26, ry + 23, kind, 7.5, on)
        q += T(rx + 52, ry + 28, n, 14.5, TX, 600) + T(rx + 126, ry + 28, ('→ ' if out else '← ') + to if on else to, 13, TX2)
        if chip:
            q += late(rx + 238, ry + 23, chip)
        return q + (T(rx + sw - 14, ry + 27.5, val, 12.5, TX2, f='m', a='end') if val else '')
    o += T(rx + 2, y + 300, 'IN', 12, TX3, 600, 'c', ls=1)
    for i, rr in enumerate((('level', 'Push', '0.44', 'Field Light', True, 64), ('level', 'Push at', '340°', 'free', False), ('level', 'Size', '0.50', 'free', False), ('level', 'Width', '0.05', 'free', False), ('level', 'Hue', '32°', 'free', False))):
        o += prow(y + 308 + i * 52, *rr)
    o += T(rx + 2, y + 588, 'OUT', 12, TX3, 600, 'c', ls=1) + prow(y + 596, 'pict', 'Picture', '', 'Composite A', True, out=True)
    save('4-pillar', W, H, o + top(W, 'sound') + foot(W, H, 'Double-click a steel cap to open a pillar. Esc closes it.'), 'kabl, one pillar from both sides')


# ================================================================ 5: making a through-wire

def through():
    o = canvas() + ghost_rack(.24)
    x, y, w = MODS[0]
    o += G(screwed(x, y, w) + rack_adsr(), .92) + R(x - 2, y - 2, w + 4, PH + 4, 'none', 4, ACC, 2.4) + rc(190, 410, 190, GAP, LEVEL, d='M190,410V454')
    o += pict_wires(.45, adsr=False) + nodes(True) + G(p_macros('pict'), .55) + p_shape('pict', halo=True) + p_output('pict', note='Trying ADSR on Brightness')
    bx, by = S['fld.Brightness']
    o += link('level', f'M190,{GAP}C186,410 172,{by} {bx},{by}') + sock(bx, by, 'level', 5.5, True, True)
    o += hole(*H_ADSR, 'level', 'sound', 'ADSR Out', hot=True) + hole(*H_STEP, 'hit', 'sound', 'Sequencer Step', label=False) + G(hole(*H_LIGHT, 'level', 'sound', 'Filter Res CV', label=False), .5)
    o += G(R(214, 389, 214, 50, RAISED, 8, LEVEL), extra='filter="url(#sh)"') + T(226, 409, 'ADSR Out → Brightness', 12.5, TX, 600) + T(226, 427, 'Loud note, bright field.', 12, TX2)
    o += cursor(bx + 3, by + 3)
    # what the hand just did
    for i, (k, a, b) in enumerate((('', 'Pull the wire out of the jack', 'ADSR Out, on the sound plane'), ('V', 'Tap V with the wire in your hand', 'It goes through the rail; the picture plane comes up'), ('', 'Let go on a lit socket', 'Esc takes the wire back'))):
        yy = 566 + i * 60
        now = i == 2
        o += R(474, yy, 396, 52, '#1C1D21' if now else '#141518', 8, LEVEL if now else LINE, 1.4 if now else 1) + C(498, yy + 26, 11, LEVEL if now else RAISED, None if now else LINE2) + T(498, yy + 30.5, i + 1, 12.5, INK if now else TX2, 700, a='middle')
        o += T(520, yy + 22, a, 13, TX if now else TX2, 600) + T(520, yy + 40, b, 12, TX2 if now else TX3)
    save('5-through-wire', W, H, o + top(W, 'pict') + foot(W, H, 'V  back to the sound plane, wire still in hand     Esc  let it go'), 'kabl, making a through-wire')


# ================================================================ 6: perform

def perform():
    w, h = 1280, 800
    o = R(0, 0, w, h, '#0E0F11')

    def card(x, y, cw, ch, t, note=''):
        return R(x, y, cw, ch, SURF, 9, LINE) + T(x + 16, y + 25, t, 12, TX2, 600, 'c', ls=.9) + T(x + cw - 14, y + 25, note, 11.5, TX3, a='end')

    def pil(x, y, cw, ch, t, note=''):
        q = R(x, y, cw, ch, '#15171A', 6, STEEL, 3.4) + R(x, y, cw, 32, 'url(#cap)', 5) + R(x, y + 26, cw, 6, '#A2A8B1') + L(x, y + 32.5, x + cw, y + 32.5, '#0B0C0D', 1.4)
        return q + pillar_glyph(x + 20, y + 16) + T(x + 37, y + 21.5, t, 15, '#17181B', 700, 'm', ls=.8) + T(x + cw - 12, y + 21, note, 12, '#3A3E45', 500, a='end')
    # left: transport and scenes
    o += card(12, 60, 212, 128, 'CLOCK', 'Internal') + T(26, 126, '124.0', 38, TX, 600) + T(136, 126, 'BPM', 11, TX3, f='m') + C(42, 160, 15, ACC) + f'<path d="M37.500,152.500L50,160L37.500,167.500Z" fill="{INK}"/>' + T(70, 166, '17 . 1', 16, TX, f='m') + ''.join(R(142 + i * 18, 154, 12, 12, ACC if i == 0 else INSET, 3) for i in range(4))
    o += card(12, 198, 212, 566, 'SCENES', 'Next bar')
    for i, (n, st) in enumerate((('Intro', 'Ready'), ('Verse', 'Ready'), ('Bloom', 'Playing'), ('Break', 'Queued'), ('Outro', 'Ready'))):
        y, on, qd = 236 + i * 104, st == 'Playing', st == 'Queued'
        o += R(24, y, 188, 94, ACC if on else RAISED, 8, ACC if (on or qd) else LINE, 2 if qd else 1) + T(38, y + 30, n, 16, INK if on else TX, 600) + T(198, y + 28, i + 1, 12, INK if on else TX3, f='m', a='end') + T(38, y + 78, st, 12, INK if on else TX2, f='m')
    # middle top: the pillars as big controls
    x = 236
    o += pil(x, 62, 184, 420, 'MACROS') + knob(x + 92, 176, 58, .62) + T(x + 92, 184, '62', 22, TX, 600, a='middle') + T(x + 92, 262, 'Bloom', 17, TX, 600, a='middle')
    o += sine_glyph(x + 40, 284) + T(x + 53, 288, 'Filter Cutoff', 12.5, TX2) + pict_glyph(x + 40, 305) + T(x + 53, 309, 'Field Scale', 12.5, TX2) + L(x + 14, 326, x + 170, 326)
    for i, n in enumerate(('M2', 'M3', 'M4')):
        o += knob(x + 38 + i * 54, 394, 18, 0, n, 'free', ls=12.5, vs=11.5, dim=True)
    x = 432
    o += pil(x, 62, 460, 420, 'SHAPE', 'heard and seen') + R(x + 14, 106, 340, 362, '#0B0C0D', 5, LINE2) + shape_line(x + 184, 292, 118, w=3.6)
    o += T(x + 28, 130, 'Drag the line', 13.5, TX, 600) + T(x + 28, 149, 'A pull bends the tone and the drawing.', 12, TX2)
    for i, (n, v, t) in enumerate((('Tension', .62, '0.62'), ('Damping', .24, '0.24'), ('Force', .55, '0.55'), ('Corners', .4, '5'))):
        o += knob(x + 407, 146 + i * 90, 23, v, n, t, ls=12.5, vs=11.5)
    # middle bottom: sequencer and pins
    x, mw = 236, 412
    o += card(x, 494, mw, 270, 'SEQUENCER', '') + ''.join(R(x + 98 + i * 30, 504, 26, 22, ACC if i == 0 else INSET, 6, LINE) + T(x + 111 + i * 30, 519.5, t, 11.5, INK if i == 0 else TX2, 600, 'm', a='middle') for i, t in enumerate('ABCD'))
    o += tag(x + mw - 14, 505, 'pict', 'Ring Spawn', anchor='end')
    for i, st in enumerate(STEPS):
        bx, bh = x + 14 + i * 48.4, 36 + st * 10
        o += R(bx, 540, 44, 192, INSET, 4) + R(bx, 732 - bh, 44, bh, HIT, 4, extra=f'opacity="{1 if i == NOW else .5}"') + T(bx + 22, 752, i + 1, 12, TX if i == NOW else TX3, f='m', a='middle')
        if i == NOW:
            o += R(bx - 2.5, 537.5, 49, 197, 'none', 6, TX, 1.6)
    x = 660
    o += card(x, 494, 232, 270, 'PINNED', '')
    for i, (n, v, t, g, md) in enumerate((('Resonance', .3, '0.30', sine_glyph, 'Filter'), ('Decay', .45, '240 ms', sine_glyph, 'ADSR'), ('Amount', .74, '0.74', pict_glyph, 'Feedback'), ('Size', .55, '0.55', pict_glyph, 'Ring'))):
        cx, cy = x + 62 + (i % 2) * 110, 580 + (i // 2) * 110
        o += knob(cx, cy, 24, v, None, t, vs=11.5) + T(cx, cy - 32, n, 12.5, TX, 600, a='middle') + g(cx - tw(md, 11.5) / 2 - 7, cy + 51) + T(cx + 7, cy + 55, md, 11.5, TX2, a='middle')
    # right: output pillar and the wires that go through
    x, cw = 904, 364
    o += pil(x, 62, cw, 420, 'OUTPUT', 'Display 2') + picture(x + 14, 106, 312) + ''.join(R(x + 334 + k * 9, 106, 7, 175.5, INSET, 2) + ''.join(R(x + 334 + k * 9, 281.5 - 6 * (j + 1), 7, 4.4, GOOD if j < 21 else ACC, 1) for j in range(int(29 * v))) for k, v in enumerate((.74, .69)))
    o += T(x + 16, 312, 'Fade', 14, TX, 600) + R(x + 62, 304, 220, 7, INSET, 3, LINE) + R(x + 62, 304, 220, 7, ACC, 3) + C(x + 282, 307.5, 10, TX) + T(x + cw - 14, 312, '100 %', 12, TX2, f='m', a='end')
    o += T(x + 16, 334, 'Sound and picture fade together', 12, TX2)
    for i, (t, k) in enumerate((('Freeze', 'F9'), ('Black out', 'F10'))):
        bx = x + 14 + i * 170
        o += R(bx, 350, 162, 50, RAISED, 8, LINE2) + T(bx + 16, 380, t, 15, TX, 600) + R(bx + 118, 365, 32, 20, INSET, 4) + T(bx + 134, 379.5, k, 11.5, TX2, f='m', a='middle')
    o += C(x + 22, 426, 4, GOOD) + T(x + 34, 430.5, 'Full screen on Display 2', 13, TX, 500) + ic('screen', x + 23, 456) + T(x + 40, 460, 'Move the picture back here', 12.5, TX2)
    o += card(x, 494, cw, 270, 'THROUGH-WIRES', '3')
    for i, (k, a, b, ga, gb, ms) in enumerate((('level', 'ADSR Out', 'Field Brightness', sine_glyph, pict_glyph, None), ('hit', 'Sequencer Step', 'Ring Spawn', sine_glyph, pict_glyph, None), ('level', 'Feedback Light', 'Filter Resonance', pict_glyph, sine_glyph, 64))):
        y = 532 + i * 76
        o += R(x + 12, y, cw - 24, 68, RAISED, 8, LINE) + C(x + 34, y + 34, 10, '#050506', STEEL, 3) + C(x + 34, y + 34, 4.6, HIT if k == 'hit' else LEVEL)
        o += ga(x + 62, y + 21) + T(x + 74, y + 25.5, a, 14, TX, 600) + gb(x + 62, y + 47) + T(x + 74, y + 51.5, '→ ' + b, 13, TX2)
        o += R(x + cw - 62, y + 24, 38, 21, ACC, 10.5) + C(x + cw - 35, y + 34.5, 8, INK) + (late(x + cw - 72, y + 34, ms, 'end') if ms else '')
    save('6-perform', w, h, o + top(w, None, 'Perform') + status(w, h, pict='Picture on Display 2'), 'kabl, Perform')


# ================================================================ 7: two more pillars, both faces side by side

def row_of_picture():
    """Brightness along the scan line of the real still, so the waveform is the picture's own."""
    from PIL import Image
    im = Image.open('out.jpg').convert('L')
    px = [im.getpixel((i, int(im.height * SCAN))) / 255 for i in range(im.width)]
    n = 6
    return [sum(px[max(0, i - n):i + n + 1]) / len(px[max(0, i - n):i + n + 1]) for i in range(0, im.width, 3)]


SCAN = .60


def wave(vals, x, y, w, h, frame=True, c=ACC):
    lo, hi = min(vals), max(vals)
    p = 'M' + 'L'.join(f'{x + 2 + (w - 4) * i / (len(vals) - 1):.1f},{y + h - 5 - (h - 10) * (v - lo) / (hi - lo):.1f}' for i, v in enumerate(vals))
    return (R(x, y, w, h, '#0B0C0D', 3, LINE2) if frame else '') + P(p, c, 1.7, extra='stroke-linejoin="round"')


def more_pillars():
    o = R(0, 0, W, H, '#0E0F11')
    vals = row_of_picture()
    import random
    rnd = random.Random(4)
    dots = [(rnd.uniform(.08, .92), rnd.uniform(.1, .9)) for _ in range(22)]
    lone = max(range(22), key=lambda i: min(math.dist(dots[i], d) for j, d in enumerate(dots) if j != i))

    def core_scan(x, y):
        q = picture(x + 12, y + 40, 246) + L(x + 12, y + 40 + 138.4 * SCAN, x + 258, y + 40 + 138.4 * SCAN, '#000', 4, 'opacity=".6"') + L(x + 12, y + 40 + 138.4 * SCAN, x + 258, y + 40 + 138.4 * SCAN, ACC, 2)
        q += G(P('M0,-6L9,0L0,6Z', fill=ACC), tr=f'translate({x + 12},{y + 40 + 138.4 * SCAN:.1f})')
        for i, (n, v, t) in enumerate((('Line', SCAN, '0.60'), ('Angle', .5, '0°'), ('Length', 1, '1.00'), ('Smooth', .35, '0.35'))):
            q += knob(x + 40 + i * 63, y + 222, 16, v, n, t, ls=11.5, vs=11)
        return q

    def core_hit(x, y):
        q = R(x + 12, y + 40, 246, 138.4, '#0B0C0D', 3, LINE2)
        for i, (a, b) in enumerate(dots):
            px, py = x + 12 + a * 246, y + 40 + b * 138.4
            if i != lone:
                q += L(px, py, px - 9 * math.cos(i), py - 9 * math.sin(i), '#FFF1DC', 1.4, 'opacity=".35"') + C(px, py, 3.4, '#FFF1DC')
        px, py = x + 12 + dots[lone][0] * 246, y + 40 + dots[lone][1] * 138.4
        q += C(px - 3.6, py, 3.6, '#fff') + C(px + 3.6, py, 3.6, '#fff') + C(px, py, 11, 'none', HIT, 1.8) + C(px, py, 18, 'none', HIT, 1.1, 'opacity=".5"')
        for i, (n, v, t) in enumerate((('Pull', .3, '0.30'), ('Bounce', .8, '0.80'), ('Size', .3, '0.12'), ('Life', .55, '8 beats'))):
            q += knob(x + 40 + i * 63, y + 222, 16, v, n, t, ls=11.5, vs=11)
        return q

    def face_s(x, y, disp_, jacks):
        q = band(x, y + 256, 270, 'sound', None) + disp_(x + 12, y + 288, 246, 62) + L(x + 8, y + 366, x + 262, y + 366)
        sep = next(i for i, j in enumerate(jacks) if j[3])
        for i, (n, c, u, out) in enumerate(jacks):
            q += jack(x + 36 + i * 66, y + 406, c, n, u)
            if i == sep:
                q += L(x + 36 + i * 66 - 33, y + 374, x + 36 + i * 66 - 33, y + 424, LINE2)
        return q

    def face_p(x, y, rows, outs):
        q = band(x, y + 256, 270, 'pict', None)
        for i, (n, v, t, k, u) in enumerate(rows):
            ry = y + 298 + i * 30
            q += (T(x + 18, ry + 4, n, 12, TX, 500) + sock(x, ry, 'pict', 5.5, u)) if k == 'pict' else bar(x, ry, 140, n, v, t, used=u)
        for i, (n, k) in enumerate(outs):
            ry = y + 298 + i * 30
            q += T(x + 252, ry + 4, n, 12, TX, 500, a='end') + sock(x + 270, ry, k, 5.5, True)
        return q

    def notes(xs, ys):
        def f(x, y, w, h):
            q = R(x, y, w, h, '#0B0C0D', 3, LINE2)
            return q + ''.join(L(x + 14 + a * 13, y + h - 6, x + 14 + a * 13, y + h - 6 - b * 46, HIT, 3, 'stroke-linecap="round"') for a, b in ((0, .7), (3, .4), (4, .9), (8, .55), (9, .3), (13, 1), (15, .5), (16.5, .8)))
        return f
    y = 232
    for x0, nm, line1, line2, core, sf, pf in (
        (60, 'SCANNER', 'Reads one line of the picture and plays it as a waveform.', 'The note is in time. Only the tone follows the picture, 64 ms behind.', core_scan,
         lambda x: face_s(x, y, lambda a, b, c, d: wave(vals, a, b, c, d), (('Pitch', NOTE, 1, 0), ('Line', LEVEL, 0, 0), ('Out', SOUND, 1, 1))) + late(x + 200, y + 266.5, 64),
         lambda x: face_p(x, y, (('Picture', 0, '', 'pict', 1), ('Line', SCAN, '0.60', 'level', 1), ('Angle', .5, '0°', 'level', 0)), (('Picture + line', 'pict'), ('Light', 'level')))),
        (740, 'COLLIDE', 'A note throws a dot in. Two dots that meet play a note.', 'The dots move with the sound, so every hit you hear is in time.', core_hit,
         lambda x: face_s(x, y, notes(0, 0), (('Throw', HIT, 1, 0), ('Pitch', NOTE, 1, 0), ('Hit', HIT, 1, 1), ('Note', NOTE, 1, 1))),
         lambda x: face_p(x, y, (('Wind', .3, '0.30', 'level', 1), ('Wind at', .7, '250°', 'level', 0), ('Dot size', .3, '0.12', 'level', 0)), (('Picture', 'pict'), ('Crowd', 'level')))),
    ):
        o += T(x0, 138, nm, 24, TX, 700, 'm', ls=1) + T(x0, 166, line1, 15, TX, 500) + T(x0, 188, line2, 14, TX2)
        for i, (side, face) in enumerate((('sound', sf), ('pict', pf))):
            x = x0 + i * 340
            o += pillar(x, y, 270, nm, 'pillar', 432) + core(x, y) + face(x)
        o += L(x0 + 276, y + 128, x0 + 334, y + 128, STEEL, 2, 'stroke-dasharray="2 6" stroke-linecap="round"') + T(x0 + 305, y + 118, 'same', 12, TX2, a='middle')
    o += R(60, 696, 1290, 148, SURF, 9, LINE) + T(80, 726, 'NOT PILLARS', 12.5, TX2, 600, 'c', ls=1)
    for i, (a, b, c) in enumerate((('ADSR, LFO, Sequencer', 'They make a signal on the sound plane.', 'One through-wire takes it to the picture.'), ('Clock', 'One beat for the whole piece, in the top strip', 'of Perform. A Beat through-wire does the rest.'),
                                   ('Echo with a trail', 'Two memories that only share three knobs.', 'Delay and Feedback on one macro do the same.'))):
        x = 80 + i * 424
        o += T(x, 760, a, 15, TX, 600) + T(x, 786, b, 13.5, TX2) + T(x, 806, c, 13.5, TX2)
    o += T(60, 62, 'Two more pillars, each from both sides. A drawing of the idea, not a screen of the program.', 15, TX2)
    save('7-more-pillars', W, H, o, 'kabl, two more pillars')


# ================================================================ 8: 27 sound modules, zoomed out

ROWS27 = [
    [('MACROS', 5, 'P'), ('CLOCK', 4, C_SEQ), ('SEQ A', 15, C_SEQ), ('SEQ B', 15, C_SEQ), ('DRUM GRID', 16, C_SEQ), ('LFO 1', 6, C_MOD), ('LFO 2', 6, C_MOD), ('LFO 3', 6, C_MOD), None],
    [('OSC BASS', 7, C_OSC), ('OSC LEAD', 7, C_OSC), ('OSC PAD', 7, C_OSC), ('WAVETABLE', 9, C_OSC), ('SHAPE', 9, 'P'), ('MIX A', 7, C_OUT), ('SVF A', 7, C_FLT), ('SVF B', 7, C_FLT), ('LADDER', 7, C_FLT), None],
    [('KICK', 5, C_OSC), ('SNARE', 5, C_OSC), ('ADSR 1', 8, C_MOD), ('ADSR 2', 8, C_MOD), ('ADSR 3', 8, C_MOD), ('VCA 1', 5, C_OUT), ('VCA 2', 5, C_OUT), None],
    [('DRIVE', 6, C_FLT), ('CHORUS', 7, C_FLT), ('DELAY', 7, C_FLT), ('REVERB', 7, C_FLT), ('MIX B', 9, C_OUT), None],
]


def dense():
    Z = .495
    o = ''
    ww = int(W / Z) + 40
    for i in range(4):
        yy = Y1 + i * 406
        for ry in (yy - 13, yy + PH + 1):
            o += R(0, ry, ww, 12, RAIL) + L(0, ry, ww, ry, '#4B4D52', 1.6)
    # the picture graph behind, big enough to have a life of its own
    def nd(x, y, t, pic):
        return R(x, y, 250, 300, SURF, 14, '#3E4148', 2) + T(x + 18, y + 34, t, 24, TX, 600) + picture(x + 2, y + 48, 246, pic) + ''.join(R(x + 22, y + 204 + k * 30, 210, 20, INSET, 5) for k in range(3)) + sock(x + 250, y + 120, 'pict', 9) + sock(x, y + 214, 'level', 8)
    gh = [(2240, 170, 'Composite', 'comp'), (2190, 560, 'Mask', 'shape'), (2560, 560, 'Feedback', 'out'), (2170, 940, 'Tint', 'field'), (2520, 960, 'Blur', 'out'), (1160, 1330, 'Ring', 'ring'), (1520, 1310, 'Warp', 'ring'), (1880, 1340, 'Mirror', 'comp')]
    g = ''
    for a, b in ((5, 6), (6, 7), (7, 3), (3, 4), (1, 2), (0, 2)):
        (ax, ay), (bx, by) = gh[a][:2], gh[b][:2]
        g += link('pict', bez(ax + 250, ay + 120, bx, by + 120, 120))
    o += G(g + ''.join(nd(*n) for n in gh), .42)
    pos = {}
    seen = 0
    for i, row in enumerate(ROWS27):
        x, y = 16, Y1 + i * 406
        for m in row:
            if not m:
                continue
            t, u, c = m
            w = u * 30
            pos[t] = (x, y, w)
            if c == 'P':
                o += R(x, y, w, PH, '#15171A', 6, STEEL, 7) + R(x, y, w, 46, 'url(#cap)', 6) + pillar_glyph(x + 24, y + 23, s=1.5) + T(x + 44, y + 32, t, 24, '#17181B', 700, 'c', ls=.6)
                o += (knob(x + 75, y + 130, 42, .62) + R(x + 3, y + 222, w - 6, 26, '#2A1E11')) if t == 'MACROS' else (R(x + 20, y + 62, 150, 150, '#0B0C0D', 5) + shape_line(x + 95, y + 137, 50, w=4) + ''.join(knob(x + 220, y + 96 + k * 76, 24, .6 - k * .3) for k in range(2)) + R(x + 3, y + 222, w - 6, 26, '#2A1E11'))
            else:
                seen += 1
                o += R(x, y, w, PH, PANEL, 3, '#45484E', 1.6) + T(x + 14, y + 36, t, 24, c, 600, 'c', ls=.6)
                if u >= 15:
                    o += ''.join(knob(x + 34 + k * (w - 68) / 7, y + 110, 18, .3 + .08 * ((k * 5) % 7)) + R(x + 21 + k * (w - 68) / 7, y + 156, 26, 15, HIT, 7) + R(x + 30 + k * (w - 68) / 7, y + 186, 7, 60, HIT, 3) for k in range(8))
                else:
                    o += R(x + 14, y + 56, w - 28, 66, '#0B0C0D', 3, LINE2)
                    o += P(f'M{x + 18},{y + 110}' + ''.join(f'L{x + 18 + (w - 36) * k / 8:.0f},{y + 110 - 46 * abs(math.sin(k * (u + i) * .9)):.0f}' for k in range(1, 9)), ACC, 2.4)
                    n = max(1, (w - 20) // 78)
                    o += ''.join(knob(x + w * (k + .5) / n, y + 186, 27, .25 + .13 * ((k * 3 + u + i) % 6)) for k in range(n))
            o += L(x + 10, y + 266, x + w - 10, y + 266, LINE, 1.6)
            x += w
    # used jacks and sound cables
    def jk(t, f, c, yy=326):
        x, y, w = pos[t]
        return (x + w * f, y + yy)
    cab = [('CLOCK', .5, 'SEQ A', .08, HIT), ('SEQ A', .8, 'OSC BASS', .3, NOTE), ('SEQ B', .75, 'SHAPE', .15, NOTE), ('SEQ B', .85, 'OSC PAD', .3, NOTE), ('LFO 1', .5, 'SVF B', .5, LEVEL), ('LFO 2', .5, 'LADDER', .5, LEVEL), ('OSC BASS', .7, 'MIX A', .2, SOUND), ('OSC LEAD', .7, 'MIX A', .35, SOUND), ('OSC PAD', .7, 'MIX A', .5, SOUND),
           ('SHAPE', .85, 'MIX A', .65, SOUND), ('MIX A', .85, 'SVF A', .25, SOUND), ('SVF A', .8, 'VCA 1', .3, SOUND), ('ADSR 1', .5, 'VCA 1', .7, LEVEL), ('ADSR 2', .2, 'VCA 2', .7, LEVEL), ('VCA 1', .5, 'DRIVE', .3, SOUND), ('DRIVE', .7, 'CHORUS', .3, SOUND), ('CHORUS', .7, 'DELAY', .3, SOUND), ('DELAY', .7, 'REVERB', .3, SOUND), ('REVERB', .7, 'MIX B', .2, SOUND),
           ('KICK', .5, 'MIX B', .4, SOUND), ('SNARE', .5, 'MIX B', .6, SOUND), ('DRUM GRID', .3, 'KICK', .3, HIT)]
    js, cs = '', ''
    for a, fa, b, fb, c in cab:
        p, q = jk(a, fa, c), jk(b, fb, c)
        cs += rc(*p, *q, c, 40)
        js += ''.join(C(*z, 15, '#1E2023', '#45484E', 1.6) + C(*z, 10, c) for z in (p, q))
    # output pillar, bottom right
    x, y, w = 2520, Y1 + 3 * 406, 370
    vx = pos['MIX B']
    p = (vx[0] + vx[2] * .85, vx[1] + 326)
    o += js + C(*p, 15, '#1E2023', '#45484E', 1.6) + C(*p, 10, SOUND) + G(cs, .5)
    o += R(x, y, w, PH, '#15171A', 6, STEEL, 7) + R(x, y, w, 46, 'url(#cap)', 6) + pillar_glyph(x + 24, y + 23, s=1.5) + T(x + 44, y + 32, 'OUTPUT', 24, '#17181B', 700, 'c', ls=.6) + picture(x + 14, y + 56, 342) + R(x + 3, y + 260, w - 6, 26, '#2A1E11')
    o += C(x + 60, y + 326, 15, '#1E2023', '#45484E', 1.6) + C(x + 60, y + 326, 10, SOUND) + G(rc(*p, x + 60, y + 326, SOUND, 60), .5)
    # through-wires: eyelets on the rails
    for t, f, k, lab, ms in (('ADSR 1', .5, 'level', 'Warp Amount', 0), ('SEQ A', .7, 'hit', 'Ring Spawn', 0), ('KICK', .75, 'hit', 'Mirror Flip', 0), ('LFO 3', .5, 'level', 'Tint Hue', 0), ('ADSR 3', .2, 'level', 'Blur Amount', 0), ('SVF B', .7, 'level', 'Feedback Light', 64)):
        hx, hy = jk(t, f, 0)
        c = LEVEL if k == 'level' else HIT
        o += C(hx, hy, 15, '#1E2023', '#45484E', 1.6) + C(hx, hy, 10, c) + rc(hx, hy, hx, hy + 58, c, d=f'M{hx},{hy}V{hy + 58}')
        o += G(hole(0, 0, k, 'pict', lab, ms=ms or None), tr=f'translate({hx:.0f},{hy + 58:.0f}) scale({1 / Z:.3f})')
    assert seen == 27, seen
    body = R(0, 48, W, H, RACK) + G(o, tr=f'translate(0,{48 - 48 * Z:.2f}) scale({Z})')
    save('8-dense', W, H, body + top(W, 'sound', title='Night Drive').replace('100 %', '50 %') + foot(W, H, '27 sound modules, 3 pillars, 8 picture nodes'), 'kabl, a dense patch')


# ================================================================ 9: both planes flat, on a large screen

def split():
    w, h, z = 2560, 1440, .81
    vw = 1200
    o = R(0, 0, w, h, '#0B0C0D')
    snd = R(0, 48, W + 60, 828, RACK) + rails(W + 60) + ''.join(screwed(*m) for m in MODS) + rack_fronts() + p_macros('sound') + p_shape('sound') + p_output('sound') + rack_cables() + holes('sound')
    pic = R(0, 48, W + 60, 828, '#0E0F11') + R(0, 48, W + 60, 828, 'url(#dots)') + pict_wires() + nodes() + p_macros('pict') + p_shape('pict') + p_output('pict') + holes('pict')
    hh = 828 * z
    y1, y2 = 48, 48 + hh + 26
    o += f'<clipPath id="vp"><rect x="0" y="48" width="{vw / z:.0f}" height="828"/></clipPath>'
    o += G(G(pic, extra='clip-path="url(#vp)"'), tr=f'translate(0,{y1 - 48 * z:.1f}) scale({z})') + G(G(snd, extra='clip-path="url(#vp)"'), tr=f'translate(0,{y2 - 48 * z:.1f}) scale({z})')
    o += R(0, y1 + hh, vw, 26, '#1B1C1F') + L(0, y1 + hh, vw, y1 + hh, PICT, 2) + L(0, y2, vw, y2, SOUND, 2)
    for px, _, pw in (MAC, SHP, OUT):
        o += R(px * z, y1 + hh - 1, pw * z, 28, STEEL, extra='opacity=".75"')
    for (hx, hy), c, dsh in ((H_ADSR, LEVEL, ''), (H_STEP, HIT, ''), (H_LIGHT, LEVEL, 'stroke-dasharray="7 5"')):
        o += L(hx * z, y1 + hh, hx * z, y2, c, 4, dsh)
    o += T(vw - 14, y1 + 26, 'PICTURE', 16, PICT, 700, 'c', a='end', ls=2) + T(vw - 14, y2 + 34, 'SOUND', 16, SOUND, 700, 'c', a='end', ls=2)
    o += R(vw, 48, 1, h, LINE2)
    pw = w - vw - 48
    o += picture(vw + 24, 72, pw) + T(vw + 24, 72 + pw * 9 / 16 + 34, 'Output', 18, TX, 600) + T(vw + 96, 72 + pw * 9 / 16 + 34, 'drag the edge to resize, or send it to Display 2', 15, TX2)
    y = 72 + pw * 9 / 16 + 64
    cx, cw = vw + 24, (pw - 24) / 2
    # what is selected, seen on both planes
    o += R(cx, y, pw, h - 24 - 24 - y, SURF, 10, LINE) + T(cx + 24, y + 36, 'SHAPE', 18, TX, 700, 'm', ls=1) + T(cx + 100, y + 35, 'selected on both planes', 15, TX2)
    o += scope(cx + 24, y + 62, cw - 40, 330, lw=3.4) + T(cx + 24, y + 424, 'Heard', 16, SOUND, 600) + T(cx + 24, y + 450, 'Pitch and Pluck from Sequencer, Out to Mixer', 15, TX2)
    mx = cx + cw + 24
    o += R(mx, y + 62, 330, 330, '#0B0C0D', 4, LINE2) + shape_line(mx + 165, y + 227, 110, w=4) + T(mx, y + 424, 'Seen', 16, PICT, 600) + T(mx, y + 450, 'Push from Field Light, Picture to Composite', 15, TX2)
    for i, (n, v, t) in enumerate((('Tension', .62, '0.62'), ('Damping', .24, '0.24'), ('Force', .55, '0.55'), ('Corners', .4, '5'))):
        o += knob(mx + 404 + (i % 2) * 128, y + 122 + (i // 2) * 176, 36, v, n, t, ls=15, vs=14)
    save('9-large-screen', w, h, o + top(w, 'both') + status(w, h, ''), 'kabl, both planes on a large screen')


if __name__ == '__main__':
    measure()
    flat_sound(), flat_picture(), both(), open_pillar(), through(), perform(), more_pillars(), dense(), split()
