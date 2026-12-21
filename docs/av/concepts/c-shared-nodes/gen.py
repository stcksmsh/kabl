"""Writes the static mockup HTML files. Run in this folder: python3 gen.py"""
from kit import *

W, H = 1440, 900
DX = 1056  # left edge of the drawer; the same in Rack and Graph


# ================================================================ drawer (identical in both views)

def rng(x, y, w, lo, hi, c, now):
    o = R(x, y, w, 6, INSET, 3, LINE) + R(x + lo * w, y, (hi - lo) * w, 6, c, 3, extra='opacity=".55"')
    for v in (lo, hi):
        o += R(x + v * w - 3, y - 4, 6, 14, TX, 2)
    return o + C(x + now * w, y + 3, 4, c, PANEL, 1.5)


def meter(x, y, kind, v):
    c = LEVEL if kind == 'level' else HIT
    if kind == 'hit':
        return ''.join(R(x + i * 7, y - 5, 5, 10, c if i == NOW else RAISED, 1) for i in range(8))
    return R(x, y - 3, 54, 6, INSET, 3, LINE) + R(x, y - 3, 54 * v, 6, c, 3)


ROWS = [('level', 'Bloom', 'Macros', 'Field', 'Scale', .62), ('level', 'Out', 'ADSR Envelope', 'Field', 'Brightness', .60), ('hit', 'Step', 'Sequencer', 'Ring', 'Spawn', 1)]


def drawer(what='final', bright=.95, selrow=1, rows=ROWS, tabs='Picture', badge='Live', body='adsr', other='Open in Graph', count=None):
    x = DX
    o = R(x, 48, 340, H - 72, BAR) + L(x + .5, 48, x + .5, H - 24, LINE)
    tx = x + 14
    for t in ('Picture', 'Routing', 'Explain', 'Inspect'):
        on = t == tabs
        o += T(tx, 72, t, 12.5, TX if on else TX2, 600 if on else 500)
        w = tw(t, 12.5) + 2
        if on:
            o += R(tx, 80, w, 2, ACC)
        tx += w + 24
    o += ic('close', x + 322, 68)
    o += picture(x + 14, 96, 312, what, bright, 5)
    bc = ACC if badge == 'Preview' else GOOD
    bw = tw(badge, 11) + 24
    o += R(x + 22, 104, bw, 20, '#08090A', 5, extra='opacity=".82"') + C(x + 32, 114, 3.2, bc) + T(x + 40, 118, badge, 11, TX, 600)
    o += pict_glyph(x + 21, 291) + T(x + 34, 295, 'Video Out', 13, TX, 600)
    o += R(x + 170, 278, 156, 26, RAISED, 7, LINE2) + ic('full', x + 184, 291) + T(x + 199, 295, 'Show on Display 2', 11.5, TX, 500)
    y = 334
    o += T(x + 14, y, 'WHAT MOVES IT', 12, TX2, 600, 'c', ls=.9) + T(x + 326, y, count or f'{len(rows)} links', 11, TX3, f='m', a='end')
    y += 10
    for i, (k, out, mod, node, par, v) in enumerate(rows):
        new = mod.startswith('+')
        o += R(x + 10, y, 320, 44, SURF if i != selrow else '#241D13', 7, ACC if i == selrow else LINE, 1.4 if i == selrow else 1, 'stroke-dasharray="5 4"' if new else '')
        o += sock(x + 27, y + 22, k, 5)
        o += T(x + 42, y + 18.5, mod.lstrip('+'), 12.5, TX, 600) + T(x + 42, y + 34.5, out, 11, TX2, f='m')
        o += T(x + 150, y + 26, '→', 13, TX3) + T(x + 172, y + 18.5, node, 12.5, TX, 600) + T(x + 172, y + 34.5, par, 11, TX2, f='m')
        o += T(x + 318, y + 26, 'on release', 11, ACC, a='end') if new else meter(x + 264, y + 22, k, v)
        y += 50
    y += 18
    if body == 'adsr':
        o += T(x + 14, y, 'SELECTED', 12, TX2, 600, 'c', ls=.9) + T(x + 326, y, other + '   Ctrl G', 11, ACC, a='end', extra='xml:space="preserve"')
        o += T(x + 14, y + 24, 'ADSR ENVELOPE', 13.5, C_MOD, 600, 'm', ls=.5) + T(x + 326, y + 24, 'env.adsr · #4', 11, TX2, f='m', a='end')
        y += 36
        o += R(x + 10, y, 320, 112, SURF, 7, LINE) + pict_glyph(x + 27, y + 20) + T(x + 40, y + 24.5, 'Field Brightness', 12.5, TX, 600)
        o += R(x + 288, y + 11, 32, 18, ACC, 9) + C(x + 311, y + 20, 7, INK)
        o += T(x + 20, y + 55, 'Range', 12, TX2) + rng(x + 84, y + 48, 156, .2, .9, LEVEL, .62) + T(x + 320, y + 55, '20 – 90 %', 11, TX, f='m', a='end')
        o += T(x + 20, y + 89, 'Smooth', 12, TX2) + R(x + 84, y + 82, 156, 6, INSET, 3, LINE) + R(x + 84, y + 82, 30, 6, ACC, 3) + C(x + 114, y + 85, 7, TX) + T(x + 320, y + 89, '40 ms', 11, TX, f='m', a='end')
        y += 120
        for g, t, v in ((sine_glyph, 'VCA CV', 'amount 1.00'), (sine_glyph, 'Gate from Sequencer', 'Gate')):
            o += R(x + 10, y, 320, 34, SURF, 7, LINE) + g(x + 27, y + 17) + T(x + 40, y + 21.5, t, 12.5, TX, 600) + T(x + 320, y + 21, v, 11, TX2, f='m', a='end')
            y += 40
    elif body == 'new':
        o += T(x + 14, y, 'NEW LINK', 12, TX2, 600, 'c', ls=.9)
        o += R(x + 10, y + 12, 320, 112, SURF, 7, LINE) + pict_glyph(x + 27, y + 32) + T(x + 40, y + 36.5, 'Field Brightness', 12.5, TX, 600)
        y += 12
        o += T(x + 20, y + 55, 'Range', 12, TX2) + rng(x + 84, y + 48, 156, .2, .9, LEVEL, .62) + T(x + 320, y + 55, '20 – 90 %', 11, TX, f='m', a='end')
        o += T(x + 20, y + 89, 'Smooth', 12, TX2) + R(x + 84, y + 82, 156, 6, INSET, 3, LINE) + C(x + 86, y + 85, 7, TX) + T(x + 320, y + 89, '0 ms', 11, TX, f='m', a='end')
        o += T(x + 14, y + 140, 'The picture already shows this link.', 12, TX2) + T(x + 14, y + 158, 'Let go to keep it, Esc to leave it out.', 12, TX2)
    return o


# ================================================================ rack

def rk_panel(x, y, w, title, kind, c, sel=False, h=362):
    o = R(x, y, w, h, PANEL, 2, '#45484E') + screws(x, y, w, h)
    if sel:
        o += R(x - 2.5, y - 2.5, w + 5, h + 5, 'none', 4, ACC, 2.4)
    return o + T(x + 13, y + 27, title, 14, c, 600, 'm', ls=.8) + T(x + 13, y + 45, kind, 11.5, TX2, f='m')


def jack(x, y, c, label, used=False):
    o = T(x, y - 19, label, 11, TX, 500, a='middle') + C(x, y, 11.5, '#1E2023', '#45484E')
    return o + (C(x, y, 7.5, c, '#0B0C0D', 1.5) + C(x, y, 3, '#000', extra='opacity=".35"') if used else C(x, y, 6.5, '#060607', c, 2))


def rc(x1, y1, x2, y2, c, sag=60, d=None):
    my = max(y1, y2) + sag
    dx = (x2 - x1)
    d = d or f'M{x1},{y1}C{x1 + dx * .12},{my} {x2 - dx * .12},{my} {x2},{y2}'
    return P(d, '#000', 9, extra='opacity=".45"') + P(d, c, 5.4) + P(d, '#fff', 1.4, extra='opacity=".28"')


def seg(x, y, opts, on, w=34, f='m'):
    o = R(x, y, w * len(opts), 19, INSET, 4)
    for i, t in enumerate(opts):
        if i == on:
            o += R(x + i * w, y, w, 19, ACC, 4)
        o += T(x + i * w + w / 2, y + 13.5, t, 11, INK if i == on else TX2, 600 if i == on else 400, f, a='middle')
    return o


def rack_view(sel=True):
    o = R(0, 48, W, H, RACK)
    for y in (55, 427, 449, 821, 843):
        o += R(0, y, DX, 9, RAIL) + L(0, y, DX, y, '#5A5B5E', 1) + ''.join(C(16 + 29 * i, y + 5, 2, HOLE) for i in range(36))
    r1, r2, J1, J2 = 64, 458, 340, 0
    # row 1
    o += rk_panel(16, r1, 128, 'CLOCK', 'clock · #1', C_SEQ)
    o += knob(80, 182, 28, .42, 'BPM', '124.0', ls=11.5, vs=12) + knob(80, 280, 19, 0, 'Swing', '0 %')
    o += L(24, 364, 136, 364) + jack(48, 401, HIT, 'Gate', True) + jack(110, 401, HIT, 'Reset')
    x = 146
    o += rk_panel(x, r1, 590, 'SEQUENCER', 'seq · #2 · A', C_SEQ)
    o += T(x + 236, 91, 'PLAY', 11, TX2, f='m') + ''.join((R(x + 274 + i * 26, 78, 20, 18, ACC if i == 0 else 'none', 9) + T(x + 284 + i * 26, 91, t, 11, INK if i == 0 else TX2, 600, 'm', a='middle')) for i, t in enumerate('ABCD'))
    o += knob(x + 58, 182, 21, .95, 'Length', '8 steps') + knob(x + 58, 280, 21, .5, 'Gate length', '50 %') + L(x + 114, 124, x + 114, 350)
    for i, st in enumerate(STEPS):
        cx = x + 148 + i * 56
        on = i == NOW
        o += C(cx, 132, 3.5, HIT if on else '#3A3C41') + T(cx, 152, i + 1, 11, TX if on else TX2, 600 if on else 400, 'm', a='middle')
        o += knob(cx, 186, 19, .5 + st / 48, None, f'+{st} st', vs=10.5) + R(cx - 14, 252, 28, 15, HIT, 7.5) + R(cx - 3, 276, 6, 60, INSET, 3) + R(cx - 3, 276 + (0 if i % 4 == 0 else 14), 6, 60 - (0 if i % 4 == 0 else 14), HIT, 3)
        if on:
            o += R(cx - 25, 121, 50, 222, 'none', 6, HIT, 1.2, 'opacity=".55"')
    o += L(x + 8, 364, x + 582, 364)
    sj = {'Clock': x + 32, 'Reset': x + 92, 'Step': x + 366, 'Gate': x + 426, 'Pitch': x + 486, 'Vel': x + 546}
    for n, c in (('Clock', HIT), ('Reset', HIT), ('Step', HIT), ('Gate', HIT), ('Pitch', NOTE), ('Vel', LEVEL)):
        o += jack(sj[n], 401, c, n, n not in ('Reset', 'Vel'))
    x = 738
    o += rk_panel(x, r1, 306, 'MACROS', 'macro · #3', C_MOD)
    for i in range(8):
        cx, cy = x + 42 + (i % 4) * 74, 172 + (i // 4) * 104
        o += knob(cx, cy, 24, .62, 'Bloom', '62 %', ls=12, vs=12, lw=600) if i == 0 else knob(cx, cy, 20, 0, f'M{i + 1}', '0 %', dim=True)
    o += L(x + 8, 364, x + 298, 364)
    mj = [x + 27 + i * 36 for i in range(8)]
    for i in range(8):
        o += jack(mj[i], 401, LEVEL, 'Bloom' if i == 0 else f'M{i + 1}', i == 0)
    # row 2
    o += rk_panel(16, r2, 218, 'VA OSCILLATOR', 'osc.va · #5', C_OSC)
    o += R(28, 514, 194, 62, '#0B0C0D', 3, LINE2) + P('M34,570L124,520V570L214,520V570', ACC, 1.8)
    o += knob(66, 628, 25, .40, 'Frequency', '262 Hz') + knob(130, 632, 17, .5, 'Fine', '+0 ct') + knob(190, 632, 17, .5, 'Width', '50 %') + seg(57, 684, ('SIN', 'TRI', 'SAW', 'SQR'), 2)
    o += L(24, 716, 226, 716)
    o += rk_panel(236, r2, 218, 'SVF FILTER', 'filter.svf · #6', C_FLT)
    o += R(248, 514, 194, 62, '#0B0C0D', 3, LINE2) + P('M252,536H330C352,536 360,532 372,548S398,570 412,570H438', ACC, 1.8) + P('M252,536H330C352,536 360,532 372,548S398,570 412,570H438V576H252Z', fill='url(#tr)')
    o += knob(292, 632, 27, .46, 'Cutoff', '1.00 kHz', (.46, .62, LEVEL), vs=11.5) + knob(392, 632, 25, .3, 'Resonance', '0.30')
    o += L(244, 716, 446, 716)
    x = 456
    o += rk_panel(x, r2, 244, 'ADSR ENVELOPE', 'env.adsr · #4', C_MOD, sel) + seg(x + 160, r2 + 14, ('CONT', 'KEY'), 0, 36)
    o += env_display(x + 12, 514, 220, 62)
    for i, (n, v, t) in enumerate((('Attack', .22, '8 ms'), ('Decay', .45, '240 ms'), ('Sustain', .6, '0.60'), ('Release', .5, '420 ms'))):
        o += knob(x + 35 + i * 58, 632, 20, v, n, t)
    o += L(x + 8, 716, x + 236, 716)
    o += rk_panel(702, r2, 176, 'VCA', 'vca · #7', C_OUT) + knob(790, 616, 31, .8, 'Gain', '0.85', ls=11.5, vs=12) + seg(756, 684, ('LIN', 'EXP'), 0) + L(710, 716, 870, 716)
    o += rk_panel(880, r2, 164, 'OUTPUT', 'out · #8', C_OUT) + ''.join(C(962, 560, r, 'none', '#8A8883', 1.3) for r in (10, 21, 32, 43)) + knob(962, 664, 20, .7, 'Level', '0.0 dB') + L(888, 716, 1036, 716)
    for a in ([(52, 'Pitch', NOTE, 1), (112, 'Sync', HIT, 0)], [(272, 'In', SOUND, 1), (332, 'Cut CV', LEVEL, 1), (392, 'Res CV', LEVEL, 0)], [(490, 'Gate', HIT, 1)], [(740, 'In', SOUND, 1), (800, 'CV', LEVEL, 1)], [(962, 'In', SOUND, 1)]):
        for (cx, n, c, u) in a:
            o += jack(cx, 751, c, n, u)
    for a in ([(52, 'Out', SOUND, 1), (112, 'Stereo', SOUND, 0)], [(272, 'LP', SOUND, 1), (322, 'BP', SOUND, 0), (372, 'HP', SOUND, 0), (422, 'Notch', SOUND, 0)], [(490, 'Out', LEVEL, 1)], [(740, 'Out', SOUND, 1)]):
        for (cx, n, c, u) in a:
            o += jack(cx, 798, c, n, u)
    # cables
    far = rc(48, 401, sj['Clock'], 401, HIT, 44) + rc(sj['Pitch'], 401, 52, 751, NOTE, -190) + rc(mj[0], 401, 332, 751, LEVEL, -150)
    far += rc(52, 798, 272, 751, SOUND, 44) + rc(272, 798, 740, 751, SOUND, 50) + rc(740, 798, 962, 751, SOUND, 42)
    o += G(far, .30) + rc(572, 401, 490, 751, HIT, d='M572,401C573,452 558,460 530,460H484C466,460 463,472 463,500C463,640 474,690 490,751') + rc(490, 798, 800, 751, LEVEL, 34)

    def hang(cx, jy, ty, c, text, hot=False, dx=0):
        return P(f'M{cx},{jy}V{ty}', '#000', 8, extra='opacity=".45"') + P(f'M{cx},{jy}V{ty}', c, 5) + tag(cx - 14 + dx, ty, 'pict', text, hot)
    o += hang(sj['Step'], 401, 431, HIT, 'Ring Spawn', dx=-62)
    o += hang(mj[0], 401, 431, LEVEL, 'Field Scale')
    o += hang(490, 798, 826, LEVEL, 'Field Brightness', sel, dx=-20)
    return o


# ================================================================ graph

def plate(x, y, w, h, title, kind, c, sel=False, shadow=True):
    """A shared module: the same faceplate as in the rack (screws, printed name), cut down to node size."""
    o = G(R(x, y, w, h, PANEL, 2, '#5A5D63'), extra='filter="url(#sh)"' if shadow else '')
    o += screws(x, y, w, h, 2.8, 6.5)
    if sel:
        o += R(x - 2.5, y - 2.5, w + 5, h + 5, 'none', 4, ACC, 2.4)
    return o + T(x + 14, y + 22, title, 13, c, 600, 'm', ls=.7) + T(x + 14, y + 37, kind, 11, TX2, f='m')


def outrow(x, y, w, name, kind, used=True, halo=False, val=None):
    o = T(x + w - 16, y + 4, name, 12, TX if used else TX2, 500, a='end') + sock(x + w, y, kind, 5.5, used, halo)
    return o


def n_macros(x, y, hot=False):
    w, h = 210, 164
    o = plate(x, y, w, h, 'MACROS', 'macro · #3', C_MOD)
    o += knob(x + 48, y + 84, 25, .62, None, None) + T(x + 48, y + 124, '62 %', 12, TX2, f='m', a='middle')
    o += outrow(x, y + 84, w, 'Bloom', 'level') + T(x + w - 16, y + 106, '+7 unused', 11, TX3, a='end')
    return o + tag(x + 10, y + h - 26, 'sound', 'Filter Cutoff'), (x + w, y + 84), h


def n_adsr(x, y, sel=False, tags=True, halo=False, used=True):
    w, h = 210, 228
    o = plate(x, y, w, h, 'ADSR ENVELOPE', 'env.adsr · #4', C_MOD, sel)
    o += env_display(x + 12, y + 46, w - 24, 44)
    for i, (n, v, t) in enumerate((('Attack', .22, '8 ms'), ('Decay', .45, '240 ms'), ('Sustain', .6, '0.60'), ('Release', .5, '420 ms'))):
        o += knob(x + 30 + i * 50, y + 126, 14, v, n, t, ls=11, vs=10.5)
    o += outrow(x, y + 178, w, 'Out', 'level', used, halo)
    o += T(x + 14, y + 182, 'Gate ← Sequencer', 11, TX2)
    return o + tag(x + 10, y + h - 27, 'sound', 'VCA CV'), (x + w, y + 178), h


def n_seq(x, y, name='SEQUENCER', kind='seq · #2 · A', tags=('Osc Pitch', 'ADSR Gate')):
    w, h = 210, 170
    o = plate(x, y, w, h, name, kind, C_SEQ)
    for i, st in enumerate(STEPS):
        cx = x + 14 + i * 23
        o += R(cx, y + 46, 20, 40, INSET, 2) + R(cx, y + 86 - 8 - st * 2.4, 20, 8 + st * 2.4, HIT, 2, extra=f'opacity="{1 if i == NOW else .5}"') + R(cx, y + 90, 20, 7, HIT, 3.5, extra=f'opacity="{1 if i == NOW else .5}"')
        if i == NOW:
            o += R(cx - 2.5, y + 43, 25, 57, 'none', 4, TX, 1.4)
    o += outrow(x, y + 118, w, 'Step', 'hit') + T(x + 14, y + 122, '+3 unused by picture', 11, TX3)
    tx = x + 10
    for t in tags:
        ww = 31 + tw(t, 11)
        o += tag(tx, y + h - 27, 'sound', t, w=ww)
        tx += ww + 5
    return o, (x + w, y + 118), h


def prow(x, y, w, label, v, txt, kind='level', driven=None, halo=False, plain=False):
    """One parameter: Blender-style bar with its own input socket."""
    c = LEVEL if kind == 'level' else HIT
    o = R(x + 13, y - 11, w - 25, 22, INSET, 4, c if (driven or halo) else LINE, 1.6 if halo else 1)
    if kind == 'level' and not plain:
        if driven:
            lo, hi = driven
            o += R(x + 14 + lo * (w - 27), y - 10, (hi - lo) * (w - 27), 20, c, 3, extra='opacity=".30"')
            o += R(x + 14 + v * (w - 27) - 1, y - 10, 2.5, 20, c)
        else:
            o += R(x + 14, y - 10, v * (w - 27), 20, '#30333A', 3)
    o += T(x + 21, y + 4, label, 12, TX, 500) + T(x + w - 20, y + 4, txt, 11, TX if driven else TX2, f='m', a='end')
    return o + sock(x, y, kind, 5, bool(driven), halo)


def vnode(x, y, w, name, kind, pic, rows, sel=False, out=True, bright=1.0, dim=False):
    """A video node: flat rounded card, its own live picture on top. rows: (label, v, txt, kind, driven, halo)."""
    ph = w * 9 / 16
    h = 32 + ph + 12 + 28 * len(rows) + 4
    o = G(R(x, y, w, h, SURF, 9, LINE2), extra='filter="url(#sh)"')
    if sel:
        o += R(x - 2.5, y - 2.5, w + 5, h + 5, 'none', 11, ACC, 2.4)
    o += T(x + 13, y + 21, name, 13.5, TX, 600) + T(x + w - 13, y + 21, kind, 11, TX3, f='m', a='end')
    o += picture(x + .5, y + 32, w - 1, pic, bright)
    s = {'out': (x + w, y + 32 + ph / 2)}
    ry = y + 32 + ph + 24
    for r in rows:
        label, v, txt, k, driven, halo = r
        if k == 'pict':
            o += T(x + 16, ry + 4, label, 12, TX, 500) + T(x + w - 20, ry + 4, txt, 11, TX3, f='m', a='end') + sock(x, ry, 'pict', 5.5, driven is not None, halo)
        else:
            o += prow(x, ry, w, label, v, txt, k, driven, halo)
        s[label] = (x, ry)
        ry += 28
    if out:
        o += sock(*s['out'], 'pict')
    return (G(o, .45) if dim else o), s, h


def canvas():
    o = R(0, 48, DX, H - 72, '#0E0F11')
    return o + f'<pattern id="dots" width="24" height="24" patternUnits="userSpaceOnUse"><circle cx="12" cy="12" r="1" fill="#24262A"/></pattern>' + R(0, 48, DX, H - 72, 'url(#dots)')


RY = 808  # top of the rail at the bottom of the graph


def chip(x, w, title, c, socks=(), n=None, hot=False, body=None):
    y = RY + 13
    o = R(x, y, w, 44, PANEL, 2, ACC if hot else '#45484E', 2 if hot else 1) + screws(x, y, w, 44, 2, 4.5)
    o += T(x + 12, y + 19, title, 11.5, c, 600, 'm', ls=.5) + T(x + 12, y + 34, n or '', 11, TX2, f='m')
    if body == 'wave':
        o += P(f'M{x + w - 62},{y + 22}' + ''.join(f'q3,{-a} 6,0t6,0' for a in (9, 16, 20, 13)), SOUND, 1.6)
    for i, k in enumerate(socks):
        o += sock(x + w - 12 - i * 22, y + 22, k, 4.6, True)
    return o


def rail(chips):
    """The rack rail along the bottom edge: rack modules that drive nothing in the picture wait here, folded."""
    o = R(0, RY, DX, H - 24 - RY, RACK)
    for y in (RY, H - 33):
        o += R(0, y, DX, 9, RAIL) + ''.join(C(16 + 29 * i, y + 5, 2, HOLE) for i in range(36))
    return o + L(0, RY, DX, RY, '#5A5B5E') + chips


SOUND4 = 'Osc · Filter · VCA · Out'


def graph_view(sel=True):
    o = canvas()
    m, pm, hm = n_macros(28, 74)
    a, pa, ha = n_adsr(28, 256, sel)
    q, pq, hq = n_seq(28, 580 - 66 + 6)
    fx, cx, bx = 330, 608, 840
    f, sf, _ = vnode(fx, 104, 206, 'Field', 'noise', 'field', [('Scale', .66, '2.6', 'level', (.4, .82), 0), ('Brightness', .62, '62 %', 'level', (.2, .9), 0), ('Drift', .3, '0.30', 'level', None, 0)])
    r, sr, _ = vnode(fx, 434, 206, 'Ring', 'shape', 'ring', [('Spawn', 0, 'each step', 'hit', (0, 1), 0), ('Size', .35, '0.35', 'level', None, 0), ('Width', .16, '0.08', 'level', None, 0)])
    c, sc, _ = vnode(cx, 250, 176, 'Composite', 'add', 'comp', [('Back', 0, '', 'pict', 1, 0), ('Front', 0, '', 'pict', 1, 0), ('Mix', 1, '100 %', 'level', None, 0)])
    b, sb, _ = vnode(bx, 196, 170, 'Feedback', 'trail', 'final', [('Image', 0, '', 'pict', 1, 0), ('Amount', .74, '0.74', 'level', None, 0), ('Zoom', .27, '1.27', 'level', None, 0)])
    o += link('level', bez(*pm, *sf['Scale'])) + link('level', bez(*pa, *sf['Brightness'])) + link('hit', bez(*pq, *sr['Spawn']))
    o += link('pict', bez(*sf['out'], *sc['Back'])) + link('pict', bez(*sr['out'], *sc['Front'])) + link('pict', bez(*sc['out'], *sb['Image'])) + link('pict', bez(*sb['out'], DX, 184, 26))
    o += m + a + q + f + r + c + b
    o += rail(T(16, RY + 39, 'Not in the', 11, TX3) + T(16, RY + 53, 'picture yet', 11, TX3) + chip(88, 278, 'SOUND', C_OSC, n=SOUND4, body='wave') + chip(376, 132, 'CLOCK', C_SEQ, ('hit',), 'clock · #1'))
    return o


def video_in(kind='pict', on=True):
    return sock(DX, 184, 'pict', 7, on)


# ================================================================ pages

def save(name, w, h, body, title):
    open(name + '.html', 'w').write(page(w, h, body, title))


def audio():
    save('1-audio', W, H, rack_view() + drawer() + rightrail(W, H) + topbar(W, 'Rack', focus=True) + status(W, H), 'kabl, Rack')


def video():
    save('2-video', W, H, graph_view() + drawer(other='Open in Rack') + video_in() + rightrail(W, H) + topbar(W, 'Graph', add='Add node') + status(W, H), 'kabl, Graph')


def cursor(x, y):
    return f'<path transform="translate({x},{y})" d="M0,0V19L5,14.5L8.2,21.5L11.5,20L8.4,13.2H15Z" fill="#fff" stroke="#000" stroke-width="1.3"/>'


def linking():
    o = canvas()
    m, pm, _ = n_macros(28, 74)
    q, pq, _ = n_seq(28, 520)
    fx, cx, bx = 330, 608, 840
    H1 = True
    f, sf, _ = vnode(fx, 104, 206, 'Field', 'noise', 'field', [('Scale', .66, '2.6', 'level', (.4, .82), 0), ('Brightness', .62, '62 %', 'level', (.2, .9), H1), ('Drift', .3, '0.30', 'level', None, H1)])
    r, sr, _ = vnode(fx, 434, 206, 'Ring', 'shape', 'ring', [('Spawn', 0, 'each step', 'hit', (0, 1), 0), ('Size', .35, '0.35', 'level', None, H1), ('Width', .16, '0.08', 'level', None, H1)])
    c, sc, _ = vnode(cx, 250, 176, 'Composite', 'add', 'comp', [('Back', 0, '', 'pict', 1, 0), ('Front', 0, '', 'pict', 1, 0), ('Mix', 1, '100 %', 'level', None, H1)])
    b, sb, _ = vnode(bx, 196, 170, 'Feedback', 'trail', 'final', [('Image', 0, '', 'pict', 1, 0), ('Amount', .74, '0.74', 'level', None, H1), ('Zoom', .27, '1.27', 'level', None, H1)])
    o += link('level', bez(*pm, *sf['Scale']), .5) + link('hit', bez(*pq, *sr['Spawn']), .5)
    o += G(link('pict', bez(*sf['out'], *sc['Back'])) + link('pict', bez(*sr['out'], *sc['Front'])) + link('pict', bez(*sc['out'], *sb['Image'])) + link('pict', bez(*sb['out'], DX, 184, 26)), .5)
    o += G(m + q, .5) + f + r + c + b
    # where it will land
    o += R(28, 256, 210, 228, ACC, 3, ACC, 1.6, 'fill-opacity=".05" stroke-dasharray="6 5"') + T(133, 366, 'ADSR Envelope', 12.5, ACC, 600, a='middle') + T(133, 384, 'will stand here', 12, TX2, a='middle')
    o += rail(T(16, RY + 39, 'Not in the', 11, TX3) + T(16, RY + 53, 'picture yet', 11, TX3) + chip(88, 278, 'SOUND', C_OSC, n=SOUND4, body='wave') + chip(376, 132, 'CLOCK', C_SEQ, ('hit',), 'clock · #1') + chip(518, 178, 'ADSR ENVELOPE', C_MOD, ('level',), 'env.adsr · #4', hot=True))
    sx, sy = 518 + 178 - 12, RY + 35
    bxy = sf['Brightness']
    d = f'M{sx},{sy}C{sx},{sy - 70} {620},{738} {520},{738}H{360}C{300},{738} {284},{700} {284},{640}V{350}C{284},{318} {296},{bxy[1]} {bxy[0]},{bxy[1]}'
    o += link('level', d) + sock(sx, sy, 'level', 5.5, True, True) + sock(*bxy, 'level', 5.5, True, True)
    # tooltip
    tx, ty = 302, 361
    o += G(R(tx, ty, 254, 62, RAISED, 8, LINE2), extra='filter="url(#sh)"') + sock(tx + 18, ty + 21, 'level', 5) + T(tx + 33, ty + 25, 'ADSR Out → Field Brightness', 12.5, TX, 600)
    o += T(tx + 14, ty + 47, 'Loud note, bright field. Let go to link.', 12, TX2) + cursor(bxy[0] + 3, bxy[1] + 4)
    rows = [ROWS[0], ('level', 'Out', '+ADSR Envelope', 'Field', 'Brightness', .6), ROWS[2]]
    save('3-link', W, H, o + drawer(badge='Preview', rows=rows, body='new', count='2 links') + video_in() + rightrail(W, H) + topbar(W, 'Graph', add='Add node')
         + status(W, H, 'Lit sockets accept this signal'), 'kabl, linking a signal to the picture')


def perform():
    w, h = 1280, 800
    o = R(0, 0, w, h, '#111214')

    def card(x, y, cw, ch, title, note=''):
        return R(x, y, cw, ch, SURF, 10, LINE) + T(x + 16, y + 25, title, 12, TX2, 600, 'c', ls=.9) + T(x + cw - 16, y + 25, note, 11, TX3, f='m', a='end')
    # transport and scenes
    o += card(12, 60, 250, 150, 'TRANSPORT', 'Internal clock') + T(27, 134, '124.0', 46, TX, 600) + T(158, 134, 'BPM', 11, TX3, f='m')
    o += C(46, 176, 18, ACC) + f'<path d="M40,167L55,176L40,185Z" fill="{INK}"/>' + T(80, 182, '17 . 1', 17, TX, f='m') + ''.join(R(158 + i * 20, 170, 13, 13, ACC if i == 0 else INSET, 3) for i in range(4))
    o += card(12, 220, 250, 546, 'SCENES', 'Next bar')
    sc = [('Intro', 'Ready'), ('Verse', 'Ready'), ('Bloom', 'Playing'), ('Break', 'Queued'), ('Outro', 'Ready')]
    for i, (n, s) in enumerate(sc):
        y = 258 + i * 100
        on, qd = s == 'Playing', s == 'Queued'
        o += R(24, y, 226, 90, ACC if on else RAISED, 8, ACC if (on or qd) else LINE, 2 if qd else 1) + T(38, y + 28, n, 15, INK if on else TX, 600) + T(236, y + 27, i + 1, 11, INK if on else TX3, f='m', a='end') + T(38, y + 74, s, 11.5, INK if on else TX2, f='m')
        if qd:
            o += R(180, y + 69, 56, 4, INSET, 2) + R(180, y + 69, 32, 4, ACC, 2)
    # macros and pins
    mx, mw = 272, 640
    o += card(mx, 60, mw, 392, 'MACROS AND PINS', 'MIDI CC 20')
    kx, ky = mx + 150, 210
    o += knob(kx, ky, 78, .62) + C(kx, ky, 40, '#1E2023') + T(kx, ky + 9, '62', 26, TX, 600, a='middle') + T(kx, ky + 112, 'Bloom', 20, TX, 600, a='middle')
    for i, (sd, t) in enumerate((('sound', 'Filter Cutoff'), ('pict', 'Field Scale'))):
        o += tag(kx, ky + 130 + i * 26, sd, t, anchor='middle', w=118)
    o += L(mx + 300, 100, mx + 300, 436)
    pins = [('Resonance', .3, '0.30', ['sound'], 'SVF Filter'), ('Decay', .45, '240 ms', ['sound', 'pict'], 'ADSR Envelope'), ('Amount', .74, '0.74', ['pict'], 'Feedback'), ('Size', .35, '0.35', ['pict'], 'Ring')]
    for i, (n, v, t, sd, mod) in enumerate(pins):
        cx, cy = mx + 388 + (i % 2) * 166, 142 + (i // 2) * 174
        o += knob(cx, cy, 33, v) + T(cx, cy + 53, t, 12, TX2, f='m', a='middle') + T(cx, cy + 75, n, 14.5, TX, 600, a='middle')
        ww = tw(mod, 11.5) + 18 * len(sd) + 4
        gx = cx - ww / 2 + 7
        for g in sd:
            o += (sine_glyph if g == 'sound' else pict_glyph)(gx, cy + 92)
            gx += 18
        o += T(gx - 5, cy + 96, mod, 11.5, TX2)
    # sequence
    o += card(mx, 462, mw, 304, 'SEQUENCER') + ''.join(R(mx + 106 + i * 32, 473, 27, 22, ACC if i == 0 else INSET, 6, LINE) + T(mx + 119.5 + i * 32, 488.5, t, 11.5, INK if i == 0 else TX2, 600, 'm', a='middle') for i, t in enumerate('ABCD'))
    o += tag(mx + mw - 16, 474, 'pict', 'Ring Spawn', anchor='end')
    for i, st in enumerate(STEPS):
        x = mx + 16 + i * 76.6
        bh = 40 + st * 12
        o += R(x, 512, 71, 212, INSET, 4) + R(x, 724 - bh, 71, bh, HIT, 4, extra=f'opacity="{1 if i == NOW else .55}"') + T(x + 35.5, 746, i + 1, 11.5, TX if i == NOW else TX3, f='m', a='middle')
        if i == NOW:
            o += R(x - 2.5, 509.5, 76, 217, 'none', 6, TX, 1.6)
    # picture
    px = 922
    o += card(px, 60, 346, 392, 'PICTURE', 'Display 2') + picture(px + 14, 98, 318, 'final', .95, 5)
    o += C(px + 22, 296, 4, GOOD) + T(px + 32, 300, 'Full screen on Display 2', 12.5, TX, 500)
    bw = 154
    for i, (t, k) in enumerate((('Freeze', 'F9'), ('Black out', 'F10'))):
        x = px + 14 + i * 164
        o += R(x, 316, bw, 48, RAISED, 8, LINE2) + T(x + 16, 345, t, 14, TX, 600) + R(x + bw - 44, 330, 32, 20, INSET, 4) + T(x + bw - 28, 344.5, k, 11.5, TX2, f='m', a='middle')
    o += T(px + 16, 393, 'Fade', 12, TX2) + R(px + 62, 386, 216, 6, INSET, 3, LINE) + R(px + 62, 386, 216, 6, ACC, 3) + C(px + 278, 389, 9, TX) + T(px + 332, 393, '100 %', 11.5, TX, f='m', a='end')
    o += L(px + 14, 412, px + 332, 412) + ic('screen', px + 24, 431) + T(px + 40, 435, 'Move picture back to this screen', 12, TX2)
    o += card(px, 462, 346, 304, 'WHAT MOVES IT', '3 links')
    for i, (k, out, mod, node, par, v) in enumerate(ROWS):
        y = 502 + i * 86
        o += R(px + 12, y, 322, 78, RAISED, 8, LINE) + sock(px + 32, y + 27, k, 6) + T(px + 50, y + 31, f'{mod} {out}', 13.5, TX, 600) + pict_glyph(px + 32, y + 55) + T(px + 50, y + 59, f'{node} {par}', 12.5, TX2)
        o += R(px + 288, y + 14, 36, 20, ACC, 10) + C(px + 314, y + 24, 8, INK) + meter(px + 268, y + 55, k, v)
    save('4-perform', w, h, o + topbar(w, 'Perform', add=None) + status(w, h, pict='Picture on Display 2'), 'kabl, Perform')


def anatomy():
    o = R(0, 0, W, H, '#0E0F11')
    o += T(48, 58, 'One module, two drawings', 25, TX, 600) + T(48, 84, 'Same name, number, display, knobs and values. Each cable is drawn in one view and becomes a tag in the other.', 14, TX2)
    # rack side
    o += T(48, 128, 'Rack', 17, TX, 600) + T(96, 128, 'sound cables drawn, picture links tagged', 13, TX2)
    ox, oy = 148 - 456, 156 - 458
    x, r2 = 456, 458
    rk = R(356, r2 - 14, 480, 12, RAIL) + R(356, 821, 480, 12, RAIL)
    rk += rk_panel(x, r2, 244, 'ADSR ENVELOPE', 'env.adsr · #4', C_MOD, True) + seg(x + 160, r2 + 14, ('CONT', 'KEY'), 0, 36) + env_display(x + 12, 514, 220, 62)
    for i, (n, v, t) in enumerate((('Attack', .22, '8 ms'), ('Decay', .45, '240 ms'), ('Sustain', .6, '0.60'), ('Release', .5, '420 ms'))):
        rk += knob(x + 35 + i * 58, 632, 20, v, n, t)
    rk += L(x + 8, 716, x + 236, 716) + jack(490, 751, HIT, 'Gate', True) + jack(490, 798, LEVEL, 'Out', True)
    rk += rc(366, 700, 490, 751, HIT, 18) + rc(490, 798, 826, 770, LEVEL, 24)
    rk += P('M490,798V826', LEVEL, 5) + tag(476, 826, 'pict', 'Field Brightness', True)
    o += f'<g transform="translate({ox},{oy})">{rk}</g>'
    o += T(50, 372, 'from', 11, TX3, f='m') + T(50, 387, 'Sequencer', 11, TX3, f='m') + T(518, 456, 'to VCA CV', 11, TX3, f='m', a='middle')
    # graph side
    gx = 800
    o += T(700, 128, 'Graph', 17, TX, 600) + T(760, 128, 'picture links drawn, sound cables tagged', 13, TX2)
    a, pa, _ = n_adsr(gx - 60, 206, True)
    f, sf, _ = vnode(gx + 270, 176, 220, 'Field', 'noise', 'field', [('Scale', .66, '2.6', 'level', (.4, .82), 0), ('Brightness', .62, '62 %', 'level', (.2, .9), 0), ('Drift', .3, '0.30', 'level', None, 0)])
    o += link('level', bez(*pa, *sf['Brightness'])) + link('pict', f'M{sf["out"][0]},{sf["out"][1]}H1392') + a + f
    o += T(1392, sf['out'][1] - 28, 'to', 11, TX3, f='m', a='end') + T(1392, sf['out'][1] - 14, 'Composite', 11, TX3, f='m', a='end')
    # callouts
    def note(x, y, t, c=TX2):
        return T(x, y, t, 12, c)
    o += note(740, 462, 'Screws and printed name: it is hardware from the rack.') + note(gx + 270, 452, 'Rounded card with its own live picture: a video node.')
    # legend
    y0 = 574
    o += L(48, y0 - 22, W - 48, y0 - 22, LINE2) + T(48, y0 + 8, 'Signals', 17, TX, 600) + T(118, y0 + 8, 'colour, socket shape and cable pattern all say the same thing', 13, TX2)
    kinds = [('sound', 'Sound', 'Audio you can hear', 'Osc Out, Filter LP'), ('level', 'Level', 'A value that moves', 'ADSR Out, Bloom, LFO'), ('hit', 'Hit', 'A moment in time', 'Step, Gate, Clock, Cue'), ('note', 'Note', 'Which pitch', 'Sequencer Pitch'), ('pict', 'Picture', 'An image, graph only', 'Field, Ring, Feedback')]
    for i, (k, n, d, e) in enumerate(kinds):
        x = 48 + i * 272
        o += R(x, y0 + 28, 256, 122, SURF, 9, LINE) + link(k, f'M{x + 24},{y0 + 62}H{x + 232}') + sock(x + 24, y0 + 62, k, 7) + sock(x + 232, y0 + 62, k, 7)
        o += T(x + 16, y0 + 102, n, 15, TX, 600) + T(x + 16 + tw(n, 15) + 12, y0 + 102, d, 12.5, TX2) + T(x + 16, y0 + 128, e, 11.5, TX3, f='m')
    y1 = y0 + 184
    o += T(48, y1 + 8, 'When the shapes differ', 17, TX, 600) + T(238, y1 + 8, 'the cable gets a small part that says how it was turned, and opens on click', 13, TX2)
    conv = [('hit', 'level', 'Pulse  180 ms', 'A kick makes the ring swell, then settle'), ('level', 'hit', 'Above  50 %', 'A loud note spawns a ring'), ('sound', 'level', 'Loudness', 'The whole mix drives brightness')]
    for i, (a_, b_, t, d) in enumerate(conv):
        x = 48 + i * 456
        yy = y1 + 46
        o += link(a_, f'M{x + 10},{yy}H{x + 90}') + link(b_, f'M{x + 180},{yy}H{x + 262}') + sock(x + 10, yy, a_, 7) + sock(x + 262, yy, b_, 7)
        o += R(x + 78, yy - 13, 112, 26, RAISED, 13, LINE2) + T(x + 134, yy + 4, t, 11.5, TX, 500, a='middle') + T(x + 4, yy + 36, d, 12.5, TX2)
    save('5-same-module', W, H, o, 'kabl, one module in two views')


def dense():
    """A big patch in the graph, and T2: ring from the kick."""
    o = canvas()
    m, pm, _ = n_macros(28, 74)
    a, pa, _ = n_adsr(28, 256)
    q, pq, _ = n_seq(28, 520, tags=('Osc Pitch', 'ADSR Gate'))
    fx, cx, bx = 330, 608, 840
    f, sf, _ = vnode(fx, 104, 206, 'Field', 'noise', 'field', [('Scale', .66, '2.6', 'level', (.4, .82), 0), ('Brightness', .62, '62 %', 'level', (.2, .9), 0), ('Drift', .3, '0.30', 'level', None, 0)])
    r, sr, _ = vnode(fx, 434, 206, 'Ring', 'shape', 'ring', [('Spawn', 0, 'each step', 'hit', (0, 1), 1), ('Size', .35, '0.35', 'level', None, 0), ('Width', .16, '0.08', 'level', None, 0)], sel=True)
    c, sc, _ = vnode(cx, 250, 176, 'Composite', 'add', 'comp', [('Back', 0, '', 'pict', 1, 0), ('Front', 0, '', 'pict', 1, 0), ('Mix', 1, '100 %', 'level', None, 0)])
    b, sb, _ = vnode(bx, 196, 170, 'Feedback', 'trail', 'final', [('Image', 0, '', 'pict', 1, 0), ('Amount', .74, '0.74', 'level', None, 0), ('Zoom', .27, '1.27', 'level', None, 0)])
    o += link('level', bez(*pm, *sf['Scale'])) + link('level', bez(*pa, *sf['Brightness'])) + link('hit', bez(*pq, *sr['Spawn']))
    o += link('pict', bez(*sf['out'], *sc['Back'])) + link('pict', bez(*sr['out'], *sc['Front'])) + link('pict', bez(*sc['out'], *sb['Image'])) + link('pict', bez(*sb['out'], DX, 184, 26))
    o += m + a + q + f + r + c + b
    ch, x = '', 88
    for t, col, n, k, ww in (('SOUND', C_OSC, '27 modules', (), 172), ('CLOCK', C_SEQ, 'clock · #1', ('hit',), 116), ('SEQUENCER ×2', C_SEQ, 'Bass, Lead', ('hit',), 146), ('LFO ×6', C_MOD, 'open to pick', ('level',), 126), ('ENVELOPES ×4', C_MOD, 'open to pick', ('level',), 150), ('DRUM GRID', C_SEQ, 'drum.grid · #22', ('hit',), 148)):
        ch += chip(x, ww, t, col, k, n, body='wave' if t == 'SOUND' else None)
        x += ww + 8
    o += rail(T(16, RY + 39, 'Not in the', 11, TX3) + T(16, RY + 53, 'picture yet', 11, TX3) + ch)
    # source picker on Ring Spawn
    px, py, pw = sr['Spawn'][0] + 218, 560, 330
    o += G(R(px, py, pw, 238, RAISED, 10, LINE2), extra='filter="url(#sh)"')
    o += T(px + 16, py + 25, 'Ring Spawn is moved by', 13, TX, 600)
    o += R(px + 12, py + 37, pw - 24, 30, INSET, 7, ACC, 1.5) + ic('search', px + 28, py + 51) + T(px + 44, py + 57, 'kick', 13, TX) + L(px + 71, py + 44, px + 71, py + 60, ACC, 1.5)
    yy = py + 76
    items = [('hit', 'Kick', 'each hit', 'in SOUND', True), ('level', 'Kick', 'loudness', 'in SOUND', False), ('hit', 'Drum Grid', 'Kick lane', 'on the rail', False)]
    for k, n, out, wh, on in items:
        o += (R(px + 8, yy, pw - 16, 32, '#3A2B16', 6) if on else '') + sock(px + 26, yy + 16, k, 5) + T(px + 42, yy + 20.5, n, 13, TX, 600) + T(px + 48 + tw(n, 13), yy + 20.5, out, 12, TX2) + T(px + pw - 18, yy + 20.5, wh, 11, TX3, f='m', a='end')
        yy += 34
    o += L(px + 12, yy + 7, px + pw - 12, yy + 7, LINE2) + sock(px + 26, yy + 26, 'hit', 5) + T(px + 42, yy + 30.5, 'Now: Sequencer Step', 12.5, TX2) + T(px + pw - 18, yy + 30.5, 'Unlink', 12, ACC, 600, a='end')
    rows = list(ROWS)
    save('6-dense-kick', W, H, o + drawer(selrow=2, body=None) + dense_side() + video_in() + rightrail(W, H) + topbar(W, 'Graph', add='Add node', name='Night Ferry', cat='PIECE')
         + status(W, H), 'kabl, a dense piece in the graph')


def dense_side():
    x, y = DX, 512
    o = T(x + 14, y, 'SELECTED', 12, TX2, 600, 'c', ls=.9)
    o += T(x + 14, y + 25, 'Ring', 15, TX, 600) + T(x + 326, y + 24, 'shape', 11, TX2, f='m', a='end')
    y += 38
    o += R(x + 10, y, 320, 118, SURF, 7, LINE)
    for i, (n, t) in enumerate((('Spawn', 'Sequencer Step'), ('On each hit', 'Draw one new ring'), ('Lives for', '1.2 s'))):
        o += T(x + 22, y + 28 + i * 34, n, 12, TX2) + T(x + 320, y + 28 + i * 34, t, 12.5, TX, 500, a='end')
    return o + T(x + 14, y + 146, 'Not in the rack. Ctrl G shows what moves it.', 12, TX2)


if __name__ == '__main__':
    audio(), video(), linking(), perform(), anatomy(), dense()
