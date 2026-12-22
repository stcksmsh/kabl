"""Contrast (WCAG 2) and colour-vision simulation (Machado, Oliveira and Fernandes 2009, severity 1.0, linear RGB). Colour distance is CIEDE2000."""
import itertools
import math

CVD = {'deuteranopia': ((.367322, .860646, -.227968), (.280085, .672501, .047413), (-.011820, .042940, .968881)),
       'protanopia': ((.152286, 1.052583, -.204868), (.114503, .786281, .099216), (-.003882, -.048116, 1.051998))}


MIXED = {}   # what over() made, so that the light theme can mix its own colours the same way


def rgb(h):
    return [int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)]


def hexa(c):
    return '#' + ''.join(f'{round(min(1, max(0, v)) * 255):02X}' for v in c)


def lin(c):
    return [v / 12.92 if v <= .04045 else ((v + .055) / 1.055) ** 2.4 for v in c]


def unlin(c):
    return [12.92 * v if v <= .0031308 else 1.055 * v ** (1 / 2.4) - .055 for v in (min(1, max(0, v)) for v in c)]


def lum(h):
    return sum(a * b for a, b in zip((.2126, .7152, .0722), lin(rgb(h))))


def contrast(a, b):
    a, b = sorted((lum(a), lum(b)))
    return (b + .05) / (a + .05)


def over(top, op, back):
    """The colour that is seen when `top` is painted with opacity `op` on `back`."""
    r = hexa([a * op + b * (1 - op) for a, b in zip(rgb(top), rgb(back))])
    MIXED[r] = top, op, back
    return r


def simulate(h, kind):
    v = lin(rgb(h))
    return hexa(unlin([sum(m * x for m, x in zip(row, v)) for row in CVD[kind]])) if kind != 'normal' else h


def lab(h):
    r, g, b = lin(rgb(h))
    f = lambda t: t ** (1 / 3) if t > .008856 else 7.787 * t + 16 / 116
    x, y, z = f((.4124 * r + .3576 * g + .1805 * b) / .95047), f(.2126 * r + .7152 * g + .0722 * b), f((.0193 * r + .1192 * g + .9505 * b) / 1.08883)
    return 116 * y - 16, 500 * (x - y), 200 * (y - z)


def distance(h1, h2):
    (l1, a1, b1), (l2, a2, b2) = lab(h1), lab(h2)
    cm = ((math.hypot(a1, b1) + math.hypot(a2, b2)) / 2) ** 7
    g = .5 * (1 - math.sqrt(cm / (cm + 25 ** 7)))
    a1, a2 = a1 * (1 + g), a2 * (1 + g)
    c1, c2 = math.hypot(a1, b1), math.hypot(a2, b2)
    h1, h2 = math.degrees(math.atan2(b1, a1)) % 360, math.degrees(math.atan2(b2, a2)) % 360
    dh = 0 if c1 * c2 == 0 else (h2 - h1 + 180) % 360 - 180
    hm = h1 + h2 if c1 * c2 == 0 else (h1 + dh / 2) % 360
    lm, cc = (l1 + l2) / 2, (c1 + c2) / 2
    t = 1 - .17 * math.cos(math.radians(hm - 30)) + .24 * math.cos(math.radians(2 * hm)) + .32 * math.cos(math.radians(3 * hm + 6)) - .2 * math.cos(math.radians(4 * hm - 63))
    sl, sc, sh = 1 + .015 * (lm - 50) ** 2 / math.sqrt(20 + (lm - 50) ** 2), 1 + .045 * cc, 1 + .015 * cc * t
    rt = -2 * math.sqrt(cc ** 7 / (cc ** 7 + 25 ** 7)) * math.sin(math.radians(60 * math.exp(-((hm - 275) / 25) ** 2)))
    x, y, z = (l2 - l1) / sl, (c2 - c1) / sc, 2 * math.sqrt(c1 * c2) * math.sin(math.radians(dh / 2)) / sh
    return math.sqrt(x * x + y * y + z * z + rt * y * z)


def closest(colours, kind):
    """The pair of named colours that is hardest to tell apart: (distance, name, name)."""
    return min((distance(simulate(colours[a], kind), simulate(colours[b], kind)), a, b) for a, b in itertools.combinations(colours, 2))
