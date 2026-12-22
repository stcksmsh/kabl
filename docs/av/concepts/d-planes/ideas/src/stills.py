"""Small simulations behind the idea sheets: the pictures and the sound placeholders come from the same numbers.
Run in this folder before gen.py: python3 -B stills.py   (writes git-ignored JPEGs and data.json)
From memory: modal synthesis and Chladni figures, Greenberg-Hastings excitable media, image-source echoes (Allen and Berkley),
Reynolds flocking, Kelly-Lochbaum tubes."""
import json
import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, map_coordinates

W, H = 520, 292
AR = W / H
rng = np.random.default_rng(5)
X, Y = np.meshgrid(np.linspace(0, 1, W), np.linspace(0, 1, H))
CREAM, AMBER, TEAL, PINK, NIGHT = map(np.array, ([1, .95, .86], [.95, .55, .2], [.16, .62, .58], [.86, .36, .58], [.02, .025, .05]))
D = {}


def save(name, a, w=W, q=82):
    im = Image.fromarray((np.clip(a, 0, 1) * 255).astype('uint8'))
    im.resize((w, round(w * im.height / im.width)), Image.LANCZOS).save(name + '.jpg', quality=q)


def ramp(t, stops):
    t = np.clip(t, 0, 1) * (len(stops) - 1)
    i = np.minimum(t.astype(int), len(stops) - 2)
    s = np.array(stops)
    return s[i] + (s[i + 1] - s[i]) * (t - i)[..., None]


# ---------------------------------------------------------------- Plate: 40 modes, one strike point, one resting hand
STRIKE, HAND = (.5, .22), (.5, .70)
modes = sorted(((m / AR) ** 2 + n ** 2, m, n) for m in range(10) for n in range(8) if m + n > 1)[:40]
phi = lambda m, n, x, y: np.cos(np.pi * m * x) * np.cos(np.pi * n * y)
u, sig, t = np.zeros((H, W)), 0, np.arange(int(.35 * 48000)) / 48000
for f, m, n in modes:
    w = phi(m, n, *STRIKE)
    dec = 1.6 + .5 * f + 14 * phi(m, n, *HAND) ** 2
    u += w * np.exp(-dec * .05) * phi(m, n, X, Y)
    sig = sig + w * np.exp(-dec * t) * np.sin(2 * np.pi * 90 * f / modes[0][0] * t) / (1 + .1 * f)
u /= np.abs(u).max()
off = np.abs(u) / (np.hypot(*np.gradient(u)) + .0018)  # distance to the nearest still line, in pixels
line = np.exp(-(off / 2.6) ** 2) + .28 * np.exp(-off / 9)
save('plate', line[..., None] * CREAM * .95 + NIGHT)
lit = np.abs(u)[..., None] ** .7
save('plate_out', np.where(u[..., None] > 0, AMBER, TEAL) * lit * .95 + (line ** 1.4)[..., None] * CREAM * .75 + NIGHT)
b = np.array_split(sig / np.abs(sig).max(), 176)
D['strike'], D['hand'] = STRIKE, HAND
D['plate'] = [[float(q.min()), float(q.max())] for q in b]

# ---------------------------------------------------------------- Wildfire: a cell burns if enough neighbours burn, then rests
GW, GH = 48, 27
REST = np.where(np.arange(GW) < 28, 11, 17) * np.ones((GH, 1), int)  # the right side rests longer, so it skips laps
walls = np.zeros((GH, GW), bool)
walls[17:23, 13:16] = True
oy, ox = [v.ravel() for v in np.mgrid[-2:3, -2:3]]
near = [(a, b) for a, b in zip(oy, ox) if 0 < a * a + b * b <= 5]


def burn(g):
    p = np.pad(g == 1, 2)
    n = sum(p[2 + a:2 + a + GH, 2 + b:2 + b + GW].astype(int) for a, b in near)
    nxt = np.where(g > 0, np.where(g >= REST, 0, g + 1), 0)
    nxt[(g == 0) & (n >= 3)] = 1
    nxt[walls] = 0
    return nxt


g = np.zeros((GH, GW), int)
for k in range(11):  # a broken front: it curls into spirals by itself
    g[8:20, 22 - k] = k + 1
EARS = [(9, 8), (24, 21), (41, 14)]
hist = []
for step in range(400):
    g = burn(g)
    hist.append([int(g[y, x] == 1) for x, y in EARS])
D['fire'] = hist[-32:]
D['ears'] = [((x + .5) / GW, (y + .5) / GH) for x, y in EARS]
print('fire, 32 steps per ear:', *(''.join('.x'[h[i]] for h in hist[-32:]) for i in range(3)), 'burning', int((g == 1).sum()))
heat = np.where(g > 0, 1 - (g - 1) / REST, 0) ** 1.5
pal = [NIGHT, [.10, .05, .16], [.42, .10, .30], [.86, .30, .20], [1, .72, .30], [1, .97, .88]]
S = 10
big = ramp(heat, pal).repeat(S, 0).repeat(S, 1)
big += (np.arange(GW * S) >= 28 * S)[None, :, None] * np.array([.05, .06, .09]) * (1 - big)
big[walls.repeat(S, 0).repeat(S, 1)] = [.20, .21, .24]
big[::S] *= .45
big[:, ::S] *= .45
save('fire', big, q=80)
yy, xx = np.mgrid[0:H, 0:W]
z = map_coordinates(gaussian_filter(heat, .55), [yy / H * GH - .5, xx / W * GW - .5], order=3, mode='nearest')
save('fire_out', ramp(z * 1.12, pal) + gaussian_filter(np.clip(z - .55, 0, 1), 9)[..., None] * np.array([1, .5, .25]) * 1.4)

# ---------------------------------------------------------------- Canyon: every echo is a mirror image of the mouth
x0, y0, x1, y1 = .05 * AR, .09, .95 * AR, .91  # four walls
MOUTH, EAR = (.27 * AR, .62), (.74 * AR, .33)
notes = [(.16, 1.), (.60, .85), (1.22, .8)]  # how long ago each sound was made (in screen heights), how loud
col, acc, taps = np.zeros((H, W, 3)), np.zeros((H, W)), []
for i in range(-2, 3):
    for j in range(-2, 3):
        sx = i * (x1 - x0) + (MOUTH[0] if i % 2 == 0 else x0 + x1 - MOUTH[0])
        sy = j * (y1 - y0) + (MOUTH[1] if j % 2 == 0 else y0 + y1 - MOUTH[1])
        d, k = np.hypot(X * AR - sx, Y - sy), .62 ** (abs(i) + abs(j))
        for (age, amp), c in zip(notes, (CREAM, AMBER, TEAL * 1.5)):
            v = k * amp * (np.exp(-((d - age) / .007) ** 2) + .30 * np.exp(-np.clip(age - d, 0, 9) / .09) * (d < age))
            acc += v
            col += v[..., None] * c
        e = float(np.hypot(EAR[0] - sx, EAR[1] - sy))
        taps.append((e, k / (1 + .35 * e)))
inside = ((X * AR > x0) & (X * AR < x1) & (Y > y0) & (Y < y1))[..., None]
D['taps'], D['mouth'], D['ear'] = sorted(taps), (MOUTH[0] / AR, MOUTH[1]), (EAR[0] / AR, EAR[1])
print('canyon echoes at the ear:', len(taps))
save('canyon', acc[..., None] * inside * CREAM * .8 + NIGHT + inside * .03)
save('canyon_out', col * inside + NIGHT)

# ---------------------------------------------------------------- Path: a drawn line; crossing a note line plays that note
c = np.array([[.05, .62], [.13, .30], [.24, .16], [.33, .40], [.27, .70], [.40, .84], [.52, .52], [.60, .20], [.72, .30], [.70, .60], [.80, .80], [.93, .55], [.95, .28]])
tt = np.linspace(0, len(c) - 1, 1200)
from scipy.interpolate import CubicSpline
pts = CubicSpline(np.arange(len(c)), c)(tt)
s = np.r_[0, np.cumsum(np.hypot(*(np.diff(pts, axis=0) * [AR, 1]).T))]
pts = np.stack([np.interp(np.linspace(0, s[-1], 480), s, pts[:, k]) for k in (0, 1)], 1)  # even speed along the line
rows = [.12 + .76 * i / 7 for i in range(8)]
hits = [((i + 1) / 480, k) for i in range(479) for k, r in enumerate(rows) if (pts[i, 1] - r) * (pts[i + 1, 1] - r) < 0]
D['path'], D['rows'], D['hits'] = pts.round(4).tolist(), rows, hits
print('path hits:', len(hits))

# ---------------------------------------------------------------- Throat: 32 widths; the widths are the filter
i = np.linspace(0, 1, 32)
wid = .30 + .55 * np.exp(-((i - .30) / .17) ** 2) + .62 * np.exp(-((i - .86) / .13) ** 2) - .20 * np.exp(-((i - .60) / .08) ** 2)
wid[:3] = [.16, .15, .22]
fr = np.linspace(80, 4800, 300)
k = 2 * np.pi * fr / 350 * (1 - .012j)
A = np.tile(np.eye(2, dtype=complex), (300, 1, 1))
for a in wid ** 2:
    q, L = np.moveaxis(np.array([[np.cos(k * .17 / 32), 1j * np.sin(k * .17 / 32) / a], [1j * a * np.sin(k * .17 / 32), np.cos(k * .17 / 32)]]), 2, 0), .17
    A = A @ q
D['wid'] = wid.tolist()
D['formant'] = (-20 * np.log10(np.abs(A[:, 1, 1]) + 1e-3)).round(2).tolist()
r = np.interp(X, np.linspace(.04, .96, 32), gaussian_filter(wid, .8)) * .40 * ((X > .04) & (X < .96))
v = (Y - .5) / np.maximum(r, 1e-6)
body = np.abs(v) < 1
shade = np.sqrt(np.clip(1 - v ** 2, 0, 1))
rib = .55 + .45 * np.cos(X * 2 * np.pi * 32 + 3.0 * shade)
glow = np.exp(-np.clip(np.abs(Y - .5) - r, 0, 1) / .035) * ~body * ((X > .03) & (X < .97))
save('throat_out', (body * (.18 + .82 * (1 - shade) ** .8) * rib)[..., None] * ramp(X, [PINK, AMBER, CREAM]) + glow[..., None] * PINK * .35 + NIGHT)

# ---------------------------------------------------------------- Swarm: 64 birds, three perches; height is pitch
N, perch = 64, np.array([.24, .47, .74])
p, v = rng.random((N, 2)) * [1, .9] + [0, .05], rng.normal(0, .006, (N, 2))
trail = []
for step in range(150):
    dv = p[None] - p[:, None]
    dv[..., 0] -= np.round(dv[..., 0])
    dist = np.hypot(dv[..., 0] * AR, dv[..., 1]) + np.eye(N)
    nb = (dist < .16)
    v = v * .93 + .05 * ((nb[..., None] * v[None]).sum(1) / np.maximum(nb.sum(1), 1)[:, None] - v)
    v -= .0009 * ((dist < .05)[..., None] * dv / dist[..., None]).sum(1)
    goal = perch[np.abs(p[:, 1:2] - perch).argmin(1)]
    v[:, 1] += (.0035 if step > 60 else 0) * (goal - p[:, 1]) + rng.normal(0, .0016 if step < 60 else .0004, N)
    v[:, 0] += .0004 + rng.normal(0, .0006, N)
    p = p + v
    p[:, 0] %= 1
    trail.append(p.copy())
trail = np.array(trail)
SNAP = 100
D['birds'] = np.concatenate([trail[SNAP], trail[SNAP] - trail[SNAP - 6]], 1).round(4).tolist()
D['pitches'] = trail[::3, ::3, 1].round(3).T.tolist()
D['perch'] = perch.tolist()
a = np.zeros((H, W))
for q in range(SNAP - 26, SNAP + 1):
    for x, y in trail[q]:
        if 0 <= y < 1:
            a[int(y * H), int(x * W)] += ((q - SNAP + 27) / 27) ** 2
a = gaussian_filter(a, 1.5) * 9 + gaussian_filter(a, 9) * 28
save('swarm_out', a[..., None] * ramp(Y, [PINK * 1.1, AMBER, TEAL * 1.2]) + np.clip(a - .7, 0, 1)[..., None] * CREAM + NIGHT)
json.dump(D, open('data.json', 'w'))
