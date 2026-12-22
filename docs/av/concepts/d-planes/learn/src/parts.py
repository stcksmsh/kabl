"""Drawing parts copied from ../../src/gen.py. Changed: every module can stand anywhere, and pillars take their state from CFG."""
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
    o = picture(x + 10, y + 38, 230, CFG.get('pic', 'out'))
    for i, v in enumerate(CFG.get('levels', (.74, .69))):
        o += R(x + 247 + i * 8, y + 38, 5.5, 129, INSET, 1) + ''.join(R(x + 247 + i * 8, y + 38 + 129 - 5.4 * (k + 1), 5.5, 4, GOOD if k < 17 else ACC, .5) for k in range(int(24 * v)))
    o += T(x + 12, y + 189, 'Fade', 12, TX, 600) + R(x + 50, y + 182, 150, 6, INSET, 3, LINE) + R(x + 50, y + 182, 150, 6, ACC, 3) + C(x + 200, y + 185, 7.5, TX) + T(x + 260, y + 189, '100 %', 11, TX2, f='m', a='end')
    return o


def moves(x, y):
    o = T(x + 11, y, 'Bloom moves', 11, TX2)
    for i, (g, t) in enumerate(((sine_glyph, 'Filter Cutoff'), (pict_glyph, 'Field Scale'))):
        o += g(x + 18, y + 17 + i * 20) + T(x + 31, y + 21 + i * 20, t, 11.5, TX, 500)
    return o


S = {}  # socket and jack positions, filled while drawing
CFG = {}  # what differs per scene: shape_out, shape_pict, push, out_snd, out_pic, pic, levels, note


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
        o += band(x, y + 192, w, side, CFG.get('shape_pict', 'to Composite'))
        o += scope(x + 12, y + 221, 138, 56) + knob(x + 180, y + 249, 14, .5, 'Tune', '+0 st', ls=11, vs=10.5) + knob(x + 236, y + 249, 14, .7, 'Level', '-3 dB', ls=11, vs=10.5)
        o += L(x + 8, y + 289, x + w - 8, y + 289) + L(x + 190, y + 296, x + 190, y + 350, LINE2)
        for n, dx, c, u in (('Pitch', 30, NOTE, 1), ('Pluck', 82, HIT, 1), ('Push', 134, LEVEL, 0), ('Out', 228, SOUND, 1)):
            S['shp.' + n] = (x + dx, y + 328)
            o += jack(*S['shp.' + n], c, n, u)
        return o
    o += band(x, y + 192, w, side, CFG.get('shape_out', 'to Mixer'))
    rows = (('Push', .44, '0.44', (.1, .7)) if CFG.get('push', True) else ('Push', 0, '0.00', None), ('Push at', .94, '340°', None), ('Size', .5, '0.50', None), ('Width', .2, '0.05', None), ('Hue', .1, '32°', None))
    for i, (n, v, t, dr) in enumerate(rows):
        S['shpp.' + n] = (x, y + 231 + i * 27)
        o += bar(x, y + 231 + i * 27, 146, n, v, t, driven=dr, halo=halo and not dr)
    o += picture(x + 156, y + 221, 104, 'shape') + T(x + w - 18, y + 308, 'Picture', 12, TX, 500, a='end') + sock(x + w, y + 304, 'pict', 5.5)
    S['shpp.Picture'] = (x + w, y + 304)
    if not CFG.get('push', True):
        return o
    return o + late(x + w - 10, y + 340, 64, 'end') + T(x + 197 - 9, y + 344, 'Push', 11, TX2, a='end')


def p_output(side, sel=False, note=None):
    x, y, w = OUT
    o = pillar(x, y, w, 'OUTPUT', 'out', sel=sel) + core_output(x, y)
    if note:
        o += R(x + 16, y + 44, tw(note, 11.5) + 18, 22, '#08090A', 5, LEVEL) + T(x + 25, y + 59, note, 11.5, TX, 600)
    o += band(x, y + 204, w, side, CFG.get('out_pic', 'from Feedback') if side == 'sound' else CFG.get('out_snd', 'from VCA'))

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


def rails(w=W, rows=2, x0=0):
    o = ''
    for i in range(rows):
        y = Y1 + i * 406
        for ry in (y - 13, y + PH + 1):
            o += R(x0, ry, w, 12, RAIL) + L(x0, ry, x0 + w, ry, '#4B4D52', 1) + ''.join(C(x0 + 31 + 30 * k, ry + 6.5, 2.1, HOLE) for k in range(int(w / 30)))
    return o



def lay(x, y, key, jacks):
    o = ''
    for n, dx, dy, c, u in jacks:
        S[f'{key}.{n}'] = (x + dx, y + dy)
        o += jack(x + dx, y + dy, c, n, u)
    return o


def m_adsr(x, y):
    o = screwed(x, y, 240) + name(x, y, 'ADSR ENVELOPE', 'env.adsr', C_MOD) + env_display(x + 12, y + 56, 216, 62)
    for i, (n, v, t) in enumerate((('Attack', .22, '8 ms'), ('Decay', .45, '240 ms'), ('Sustain', .6, '0.60'), ('Release', .5, '420 ms'))):
        o += knob(x + 35 + i * 57, y + 174, 20, v, n, t)
    return o + L(x + 8, y + 262, x + 232, y + 262) + lay(x, y, 'adsr', (('Gate', 80, 293, HIT, 1), ('Out', 24, 340, LEVEL, 1)))


def m_seq(x, y):
    o = screwed(x, y, 450) + name(x, y, 'SEQUENCER', 'seq · A', C_SEQ) + T(x + 236, y + 27, 'PLAY', 11, TX2, f='m')
    o += ''.join((R(x + 274 + i * 26, y + 14, 20, 18, ACC if i == 0 else 'none', 9) + T(x + 284 + i * 26, y + 27, t, 11, INK if i == 0 else TX2, 600, 'm', a='middle')) for i, t in enumerate('ABCD'))
    for i, st in enumerate(STEPS):
        cx, on = x + 36 + i * 54, i == NOW and not CFG.get('stopped')
        o += T(cx, y + 78, i + 1, 11, TX if on else TX2, 600 if on else 400, 'm', a='middle') + knob(cx, y + 112, 18, .5 + st / 48, None, f'+{st} st', vs=10.5)
        o += R(cx - 13, y + 160, 26, 14, HIT, 7) + R(cx - 3, y + 186, 6, 66, INSET, 3) + R(cx - 3, y + 186 + (0 if i % 4 == 0 else 16), 6, 66 - (0 if i % 4 == 0 else 16), HIT, 3)
        if on:
            o += R(cx - 24, y + 58, 48, 204, 'none', 6, HIT, 1.2, 'opacity=".6"')
    o += L(x + 8, y + 284, x + 442, y + 284) + L(x + 268, y + 294, x + 268, y + 350, LINE2)
    return o + lay(x, y, 'seq', (('Clock', 32, 328, HIT, 0), ('Reset', 82, 328, HIT, 0), ('Step', 314, 328, HIT, CFG.get('step', 1)), ('Gate', 352, 328, HIT, 1), ('Pitch', 390, 328, NOTE, 1), ('Vel', 427, 328, LEVEL, 0)))


def m_osc(x, y):
    o = screwed(x, y, 210) + name(x, y, 'VA OSCILLATOR', 'osc.va', C_OSC) + R(x + 12, y + 56, 186, 62, '#0B0C0D', 3, LINE2) + P(f'M{x + 18},{y + 112}L{x + 104},{y + 62}V{y + 112}L{x + 190},{y + 62}V{y + 112}', ACC, 1.8)
    o += knob(x + 44, y + 170, 23, .40, 'Frequency', '262 Hz') + knob(x + 108, y + 174, 16, .5, 'Fine', '+0 ct') + knob(x + 166, y + 174, 16, .5, 'Width', '50 %') + seg(x + 37, y + 226, ('SIN', 'TRI', 'SAW', 'SQR'), 2)
    return o + L(x + 8, y + 262, x + 202, y + 262) + lay(x, y, 'osc', (('Pitch', 28, 293, NOTE, 1), ('Sync', 84, 293, HIT, 0), ('Out', 28, 340, SOUND, 1), ('Stereo', 84, 340, SOUND, 0)))


def m_mix(x, y):
    o = screwed(x, y, 120) + name(x, y, 'MIXER', 'mixer', C_OUT) + R(x + 12, y + 56, 96, 62, '#0B0C0D', 3, LINE2)
    for i, v in enumerate((8, 6)):
        o += ''.join(R(x + 30 + i * 38, y + 111 - k * 6, 20, 4.2, (ACC if k > 6 else GOOD) if k < v else '#26282C', 1) for k in range(9))
    o += knob(x + 34, y + 174, 17, .7, 'Osc', '0.80') + knob(x + 86, y + 174, 17, .55, 'Shape', '0.65') + L(x + 8, y + 262, x + 112, y + 262)
    return o + lay(x, y, 'mix', (('In 1', 30, 293, SOUND, 1), ('In 2', 90, 293, SOUND, 1), ('Out', 30, 340, SOUND, 1)))


def m_flt(x, y):
    o = screwed(x, y, 210) + name(x, y, 'SVF FILTER', 'filter.svf', C_FLT) + R(x + 12, y + 56, 186, 62, '#0B0C0D', 3, LINE2)
    d = f'M{x + 15},{y + 82}H{x + 90}C{x + 112},{y + 82} {x + 118},{y + 62} {x + 130},{y + 74}S{x + 150},{y + 113} {x + 166},{y + 114}H{x + 194}'
    o += P(d + f'V{y + 118}H{x + 15}Z', fill='url(#tr)') + P(d, ACC, 1.8)
    o += knob(x + 56, y + 174, 25, .46, 'Cutoff', '1.00 kHz', (.46, .62, LEVEL)) + knob(x + 152, y + 174, 23, .3, 'Resonance', '0.30', (.3, .55, LEVEL)) + L(x + 8, y + 262, x + 202, y + 262)
    return o + lay(x, y, 'flt', (('In', 28, 293, SOUND, 1), ('Cut CV', 84, 293, LEVEL, 1), ('Res CV', 140, 293, LEVEL, 1), ('LP', 28, 340, SOUND, 1), ('BP', 74, 340, SOUND, 0), ('HP', 180, 340, SOUND, 0)))


def m_vca(x, y):
    o = screwed(x, y, 150) + name(x, y, 'VCA', 'vca', C_OUT) + knob(x + 75, y + 142, 29, .8, 'Gain', '0.85', ls=11.5, vs=12) + seg(x + 41, y + 226, ('LIN', 'EXP'), 0)
    return o + L(x + 8, y + 262, x + 142, y + 262) + lay(x, y, 'vca', (('In', 34, 293, SOUND, 1), ('CV', 104, 293, LEVEL, 1), ('Out', 34, 340, SOUND, 1)))


def wire(a, b, c, sag=40, d=None):
    return rc(*S[a], *S[b], c, sag, d)


def b2(a, b, d=None):
    return bez(*S[a], *S[b], d)


def dimmed(fn, op=.30):
    """The rack as it shows behind the picture plane: titles only, faint."""
    kit.TEXT[0] = 1
    o = fn()
    kit.TEXT[0] = 2
    return G(o, op)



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


def canvas(y=48):
    return R(0, y, W, H, '#0E0F11') + R(0, y, W, H, 'url(#dots)')
