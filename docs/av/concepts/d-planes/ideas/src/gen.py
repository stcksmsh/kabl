"""Writes the idea sheets I1, I2 and I3. Run in this folder: python3 -B stills.py, then python3 -B gen.py"""
import json
from kit import *

W, H = 1440, 900
D = json.load(open('data.json'))
PW, PH = 668, 352
CREAM = '#FFF1DC'


# ================================================================ one pillar with both sides open

def view(x, y, w, h, body):
    """Body drawn in a w by w*9/16 frame, cropped to its middle h."""
    f = w * 9 / 16
    return f'<svg x="{x}" y="{y}" width="{w}" height="{h}" viewBox="0 {(f - h) / 2:.1f} {w} {h}">{body}</svg>' + R(x, y, w, h, 'none', 0, LINE2)


def rows(x, y, items):
    o = ''
    for i, (kind, nm, note, ms) in enumerate(items):
        ry = y + i * 24
        o += sock(x + 9, ry, kind, 5, True) + T(x + 26, ry + 4, nm, 12.5, TX, 600)
        o += late(x + 186, ry, ms, 'end') if ms else T(x + 186, ry + 4, note, 11.5, TX2, a='end')
    return o


def pillar(x, y, p):
    o = T(x, y - 30, p['what'], 15, TX, 600) + T(x, y - 11, p['more'], 13, TX2)
    o += R(x - 1, y - 1, PW + 2, PH + 2, '#000', 5) + R(x, y, PW, PH, '#15171A', 4, STEEL, 3.4)
    o += R(x, y, PW, 29, 'url(#cap)', 4) + R(x, y + 24, PW, 5, '#A2A8B1') + L(x, y + 29.5, x + PW, y + 29.5, '#0B0C0D', 1.4)
    o += pillar_glyph(x + 17, y + 14.5) + T(x + 32, y + 19.5, p['name'], 14, '#17181B', 700, 'm', ls=.8, title=True)
    o += T(x + PW - 10, y + 19, p['role'], 11.5, '#33373D', 500, 'm', a='end')
    a, b, c = x + 10, x + 206, x + 472
    for bx, w, t, col, bg in ((a, 186, 'SOUND SIDE', SOUND, '#2A1E11'), (b, 256, p['one'], '#D5D9DF', '#2B2F37'), (c, 186, 'PICTURE SIDE', PICT, '#2A1822')):
        o += R(bx, y + 39, w, 21, bg, 3) + T(bx + 9, y + 53.5, t, 11.5, col, 600, 'c', ls=.8)
    o += R(a, y + 67, 186, 66, '#0B0C0D', 3, LINE2) + p['hear'](a, y + 67, 186, 66) + T(a + 1, y + 148, p['heard'], 11.5, TX2)
    o += view(c, y + 67, 186, 66, p['see']()) + T(c + 1, y + 148, p['seen'], 11.5, TX2)
    o += p['core'](b, y + 67) + R(b, y + 67, 256, 144, 'none', 0, LINE2)
    for i, (n, v, t) in enumerate(p['knobs']):
        o += knob(b + 34 + i * 63, y + 252, 14.5, v, n, t, ls=11.5, vs=11)
    o += L(b, y + 292, b + 256, y + 292) + T(b + 128, y + 312, p['state'][0], 12, TX, 500, a='middle') + T(b + 128, y + 330, p['state'][1], 12, TX2, a='middle')
    for bx, k in ((a, 's'), (c, 'p')):
        ins, outs = p[k + 'in'], p[k + 'out']
        o += T(bx + 1, y + 171, 'IN', 11, TX2, 600, 'c', ls=.8) + rows(bx, y + 188, ins)
        q = y + 188 + 24 * len(ins)
        o += T(bx + 1, q + 7, 'OUT', 11, TX2, 600, 'c', ls=.8) + rows(bx, q + 24, outs)
    return o


def still(n, w=256):
    return lambda: picture(0, 0, w, n)


def dot(x, y, label, c, dx=0, dy=-12, a='middle'):
    return C(x, y, 9, 'none', c, 1.4, 'opacity=".7"') + C(x, y, 4.5, c, '#0B0C0D', 1.4) + T(x + dx, y + dy, label, 11.5, '#fff', 600, a=a, extra='stroke="#000" stroke-width="3" paint-order="stroke"')


# ---------------------------------------------------------------- what is heard

def wave_plate(x, y, w, h):
    return P(''.join(f'M{x + 5 + i:.1f},{y + h / 2 - a * h * .46:.1f}V{y + h / 2 - b * h * .46 + .6:.1f}' for i, (a, b) in enumerate(D['plate'])), ACC, 1.1)


def hits_fire(x, y, w, h):
    o = ''.join(L(x + 34 + i * 4.6, y + 7, x + 34 + i * 4.6, y + h - 7, LINE2 if i % 4 else '#54575E') for i in range(33))
    for e in range(3):
        ry = y + 14 + e * 19
        o += T(x + 7, ry + 4, f'Ear {e + 1}', 10.5, TX2, f='c')
        o += ''.join(R(x + 34 + i * 4.6, ry - 6, 4.2, 12, HIT, 1) for i in range(32) if D['fire'][i][e])
    return o


def taps(x, y, w, h):
    m, t0 = D['taps'][-1][0], D['taps'][0][0]
    o = L(x + 6, y + h - 8, x + w - 6, y + h - 8, LINE2)
    return o + ''.join(L(x + 12 + (w - 24) * (d - t0) / (m - t0), y + h - 8, x + 12 + (w - 24) * (d - t0) / (m - t0), y + h - 8 - 50 * k / D['taps'][0][1], SOUND, 2.4) for d, k in D['taps'])


def notes_path(x, y, w, h):
    o = ''.join(L(x + 6, y + 8 + i * 7.2, x + w - 6, y + 8 + i * 7.2, '#212327') for i in range(8))
    hs = D['hits'] + [(1, 0)]
    return o + ''.join(R(x + 6 + (w - 12) * a, y + 5 + r * 7.2, max(2.5, (w - 12) * (hs[i + 1][0] - a) - 1.2), 6, NOTE, 1) for i, (a, r) in enumerate(D['hits']))


def formant(x, y, w, h):
    v = D['formant']
    lo, hi = min(v), max(v)
    d = 'M' + 'L'.join(f'{x + 4 + (w - 8) * i / (len(v) - 1):.1f},{y + h - 6 - (h - 14) * (q - lo) / (hi - lo):.1f}' for i, q in enumerate(v))
    return P(d + f'V{y + h - 2}H{x + 4}Z', fill='url(#tr)') + P(d, ACC, 1.7)


def glide(x, y, w, h):
    return ''.join(P('M' + 'L'.join(f'{x + 4 + (w - 8) * i / 49:.1f},{y + 2 + (h - 4) * min(1, max(0, v)):.1f}' for i, v in enumerate(q)), SOUND, 1, extra='opacity=".75"') for q in D['pitches'])


def chord(x, y, w, h):
    o = ''
    for i, c in enumerate(((2, 5, 9), (0, 5, 9), (0, 4, 9), (0, 4, 7))):  # E minor, G, B minor, D
        for n in c:
            o += R(x + 8 + i * 43, y + 57 - n * 5.6, 40, 5, NOTE, 1.5)
    return o


def slices(x, y, w, h):
    import random
    rnd, o = random.Random(3), ''
    for i, s in enumerate(ORDER):
        rnd.seed(s)
        x0 = x + 5 + i * 22
        for k in range(20):
            a = (.95 * math.exp(-k / (4 + s)) + .12) * rnd.uniform(.5, 1) * 28
            o += L(x0 + k, y + h / 2 - a, x0 + k, y + h / 2 + a, SOUND, 1)
        o += L(x0 + 20.6, y + 5, x0 + 20.6, y + h - 5, LINE2)
    return o


# ---------------------------------------------------------------- the shared state

def core_plate(x, y):
    return picture(x, y, 256, 'plate') + dot(x + D['strike'][0] * 256, y + D['strike'][1] * 144, 'Strike', HIT, 13, 4, 'start') + dot(x + D['hand'][0] * 256, y + D['hand'][1] * 144, 'Hand', LEVEL, 13, 4, 'start')


def core_fire(x, y):
    o = picture(x, y, 256, 'fire')
    for i, (a, b) in enumerate(D['ears']):
        o += dot(x + a * 256, y + b * 144, f'Ear {i + 1}', HIT, 0, -13)
    return o + T(x + 250, y + 137, 'slower ground', 11, '#C9CBD0', a='end', extra='stroke="#000" stroke-width="3" paint-order="stroke"')


def core_canyon(x, y):
    return picture(x, y, 256, 'canyon') + R(x + 12.8, y + 13, 230.4, 118, 'none', 0, STEEL, 2) + dot(x + D['mouth'][0] * 256, y + D['mouth'][1] * 144, 'Mouth', SOUND, 0, 23) + dot(x + D['ear'][0] * 256, y + D['ear'][1] * 144, 'Ear', '#fff', 13, 4, 'start')


def path_d(x, y, w):
    return 'M' + 'L'.join(f'{x + a * w:.1f},{y + b * w * 9 / 16:.1f}' for a, b in D['path'][::3])


def core_path(x, y):
    o = R(x, y, 256, 144, '#0B0C0D') + ''.join(L(x, y + r * 144, x + 256, y + r * 144, '#3A4A5C' if i not in (0, 7) else NOTE) for i, r in enumerate(D['rows']))
    o += P(path_d(x, y, 256), CREAM, 2.4, extra='stroke-linejoin="round" stroke-linecap="round"')
    for t, r in D['hits']:
        a, b = D['path'][min(479, int(t * 480))]
        o += C(x + a * 256, y + b * 144, 2.6, NOTE, '#0B0C0D', .8)
    a, b = D['path'][300]
    return o + C(x + a * 256, y + b * 144, 10, 'none', ACC, 1.4, 'opacity=".7"') + C(x + a * 256, y + b * 144, 5, ACC, '#0B0C0D', 1.4)


def see_path():
    n, o = 300, R(0, 0, 256, 144, '#05060B')
    pts = [(36 + a * 114, 20 + b * 64) for a, b in D['path']]  # the whole line, inside the cropped frame
    seg = lambda i, j: 'M' + 'L'.join(f'{a:.1f},{b:.1f}' for a, b in pts[i:j + 1:3])
    o += P(seg(0, 479), '#5A3A52', 1.2)
    for k in range(10):
        o += P(seg(n - 210 + k * 21, n - 189 + k * 21), ('#8A3F63', '#B5506F', '#D9685F', '#F59E3B', CREAM)[k // 2], 1 + k * .45, extra='stroke-linecap="round" stroke-linejoin="round"')
    return o + C(*pts[n], 10, ACC, extra='opacity=".25" filter="url(#gl)"') + C(*pts[n], 3.6, '#fff')


def core_throat(x, y):
    w, o = D['wid'], R(x, y, 256, 144, '#0B0C0D') + L(x, y + 72, x + 256, y + 72, LINE2)
    xs = [x + 14 + i * 7.2 for i in range(32)]
    for i, v in enumerate(w):
        o += R(xs[i], y + 72 - v * 58, 6, v * 116, '#7A3B52' if i not in (18, 19) else ACC, 1)
    top = 'M' + 'L'.join(f'{xs[i] + 3:.1f},{y + 72 - v * 58:.1f}' for i, v in enumerate(w))
    bot = 'M' + 'L'.join(f'{xs[i] + 3:.1f},{y + 72 + v * 58:.1f}' for i, v in enumerate(w))
    px = xs[19] - 1
    for s in (-1, 1):
        o += P(f'M{px},{y + 72 + s * 62}V{y + 72 + s * 34}M{px - 5},{y + 72 + s * 42}L{px},{y + 72 + s * 33}L{px + 5},{y + 72 + s * 42}', LEVEL, 2.2, extra='stroke-linecap="round" stroke-linejoin="round"')
    o += P(top, CREAM, 2) + P(bot, CREAM, 2)
    return o + T(px + 10, y + 137, 'Pinch', 11.5, '#fff', 600) + T(x + 8, y + 16, 'voice box', 11, TX2) + T(x + 249, y + 16, 'mouth', 11, TX2, a='end')


def core_swarm(x, y):
    o = R(x, y, 256, 144, '#0B0C0D')
    for v, n in zip(D['perch'], ('A', 'E', 'A')):
        o += L(x + 24, y + v * 144, x + 252, y + v * 144, NOTE, 1.4, 'opacity=".75"') + T(x + 8, y + v * 144 + 4, n, 12, '#A9D0FB', 600)
    for a, b, da, db in D['birds']:
        if 0 < b < 1 and .11 < a < .98:
            q = max(1e-6, math.hypot(da * 256, db * 144))
            ux, uy = da * 256 / q * 5, db * 144 / q * 5
            px, py = x + a * 256, y + b * 144
            o += P(f'M{px + ux:.1f},{py + uy:.1f}L{px - ux - uy * .5:.1f},{py - uy + ux * .5:.1f}L{px - ux + uy * .5:.1f},{py - uy - ux * .5:.1f}Z', fill=CREAM)
    return o


FIFTHS = ['F', 'C', 'G', 'D', 'A', 'E', 'B', 'F♯', 'C♯', 'G♯', 'D♯', 'A♯']


def net(x, y, w, h, sp, lab=True):
    """Euler's lattice: one step right is a fifth, one step up and right is a major third."""
    o, ht, node = R(x, y, w, h, '#0B0C0D'), sp * .82, {}
    for r in range(-2, 3):
        for c in range(-6, 7):
            px, py = x + w / 2 + (c + r * .5 - .25) * sp, y + h / 2 - r * ht + ht * .5
            node[c, r] = (px, py)
    for (c, r), (px, py) in node.items():
        for q in ((c + 1, r), (c, r + 1), (c - 1, r + 1)):
            if q in node:
                o += L(px, py, *node[q], '#33363C', 1)
    tri = [node[0, 0], node[1, 0], node[0, 1]]
    old = [node[-1, 1], node[0, 0], node[0, 1]]
    pt = lambda t: 'M' + 'L'.join(f'{a:.1f},{b:.1f}' for a, b in t) + 'Z'
    o += P(pt(old), PICT, 1.4, PICT, 'fill-opacity=".10" stroke-dasharray="4 4"') + P(pt(tri), ACC, 2.4, ACC, 'fill-opacity=".30" stroke-linejoin="round"')
    for (c, r), (px, py) in node.items():
        on = (px, py) in tri
        if lab:
            o += C(px, py, 10, ACC if on else '#1B1D21', '#0B0C0D' if on else '#45484E') + T(px, py + 4, FIFTHS[(3 + c + 4 * r) % 12], 10.5, INK if on else TX2, 700 if on else 500, a='middle')
        else:
            o += C(px, py, 3.4 if on else 1.6, '#fff' if on else '#6D7079')
    return f'<svg x="{x}" y="{y}" width="{w}" height="{h}" viewBox="{x} {y} {w} {h}">{o}</svg>'


def see_net():
    o = R(0, 0, 256, 144, '#05060B')
    tri = lambda a, b, s, up: f'M{a - s},{b + up * s * .8}L{a + s},{b + up * s * .8}L{a},{b - up * s * .8}Z'
    for i, c in enumerate(('#5B2440', '#8A3F63', '#C2566E', ACC)):
        o += P(tri(56 + i * 25, 52, 25, i % 2 * 2 - 1), c, 2.2, c, f'fill-opacity="{.18 + i * .16}" stroke-linejoin="round"')
    return o + C(131, 32, 3, '#fff') + C(106, 72, 3, '#fff') + C(156, 72, 3, '#fff')


ORDER = [0, 1, 2, 2, 4, 1, 6, 7]


def core_tape(x, y):
    fr = ('plate_out', 'fire_out', 'canyon_out', 'canyon_out', 'swarm_out', 'fire_out', 'throat_out', 'plate_out')
    o = R(x, y, 256, 144, '#0B0C0D')
    for i, n in enumerate(fr):
        px, py = x + 10 + (i % 4) * 60, y + 10 + (i // 4) * 66
        o += picture(px, py, 56, n) + R(px, py + 31.5, 56, 20, '#17130D')
        for k in range(26):
            a = (.95 * math.exp(-k / (4 + ORDER[i])) + .1) * (.6 + .4 * math.sin(k * 2.1 + ORDER[i])) * 9
            o += L(px + 2 + k * 2.05, py + 41.5 - a, px + 2 + k * 2.05, py + 41.5 + a, SOUND, 1.2)
        o += R(px, py, 56, 51.5, 'none', 2, ACC if i == 2 else LINE2, 2 if i == 2 else 1)
        o += T(px + 4, py + 11, ORDER[i] + 1, 11, '#fff', 700, extra='stroke="#000" stroke-width="3" paint-order="stroke"')
    return o + L(x + 158, y + 6, x + 158, y + 66, '#fff', 2)


# ================================================================ the sheets

PLATE = dict(
    name='PLATE', role='tone', one='ONE RINGING PLATE', what='A metal plate you hit. The lines you see are where it stands still.',
    more='Hit it elsewhere, or rest a hand on it: the figure and the tone change together.',
    hear=wave_plate, heard='One strike, dying away', see=still('plate_out', 186), seen='The figure of that same strike', core=core_plate,
    knobs=(('Metal', .7, '0.70'), ('Ring', .55, '2.4 s'), ('Detail', .8, '40'), ('Hand', .4, '0.40')),
    state=('How strongly each of 40 tones rings', 'Lives with the sound. Strikes are in time.'),
    sin=(('note', 'Pitch', 'size of plate', 0), ('hit', 'Strike', 'hits it', 0), ('sound', 'Sound', 'rings through it', 0)), sout=(('sound', 'Out', 'the ringing', 0),),
    pin=(('level', 'Strike at X, Y', 'where it is hit', 0), ('level', 'Hand X, Y', 'where it is held', 0), ('level', 'Hand', 'how firmly', 0)), pout=(('pict', 'Picture', 'figure', 0), ('pict', 'Height', 'bends images', 0)))
FIRE = dict(
    name='WILDFIRE', role='rhythm', one='ONE FIRE, 48 x 27 CELLS', what='Fire spreads one cell per step. When it reaches an ear, that ear plays.',
    more='Distance is delay. Ground that recovers slowly misses every second lap: Ear 3 here.',
    hear=hits_fire, heard='Two bars, three ears', see=still('fire_out', 186), seen='The same fire, smoothed', core=core_fire,
    knobs=(('Step', .5, '1/16'), ('Rest', .45, '11'), ('Spark', .1, '0.02'), ('Keep', 0, 'off')),
    state=('Which cells burn, rest or are ready', 'Lives with the sound. Every hit is on the step.'),
    sin=(('hit', 'Clock', 'one step', 0), ('hit', 'Light', 'starts a fire', 0)), sout=(('hit', 'Ear 1', 'drag it anywhere', 0), ('hit', 'Ear 2', '', 0), ('hit', 'Ear 3', '', 0)),
    pin=(('pict', 'Ground', '', '20-60'), ('level', 'Light at X, Y', 'where it starts', 0)), pout=(('pict', 'Picture', 'the fire', 0), ('level', 'Heat', 'how much burns', 0)))
CANYON = dict(
    name='CANYON', role='space', one='ONE SPACE, 4 S OF SOUND', what='An echo you can watch travel. When a ring reaches the ear, you hear it.',
    more='The rings are the memory of the delay, laid out in space. Drag a wall and the echoes move.',
    hear=taps, heard='One clap, its 25 echoes', see=still('canyon_out', 186), seen='Three sounds still in the air', core=core_canyon,
    knobs=(('Size', .5, '1.2 s'), ('Walls', .62, '0.62'), ('Air', .3, '0.30'), ('Snap', 0, 'off')),
    state=('The last 4 s of sound, and four walls', 'Lives with the sound. Echoes are in time.'),
    sin=(('sound', 'In', 'at the mouth', 0), ('level', 'Size', 'how far the walls', 0)), sout=(('sound', 'Out', 'at the ear', 0), ('level', 'Echo', 'how loud there', 0)),
    pin=(('level', 'Mouth X, Y', 'where it is made', 0), ('level', 'Ear X, Y', 'where it is heard', 0), ('level', 'Walls', 'hard or open', 0)), pout=(('pict', 'Picture', 'the rings', 0),))
PATH = dict(
    name='PATH', role='performance', one='ONE DRAWN LINE', what='Draw a line. A dot runs along it and plays each note line it crosses.',
    more='A steep stroke is a fast run, a flat one is a rest. The next stroke replaces the melody.',
    hear=notes_path, heard='The 27 notes of this line', see=see_path, seen='The same line, drawn by the dot', core=core_path,
    knobs=(('Length', .4, '2 bars'), ('Lines', .5, '8'), ('Snap', .4, '1/16'), ('Fade', 0, 'off')),
    state=('Up to 128 points, and where the dot is', 'Lives with the sound. Notes are in time.'),
    sin=(('hit', 'Clock', 'moves the dot', 0), ('hit', 'Reset', 'back to the start', 0)), sout=(('note', 'Pitch', 'which note line', 0), ('hit', 'Hit', 'at each crossing', 0), ('level', 'Height', 'between the lines', 0)),
    pin=(('level', 'Bend', 'pulls the line', 0), ('level', 'Bend at', 'where', 0), ('level', 'Width', '', 0)), pout=(('pict', 'Picture', 'the line', 0), ('level', 'Dot X, Y', 'where it is', 0)))
THROAT = dict(
    name='THROAT', role='filter', one='ONE TUBE, 32 WIDTHS', what='A tube you squeeze. Its outline is the filter.',
    more='Any sound that goes in comes out with a vowel. Pinch it and the vowel changes.',
    hear=formant, heard='What this outline lets through', see=still('throat_out', 186), seen='The same outline, turned round', core=core_throat,
    knobs=(('Length', .5, '17 cm'), ('Pinch', .35, '0.35'), ('Mouth', .7, '0.70'), ('Soft', .4, '0.40')),
    state=('How wide the tube is at 32 places', 'Lives with the sound. Pinches are smoothed.'),
    sin=(('sound', 'In', 'any tone', 0), ('level', 'Pinch', 'how hard', 0), ('level', 'Pinch at', 'where', 0)), sout=(('sound', 'Out', 'the voice', 0),),
    pin=(('level', 'Pinch', 'how hard', 0), ('level', 'Pinch at', 'where', 0), ('level', 'Hue', '', 0)), pout=(('pict', 'Picture', 'the body', 0), ('level', 'Mouth', 'how open', 0)))
SWARM = dict(
    name='SWARM', role='pad', one='64 BIRDS, 64 VOICES', what='Every bird sings. The higher it flies, the higher it sings.',
    more='Hold a chord and they settle on its notes. Let go and the chord scatters.',
    hear=glide, heard='Pitches finding the chord', see=still('swarm_out', 186), seen='The same birds, with trails', core=core_swarm,
    knobs=(('Flock', .6, '0.60'), ('Speed', .3, '0.30'), ('Grip', .7, '0.70'), ('Fear', .15, '0.15')),
    state=('Where 64 birds are and how fast they fly', 'Lives with the sound, at the size limit.'),
    sin=(('note', 'Chord', 'the perches', 0), ('level', 'Grip', 'how strongly', 0)), sout=(('sound', 'Out', 'all of them', 0), ('level', 'Order', 'how settled', 0)),
    pin=(('level', 'Wind', 'how strong', 0), ('level', 'Wind at', 'from where', 0), ('level', 'Fear', 'scatters them', 0)), pout=(('pict', 'Picture', 'the birds', 0), ('level', 'Centre X, Y', 'of the flock', 0)))
LATTICE = dict(
    name='LATTICE', role='harmony', one='ONE TRIANGLE ON A NET OF NOTES', what='Harmony as a place. A triangle covers three notes: that is the chord.',
    more='Slide it by one and one note changes. Far from home sounds far from home.',
    hear=chord, heard='Em, G, Bm, D: one note at a time', see=see_net, seen='The way the chord has come', core=lambda x, y: net(x, y, 256, 144, 40),
    knobs=(('Home', .4, 'D'), ('Pure', .8, '0.80'), ('Glide', .3, '90 ms'), ('Stay', .5, '1 bar')),
    state=('Where the triangle is, and its tuning', 'Lives with the sound. Moves wait for the beat.'),
    sin=(('hit', 'Step', 'one move', 0), ('note', 'Root', 'home note', 0)), sout=(('note', 'Low', '', 0), ('note', 'Middle', '', 0), ('note', 'High', '', 0)),
    pin=(('level', 'Pull X, Y', 'which way it goes', 0), ('level', 'Flip', 'major, minor', 0)), pout=(('pict', 'Picture', 'the way', 0), ('level', 'Distance', 'from home', 0)))
TAPE = dict(
    name='TAPE', role='memory', one='ONE LOOP, 8 PIECES', what='Records sound and picture together, and cuts them together.',
    more='Repeat, swap or reverse a piece and both follow. Lay new takes over old ones.',
    hear=slices, heard='The pieces in their new order', see=still('canyon_out', 186), seen='The piece that plays now', core=core_tape,
    knobs=(('Length', .4, '2 bars'), ('Speed', .75, '1.00'), ('Keep', .8, '0.80'), ('Jump', .2, '0.20')),
    state=('One head and one order, two recordings', 'Head: with the sound. Frames: up to one late.'),
    sin=(('sound', 'In', 'what to record', 0), ('hit', 'Record', 'on and off', 0), ('hit', 'Jump', 'to another piece', 0)), sout=(('sound', 'Out', '', 0),),
    pin=(('pict', 'Picture', 'what to record', 0), ('level', 'Jump to', 'which piece', 0)), pout=(('pict', 'Picture', 'the frame', 0), ('level', 'Head', 'where it is', 0)))


def sheet(n, title, items, stills):
    o = R(0, 0, W, H, '#0E0F11')
    for i, p in enumerate(items):
        o += pillar(40 + (i % 2) * 692, 93 + (i // 2) * 413, p)
    o += T(40, 34, title, 14.5, TX2) + R(1239, 18, 161, 23, '#2A2413', 11, C_OUT, 1) + T(1319.5, 34, 'Proposal, not built', 12.5, C_OUT, 600, a='middle')
    x = 40
    for k, t in (('sound', 'Sound'), ('level', 'Level'), ('hit', 'Hit'), ('note', 'Note'), ('pict', 'Picture')):
        o += sock(x + 6, 881, k, 5) + T(x + 21, 885, t, 12.5, TX2)
        x += 40 + tw(t, 12.5) + 14
    o += T(1400, 885, 'Estimates: a level from the picture reaches the sound 5-18 ms late, pixels 20-60 ms. Drawings computed from small simulations.', 12.5, TX2, a='end')
    save(n, o, title, stills)


# ---------------------------------------------------------------- three small instruments

SK, DEP, TOP = 40, 124, {'pict': 150, 'sound': 420}


def quad(x0, plane, u, v0, w, v1, fill, st, sw=1, extra=''):
    p = [at(x0, plane, a, b) for a, b in ((u, v0), (u + w, v0), (u + w, v1), (u, v1))]
    return P('M' + 'L'.join(f'{a:.1f},{b:.1f}' for a, b in p) + 'Z', st, sw, fill, extra + ' stroke-linejoin="round"')


def at(x0, plane, u, v):
    return x0 + u + (1 - v) * SK, TOP[plane] + v * DEP


def wire(x0, plane, kind, a, b, bow=0):
    """a and b are (u, v) on one plane."""
    (x1, y1), (x2, y2) = at(x0, plane, *a), at(x0, plane, *b)
    my = (y1 + y2) / 2 + bow
    d = f'M{x1:.1f},{y1:.1f}C{x1:.1f},{my:.1f} {x2:.1f},{my:.1f} {x2:.1f},{y2:.1f}'
    c = {'level': LEVEL, 'hit': HIT, 'note': NOTE, 'sound': SOUND, 'pict': PICT}[kind]
    return P(d, '#08090A', 5.5) + P(d, c, 3 if kind in ('pict', 'sound') else 2.2) + C(x1, y1, 2.6, c) + sock(x2, y2, kind, 3.4)


def instrument(x0, p):
    o = T(x0, 84, p['name'], 22, TX, 700, 'm', ls=1) + T(x0, 108, p['line'], 14, TX2)
    for plane, c, f, lab in (('sound', SOUND, '#14110C', 'SOUND'), ('pict', PICT, '#151118', 'PICTURE')):
        if plane == 'pict':  # columns stand on the sound plane, under the picture plane
            for nm, u, w, im in p['pillars']:
                yb, yt = at(x0, 'sound', 0, .50)[1], TOP['pict'] + DEP
                x = at(x0, 'sound', u, .50)[0]
                o += R(x, yt, w, yb - yt, '#2B2E33', 0, None, extra='opacity=".93"') + L(x, yt, x, yb, STEEL, 2) + L(x + w, yt, x + w, yb, STEEL, 2) + L(x, yb, x + w, yb, STEEL, 2)
                o += R(x + 4, yt + 14, w - 8, 20, 'url(#cap)', 2) + T(x + w / 2, yt + 28.5, nm, 11.5, '#17181B', 700, 'c', a='middle', ls=.5) + R(x + 4, yt + 34, w - 8, 104, '#0B0C0D')
                o += f'<svg x="{x + 4}" y="{yt + 36}" width="{w - 8}" height="100" viewBox="0 0 {w - 8} 100">{im(w - 8)}</svg>'
        o += quad(x0, plane, 0, 0, 400, 1, f, c, 1.4) + P('M%.1f,%.1fh400v5h-400Z' % at(x0, plane, 0, 1), fill=c, extra='opacity=".75"')
        o += T(x0 + (436 if plane == 'pict' else 400), TOP[plane] + (-7 if plane == 'pict' else DEP + 20), lab, 11.5, c, 600, 'c', a='end', ls=.8)
        for nm, u, w, im in p['pillars']:
            o += quad(x0, plane, u, .08, w, .50, '#24272C', STEEL, 1.8)
            cx, cy = at(x0, plane, u + w / 2, .29)
            o += T(cx, cy + 4, nm.capitalize(), 12, '#D5D9DF', 600, 'c', a='middle') if plane == 'pict' else ''
        for nm, u, w in p[plane]:
            cx, cy = at(x0, plane, u + w / 2, .81)
            o += quad(x0, plane, u, .68, w, .93, '#1E2024', '#4A4D54') + T(cx, cy + 4, nm, 12, TX, 500, 'c', a='middle')
        wires = ''.join(wire(x0, plane, *w) for w in p[plane + '_w'])
        if plane == 'sound':
            under = wires  # drawn after the columns, whose feet would cover the plugs
        else:
            o += under + wires
    y = 586
    o += T(x0, y, 'THE FIRST MINUTE', 12, TX2, 600, 'c', ls=1)
    for t, a, b in p['minute']:
        y += 29
        o += T(x0, y, t, 12, C_OUT, 500, 'm') + T(x0 + 46, y, a, 13.5, TX, 500) + (T(x0 + 46, y + 18, b, 13, TX2) if b else '')
        y += 17 if b else 0
    o += T(x0, 809, 'WHY IT IS ONE THING', 12, TX2, 600, 'c', ls=1)
    return o + T(x0, 830, p['why'][0], 13.5, TX) + T(x0, 849, p['why'][1], 13.5, TX)


def mini(n, at_=.5):
    return lambda w: picture(w / 2 - at_ * 178, 0, 178, n)


def mini_path(w):
    return R(0, 0, w, 100, '#0B0C0D') + ''.join(L(0, 12 + i * 11, w, 12 + i * 11, '#2C3744') for i in range(8)) + P('M' + 'L'.join(f'{a * w:.1f},{b * 100:.1f}' for a, b in D['path'][::6]), CREAM, 1.8) + C(D['path'][300][0] * w, D['path'][300][1] * 100, 3.6, ACC)


EMBER = dict(
    name='EMBER', line='A bell garden that plays itself, and that you tend.',
    pillars=(('WILDFIRE', 6, 88, mini('fire')), ('PLATE', 106, 88, mini('plate')), ('CANYON', 206, 88, mini('canyon', .3)), ('OUTPUT', 306, 88, mini('fire_out'))),
    sound=(('Clock', 8, 62), ('Sequencer', 88, 82), ('Kick', 188, 60), ('Mixer', 268, 70)),
    sound_w=(('hit', (39, .68), (22, .5)), ('hit', (90, .5), (112, .5), 14), ('hit', (52, .5), (110, .68)), ('hit', (72, .5), (200, .68), 7), ('note', (150, .68), (136, .5)), ('sound', (180, .5), (222, .5), 26), ('sound', (236, .68), (284, .68), -16), ('sound', (262, .5), (316, .68), -4), ('sound', (330, .68), (340, .5))),
    pict=(('Feedback', 118, 78), ('Composite', 232, 84)),
    pict_w=(('pict', (118, .5), (40, .5), 22), ('pict', (84, .5), (146, .68), 2), ('pict', (190, .8), (240, .8)), ('pict', (250, .5), (270, .68)), ('pict', (306, .68), (340, .5))),
    minute=(('0:00', 'Black and silent. You touch the picture: a fire starts.', 'Its front reaches the first ear, and the plate rings.'), ('0:15', 'It burns out. You touch twice, quickly: it curls,', 'and now it loops. Drag an ear away: its bell is later.'),
            ('0:30', 'The bright lines of the plate slow the fire down.', 'So every bell changes the rhythm of the next ones.'), ('0:50', 'You pull a canyon wall out. Rings fly further,', 'and the echoes open up with them.')),
    why=('The fire strikes the plate, and the figure of the plate', 'slows the fire. That circle runs through both planes.'))
SIGN = dict(
    name='SIGNATURE', line='One hand, one line, one voice. For playing in front of people.',
    pillars=(('PATH', 26, 96, mini_path), ('CANYON', 166, 96, mini('canyon', .3)), ('OUTPUT', 300, 94, mini('canyon_out'))),
    sound=(('Clock', 4, 52), ('Oscillator', 66, 76), ('Filter', 152, 54), ('VCA', 216, 46), ('ADSR', 272, 56)),
    sound_w=(('hit', (30, .68), (38, .5)), ('note', (62, .5), (92, .68)), ('level', (86, .5), (166, .68), 3), ('hit', (110, .5), (300, .68), -10), ('sound', (142, .8), (152, .8)), ('sound', (206, .8), (216, .8)), ('level', (272, .8), (262, .8)), ('sound', (240, .68), (222, .5)), ('sound', (252, .5), (330, .5), 24)),
    pict=(('Feedback', 60, 78), ('Composite', 210, 84)),
    pict_w=(('pict', (50, .5), (84, .68)), ('level', (112, .5), (184, .5), 22), ('pict', (138, .8), (210, .8)), ('pict', (236, .5), (250, .68)), ('pict', (294, .8), (336, .5), 6)),
    minute=(('0:00', 'You draw one stroke. The dot runs along it: a melody,', 'and it repeats, always two bars long.'), ('0:15', 'You draw a loop into it. The melody gets a fast run', 'exactly where the curl is.'),
            ('0:30', 'The voice sits where the dot is, so its echoes swing', 'from near to far with every pass.'), ('0:50', 'You turn up Fade. The line forgets itself, and you', 'keep drawing to keep it alive.')),
    why=('The stroke is the melody, the picture and the place', 'the voice stands. There is nothing else to look at.'))
CHOIR = dict(
    name='CHOIR', line='Slow chords sung by a flock. A drone set or a gallery piece.',
    pillars=(('LATTICE', 6, 88, lambda w: net(0, 0, w, 100, 32, False)), ('SWARM', 106, 88, mini('swarm_out')), ('THROAT', 206, 88, mini('throat_out')), ('OUTPUT', 306, 88, mini('swarm_out'))),
    sound=(('Clock Div', 8, 76), ('LFO', 186, 46), ('Reverb', 262, 66)),
    sound_w=(('hit', (44, .68), (30, .5)), ('note', (76, .5), (122, .5), 24), ('sound', (182, .5), (216, .5), 14), ('level', (212, .68), (240, .5)), ('sound', (274, .5), (284, .68)), ('sound', (310, .68), (340, .5))),
    pict=(('Field', 10, 60), ('Composite', 200, 84)),
    pict_w=(('level', (36, .68), (44, .5)), ('level', (166, .5), (222, .5), 20), ('pict', (136, .5), (214, .68), 5), ('pict', (262, .5), (258, .68)), ('pict', (284, .8), (340, .5), 6)),
    minute=(('0:00', 'A hum. Sixty-four birds wander, and each is a voice.', 'It is a cloud of sound with no chord in it.'), ('0:12', 'The first beat of the clock: three perches appear.', 'The birds land, and the cloud becomes D major.'),
            ('0:30', 'The triangle slides by one. A third of the flock', 'flies to the next perch, and you hear them go.'), ('0:50', 'You push the wind up. The flock leans into the throat', 'and the choir opens from "oo" to "ah".')),
    why=('One chord is a triangle, three perches, a settled flock', 'and an open throat. You can follow it by eye or by ear.'))


def instruments():
    o = R(0, 0, W, H, '#0E0F11') + T(40, 34, 'Three small instruments made of these. Steel columns stand in both planes.', 14.5, TX2)
    o += R(1239, 18, 161, 23, '#2A2413', 11, C_OUT, 1) + T(1319.5, 34, 'Proposal, not built', 12.5, C_OUT, 600, a='middle')
    for i, p in enumerate((EMBER, SIGN, CHOIR)):
        o += instrument(40 + i * 461, p)
    x = 40
    for k, t in (('sound', 'Sound'), ('level', 'Level'), ('hit', 'Hit'), ('note', 'Note'), ('pict', 'Picture')):
        o += sock(x + 6, 881, k, 5) + T(x + 21, 885, t, 12.5, TX2)
        x += 40 + tw(t, 12.5) + 14
    save('I3-instruments', o, 'three small instruments', ('fire', 'fire_out', 'plate', 'canyon', 'canyon_out', 'swarm_out', 'throat_out'))


def save(n, body, title, stills=()):
    s = page(W, H, body, 'kabl, ' + title, stills)
    open(f'../{n}.html', 'w').write(s)
    print(n, len(s) // 1024, 'KB')


if __name__ == '__main__':
    sheet('I1-first-four', 'The first four pillars, each with both sides open. The middle is shared: turn a knob there from either side.', (PLATE, FIRE, CANYON, PATH), ('plate', 'plate_out', 'fire', 'fire_out', 'canyon', 'canyon_out'))
    sheet('I2-more', 'Four more: a filter, a pad, harmony and a memory.', (THROAT, SWARM, LATTICE, TAPE), ('throat_out', 'swarm_out', 'plate_out', 'fire_out', 'canyon_out'))
    instruments()
