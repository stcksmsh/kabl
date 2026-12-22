"""Drawing kit for the mockups: emits plain HTML with one inline SVG. Colours are kabl's graphite theme."""
import base64, math, os, subprocess
from PIL import ImageFont
HERE = os.path.dirname(os.path.abspath(__file__))
LOGO = open(os.path.join(HERE, '../../../../../docs/design/redesign/g4/logo/kabl-lockup-rebuilt.svg')).read()
LOGO = LOGO[LOGO.index('<g'):LOGO.rindex('</svg>')]
BG, BAR, SURF, RAISED, INSET, LINE, LINE2 = '#111214', '#17181B', '#1A1B1E', '#232529', '#0F1012', '#2A2C31', '#393C42'
TX, TX2, TX3, RACK, RAIL = '#ECEAE6', '#A8A59F', '#7D7A74', '#0C0D0E', '#1B1C1F'
ACC, ACCINK, GOOD, WARN, BAD = '#F2A33A', '#1C1206', '#5CCB8A', '#E3A93C', '#F06A5F'
COL = {'audio': '#F59E3A', 'cv': '#3FC2B0', 'gate': '#A78BFA', 'pitch': '#5AA6F5', 'pic': '#F08BC0'}
# bridge/video socket types reuse the rack colour of the jack they come from
TYP = {'level': 'cv', 'hit': 'gate', 'note': 'pitch', 'sound': 'audio', 'pic': 'pic'}
CAT = {'osc': '#E8836A', 'filter': '#8CC9A1', 'mod': '#A79BEA', 'amp': '#DDC46C', 'time': '#6DB4DE', 'drum': '#E8836A'}
def tc(t): return COL[TYP[t]]
_f = {}
def tw(s, size, mono=False, w=500):
    if mono: return len(s)*size*.6
    k = 'SemiBold' if w >= 600 else 'Medium' if w >= 500 else 'Regular'
    if k not in _f:
        p = subprocess.run(['fc-match', '-f', '%{file}', f'IBM Plex Sans:style={k}'], capture_output=True, text=True).stdout
        _f[k] = ImageFont.truetype(p, 100)
    return _f[k].getlength(s)*size/100
def esc(s): return str(s).replace('&', '&amp;').replace('<', '&lt;')
def img(name): return 'data:image/jpeg;base64,'+base64.b64encode(open(os.path.join(HERE, name), 'rb').read()).decode()

ICONS = {'undo': 'M-6,-1H3a4,4 0 0 1 0,8h-2M-6,-1l4,-4M-6,-1l4,4', 'redo': 'M6,-1H-3a4,4 0 0 0 0,8h2M6,-1l-4,-4M6,-1l-4,4',
         'x': 'M-4,-4L4,4M4,-4L-4,4', 'plus': 'M-5,0H5M0,-5V5', 'left': 'M2.5,-5L-2.5,0L2.5,5', 'right': 'M-2.5,-5L2.5,0L-2.5,5',
         'down': 'M-4,-2L0,2L4,-2', 'fit': 'M-6,-2V-6H-2M2,-6H6V-2M6,2V6H2M-2,6H-6V2', 'search': 'M2,2L6,6M3,-1a4,4 0 1 1 -8,0a4,4 0 0 1 8,0',
         'screen': 'M-7,-5H7V4H-7ZM-3,7H3M0,4V7', 'snow': 'M0,-6V6M-5.2,-3L5.2,3M5.2,-3L-5.2,3', 'moon': 'M-5,-5H5V5H-5Z',
         'pop': 'M-1,-5H-5V5H5V1M1,-5H5V-1M5,-5L-1,1'}

class Page:
    def __init__(s, w, h, title):
        s.w, s.h, s.title, s.o, s.defs, s.imgs, s.n = w, h, title, [], [], {}, 0
    def a(s, x): s.o.append(x)
    def T(s, x, y, t, size=12, fill=TX, w=400, a='start', mono=False, ls=0, op=1):
        s.a(f'<text x="{x:.1f}" y="{y:.1f}" font-size="{size}" fill="{fill}" font-weight="{w}" text-anchor="{a}"'
            + (' class="m"' if mono else '') + (f' letter-spacing="{ls}"' if ls else '') + (f' opacity="{op}"' if op != 1 else '') + f'>{esc(t)}</text>')
    def R(s, x, y, w, h, fill='none', st=None, r=0, sw=1, op=1, dash=None):
        s.a(f'<rect x="{x:.1f}" y="{y:.1f}" width="{w:.1f}" height="{h:.1f}" rx="{r}" fill="{fill}"'
            + (f' stroke="{st}" stroke-width="{sw}"' if st else '') + (f' opacity="{op}"' if op != 1 else '') + (f' stroke-dasharray="{dash}"' if dash else '') + '/>')
    def L(s, x1, y1, x2, y2, st=LINE, sw=1, dash=None, op=1, cap='butt'):
        s.a(f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" stroke="{st}" stroke-width="{sw}" stroke-linecap="{cap}" opacity="{op}"' + (f' stroke-dasharray="{dash}"' if dash else '') + '/>')
    def C(s, x, y, r, fill='none', st=None, sw=1, op=1):
        s.a(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{r:.1f}" fill="{fill}"' + (f' stroke="{st}" stroke-width="{sw}"' if st else '') + (f' opacity="{op}"' if op != 1 else '') + '/>')
    def P(s, d, st=TX2, sw=1.6, fill='none', op=1, dash=None, cap='round'):
        s.a(f'<path d="{d}" fill="{fill}" stroke="{st}" stroke-width="{sw}" stroke-linecap="{cap}" stroke-linejoin="round" opacity="{op}"' + (f' stroke-dasharray="{dash}"' if dash else '') + '/>')
    def clip(s, x, y, w, h, r=0):
        s.n += 1
        s.defs.append(f'<clipPath id="c{s.n}"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}"/></clipPath>')
        s.a(f'<g clip-path="url(#c{s.n})">')
    def g(s, attr): s.a(f'<g {attr}>')
    def end(s): s.a('</g>')
    def I(s, name, x, y, w, h, r=3, op=1):
        if name not in s.imgs:
            s.imgs[name] = f'im{len(s.imgs)}'
            s.defs.append(f'<symbol id="{s.imgs[name]}" viewBox="0 0 16 9" preserveAspectRatio="xMidYMid slice"><image href="{img(name)}" width="16" height="9"/></symbol>')
        s.clip(x, y, w, h, r); s.a(f'<use href="#{s.imgs[name]}" x="{x}" y="{y}" width="{w}" height="{h}" opacity="{op}"/>'); s.end()
    def out(s, path):
        css = ('html,body{margin:0;background:#111214}svg{display:block;font-family:"IBM Plex Sans",system-ui,sans-serif}'
               '.m{font-family:"IBM Plex Mono",ui-monospace,monospace}')
        open(path, 'w').write(f'<!DOCTYPE html>\n<html lang="en"><head><meta charset="utf-8"><title>{esc(s.title)}</title><style>{css}</style></head><body>\n'
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{s.w}" height="{s.h}" viewBox="0 0 {s.w} {s.h}">\n<defs>{"".join(s.defs)}</defs>\n' + '\n'.join(s.o) + '\n</svg></body></html>\n')

    # ---- shared language -------------------------------------------------------------------------
    def sock(s, x, y, t, on=True, r=6, op=1, halo=False, bg=BG):
        """Bridge/video socket. Shape says the type: circle level, diamond hit, triangle note, double ring sound, square picture."""
        c = tc(t); f = c if on else bg
        s.g(f'opacity="{op}"')
        if halo: s.C(x, y, r+7, c, op=.25); s.C(x, y, r+3.5, 'none', c, 1.5, .8)
        def shape(k, fill, st, sw):
            if t == 'level': s.C(x, y, k, fill, st, sw)
            elif t == 'hit': s.P(f'M{x},{y-k*1.25}L{x+k*1.25},{y}L{x},{y+k*1.25}L{x-k*1.25},{y}Z', st, sw, fill)
            elif t == 'note': s.P(f'M{x-k*.9},{y-k*1.05}L{x+k*1.2},{y}L{x-k*.9},{y+k*1.05}Z', st, sw, fill)
            elif t == 'sound': s.C(x, y, k*1.1, bg, st, sw); s.C(x, y, k*.5, fill, st if sw < 3 else 'none', sw)
            else: s.R(x-k, y-k, 2*k, 2*k, fill, st, 1.5, sw)
        shape(r, bg, bg, 4.5); shape(r, f, c, 1.8); s.end()
    def jack(s, x, y, c, on=False, r=8, op=1):
        """Rack jack, as in kabl: dark nut, colour ring, filled when a plug is in."""
        s.g(f'opacity="{op}"'); s.C(x, y, r+2.5, '#2B2D32', '#45484E'); s.C(x, y, r*.72, c if on else '#060607', c, 2)
        if on: s.C(x, y, r*.3, '#1a1206', op=.35)
        s.end()
    def cable(s, x1, y1, x2, y2, c, sag=40, sw=4, op=1, glow=False, side=None):
        """Sagging rack cable. side='r' ends horizontally into the bridge edge."""
        dx = x2-x1
        if side == 'r': d = f'M{x1:.0f},{y1:.0f}C{x1+dx*.12:.0f},{y1+sag:.0f} {x2-max(46,abs(dx)*.3):.0f},{y2+sag*.55:.0f} {x2:.0f},{y2:.0f}'
        else: d = f'M{x1:.0f},{y1:.0f}C{x1+dx*.15:.0f},{y1+sag:.0f} {x2-dx*.15:.0f},{y2+sag:.0f} {x2:.0f},{y2:.0f}'
        s.g(f'opacity="{op}"')
        if glow: s.P(d, c, sw+8, op=.22)
        s.P(d, '#08080a', sw+2.4); s.P(d, c, sw); s.P(d, '#fff', sw*.28, op=.35); s.end()
    def tie(s, pts, c, sw=3.4, op=1, glow=False, r=8):
        """A landed bridge cable: runs in the rails and the gutter beside the bridge, so it never lies over a panel."""
        d = f'M{pts[0][0]:.0f},{pts[0][1]:.0f}'
        for a, b, n in zip(pts, pts[1:], pts[2:]):
            def at(q, o, k): l = math.hypot(o[0]-q[0], o[1]-q[1]) or 1; k = min(k, l/2); return q[0]+(o[0]-q[0])/l*k, q[1]+(o[1]-q[1])/l*k
            u, v = at(b, a, r), at(b, n, r); d += f'L{u[0]:.1f},{u[1]:.1f}Q{b[0]:.1f},{b[1]:.1f} {v[0]:.1f},{v[1]:.1f}'
        d += f'L{pts[-1][0]:.0f},{pts[-1][1]:.0f}'
        s.g(f'opacity="{op}"')
        if glow: s.P(d, c, sw+7, op=.22)
        s.P(d, '#08080a', sw+2.2); s.P(d, c, sw); s.P(d, '#fff', sw*.28, op=.35); s.end()
    def wire(s, x1, y1, x2, y2, t, op=1, glow=False, pulse=(), sw=None, bend=None):
        """Flat video wire. Pattern says the type: solid level, dotted hit, dashed note, double sound, wide band picture."""
        c = tc(t); k = bend or max(26, abs(x2-x1)*.45)
        p = [(x1, y1), (x1+k, y1), (x2-k, y2), (x2, y2)]
        d = 'M%.0f,%.0fC%.0f,%.0f %.0f,%.0f %.0f,%.0f' % sum(p, ())
        s.g(f'opacity="{op}"')
        if glow: s.P(d, c, 9, op=.22)
        if t == 'level': s.P(d, BG, 5); s.P(d, c, sw or 2.2)
        elif t == 'hit': s.P(d, BG, 5); s.P(d, c, sw or 2.6, dash='1 6')
        elif t == 'note': s.P(d, BG, 5); s.P(d, c, sw or 2.2, dash='9 5')
        elif t == 'sound': s.P(d, c, 5); s.P(d, BG, 2)
        else: s.P(d, BG, 7.5); s.P(d, c, 4.6, op=.85)
        for q in pulse:
            b = [(1-q)**3, 3*q*(1-q)**2, 3*q*q*(1-q), q**3]
            s.sock(sum(b[i]*p[i][0] for i in range(4)), sum(b[i]*p[i][1] for i in range(4)), t, True, 4)
        s.end()
    def knob(s, x, y, r, f, label=None, val=None, c=ACC, lab=11, rng=None, op=1):
        def arc(a, b, R):
            A, B = math.radians(135+270*a), math.radians(135+270*b)
            return f'M{x+R*math.cos(A):.1f},{y+R*math.sin(A):.1f}A{R},{R} 0 {int(270*(b-a)>180)} 1 {x+R*math.cos(B):.1f},{y+R*math.sin(B):.1f}'
        k = max(2, r*.11)
        s.g(f'opacity="{op}"')
        s.P(arc(0, 1, r+3), LINE2, k); s.P(arc(0, max(f, .004), r+3), c, k)
        if rng: s.P(arc(rng[0], rng[1], r+7), rng[2], 2.6)
        s.C(x, y, r, '#202226', '#34373c'); s.C(x, y-r*.12, r*.78, '#26282d')
        A = math.radians(135+270*f)
        q = .3 if r < 40 else .58
        s.L(x+r*q*math.cos(A), y+r*q*math.sin(A), x+r*.82*math.cos(A), y+r*.82*math.sin(A), TX, min(4, max(1.8, r*.11)), cap='round')
        if label: s.T(x, y-r-(12 if rng else 9), label, lab, TX, 500, 'middle')
        if val: s.T(x, y+r+15, val, lab-.5, TX2, 400, 'middle', True)
        s.end()
    def btn(s, x, y, w, h, t, kind='sec', size=12, icon=None):
        f, st, c = {'pri': (ACC, None, ACCINK), 'sec': (RAISED, LINE2, TX), 'on': ('#3A2C17', ACC, ACC)}[kind]
        s.R(x, y, w, h, f, st, 7)
        tx = x+w/2+(9 if icon else 0)
        s.T(tx, y+h/2+size*.36, t, size, c, 600, 'middle')
        if icon: s.icon(icon, tx-tw(t, size, w=600)/2-13, y+h/2, c)
    def icon(s, k, x, y, c=TX2, z=1):
        s.g(f'transform="translate({x:.1f} {y:.1f}) scale({z})"'); s.P(ICONS[k], c, 1.6); s.end()
    def chip(s, x, y, t, c=TX2, fill=RAISED, size=11, mono=False, h=20, st=None):
        w = tw(t, size, mono, 500)+14
        s.R(x, y, w, h, fill, st, 6); s.T(x+w/2, y+h/2+size*.36, t, size, c, 500, 'middle', mono); return w

    # ---- chrome ----------------------------------------------------------------------------------
    def topbar(s, tab, layout, small=False):
        W = s.w; s.R(0, 0, W, 48, BAR); s.L(0, 48, W, 48, LINE)
        s.a(f'<svg x="10" y="8" width="92" height="33" viewBox="0 0 272 100" color="{TX}">{LOGO}</svg>')
        pw = 170 if small else 206
        s.R(112, 10, pw, 28, INSET, LINE2, 5); s.T(122, 28.5, 'AV', 10.5, TX3, 600, ls=.5); s.T(144, 29, 'Slow Bloom', 13, TX, 600); s.icon('down', 112+pw-16, 24)
        x = 294 if small else 452
        s.R(x, 9, 256, 30, INSET, LINE, 6)
        for i, t in enumerate(('Patch', 'Perform', 'Sounds')):
            on = t == tab
            if on: s.R(x+3+i*84, 12, 82, 24, RAISED, LINE2, 5)
            s.T(x+44+i*84, 28.5, t, 13, TX if on else TX2, 600, 'middle')
        if tab == 'Perform':
            s.icon('undo', x+284, 23); s.icon('redo', x+314, 23, TX3); s.btn(W-68, 10, 56, 28, 'Save', 'pri', 13); return
        x += 268
        s.R(x, 9, 112, 30, INSET, LINE, 6)                       # layout: rack, both, video
        for i, k in enumerate(('rack', 'both', 'video')):
            on = k == layout; X = x+3+i*35.5
            if on: s.R(X, 12, 35, 24, '#3A2C17', None, 5)
            c = ACC if on else TX3; s.R(X+8, 17, 19, 14, 'none', c, 2, 1.4)
            if k == 'rack': s.R(X+8, 17, 13, 14, c, None, 1)
            if k == 'both': s.R(X+15.5, 17, 4, 14, c)
            if k == 'video': s.R(X+14, 17, 13, 14, c, None, 1)
        if not small:
            s.R(844, 10, 184, 28, INSET, LINE, 6); s.icon('search', 860, 24); s.T(874, 28.5, 'Add module or node', 12.5, TX3); s.R(1006, 15, 17, 18, RAISED, None, 3); s.T(1014.5, 28, 'A', 11, TX2, 500, 'middle', True)
        else: s.btn(686, 10, 62, 28, 'Add', icon='plus')
        x = 1056 if not small else 772
        s.icon('undo', x, 23); s.icon('redo', x+30, 23, TX3)
        x += 54; s.T(x, 28, 'Cables', 11.5, TX2, 500); x += 44
        s.R(x, 10, 150, 28, INSET, LINE, 6)
        cm = getattr(s, 'cmode', 'All')
        for i, t in enumerate(('All', 'Focus', 'Hidden')):
            if t == cm: s.R(x+2+i*49, 12, 48, 24, RAISED, LINE2, 5)
            s.T(x+26+i*49, 28, t, 11.5, TX if t == cm else TX2, 600, 'middle')
        s.btn(W-68, 10, 56, 28, 'Save', 'pri', 13)
    def status(s, hint=None):
        W, y = s.w, s.h-24; s.R(0, y, W, 24, BAR); s.L(0, y, W, y, LINE)
        s.T(12, y+16, 'Out', 11.5, TX2, 500)
        for k, v in ((7, 52), (13, 47)): s.R(40, y+k, 90, 4, INSET, LINE); s.R(40, y+k, v, 4, GOOD)
        s.T(146, y+16, hint or 'Voices 4 / 8', 11.5, TX if hint else TX2, 400, mono=not hint)
        s.T(W-12, y+16, '124.0 BPM   17 . 3 . 2', 11.5, TX2, 400, 'end', True)

# ---- rack ----------------------------------------------------------------------------------------
GATES = [1, 1, 0, 1, 1, 0, 1, 0]
PITCH = [0, 3, 7, 10, 12, 10, 7, 3]
MW = dict(clock=78, seq=406, osc=150, filter=176, vca=142, adsr=178, kick=104, mixer=112, out=74)
class Rack:
    """Rack modules drawn at 1.0 = split-view size. J holds absolute jack/knob positions for cables."""
    H, ROW = 256, 276
    def __init__(s, p, ox, oy, sc=1): s.p, s.ox, s.oy, s.sc, s.J = p, ox, oy, sc, {}
    def rails(s, n, w):
        for i in range(n):
            for y in (i*s.ROW, i*s.ROW+s.ROW-10):
                s.p.R(-20, y, w+40, 10, RAIL); s.p.L(-20, y+.5, w+40, y+.5, '#2C2E33')
                for k in range(int(w/26)+2): s.p.C(-8+k*26, y+5, 1.8, '#060607')
    def mod(s, k, x, row, **kw):
        p, w, y0 = s.p, MW[k], row*s.ROW+10
        op, sel = kw.get('op', 1), kw.get('sel')
        p.g(f'opacity="{op}"'); p.R(x, y0, w, s.H, '#141518', '#46494F', 3)
        for a in (6, w-6):
            for b in (6, s.H-6): p.C(x+a, y0+b, 2.4, '#2B2D32', '#45484E', .8)
        if sel: p.R(x-1, y0-1, w+2, s.H+2, 'none', sel, 4, 2)
        def J(name, lab, jx, jy, c, on=False):
            p.T(x+jx, y0+jy-14, lab, 10.5, TX, 500, 'middle'); p.jack(x+jx, y0+jy, COL[c], on, 7)
            s.J[f'{k}.{name}'] = (s.ox+(x+jx)*s.sc, s.oy+(y0+jy)*s.sc)
        def K(name, lab, kx, ky, r, f, v, **q):
            p.knob(x+kx, y0+ky, r, f, lab, v, lab=10.5, **q); s.J[f'{k}.{name}'] = (s.ox+(x+kx)*s.sc, s.oy+(y0+ky)*s.sc)
        def head(t, kind, c):
            p.T(x+12, y0+20, t, 11.5, CAT[c], 600, ls=.9); p.T(x+12, y0+33, kind, 9.5, TX3, 400, mono=True)
        def disp(d):
            p.R(x+10, y0+40, w-20, 42, INSET, LINE2, 2); p.P(d, ACC, 1.6)
        def div(y=160): p.L(x+6, y0+y, x+w-6, y0+y, LINE2)
        def mid(): p.L(x+8, y0+204, x+w-8, y0+204, LINE, dash='3 3')
        X, Y = x, y0
        if k == 'clock':
            head('CLOCK', 'clock', 'time'); K('tempo', 'Tempo', 39, 80, 16, .55, '124.0'); K('swing', 'Swing', 39, 154, 11, .0, '0 %')
            div(188); J('reset', 'Reset', 22, 228, 'gate'); J('gate', 'Gate', 56, 228, 'gate', True)
        if k == 'seq':
            head('SEQUENCER', 'seq', 'time'); p.chip(X+112, Y+9, 'Play A', TX2, RAISED, 10.5, h=18)
            for i in range(8):
                cx = 34+i*47.5; on = i == 4
                if on: p.R(X+cx-21, Y+44, 42, 136, '#2A2115', ACC, 5, 1.2)
                p.T(X+cx, Y+60, i+1, 10.5, ACC if on else TX2, 600, 'middle', True)
                p.knob(X+cx, Y+84, 12, .5+PITCH[i]/30); p.T(X+cx, Y+114, f'+{PITCH[i]} st', 10, TX2, 400, 'middle', True)
                p.R(X+cx-12, Y+124, 24, 12, COL['gate'] if GATES[i] else INSET, None if GATES[i] else LINE2, 6)
                h = [26, 22, 6, 28, 30, 6, 24, 6][i]; p.R(X+cx-2.5, Y+174-h, 5, h, COL['gate'], None, 2, op=1 if GATES[i] else .35)
            div(188)
            for n, l, jx, c, on in (('clock', 'Clock', 34, 'gate', 1), ('reset', 'Reset', 80, 'gate', 0), ('gate', 'Gate', 270, 'gate', 1), ('pitch', 'Pitch', 318, 'pitch', 1), ('vel', 'Vel', 366, 'cv', 0)): J(n, l, jx, 228, c, on)
            p.L(X+240, Y+196, X+240, Y+248, LINE2)
        if k == 'osc':
            head('VA OSCILLATOR', 'osc.va', 'osc'); disp(f'M{X+12},{Y+78}L{X+74},{Y+44}V{Y+78}L{X+136},{Y+44}V{Y+78}')
            K('freq', 'Frequency', 34, 118, 13, .42, '262 Hz'); K('fine', 'Fine', 79, 118, 11, .5, '0 ct'); K('pw', 'Pulse', 118, 118, 11, .5, '50 %')
            div(); J('pitch', 'Pitch', 28, 188, 'pitch', True); J('sync', 'Sync', 74, 188, 'gate'); mid(); J('out', 'Out', 28, 234, 'audio', True); J('stereo', 'Stereo', 74, 234, 'audio')
        if k == 'filter':
            head('SVF FILTER', 'filter.svf', 'filter'); disp(f'M{X+12},{Y+54}H{X+90}C{X+112},{Y+54} {X+116},{Y+46} {X+124},{Y+56}L{X+146},{Y+81}')
            K('cutoff', 'Cutoff', 48, 121, 13, .58, '1.86 kHz', rng=kw.get('cut')); K('res', 'Resonance', 129, 121, 12, .34, '0.30')
            div(); J('in', 'In', 26, 188, 'audio', True); J('ccv', 'Cut CV', 70, 188, 'cv'); J('rcv', 'Res CV', 116, 188, 'cv'); mid()
            for i, n in enumerate(('LP', 'BP', 'HP', 'Notch')): J(n.lower(), n, 26+i*41, 234, 'audio', i == 0)
        if k == 'vca':
            head('VCA', 'vca', 'amp'); p.R(X+10, Y+40, 122, 42, INSET, LINE2, 2)
            for i in range(18): p.R(X+16+i*6.2, Y+50, 4, 22, ACC if i < 11 else LINE)
            K('gain', 'Gain', 44, 118, 13, .8, '0.85'); K('exp', 'Curve', 98, 118, 11, .0, 'Lin')
            div(); J('in', 'In', 34, 188, 'audio', True); J('cv', 'CV', 84, 188, 'cv', True); mid(); J('out', 'Out', 34, 234, 'audio', True)
        if k == 'adsr':
            head('ADSR ENVELOPE', 'env.adsr', 'mod'); disp(f'M{X+12},{Y+80}L{X+28},{Y+45}C{X+44},{Y+58} {X+56},{Y+60} {X+66},{Y+60}H{X+116}C{X+130},{Y+74} {X+146},{Y+79} {X+166},{Y+80}')
            p.C(X+90, Y+60, 3.4, TX)
            for i, (l, f, v) in enumerate((('Attack', .1, '10'), ('Decay', .35, '240'), ('Sustain', .6, '0.60'), ('Release', .45, '420'))): K(l, l, 25+i*43, 118, 11, f, v)
            div(); J('gate', 'Gate', 30, 188, 'gate', True); mid(); J('out', 'Out', 30, 234, 'cv', True)
        if k == 'kick':
            head('KICK', 'drum.kick', 'drum'); disp(f'M{X+14},{Y+62}C{X+18},{Y+30} {X+22},{Y+92} {X+28},{Y+62}C{X+34},{Y+42} {X+38},{Y+80} {X+46},{Y+62}C{X+54},{Y+54} {X+60},{Y+68} {X+70},{Y+62}H{X+90}')
            K('tune', 'Tune', 30, 118, 11, .5, '0 st'); K('drive', 'Drive', 74, 118, 11, .3, '3 dB')
            div(); J('gate', 'Gate', 28, 188, 'gate', True); J('vel', 'Vel', 72, 188, 'cv'); mid(); J('out', 'Out', 28, 234, 'audio', True)
        if k == 'mixer':
            head('MIXER', 'mixer', 'amp'); p.R(X+10, Y+40, 92, 42, INSET, LINE2, 2)
            for i, n in enumerate((6, 8, 0, 0)):
                for j in range(9): p.R(X+17+i*22, Y+75-j*4, 12, 2.6, ACC if j < n else LINE)
            K('l1', 'Level 1', 32, 118, 11, .8, '0.80'); K('l2', 'Level 2', 80, 118, 11, .9, '0.90')
            div()
            for i in range(4): J(f'in{i+1}', f'In {i+1}' if i == 0 else str(i+1), 17+i*26, 188, 'audio', i < 2)
            mid(); J('out', 'Out', 24, 234, 'audio', True)
        if k == 'out':
            head('OUTPUT', 'out', 'amp')
            for r in (8, 16, 24): p.C(X+37, Y+100, r, 'none', '#8B8984', 1.2)
            div(); J('in', 'In', 37, 206, 'audio', True)
        if kw.get('share'): s.share(x+w-24, y0+18, k)
        p.end()
    def share(s, x, y, k):
        """Bridge handle on a module header: signals that have no jack (the running step) leave from here."""
        s.p.R(x-9, y-9, 24, 18, '#2B2440', COL['gate'], 5, 1.2); s.p.sock(x+3, y, 'hit', True, 4, bg='#2B2440')
        s.J[f'{k}.share'] = (s.ox+(x+3)*s.sc, s.oy+y*s.sc)
    def cables(s, op=1):
        for a, b, c, g in (('clock.gate', 'seq.clock', 'gate', 20), ('seq.pitch', 'osc.pitch', 'pitch', 56), ('seq.gate', 'adsr.gate', 'gate', 90), ('clock.gate', 'kick.gate', 'gate', 80),
                           ('osc.out', 'filter.in', 'audio', 34), ('filter.lp', 'vca.in', 'audio', 34), ('adsr.out', 'vca.cv', 'cv', 40), ('vca.out', 'mixer.in1', 'audio', 50),
                           ('kick.out', 'mixer.in2', 'audio', 22), ('mixer.out', 'out.in', 'audio', 24)):
            if a in s.J and b in s.J: s.p.cable(*s.J[a], *s.J[b], COL[c], g*s.sc, 3.4*s.sc, op)
def rack_view(p, x, y, w, h, folded, sc=1, ox=8, op=None, cable_op=1, **kw):
    """The example patch. folded: row one wraps after the sequencer, as the split view does."""
    op = op or {}; p.R(x, y, w, h, RACK); p.clip(x, y, w, h)
    r = Rack(p, x+ox, y, sc); p.g(f'transform="translate({x+ox} {y}) scale({sc})"'); r.rails(3, w/sc)
    rows = [['clock', 'seq'], ['osc', 'filter', 'vca'], ['adsr', 'kick', 'mixer', 'out']] if folded else [['clock', 'seq', 'osc', 'filter', 'vca'], ['adsr', 'kick', 'mixer', 'out']]
    for i, row in enumerate(rows):
        cx = 0
        for k in row: r.mod(k, cx, i, op=op.get(k, op.get('*', 1)), sel=kw.get('sel', {}).get(k), cut=kw.get('cut'), share=k == 'seq'); cx += MW[k]
    p.end(); r.cables(cable_op); p.end(); return r

# ---- bridge --------------------------------------------------------------------------------------
def strip(p, x, y, w, h, kind, c, seed=0, op=1):
    """Two seconds of a signal, newest at the right edge. Every row shares this time axis, so events line up."""
    p.R(x, y, w, h, INSET, None, 3); p.clip(x, y, w, h, 3); T = w/8.3; t0 = -T*.55; b = y+h-2; H = h-4
    p.g(f'opacity="{op}"')
    if kind == 'step':
        for i in range(10):
            s = (i+4) % 8; X = t0+i*T; k = H*(s+1)/8
            p.R(x+X, b-k, T-2, k if GATES[s] else 1.5, c, op=(1 if i == 8 else .6) if GATES[s] else .5)
    elif kind in ('env', 'env2', 'lfo', 'slow', 'rand', 'flat'):
        pts = []; v = .2
        for i in range(int(w)+1):
            u = (i-t0)/T; s = (int(u)+4) % 8; f = u % 1
            if kind == 'env':
                if GATES[s]: v = min(1, f/.12) if f < .12 else max(.55, 1-(f-.12)*.9)
                else: v = max(.0, .5*(1-f*1.6))
            elif kind == 'env2': g = (u+seed) % 4; v = min(1, g/.3) if g < .3 else math.exp(-(g-.3)*.8)
            elif kind == 'lfo': v = .5+.45*math.sin(u*2.1+seed)
            elif kind == 'slow': v = .5+.4*math.sin(u*.5+seed)
            elif kind == 'rand': v = [.3, .8, .5, .95, .1, .6, .4, .7, .2, .9][int(u) % 10]
            else: v = .32
            pts.append(f'{x+i:.0f},{b-v*H:.1f}')
        p.P(f'M{x},{b}L'+'L'.join(pts)+f'L{x+w},{b}Z', 'none', 0, c, .28); p.P('M'+'L'.join(pts), c, 1.5)
    elif kind.startswith('hit'):
        on = [int(q) for q in kind[3:]]
        for i in range(10):
            if on[(i+4) % len(on)]: X = x+t0+i*T; p.L(X+2, y+3, X+2, b, c, 2, cap='round'); p.R(X+2, y+3, T*.55, H, c, op=.2)
    elif kind == 'note':
        for i in range(10):
            s = (i+4) % 8
            if GATES[s]: p.R(x+t0+i*T, b-2-(H-5)*PITCH[s]/12, T-3, 3.2, c, None, 1)
    elif kind == 'wave':
        d = ''
        for i in range(0, int(w), 3):
            a = H*.48*abs(math.sin(i*.37+seed))*(.35+.65*abs(math.cos(i*.05+seed)))
            d += f'M{x+i},{y+h/2-a:.1f}V{y+h/2+a:.1f}'
        p.P(d, c, 1.6)
    p.end(); p.end()
def bridge_frame(p, x, w, y0, y1, head=34):
    p.R(x, y0, w, y1-y0, '#1C1E22'); p.R(x, y0, w, head, '#24262B')
    p.L(x, y0, x, y1, '#4A4E56', 1.5); p.L(x+w, y0, x+w, y1, '#4A4E56', 1.5); p.L(x, y0+head, x+w, y0+head, LINE2)
    for X, k in ((x+10, 'left'), (x+w-32, 'right')): p.R(X, y0+head/2-11, 22, 22, RAISED, LINE2, 5); p.icon(k, X+11, y0+head/2, TX2, .8)
    p.T(x+w/2, y0+head/2+4.5, 'BRIDGE', 12, TX, 600, 'middle', ls=1.6)
    for i in range(3): p.C(x+w/2-46, y0+head/2-5+i*5, 1.3, TX3); p.C(x+w/2+44, y0+head/2-5+i*5, 1.3, TX3)
def caption(p, x, y, w, t):
    p.T(x+18, y, t.upper(), 10.5, TX2, 600, ls=.8)
def macro_row(p, x, y, w, h, name, val, op=1, words=()):
    p.g(f'opacity="{op}"'); p.L(x, y+h, x+w, y+h, LINE)
    p.knob(x+39, y+28, 17, val/100); p.T(x+70, y+24, name, 13.5, TX, 600); p.T(x+70, y+40, 'Macro 1', 11, TX2)
    p.T(x+w-22, y+32, val, 16, TX, 600, 'end', True)
    for i, t in enumerate(words): p.T(x+18, y+66+i*16, t, 11.5, TX2, 500)
    p.end()
def sig_row(p, x, y, w, name, typ, kind, now=None, op=1, words=(), new=False):
    """Comfortable row: name, live value, two seconds of the signal, then where it goes when that side is folded away."""
    h = 52+17*len(words); c = tc(typ)
    if new: p.R(x+1, y+1, w-2, h-1, '#20302F', c, 4, 1.6)
    p.L(x, y+h, x+w, y+h, LINE); p.g(f'opacity="{op}"')
    p.T(x+18, y+17, name, 13, TX, 600)
    if now: p.T(x+w-20, y+17, now, 11.5, c, 500, 'end', True)
    strip(p, x+18, y+25, w-38, 21, kind, c)
    for i, t in enumerate(words): p.T(x+18, y+61+i*16, t, 11.5, TX2, 500)
    p.end(); return h
def cues_row(p, x, y, w):
    p.T(x+18, y+17, 'Cues', 13, TX, 600); p.T(x+w-20, y+17, 'Build next', 11.5, ACC, 500, 'end'); bw = (w-38-12)/4
    for i, t in enumerate(('Intro', 'Build', 'Drop', 'Break')):
        X = x+18+i*(bw+4); on = i == 0
        p.R(X, y+25, bw, 22, ACC if on else RAISED, ACC if i == 1 else None, 4, 1.4); p.T(X+bw/2, y+40, t, 11, ACCINK if on else TX, 600, 'middle')
    p.L(x, y+54, x+w, y+54, LINE)
def side_tab(p, x, y0, y1, t, right):
    m = y1-90; p.R(x, y0, 28, y1-y0, BAR); p.R(x+3, m-54, 22, 108, RAISED, LINE2, 5)
    p.icon('left' if right else 'right', x+14, m-38, TX2, .8)
    p.g(f'transform="translate({x+18.5} {m+10}) rotate(-90)"'); p.T(0, 0, t, 12, TX, 600, 'middle', ls=.4); p.end()

# ---- video ---------------------------------------------------------------------------------------
def node(p, x, y, title, im, params, sc=1, w=142, out=True, op=1, sel=None, sub=None, hl=()):
    """params: (type, label, value text, base 0..1 or None, driven (lo, hi, now) or None, connected)"""
    A = {}; th = w*9/16; h = 24+th+22*len(params)+6+(20 if sub else 0)
    p.g(f'opacity="{op}" transform="translate({x} {y}) scale({sc})"')
    p.R(3, 5, w, h, '#000', None, 7, op=.35); p.R(0, 0, w, h, RAISED, sel or LINE2, 6, 2 if sel else 1); p.T(10, 16.5, title, 12.5, TX, 600)
    p.R(0, 24, w, th, '#000'); p.I(im, .6, 24, w-1.2, th, 0); yy = 24+th
    if out: p.sock(w, 12.5, 'pic', True, 5.5); A['out'] = (x+w*sc, y+12.5*sc)
    if sub: p.T(10, yy+15, sub, 11, TX2, 500); p.icon('down', w-14, yy+11, TX3, .8); yy += 20
    yy += 3
    for t, l, v, b, dr, on in params:
        cy = yy+11
        if b is not None:
            p.R(10, cy-8, w-20, 16, INSET, None, 3)
            if dr: c = tc(t); p.R(10+(w-20)*dr[0], cy-8, (w-20)*(dr[1]-dr[0]), 16, c, None, 2, op=.38); p.R(9+(w-20)*dr[2], cy-8, 2.6, 16, c)
            else: p.R(10, cy-8, (w-20)*b, 16, '#34373D', None, 3)
        p.T(16, cy+4, l, 11, TX if on or b is not None else TX2, 500)
        if v: p.T(w-16, cy+4, v, 10.5, TX if dr else TX2, 400, 'end', True)
        p.sock(0, cy, t, on, 5, halo=l in hl); A[l] = (x, y+cy*sc); yy += 22
    p.end(); return A
def grid(p, x, y, w, h):
    p.R(x, y, w, h, '#131417'); p.clip(x, y, w, h)
    for i in range(int(w/24)+1):
        for j in range(int(h/24)+1): p.C(x+12+i*24, y+12+j*24, .8, '#2E3136')
    p.end()
def FIELD(): return [('level', 'Scale', '2.4', .3, (.3, .72, .55), True), ('level', 'Brightness', '0.66', .22, (.22, .82, .66), True), ('level', 'Speed', '0.20', .2, None, False)]
RING = [('hit', 'Spawn', 'step 5', None, None, True), ('level', 'Radius', '0.42', .42, None, False), ('level', 'Width', '0.06', .12, None, False)]
COMP = [('pic', 'Base', '', None, None, True), ('pic', 'Over', '', None, None, True), ('level', 'Mix', '1.00', 1, None, False)]
FEED = [('pic', 'In', '', None, None, True), ('level', 'Amount', '0.84', .84, None, False), ('level', 'Zoom', '1.05', .3, None, False)]
