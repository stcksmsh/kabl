"""Draws the example picture as JPEG stills: field, ring, the Shape line, composite, feedback. Run once: python3 picture.py"""
import numpy as np
from scipy.ndimage import map_coordinates
from PIL import Image
W, H = 960, 540
rng = np.random.default_rng(7)
yy, xx = np.mgrid[0:H, 0:W].astype(float)
R, A = np.hypot(xx - W / 2, yy - H / 2), np.arctan2(yy - H / 2, xx - W / 2)


def noise(f):
    g = rng.random((int(f * 9 / 16) + 4, int(f) + 4))
    return map_coordinates(g, np.meshgrid(np.linspace(1, 1 + f * 9 / 16, H), np.linspace(1, 1 + f, W), indexing='ij'), order=3, mode='reflect')


def fbm(f):
    return sum(noise(f * 2 ** i) * .5 ** i for i in range(6)) / 1.97


def field(f):
    base, wx, wy = fbm(f), fbm(f * .8), fbm(f * .8)
    n = map_coordinates(base, [yy + (wy - .5) * 320, xx + (wx - .5) * 320], order=1, mode='reflect')
    n, m = np.clip((n - .3) / .42, 0, 1)[..., None], np.clip((wx - .3) / .42, 0, 1)[..., None]
    c0, c1, c2, c3 = map(np.array, ([.02, .03, .07], [.05, .24, .33], [.25, .72, .68], [.98, .62, .24]))
    a = c0 + (c1 - c0) * np.clip(n * 2, 0, 1) + (c2 - c1) * np.clip(n * 2 - 1, 0, 1) ** 1.3
    return np.clip(a + (c3 - a) * np.clip(m * n * 1.7 - .62, 0, 1), 0, 1)


def disp(a):  # the same line gen.py draws on the pillar
    return .15 * np.cos(5 * a + .4) + .10 * np.cos(2 * a - .6) + .035 * np.cos(9 * a + 1)


def line(rad, w, col):
    g = np.exp(-((R - rad) / w) ** 2) + .33 * np.exp(-np.abs(R - rad) / (w * 5))
    return g[..., None] * np.array(col)


def feed(img, amt, z=1.075, rot=.03, n=14):
    buf = np.zeros_like(img)
    c, s = np.cos(rot) / z, np.sin(rot) / z
    sy, sx = H / 2 + (yy - H / 2) * c - (xx - W / 2) * s, W / 2 + (yy - H / 2) * s + (xx - W / 2) * c
    for _ in range(n):
        b = np.stack([map_coordinates(buf[..., k], [sy, sx], order=1, cval=0) for k in range(3)], -1)
        buf = np.maximum(img, b * amt * np.array([1.0, .93, .97]))
    return buf


def save(name, a, w, q=84):
    Image.fromarray((np.clip(a, 0, 1) ** .9 * 255).astype('uint8')).resize((w, w * 9 // 16), Image.LANCZOS).save(name + '.jpg', quality=q)


f = field(3.2) * .66
ring = line(205, 3.5, (1, .60, .74))
shape = line(118 * (1 + disp(A)), 5, (1, .94, .84))
save('field', f, 320), save('ring', ring, 240), save('shape', shape, 320), save('comp', f + ring + shape, 320)
save('out', feed(ring + shape, .85) + feed(f, .5, n=5), 640)
