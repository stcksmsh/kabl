"""Render the example picture (noise field + ring -> composite -> feedback) as JPEG stills for the mockups."""
import numpy as np
from scipy.ndimage import zoom, map_coordinates, gaussian_filter
from PIL import Image
W, H = 1280, 720
rng = np.random.default_rng(7)
def noise(freq):
    gy, gx = int(freq*9/16)+4, int(freq)+4
    g = rng.random((gy, gx))
    y = np.linspace(1, 1+freq*9/16, H); x = np.linspace(1, 1+freq, W)
    return map_coordinates(g, np.meshgrid(y, x, indexing='ij'), order=3, mode='reflect')
def fbm(f):
    return sum(noise(f*2**i)*.5**i for i in range(6))/1.97
yy, xx = np.mgrid[0:H, 0:W].astype(float)
def field(f):
    base, wx, wy = fbm(f), fbm(f*.8), fbm(f*.8)
    n = map_coordinates(base, [yy+(wy-.5)*420, xx+(wx-.5)*420], order=1, mode='reflect')
    n = np.clip((n-.3)/.42, 0, 1); m = np.clip((wx-.3)/.42, 0, 1)
    c0, c1, c2, c3 = map(np.array, ([.02,.03,.07],[.05,.24,.33],[.25,.72,.68],[.98,.62,.24]))
    n = n[..., None]; m = m[..., None]
    a = c0+(c1-c0)*np.clip(n*2, 0, 1)+(c2-c1)*np.clip(n*2-1, 0, 1)**1.3
    return np.clip(a+(c3-a)*np.clip(m*n*1.7-.62, 0, 1), 0, 1)
r = np.hypot(xx-W/2, yy-H/2)
ang = np.arctan2(yy-H/2, xx-W/2)
def ring(rad, w, col=(1, .93, .82)):
    wob = rad*(1+.018*np.sin(ang*5+rad*.03))
    g = np.exp(-((r-wob)/w)**2)+.35*np.exp(-np.abs(r-wob)/(w*5))
    return g[..., None]*np.array(col)
def feed(img, amt=.86, z=1.055, rot=.02, n=14):
    buf = np.zeros_like(img)
    c, s = np.cos(rot)/z, np.sin(rot)/z
    sy, sx = H/2+(yy-H/2)*c-(xx-W/2)*s, W/2+(yy-H/2)*s+(xx-W/2)*c
    for _ in range(n):
        b = np.stack([map_coordinates(buf[..., k], [sy, sx], order=1, cval=0) for k in range(3)], -1)
        buf = np.maximum(img, b*amt*np.array([1.0, .93, .97]))
    return buf
def save(name, a, w):
    Image.fromarray((np.clip(a, 0, 1)**.9*255).astype('uint8')).resize((w, w*9//16), Image.LANCZOS).save(name, quality=88)
f = field(3.2); rg = ring(150, 7)
for tag, b in (('dim', .22), ('lit', .72)):
    F = f*b; C = F+rg; O = feed(rg*1.0+0*F, .84)+feed(F, .55, n=5)
    save(f'field_{tag}.jpg', F, 360); save(f'comp_{tag}.jpg', C, 360); save(f'out_{tag}.jpg', O, 1280)
save('ring.jpg', rg, 360)
