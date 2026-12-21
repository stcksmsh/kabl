"""Write the six static HTML mockups next to this folder. Usage: python3 build.py, then sh shoot.sh NAME..."""
from lib import *
OUT = os.path.join(HERE, '..')
def graph(p, at, sc=1, sel=None, hl=()):
    N, sel = {}, sel or {}
    N['field'] = node(p, *at['field'], 'Noise field', 'field_lit.jpg', FIELD(), sc, sel=sel.get('field'), hl=hl)
    N['ring'] = node(p, *at['ring'], 'Ring', 'ring.jpg', RING, sc, sel=sel.get('ring'), hl=hl)
    N['comp'] = node(p, *at['comp'], 'Composite', 'comp_lit.jpg', COMP, sc, sub='Add', hl=hl)
    N['feed'] = node(p, *at['feed'], 'Feedback', 'out_lit.jpg', FEED, sc, hl=hl)
    N['out'] = node(p, *at['out'], 'Video Out', 'out_lit.jpg', [('pic', 'In', '', None, None, True)], sc, out=False)
    return N
def picwires(p, N, op=1):
    for a, b, k in (('field', 'comp', 'Base'), ('ring', 'comp', 'Over'), ('comp', 'feed', 'In'), ('feed', 'out', 'In')):
        if a in N and b in N: p.wire(*N[a]['out'], *N[b][k], 'pic', op=op)
def gbar(p, x, y, w, zoom='100 %'):
    p.R(x, y, w, 30, BAR); p.L(x, y+30, x+w, y+30, LINE); p.T(x+16, y+19.5, 'Video', 12.5, TX, 600)
    p.btn(x+62, y+4, 92, 22, 'Add node', size=11.5, icon='plus')
    p.icon('fit', x+w-72, y+15); p.T(x+w-14, y+19.5, zoom, 11, TX2, 400, 'end', True)
def picture(p, x, y, w, h, ctl=116, tag=None):
    """Live picture docked under the graph, its controls on the left."""
    p.R(x, y, w, h, '#08090A'); p.L(x, y, x+w, y, LINE2)
    iw = min(w-ctl, h*16/9); ih = iw*9/16; X = x+w-iw; p.I('out_lit.jpg', X, y+(h-ih), iw, ih, 0)
    p.R(x+w/2-18, y+4, 36, 3, '#6b6e75', None, 2)
    p.T(x+16, y+30, 'Picture', 12.5, TX, 600); p.C(x+20, y+46, 3.5, GOOD); p.T(x+29, y+50, 'Live', 11.5, TX2, 500)
    for i, (t, ic) in enumerate((('Display 2', 'pop'), ('Freeze', 'snow'), ('Black out', 'moon'))): p.btn(x+13, y+66+i*36, ctl-26, 28, t, size=11.5, icon=ic)
    if tag: p.R(X+12, y+(h-ih)+14, tw(tag, 12, w=600)+20, 24, '#10211F', COL['cv'], 6, 1.2); p.T(X+22, y+(h-ih)+30, tag, 12, TX, 600)
def legend(p, x, y, w):
    caption(p, x, y, w, 'What can cross')
    for i, (t, n, d) in enumerate((('level', 'Level', 'moves smoothly, 0 to 1'), ('hit', 'Hit', 'happens at one moment'), ('note', 'Note', 'a hit with a pitch'), ('sound', 'Sound', 'the wave itself'))):
        Y = y+20+i*21; p.sock(x+26, Y, t, True, 5, bg='#1C1E22'); p.T(x+44, Y+4, n, 11.5, TX, 600); p.T(x+88, Y+4, d, 11.5, TX2)
def dropzone(p, x, y, w, h=52):
    p.R(x+18, y, w-38, h, 'none', TX3, 6, 1.2, dash='5 4'); p.T(x+w/2, y+h/2-2, 'Drag a jack here', 12, TX, 600, 'middle'); p.T(x+w/2, y+h/2+14, 'to share it with the picture', 11, TX2, 500, 'middle')
def ties(p, r, X, my, sy, ay, oy, op, lanes, gut, sw=3.4):
    """The example's four cables into the bridge edge at X: macro to Cutoff, step, ADSR level, main sound."""
    (x, y), (R, Lf) = r.J['filter.cutoff'], gut; d = r.sc
    p.tie([(X, my), (Lf, my), (Lf, lanes[0]), (x+45*d, lanes[0]), (x+45*d, y), (x+21*d, y)], COL['cv'], sw, op)
    x, y = r.J['seq.share']; p.tie([(x, y), (x, lanes[1]), (R, lanes[1]), (R, sy), (X, sy)], COL['gate'], sw, op)
    if ay: x, y = r.J['adsr.out']; p.tie([(x, y), (x, lanes[2]), (Lf, lanes[2]), (Lf, ay), (X, ay)], COL['cv'], sw, op)
    x, y = r.J['mixer.out']; p.tie([(x, y), (x, lanes[3]), (R, lanes[3]), (R, oy), (X, oy)], COL['audio'], sw, op)
BL, BR, BW = 516, 752, 236
CUT = (.3, .66, COL['cv'])

def split(link=False):
    """Both sides at 1440x900: at rest, or in the middle of a drag (link)."""
    p = Page(1440, 900, 'Side by side: linking' if link else 'Side by side: both')
    k = .3 if link else 1
    r = rack_view(p, 0, 48, BL, 828, True, cut=CUT, op={'*': .42, 'adsr': 1} if link else None, cable_op=.2 if link else .72, sel={'adsr': COL['cv']} if link else {})
    grid(p, BR, 78, 688, 468); gbar(p, BR, 48, 688)
    at = dict(field=(780, 96), ring=(780, 322), comp=(945, 206), feed=(1110, 206), out=(1275, 206))
    N = graph(p, at, hl=('Scale', 'Brightness', 'Speed', 'Radius', 'Width', 'Mix', 'Amount', 'Zoom') if link else (), sel={'field': COL['cv']} if link else None)
    picwires(p, N, .3 if link else 1)
    picture(p, BR, 546, 688, 330, ctl=112, tag='Trying ADSR level on Brightness' if link else None)
    bridge_frame(p, BL, BW, 48, 876); y = 82; dim = .45 if link else 1
    caption(p, BL, y+18, BW, 'Plays both sides'); y += 26
    macro_row(p, BL, y, BW, 54, 'Bloom', 62, op=dim); my = y+27; y += 54
    p.g(f'opacity="{dim}"'); cues_row(p, BL, y+4, BW); p.end(); cy = y+30; y += 60
    caption(p, BL, y+20, BW, 'From sound'); y += 28
    sig_row(p, BL, y, BW, 'Sequencer step', 'hit', 'step', '5', op=dim); sy = y+26; y += 52
    sig_row(p, BL, y, BW, 'ADSR level', 'level', 'env', '0.66', new=link); ay = y+26; y += 52
    sig_row(p, BL, y, BW, 'Main sound', 'sound', 'wave', op=dim); oy = y+26; y += 52
    if link: p.g('opacity="0.45"')
    dropzone(p, BL, y+16, BW)
    if link: p.end()
    legend(p, BL, 768, BW)
    # sound side: cables into the bridge. A macro's cable goes the other way, from the bridge to a knob.
    ties(p, r, BL, my, sy, None if link else ay, oy, k, lanes=(324, 53, 867, 873), gut=(502, 495))
    if link: p.cable(*r.J['adsr.out'], BL, ay, COL['cv'], 30, 5, 1, glow=True, side='r')
    for Y, c, on, o in ((my, 'cv', 1, k), (cy, 'gate', 0, k), (sy, 'gate', 1, k), (ay, 'cv', 1, 1), (oy, 'audio', 1, k)): p.jack(BL, Y, COL[c], on, 7, op=max(o, .5))
    # video side: flat wires
    p.wire(BR, my, *N['field']['Scale'], 'level', op=k, bend=22); p.wire(BR, sy, *N['ring']['Spawn'], 'hit', op=k, pulse=(.55,), bend=22)
    F = N['field']['Brightness']; p.wire(BR, ay, *F, 'level', glow=link, sw=3 if link else None, bend=26)
    for Y, t, on, o in ((my, 'level', 1, k), (cy, 'hit', 0, k), (sy, 'hit', 1, k), (ay, 'level', 1, 1), (oy, 'sound', 0, k)): p.sock(BR, Y, t, on, 6, op=max(o, .5))
    if link:
        X, Y = F[0]+4, F[1]+3
        p.sock(*F, 'level', True, 6, halo=True)
        bx, by = 944, 100; p.R(bx+3, by+5, 236, 92, '#000', None, 9, op=.4); p.R(bx, by, 236, 92, '#24262B', COL['cv'], 9, 1.4)
        p.T(bx+14, by+22, 'ADSR level', 13, TX, 600); p.icon('right', bx+91, by+17.5, TX2, .8); p.T(bx+103, by+22, 'Field Brightness', 13, TX, 600)
        p.T(bx+14, by+43, 'Moves it between 0.22 and 0.82', 12, TX2, 500)
        p.R(bx+14, by+54, 208, 1, LINE2); p.T(bx+14, by+76, 'Release to link', 12, COL['cv'], 600); p.T(bx+222, by+76, 'Esc cancels', 11.5, TX2, 500, 'end')
        p.P(f'M{X},{Y}l0,19l4.6,-4.2l3.2,7.2l3.6,-1.6l-3.2,-7l6.2,-.5Z', '#111', 1.4, '#fff')
    p.topbar('Patch', 'both')
    p.status('Drop on a glowing socket to link. Drop on the bridge to keep it there for later.' if link else None)
    p.out(f'{OUT}/{"3-link" if link else "5-both"}.html')

def audio():
    p = Page(1440, 900, 'Side by side: rack open, video folded'); X = 1176; S = 1.2
    r = rack_view(p, 0, 48, X, 828, False, S, ox=7, cut=CUT, cable_op=.8)
    ax, ay0 = 7+468*S+14, 48+276*S+12.2; p.R(ax, ay0, 190, 256*S, 'none', LINE2, 6, 1.2, dash='5 5'); p.T(ax+95, ay0+32, '+ Add module', 13, TX2, 600, 'middle')
    bridge_frame(p, X, BW, 48, 876)
    p.I('out_lit.jpg', X+1, 83, BW-2, 132, 0); p.chip(X+10, 188, 'Picture, live', TX, '#0F1012', 11); y = 216
    caption(p, X, y+18, BW, 'Plays both sides'); y += 26
    macro_row(p, X, y, BW, 90, 'Bloom', 62, words=('← Filter Cutoff', '→ Field Scale')); my = y+27; y += 90
    cues_row(p, X, y+4, BW); cy = y+30; y += 60
    caption(p, X, y+20, BW, 'From sound'); y += 28
    sy = y+26; y += sig_row(p, X, y, BW, 'Sequencer step', 'hit', 'step', '5', words=['→ Ring Spawn'])
    ay = y+26; y += sig_row(p, X, y, BW, 'ADSR level', 'level', 'env', '0.66', words=['→ Field Brightness'])
    oy = y+26; y += sig_row(p, X, y, BW, 'Main sound', 'sound', 'wave', words=['not used in the picture'])
    dropzone(p, X, y+16, BW)
    ties(p, r, X, my, sy, ay, oy, 1, lanes=(57, 52, 705, 712), gut=(1161, 1154), sw=3.6)
    for Y, c, on in ((my, 'cv', 1), (cy, 'gate', 0), (sy, 'gate', 1), (ay, 'cv', 1), (oy, 'audio', 1)): p.jack(X, Y, COL[c], on, 7)
    side_tab(p, X+BW, 48, 876, 'Video', True)
    for Y, t, on in ((my, 'level', 1), (cy, 'hit', 0), (sy, 'hit', 1), (ay, 'level', 1), (oy, 'sound', 0)): p.sock(X+BW, Y, t, on, 6, bg='#1C1E22')
    p.topbar('Patch', 'rack'); p.status(); p.out(f'{OUT}/1-audio.html')

def video():
    p = Page(1440, 900, 'Side by side: video open, rack folded'); X = 28; E = X+BW; c = COL['gate']
    grid(p, E, 78, 1440-E, 798); gbar(p, E, 48, 1440-E, '125 %')
    at = dict(field=(330, 118), ring=(330, 480), comp=(592, 262), feed=(852, 150), out=(1112, 150))
    N = graph(p, at, 1.28, sel={'ring': c}); picwires(p, N)
    picture(p, 800, 578, 640, 298, ctl=112); p.L(800, 578, 800, 876, LINE2)
    side_tab(p, 0, 48, 876, 'Rack', False); bridge_frame(p, X, BW, 48, 876); y = 82
    caption(p, X, y+18, BW, 'Plays both sides'); y += 26
    macro_row(p, X, y, BW, 90, 'Bloom', 62, words=('← Filter Cutoff', '→ Field Scale')); my = y+27; y += 90
    cues_row(p, X, y+4, BW); cy = y+30; y += 60
    caption(p, X, y+20, BW, 'From sound'); y += 28
    p.R(X+1, y+1, BW-2, 184, '#262238', c, 4, 1.6)
    sy = y+26; y += sig_row(p, X, y, BW, 'Sequencer step', 'hit', 'step', '5', words=['← Sequencer'])
    p.R(X+12, y+4, BW-24, 104, INSET, LINE2, 6); p.sock(X+27, y+21, 'hit', True, 4.5, bg=INSET); p.T(X+39, y+25, 'Ring Spawn', 12.5, TX, 600); p.icon('x', X+BW-26, y+21, TX2, .8)
    p.T(X+22, y+46, 'Which steps', 11, TX2, 500)
    for i in range(8): p.R(X+22+i*24.2, y+52, 21, 18, c, TX if i == 4 else None, 3, 1.6); p.T(X+32.5+i*24.2, y+65, i+1, 10.5, '#17122B', 600, 'middle', True)
    p.T(X+22, y+94, 'All steps', 11.5, TX, 500); p.T(X+BW-60, y+94, 'Mute', 11.5, TX2, 500, 'end'); p.R(X+BW-52, y+82, 30, 16, RAISED, LINE2, 8); p.C(X+BW-44, y+90, 5.5, TX2); y += 117
    ay = y+26; y += sig_row(p, X, y, BW, 'ADSR level', 'level', 'env', '0.66', words=['← ADSR Envelope'])
    oy = y+26; y += sig_row(p, X, y, BW, 'Main sound', 'sound', 'wave', words=['← Mixer'])
    dropzone(p, X, y+14, BW)
    p.wire(E, my, *N['field']['Scale'], 'level', bend=34); p.wire(E, sy, *N['ring']['Spawn'], 'hit', glow=True, pulse=(.55,), bend=34); p.wire(E, ay, *N['field']['Brightness'], 'level', bend=34)
    for Y, k, on in ((my, 'cv', 1), (cy, 'gate', 0), (sy, 'gate', 1), (ay, 'cv', 1), (oy, 'audio', 1)): p.jack(X, Y, COL[k], on, 7)
    for Y, t, on in ((my, 'level', 1), (cy, 'hit', 0), (sy, 'hit', 1), (ay, 'level', 1), (oy, 'sound', 0)): p.sock(E, Y, t, on, 6)
    p.topbar('Patch', 'video'); p.status(); p.out(f'{OUT}/2-video.html')

def card(p, x, y, w, h, t=None, right=None):
    p.R(x, y, w, h, '#1F2125', LINE, 8)
    if t: p.T(x+14, y+22, t.upper(), 11, TX2, 600, ls=.8)
    if right: p.T(x+w-14, y+22, right, 11.5, TX2, 400, 'end')
def perform():
    p = Page(1280, 800, 'Side by side: perform'); p.R(0, 0, 1280, 800, BG)
    card(p, 12, 60, 252, 268, 'Transport', 'Internal clock'); p.T(26, 146, '124.0', 58, TX, 600); p.T(192, 146, 'BPM', 11, TX3, 500, mono=True)
    p.T(26, 190, '17 . 3', 24, TX, 400, mono=True)
    for i in range(4): p.R(134+i*22, 175, 14, 14, ACC if i == 2 else INSET, None, 3)
    p.C(54, 266, 28, ACC); p.R(45, 257, 18, 18, ACCINK, None, 3); p.C(118, 266, 22, RAISED, LINE2); p.g('transform="translate(118 266) scale(1.2)"'); p.P('M-5,-3.3a6,6 0 1 1 -1,4.5M-5.5,-7.5v4.4h4.4', TX, 1.5); p.end()
    # the bridge, opened to full width: macro in the middle, sound end left, video end right
    x, w = 276, 540; card(p, x, 60, w, 268, 'Bridge', 'Plays both sides'); cx = x+w/2
    p.knob(cx, 186, 62, .62); p.T(cx, 197, '62', 30, TX, 600, 'middle'); p.T(cx, 288, 'Bloom', 21, TX, 600, 'middle'); p.T(cx, 311, 'CC 20', 11.5, TX2, 400, 'middle', True)
    for s, X, a, h, l1, l2 in ((-1, x+22, 'start', 'SOUND', 'Filter Cutoff', '1.86 kHz'), (1, x+w-22, 'end', 'VIDEO', 'Field Scale', '2.4')):
        p.T(X, 134, h, 11, TX2, 600, a, ls=.8); p.T(X, 158, l1, 16, TX, 600, a); p.T(X, 224, l2, 13, TX2, 400, a, True)
        bx = X if s < 0 else X-118; p.R(bx, 173, 118, 26, INSET, LINE2, 4); p.R(bx+26, 174, 62, 24, COL['cv'], None, 3, op=.38); p.R(bx+64, 174, 3, 24, COL['cv'])
        ex = bx+118 if s < 0 else bx; p.L(ex, 186, cx+s*72, 186, COL['cv'], 4.4 if s < 0 else 2.4)
        p.jack(ex, 186, COL['cv'], True, 7) if s < 0 else p.sock(ex, 186, 'level', True, 7)
    x = 828; card(p, x, 60, 440, 414); p.I('out_lit.jpg', x+10, 70, 420, 236, 5); p.chip(x+20, 80, 'On Display 2', TX, '#0F1012', 12, h=24)
    p.T(x+14, 336, 'Picture level', 12.5, TX, 500); p.R(x+110, 329, 268, 6, ACC, None, 3); p.C(x+378, 332, 9, ACC, '#1F2125', 2); p.T(x+426, 336, '1.00', 12, TX2, 400, 'end', True)
    p.btn(x+14, 358, 200, 48, 'Black out', size=15, icon='moon'); p.btn(x+226, 358, 200, 48, 'Freeze', size=15, icon='snow')
    p.btn(x+14, 418, 200, 42, 'Display 2, full screen', 'on', 12.5, icon='screen'); p.btn(x+226, 418, 200, 42, 'Bring it back here', size=12.5, icon='pop')
    card(p, 12, 340, 804, 134, 'Cues', 'Next bar'); bw = (804-28-36)/4
    for i, (t, s) in enumerate((('Intro', 'Playing'), ('Build', 'Queued'), ('Drop', 'Ready'), ('Break', 'Ready'))):
        X = 26+i*(bw+12); on = i == 0; p.R(X, 374, bw, 86, ACC if on else RAISED, ACC if i == 1 else None, 6, 2)
        p.T(X+12, 400, t, 18, ACCINK if on else TX, 600); p.T(X+bw-12, 398, i+1, 12, ACCINK if on else TX2, 400, 'end', True); p.T(X+12, 447, s, 12, ACCINK if on else ACC if i == 1 else TX2, 400, mono=True)
        if i == 1: p.R(X+bw-72, 441, 60, 4, INSET, None, 2); p.R(X+bw-72, 441, 34, 4, ACC, None, 2)
    card(p, 12, 486, 1256, 278, 'What moves the picture', 'Mute a link or ride its amount')
    rows = (('Sequencer step', 'hit', 'step', 'Ring Spawn', None, True), ('ADSR level', 'level', 'env', 'Field Brightness', .6, True), ('Main sound', 'sound', 'wave', 'Not used in the picture', None, None))
    for i, (n, t, k, d, amt, on) in enumerate(rows):
        y = 520+i*81; c = tc(t); p.L(26, y, 1254, y, LINE); m = y+41; o = 1 if on else .55
        if on: p.R(26, m-22, 76, 44, '#2C2A3E' if t == 'hit' else '#1C3330', c, 7, 1.6); p.T(64, m+5, 'On', 15, TX, 600, 'middle')
        else: p.R(26, m-22, 76, 44, 'none', LINE2, 7, 1.2, dash='4 4'); p.T(64, m+5, 'Link', 13, TX2, 600, 'middle')
        p.T(120, m+5, n, 16, TX, 600)
        if k == 'step':
            for j in range(8):
                X = 276+j*62; now = j == 4; p.R(X, m-24, 56, 48, c if GATES[j] else INSET, TX if now else None, 5, 2, op=1 if now or not GATES[j] else .62); p.T(X+28, m+6, j+1, 14, '#17122B' if GATES[j] else TX2, 600, 'middle', True)
        else: strip(p, 276, m-24, 490, 48, k, c, op=o)
        p.jack(258, m, COL[TYP[t]], True, 7); p.sock(790, m, t, bool(on), 7, bg='#1F2125')
        if on: p.wire(800, m, 846, m, t, bend=16)
        p.T(858, m+5, d, 15, TX if on else TX2, 600 if on else 500)
        if amt: p.T(1010, m+4, 'Amount', 12, TX2, 500); p.R(1064, m-3, 136, 6, INSET, None, 3); p.R(1064, m-3, 136*amt, 6, c, None, 3); p.C(1064+136*amt, m, 9, c, '#1F2125', 2); p.T(1254, m+4, '+60 %', 12, TX, 400, 'end', True)
        elif on:
            p.T(1010, m+4, 'All steps', 12, TX2, 500); p.T(1090, m+4, 'Bank', 12, TX2, 500)
            for j, b in enumerate('ABCD'): p.R(1126+j*33, m-14, 28, 28, ACC if j == 0 else INSET, ACC if j == 1 else LINE2, 6, 1.4); p.T(1140+j*33, m+4.5, b, 12.5, ACCINK if j == 0 else TX, 600, 'middle')
    p.topbar('Perform', None, True); p.status(); p.out(f'{OUT}/4-perform.html')

def twenty():
    """Stress test, not the shared example: twenty signals at 1280x800, following one link."""
    p = Page(1280, 800, 'Side by side: twenty signals'); p.cmode = 'Focus'; X, w = 506, 214; E = X+w
    p.R(0, 48, X, 728, RACK); p.clip(0, 48, X, 728); r = Rack(p, 4, -92); p.g('transform="translate(4 -92)"'); r.rails(4, X)
    for i, row in enumerate((['osc', 'filter', 'vca'], ['adsr', 'kick', 'mixer', 'out'], ['clock', 'seq'])):
        cx = 0
        for k in row: r.mod(k, cx, i, op=1 if k == 'kick' else .45, sel=COL['gate'] if k == 'kick' else None, share=k == 'seq'); cx += MW[k]
    p.end(); r.cables(.13); p.end()
    grid(p, E, 78, 1280-E, 440); gbar(p, E, 48, 1280-E)
    p.clip(E, 78, 1280-E, 440)
    at = dict(field=(750, 90), ring=(750, 296), comp=(926, 150), feed=(1100, 150)); D = .4
    RK = [('hit', 'Spawn', 'kick', None, None, True), ('level', 'Radius', '0.42', .42, None, False), ('level', 'Width', '0.11', .12, (.12, .6, .3), True)]
    N = {'field': node(p, *at['field'], 'Noise field', 'field_lit.jpg', FIELD(), op=D), 'ring': node(p, *at['ring'], 'Ring', 'ring.jpg', RK, sel=COL['gate']),
         'comp': node(p, *at['comp'], 'Composite', 'comp_lit.jpg', COMP, sub='Add', op=D), 'feed': node(p, *at['feed'], 'Feedback', 'out_lit.jpg', FEED, op=D)}
    picwires(p, N, .25); p.wire(*N['feed']['out'], 1290, 230, 'pic', op=.25); p.end()
    picture(p, E, 518, 1280-E, 258, ctl=112)
    H = 30; bridge_frame(p, X, w, 48, 776, H); y = 48+H; pos = {}
    def row(n, t, kind, links, sel=False, seed=0, h=22):
        nonlocal y; c = tc(t)
        if sel: p.R(X+1, y, w-2, h+43, '#2B2742', c, 4, 1.4)
        used = links > 0; p.T(X+16, y+15.5, n, 12, TX if used else TX2, 600 if sel else 500)
        strip(p, X+108, y+3, 74, h-6, kind, c, seed, 1 if used else .45)
        if used: p.T(X+w-20, y+15.5, links, 11, TX2, 500, 'middle', True)
        pos[n] = (y+h/2, t, used, 1); y += h
    for n, v, a, b in (('Bloom', 62, 1, 1), ('Bite', 35, 1, 0), ('Trails', 80, 0, 1), ('Space', 48, 1, 1)):
        p.knob(X+27, y+14, 7.5, v/100); p.T(X+44, y+18, n, 12, TX, 600)
        p.R(X+108, y+12, 52, 4, INSET, None, 2); p.R(X+108, y+12, 52*v/100, 4, ACC, None, 2); p.T(X+w-14, y+18, v, 11.5, TX, 500, 'end', True); pos[n] = (y+14, 'level', b, a); y += 28
    p.L(X, y, E, y, LINE2); p.T(X+16, y+19, 'Cues', 12, TX, 600)
    for i in range(8): p.R(X+50+i*18.6, y+5, 16, 20, ACC if i == 2 else RAISED, ACC if i == 3 else None, 3, 1.4); p.T(X+58+i*18.6, y+19, i+1, 11, ACCINK if i == 2 else TX, 600, 'middle', True)
    pos['Cues'] = (y+15, 'hit', 1, 0); y += 30
    def cap(t, q):
        nonlocal y; p.L(X, y, E, y, LINE2); p.T(X+16, y+12.5, t.upper(), 10, TX2, 600, ls=.8); p.T(X+w-20, y+12.5, q, 10, TX2, 400, 'middle', True); y += 17
    cap('Hits', '8'); row('Beat', 'hit', 'hit1010', 0); row('Bar', 'hit', 'hit10000000', 1); row('Sequencer step', 'hit', 'step', 1); row('Bass gate', 'hit', 'hit11011010', 0)
    row('Kick hit', 'hit', 'hit1000', 2, sel=True)
    for i, (n, t, how) in enumerate((('Ring Spawn', 'hit', 'every hit'), ('Ring Width', 'level', 'pulse'))):
        yy = y+10+i*20; p.P(f'M{X+22},{yy-11}v11h9', TX3, 1.2); p.sock(X+40, yy, t, True, 3.8, bg='#2B2742'); p.T(X+52, yy+4, n, 11.5, TX, 500); p.T(X+w-16, yy+4, how, 11, TX2, 400, 'end')
    y += 43
    row('Snare hit', 'hit', 'hit00001000', 1); row('Hat hit', 'hit', 'hit1', 0); row('Clap hit', 'hit', 'hit00000010', 0)
    cap('Levels', '7'); row('ADSR level', 'level', 'env', 1); row('Bass env', 'level', 'env2', 1); row('Pad env', 'level', 'env2', 0, seed=1.7); row('Filter LFO', 'level', 'lfo', 1)
    row('Slow LFO', 'level', 'slow', 1, seed=2); row('Random', 'level', 'rand', 0); row('Mod wheel', 'level', 'flat', 0)
    cap('Notes', '2'); row('Lead note', 'note', 'note', 1); row('Bass note', 'note', 'note', 0)
    cap('Sound', '3'); row('Main sound', 'sound', 'wave', 1); row('Drums sound', 'sound', 'wave', 0, seed=1); row('Lead sound', 'sound', 'wave', 0, seed=2)
    print('twenty: bridge rows end at', y, 'of 776')
    ky = pos['Kick hit'][0]
    kx, kk = r.J['kick.gate']; p.tie([(kx, kk), (kx+22, kk), (kx+22, 460), (493, 460), (493, ky), (X, ky)], COL['gate'], 4, glow=True)
    p.wire(E, ky, *N['ring']['Width'], 'level', glow=True, bend=26); p.wire(E, ky, *N['ring']['Spawn'], 'hit', glow=True, pulse=(.5,), bend=26)
    for n, q in pos.items():
        o = 1 if n == 'Kick hit' else .6; p.jack(X, q[0], COL[TYP[q[1]]], bool(q[3]), 5.5, op=o); p.sock(E, q[0], q[1], bool(q[2]), 4.6, op=o)
    p.topbar('Patch', 'both', True); p.status('Following Kick hit. Click an empty spot to let go.'); p.out(f'{OUT}/6-twenty.html')
if __name__ == '__main__':
    split(); split(True); audio(); video(); perform(); twenty()
