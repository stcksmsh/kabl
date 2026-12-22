"""Writes the five learning mockups of concept D. Run in this folder: python3 gen.py
The JPEG stills it embeds are git-ignored: make them here first with `python3 <path to d-planes/src>/picture.py`."""
import parts
from parts import *

BOT = 876
CSS = f'''
body{{width:{W}px;height:{H}px;position:relative;overflow:hidden;font:400 13.5px/19px "IBM Plex Sans";color:{TX}}}
.card{{position:absolute;box-sizing:border-box;background:{RAISED};border:1px solid {LINE2};border-radius:10px;padding:15px 16px 14px;box-shadow:0 8px 24px rgba(0,0,0,.55)}}
.cap{{font:600 11.5px/16px "IBM Plex Sans Condensed";letter-spacing:.7px;color:{TX2};text-transform:uppercase;display:flex;justify-content:space-between;align-items:center}}
.dash i{{display:inline-block;width:12px;height:3px;border-radius:2px;background:{LINE2};margin-left:4px;vertical-align:middle}}.dash i.on{{background:{ACC}}}
h2{{font:600 17px/23px "IBM Plex Sans";margin:7px 0 4px}}p{{margin:0 0 8px;color:#C4C1BA}}b{{font-weight:600;color:{TX}}}
.pr{{display:grid;grid-template-columns:22px 1fr;gap:0 8px;border-top:1px solid {LINE2};padding:8px 0 7px;color:#C4C1BA}}.pr svg{{margin-top:1px}}.pr b{{display:block}}
.mv{{display:grid;grid-template-columns:20px 1fr;gap:0 9px;margin:0 0 6px;color:{TX2}}}.mv.now{{color:{TX};font-weight:600}}
.dot{{width:17px;height:17px;border-radius:50%;box-sizing:border-box;border:1.5px solid {LINE2};font:600 11px/14px "IBM Plex Sans";text-align:center;color:{TX2};margin-top:1px}}
.now .dot{{background:{ACC};border-color:{ACC};color:{INK}}}.ok .dot{{border-color:{GOOD};color:{GOOD}}}
.ft{{display:flex;align-items:center;gap:8px;border-top:1px solid {LINE2};padding-top:11px;margin-top:3px}}.sp{{flex:1}}
.bt{{box-sizing:border-box;height:28px;border-radius:6px;padding:0 13px;font:600 12.5px/26px "IBM Plex Sans";border:1px solid {LINE2};background:{SURF};color:{TX};white-space:nowrap}}
.bt.go{{background:{ACC};border-color:{ACC};color:{INK}}}.bt.no{{background:none;border-color:transparent;color:{TX2};padding:0 2px}}
.key{{font:500 11.5px/17px "IBM Plex Mono";display:inline-block;min-width:17px;text-align:center;padding:0 3px;border:1px solid #5A5D63;border-radius:4px;background:{INSET};color:{TX}}}
.dr{{position:absolute;left:1076px;top:48px;width:364px;height:828px;box-sizing:border-box;background:#141518;border-left:1px solid {LINE2};padding:0 54px 0 12px}}
.tabs{{display:flex;gap:27px;height:30px;font:500 12.5px/30px "IBM Plex Sans";color:{TX2};padding:2px 12px 0;margin-bottom:7px}}.tabs .on{{color:{TX};font-weight:600;border-bottom:2px solid {ACC};margin:0 -8px;padding:0 8px;height:26px}}
.row{{display:flex;justify-content:space-between;color:{TX2};font-size:12.5px;line-height:18px;margin-bottom:4px}}
.dr .cap{{margin:11px 0 5px;justify-content:flex-start;gap:7px}}.dr p{{margin-bottom:6px}}.dr h2{{font-size:19px;line-height:25px;font-weight:500;margin:1px 0 5px}}
.kv{{display:grid;grid-template-columns:104px 1fr;gap:3px 8px;color:{TX2};font-size:13px;line-height:19px}}.kv span:nth-child(even){{color:{TX};font-family:"IBM Plex Mono";font-size:12.5px}}
.ch{{display:inline-block;font:500 11.5px/20px "IBM Plex Mono";border:1px solid {LINE2};border-radius:11px;padding:0 9px;margin:0 3px 6px 0;color:{TX}}}.ch.p{{border-color:#8E4569;background:#26171F}}.ch.s{{border-color:#8A5C22;background:#251B10}}.ch.x{{border-color:{STEEL};background:{STEEL};color:#17181B;font-weight:600}}
.ar{{color:{TX3};margin-right:3px}}
.box{{background:#1E2024;border:1px solid {LINE2};border-radius:8px;padding:10px 11px 9px;margin:9px 0}}
ul{{margin:0 0 4px;padding:0 0 0 15px;color:#C4C1BA;font-size:13px;line-height:18px}}li{{margin-bottom:4px}}li::marker{{color:{TX3}}}
'''
EAR = f'<svg width="22" height="20" viewBox="0 0 22 20"><path d="M3,10h2.5M8,5v10M11.5,2v16M15,6v8M18.5,10h.1" stroke="{SOUND}" stroke-width="2" stroke-linecap="round" fill="none"/></svg>'
EYE = f'<svg width="22" height="20" viewBox="0 0 22 20"><path d="M2,10C6,3.5 16,3.5 20,10C16,16.5 6,16.5 2,10Z" stroke="{PICT}" stroke-width="1.8" fill="none"/><circle cx="11" cy="10" r="3" fill="{PICT}"/></svg>'


def write(n, body, title, over):
    s = page(W, H, body, title, CSS, over)
    open(f'../{n}.html', 'w').write(s)
    print(n, len(s) // 1024, 'KB')


def prompt(kind, text):
    return f'<div class="pr">{EAR if kind == "Listen" else EYE}<div><b>{kind}</b>{text}</div></div>'


def card(x, y, w, head, at, of, title, inner, play='Stop'):
    dash = ''.join(f'<i class="{"on" if k < at else ""}"></i>' for k in range(of))
    return (f'<div class="card" style="left:{x}px;top:{y}px;width:{w}px"><div class="cap"><span>{head} · step {at} of {of}</span><span class="dash">{dash}</span></div>'
            f'<h2>{title}</h2>{inner}<div class="ft"><span class="bt no">Skip</span><span class="key">Esc</span><span class="sp"></span><span class="bt">{play}</span><span class="bt go">Next</span></div></div>')


def ring(x, y, w, h, r=8, other=False, pulse=5):
    """Do something here. Dashed: the thing is on the other plane."""
    o = R(x - pulse, y - pulse, w + 2 * pulse, h + 2 * pulse, 'none', r + pulse, ACC, 1.6, 'opacity=".35"') if pulse else ''
    return o + R(x, y, w, h, 'none', r, ACC, 2.6, 'stroke-dasharray="8 5"' if other else '')


def look(x, y, w, h, text='Look here'):
    """Watch this while you do it: corner brackets, never a full ring, so it does not say 'click me'."""
    q, o = 16, ''
    for a, b, sx, sy in ((x, y, 1, 1), (x + w, y, -1, 1), (x, y + h, 1, -1), (x + w, y + h, -1, -1)):
        o += P(f'M{a + sx * q},{b}H{a}V{b + sy * q}', '#fff', 2.6, extra='stroke-linecap="round" stroke-linejoin="round"')
    ww = 34 + tw(text, 12) + 6
    return o + R(x + 9, y + 9, ww, 22, '#08090A', 5, extra='opacity=".88"') + G(P('M-7,0C-4,-5 4,-5 7,0C4,5 -4,5 -7,0Z', PICT, 1.5) + C(0, 0, 2, PICT), tr=f'translate({x + 23},{y + 20})') + T(x + 35, y + 24.3, text, 12, TX, 600)


def flag(x, y, text, key=None, w=None):
    w = w or 20 + tw(text, 12.5) + (30 if key else 0)
    o = R(x, y - 14, w, 28, '#1C1712', 7, ACC, 1.4) + T(x + 11, y + 4.5, text, 12.5, TX, 600)
    return o + (R(x + w - 29, y - 9.5, 20, 19, RAISED, 4, '#5A5D63') + T(x + w - 19, y + 4.5, key, 12, TX, 500, 'm', a='middle') if key else '')


def field(x, y, bright=(.2, .9), used=True, lit=None, pic='field', scale=(.4, .8), txt='62 %', v=.62, w=180):
    return node('fld', (x, y, w), 'Field', 'noise', pic, [('Scale', .62, '2.6', 'level', scale, 0), ('Brightness', v, txt, 'level', bright, 0), ('Drift', .3, '0.30', 'level', None, 0)], [('Picture', 'pict', used), ('Light', 'level', 0 if lit is None else lit)])


def ring_node(x, y, pic='ring'):
    return node('rng', (x, y, 180), 'Ring', 'shape', pic, [('Spawn', 0, 'each step', 'hit', (0, 1), 0), ('Size', .55, '0.55', 'level', None, 0), ('Width', .16, '0.03', 'level', None, 0)], [('Picture', 'pict', 1)])


# ---------------------------------------------------------------- Slow Bloom, exactly as in the concept's own mockups

def bloom_rack():
    return m_adsr(166, Y1) + m_seq(16, Y2) + m_osc(466, Y2) + m_mix(676, Y2) + m_flt(796, Y2) + m_vca(1006, Y2)


def bloom_cables(light=True):
    s = S
    o = rc(0, 0, 0, 0, LEVEL, d=f"M{s['mac.Bloom'][0]},{s['mac.Bloom'][1]}C60,500 300,440 560,446S880,560 880,{s['flt.Cut CV'][1]}")
    o += rc(0, 0, 0, 0, LEVEL, d=f"M190,410C230,480 420,452 640,456S1110,560 1110,{s['vca.CV'][1]}")
    o += rc(0, 0, 0, 0, HIT, d='M368,804C364,640 270,560 246,363') + rc(0, 0, 0, 0, HIT, d='M368,804C400,640 500,560 518,398')
    o += rc(0, 0, 0, 0, NOTE, d='M406,804C430,640 460,520 466,398') + wire('seq.Pitch', 'osc.Pitch', NOTE, 34) + wire('osc.Out', 'mix.In 1', SOUND)
    o += rc(0, 0, 0, 0, SOUND, d='M664,398C690,470 780,560 766,769') + wire('mix.Out', 'flt.In', SOUND, 34) + wire('flt.LP', 'vca.In', SOUND) + wire('vca.Out', 'out.In', SOUND, 44)
    return G(o, .86) + rc(0, 0, 0, 0, LEVEL, d='M190,410V454') + rc(0, 0, 0, 0, HIT, d='M330,804V857') + (beads('M936,857V769') if light else '')


def bloom_nodes():
    o = field(208, 106, lit=1) + ring_node(208, 494)
    o += node('cmp', (772, 226, 160), 'Composite', 'add', 'comp', [('A', 0, '', 'pict', 1, 0), ('B', 0, '', 'pict', 1, 0), ('C', 0, '', 'pict', 1, 0), ('Mix', 1, '100 %', 'level', None, 0)], [('Picture', 'pict', 1)])
    return o + feedback()


def feedback():
    return node('fbk', (966, 160, 160), 'Feedback', 'trail', 'out', [('Picture ', 0, '', 'pict', 1, 0), ('Amount', .74, '0.74', 'level', None, 0), ('Zoom', .4, '1.08', 'level', None, 0)], [('Picture', 'pict', 1), ('Light', 'level', 1)])


LIGHT = 'M1126,327C1152,327 1132,457 1066,557S936,740 936,857'


def bloom_wires(light=True):
    s = S
    (fx, fy), (cx, cy), (dx, dy) = s['fld.Picture'], s['cmp.B'], s['cmp.C']
    o = link('pict', f'M{fx},{fy}C{fx + 22},{fy} {fx + 14},{GAP - 2} {fx + 60},{GAP - 2}H690C726,{GAP - 2} 736,{cy} {cx},{cy}')
    rx, ry = s['rng.Picture']
    o += link('pict', f'M{rx},{ry}C{rx + 190},{ry} 640,{dy + 6} {dx},{dy}') + link('pict', b2('shpp.Picture', 'cmp.A', 24)) + link('pict', b2('cmp.Picture', 'fbk.Picture ', 16))
    (fx, fy), (ox, oy) = s['fbk.Picture'], s['outp.In']
    o += link('pict', f'M{fx},{fy}C{fx + 34},{fy} {fx + 8},{fy + 110} {fx + 6},{fy + 200}S{ox - 34},{oy} {ox},{oy}') + link('level', b2('fld.Light', 'shpp.Push', 24))
    return o + (beads(LIGHT) if light else '')


def bloom_sound(light=True):
    o = R(0, 48, W, H, RACK) + rails() + G(bloom_wires(light) + bloom_nodes(), .42) + bloom_rack() + p_macros('sound') + p_shape('sound') + p_output('sound') + bloom_cables(light)
    return o + hole(190, GAP, 'level', 'pict', 'Field Brightness') + hole(330, LOW, 'hit', 'pict', 'Ring Spawn', 'left')


def measure_bloom():
    CFG.clear()
    bloom_rack(), bloom_nodes()
    for f in (p_macros, p_shape, p_output):
        f('sound'), f('pict')


# ================================================================ L1: the first card on a piece with a picture

def l1():
    measure_bloom()
    o = bloom_sound() + hole(936, LOW, 'level', 'pict', 'Feedback Light', ms=64)
    o += ring(448, 110, 138, 138, 6) + cursor(561, 160) + look(1166, 514, 230, 129.4)
    inner = ('<p>Shape is one line that you can hear and see. <b>Drag the line in the ring</b>, then let it spring back.</p>'
             + prompt('Listen', 'The tone changes as the line bends.') + prompt('Look', 'The star in Output bends with it.'))
    write('L1-first-run', o + top(W, 'sound') + status(W, H), 'kabl, first card on a piece with a picture', card(1104, 64, 320, 'Sound and picture', 1, 4, 'One line, heard and seen', inner))


# ================================================================ L2: a wire that goes through, on its way

def l2():
    CFG.clear()
    CFG.update(pic='field', out_pic='from Field', step=0)
    fx, fy = 430, 92
    draw = lambda: m_adsr(16, Y1) + m_seq(16, Y2) + m_osc(466, Y2) + m_vca(676, Y2)
    draw(), field(fx, fy, None, txt='30 %', v=.3, scale=None), p_output('sound'), p_output('pict')
    s = S
    px, py = s['fld.Picture']
    ox, oy = s['outp.In']
    ghost = link('pict', f'M{px},{py}C{px + 130},{py} 880,{py + 60} 940,{py + 230}S{ox - 110},{oy} {ox},{oy}') + field(fx, fy, None, txt='30 %', v=.3, scale=None)
    o = R(0, 48, W, H, RACK) + rails() + G(ghost, .42) + draw() + p_output('sound')
    c = wire('seq.Pitch', 'osc.Pitch', NOTE, 34) + wire('osc.Out', 'vca.In', SOUND) + wire('vca.Out', 'out.In', SOUND, 44)
    c += rc(0, 0, 0, 0, HIT, d='M368,804C364,640 140,560 96,363') + rc(0, 0, 0, 0, LEVEL, d='M40,410C80,470 300,452 520,454C690,455 806,470 812,620S784,720 780,769')
    o += G(c, .86)
    # the wire in the hand
    cx, cy = 330, 372
    o += C(40, 410, 19, LEVEL, extra='opacity=".28"') + rc(0, 0, 0, 0, LEVEL, d=f'M40,410C90,470 250,455 {cx},{cy}') + C(cx, cy, 6.5, LEVEL, '#0B0C0D', 1.5) + cursor(cx + 2, cy + 2)
    # the socket it is for, on the other plane
    bx, by = s['fld.Brightness']
    o += R(bx - 11, by - 14, 184, 28, '#0E0F11', 6) + parts.bar(bx, by, 168, 'Brightness', .3, '30 %', halo=True) + ring(bx - 15, by - 19, 192, 38, 8, other=True)
    o += flag(bx + 196, by, 'On the picture plane. Turn over with', 'V', 268)
    o += look(1166, 514, 230, 129.4)
    o += top(W, 'sound', title='A light on each note') + ring(912, 12, 24, 24, 5) + status(W, H) + T(W / 2, H - 8, 'Wire in hand: ADSR Out     V  turn over     Esc  put it back', 12, TX2, a='middle', extra='xml:space="preserve"')
    tick = '<svg width="14" height="14" viewBox="0 0 14 14" style="display:block"><path d="M3.5,7.4L6,9.8L10.6,4.4" stroke="#5CCB8A" stroke-width="1.9" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>'
    mv = lambda cls, k, t: f'<div class="mv {cls}"><span class="dot">{k}</span><span>{t}</span></div>'
    inner = ('<p>The envelope that opens each note can also light the picture. Its wire goes through to the other side.</p>'
             + mv('ok', tick, 'Pull a wire out of ADSR <b>Out</b>') + mv('now', '', 'Keep holding it and press <span class="key">V</span>') + mv('', '', 'Let go on Field <b>Brightness</b>')
             + '<div style="height:4px"></div>' + prompt('Look', 'The field will light up on every note and fade with it.'))
    write('L2-lesson-through-wire', o, 'kabl, lesson: a wire that goes through', card(1104, 64, 320, 'A light on each note', 2, 4, 'Take the wire through', inner))


# ================================================================ L3: the Shape lesson

def l3():
    CFG.clear()
    CFG.update(pic='shape', push=False, shape_out='to Output', shape_pict='to Output', out_snd='from Shape', out_pic='from Shape', step=0)
    parts.SHP = (466, Y1, 270)
    draw = lambda: m_seq(16, Y2)
    draw()
    for f in (p_shape, p_output):
        f('sound')
    s = S

    def rack():
        c = rc(0, 0, 0, 0, HIT, d=f"M368,804C400,640 520,560 {s['shp.Pluck'][0]},{s['shp.Pluck'][1]}") + rc(0, 0, 0, 0, NOTE, d=f"M406,804C440,640 470,520 {s['shp.Pitch'][0]},{s['shp.Pitch'][1]}")
        c += rc(0, 0, 0, 0, SOUND, d=f"M{s['shp.Out'][0]},{s['shp.Out'][1]}C740,640 1240,940 {s['out.In'][0]},{s['out.In'][1]}")
        return rails() + draw() + c
    o = canvas() + dimmed(rack, .34)
    sh, ou = p_shape('pict'), p_output('pict')
    (px, py), (ox, oy) = s['shpp.Picture'], s['outp.In']
    o += link('pict', f'M{px},{py}C{px + 210},{py} {ox - 210},{oy} {ox},{oy}') + sh + ou
    kx, ky = 466 + 236, Y1 + 141
    o += ring(kx - 29, ky - 36, 58, 71, 8, pulse=0) + cursor(kx + 7, ky + 4) + look(1166, 514, 230, 129.4)
    o += top(W, 'pict', title='One line') + status(W, H)
    chip = lambda t, c: f'<span class="ch {c}" style="margin:0 0 0 4px">{t}</span>'
    line = lambda n, r, on='': f'<div style="display:flex;align-items:center;height:27px;color:{TX if on else TX2};font-weight:{600 if on else 400}"><span style="flex:1">{n}</span>{r}</div>'
    inner = ('<p>Guess first: will <b>Corners</b> change what you hear, what you see, or both? Now turn it.</p>'
             + prompt('Listen', 'Does the tone change? The sound plane is behind, not off.') + prompt('Look', 'Does the star in Output change?')
             + f'<div style="border-top:1px solid {LINE2};padding:6px 0 5px"><div class="cap" style="margin:2px 0 1px">What each knob changes</div>' + line('Tune', chip('sound', 's')) + line('Corners', '?', 1) + line('Hue', f'<span style="color:{TX3}">next</span>') + '</div>')
    write('L3-lesson-pillar', o, 'kabl, lesson: one line', card(1104, 58, 320, 'One line', 4, 5, 'What does Corners change?', inner))
    parts.SHP = SHP


# ================================================================ the drawer, as in the app today

def drawer(tab, inner):
    tabs = ''.join(f'<span class="{"on" if t == tab else ""}">{t}</span>' for t in ('Routing', 'Explain', 'Inspect', 'More'))
    rail = f'<svg style="position:absolute;right:0;top:0" width="44" height="828">{L(.5, 0, .5, 828, LINE)}' + (R(8, 39, 29, 30, "#4A3416", 6)) + ic('screen', 22, 22) + ic('cable', 22, 54, ACC) + ic('inspect', 22, 92) + ic('gear', 22, 806) + '</svg>'
    return f'<div class="dr">{rail}<div class="tabs">{tabs}</div>{inner}</div>'


# ================================================================ L4: Explain on a wire from picture to sound

def l4():
    measure_bloom()
    sh = 364
    o = bloom_sound(False) + R(0, 48, W * 2, BOT - 48, '#0A0B0C', extra='opacity=".58"')
    # both ends and the wire stay lit; the far end is drawn over whatever stands in front of it
    s = S
    o += m_flt(796, Y2) + '<clipPath id="fc"><rect x="796" y="476" width="210" height="362"/></clipPath>' + G(bloom_cables(False), .55, extra='clip-path="url(#fc)"') + R(794, Y2 - 2, 214, PH + 4, 'none', 4, ACC, 2.2)
    o += G(feedback(), .92) + R(955, 150, 182, 285, 'none', 13, ACC, 2.2, 'stroke-dasharray="8 5"')
    o += G(P('M0,0H138V20H0Z', fill='#26171F') + R(0, 0, 138, 20, 'none', 4, PICT, 1, 'stroke-opacity=".7"') + pict_glyph(13, 10) + T(23, 14, 'on the picture plane', 11, TX, 500), tr='translate(955,124)')
    o += beads(LIGHT) + beads('M936,857V769') + sock(1126, 327, 'level', 5.5, True, True) + C(936, 769, 14, 'none', LEVEL, 2)
    o += hole(936, LOW, 'level', 'pict', 'Feedback Light', ms=64, hot=True)
    o = G(o, tr=f'translate({-sh},0)')
    # why it is late, as a strip of frames
    fr = ''
    for i in range(5):
        x = 6 + i * 48
        fr += (f'<svg x="{x}" y="15" width="40" height="23" viewBox="0 0 320 180" preserveAspectRatio="none"><use href="#im_out"/></svg>' if i == 0 else R(x, 15, 40, 23, '#0B0C0D', 2, LINE2)) + R(x, 15, 40, 23, 'none', 2, LINE2)
    fr += T(6, 10, 'picture drawn', 11, TX2) + T(212 + 28, 10, 'heard', 11, TX2, a='end') + L(26, 47, 212, 47, LEVEL, 5, 'stroke-dasharray="7 5"') + G(P('M0,-5L8,0L0,5Z', fill=LEVEL), tr='translate(212,47)') + T(119, 63, '64 ms', 11, '#9BE5DA', 500, 'm', a='middle')
    strip = f'<svg width="252" height="66" style="margin:2px 0 4px">{fr}</svg>'
    ch = lambda t, c: f'<span class="ch {c}">{t}</span>'
    a = '<span class="ar">›</span>'
    inner = (f'<div class="row"><span>‹ Back</span><span>✕ Close</span></div><div class="cap" style="margin-top:6px">Explain · wire, picture to sound</div><h2>Feedback Light → Filter Resonance</h2>'
             '<p>The brighter the picture in Feedback, the sharper the filter rings.</p>'
             '<div class="kv"><span>Light now</span><span>58 %</span><span>Base</span><span>0.30</span><span>Moves within</span><span>0.30 – 0.55</span><span>Arrives</span><span style="color:#9BE5DA">64 ms late, every time</span></div>'
             f'<div class="box"><b>Why is it late?</b>{strip}<p style="margin:0;font-size:13px;line-height:18px">Light can only be measured after the picture is drawn. kabl allows a fixed four frames for that, so the sound never has to wait.</p></div>'
             '<ul><li><b>Good for</b> slow changes. For a beat, use a wire that starts on the sound plane.</li><li><b>If the picture stops,</b> the last value stays and the sound goes on.</li></ul>'
             f'<div class="cap">The way it goes</div><div>{ch("Composite", "p")}{a}{ch("Feedback", "p")}{a}{ch("through", "x")}{a}<br>{ch("SVF Filter", "s")}{a}{ch("VCA", "s")}{a}{ch("Output", "s")}</div>'
             '<div style="display:flex;gap:8px;margin-top:8px"><span class="bt">Show Feedback Light</span><span class="bt">Switch off</span></div>'
             f'<p style="font-size:12px;line-height:17px;color:{TX2};margin-top:8px">Show turns the space over. Back returns you here.</p>')
    write('L4-explain', o + top(W, 'sound') + status(W, H), 'kabl, Explain on a wire from picture to sound', drawer('Explain', inner))


# ================================================================ L5: Why is it black?

def l5():
    CFG.clear()
    CFG.update(pic=None, levels=(0, 0), out_pic='from Composite', stopped=True)
    parts.OUT = (792, Y2, 270)
    draw = lambda: m_adsr(16, Y1) + m_vca(256, Y1) + m_seq(16, Y2) + m_osc(466, Y2)

    def pics():
        q = field(436, 92, (0, .62), pic=None, txt='0 %', v=0, scale=None) + ring_node(208, 494, None)
        return q + node('cmp', (740, 92, 180), 'Composite', 'add', None, [('A', 0, '', 'pict', 1, 0), ('B', 0, '', 'pict', 1, 0), ('Mix', 1, '100 %', 'level', None, 0)], [('Picture', 'pict', 1)])
    draw(), pics(), p_output('pict'), p_output('sound')
    s = S

    def rack():
        c = rc(0, 0, 0, 0, HIT, d='M368,804C364,640 140,560 96,363') + wire('seq.Pitch', 'osc.Pitch', NOTE, 34) + rc(0, 0, 0, 0, LEVEL, d='M40,410C90,470 340,470 360,363')
        c += rc(0, 0, 0, 0, SOUND, d='M494,816C470,640 330,560 290,363') + rc(0, 0, 0, 0, SOUND, d='M290,410C420,700 700,960 992,794')
        return rails() + draw() + c + rc(0, 0, 0, 0, LEVEL, d='M40,410V454') + rc(0, 0, 0, 0, HIT, d='M330,804V857')
    o = canvas() + dimmed(rack, .34)
    (fx, fy), (ax, ay), (rx, ry), (bx, by) = s['fld.Picture'], s['cmp.A'], s['rng.Picture'], s['cmp.B']
    o += link('pict', bez(fx, fy, ax, ay, 60)) + link('pict', f'M{rx},{ry}C{rx + 230},{ry} {bx - 110},{by + 10} {bx},{by}')
    (px, py), (ox, oy) = s['cmp.Picture'], s['outp.In']
    o += link('pict', f'M{px},{py}C{px + 70},{py} {px + 60},{GAP - 6} {px - 30},{GAP - 6}H790C740,{GAP - 6} 738,480 738,570S{ox - 40},{oy} {ox},{oy}')
    vx, vy = s['fld.Brightness']
    o += link('level', f'M40,{GAP}C300,{GAP} 330,{vy} {vx},{vy}')
    sx, sy = s['rng.Spawn']
    o += link('hit', f'M330,{LOW}C250,{LOW} 150,{LOW} 150,{sy + 90}S170,{sy} {sx},{sy}')
    o += pics() + p_output('pict') + hole(40, GAP, 'level', 'sound', 'ADSR Out') + hole(330, LOW, 'hit', 'sound', 'Sequencer Step')
    # what each picture says about its own black: in the editor only, never on the display
    say = lambda x, y, w, a, b, c=TX2: T(x + w / 2, y + 47, a, 12.5, TX, 600, a='middle') + T(x + w / 2, y + 65, b, 12, c, a='middle')
    o += say(436, 122, 180, 'Black starts here', 'Brightness is 0 %') + say(208, 524, 180, 'Black starts here', 'no ring drawn yet') + say(740, 122, 180, 'Black', 'both inputs are black')
    o += ring(425, 83, 202, 292, 14, pulse=0) + ring(196, 484, 204, 268, 14, pulse=0)
    ux, uy = 802, Y2 + 38
    o += T(ux + 115, uy + 52, 'Black', 13, TX, 600, a='middle') + R(ux + 49, uy + 64, 132, 26, RAISED, 6, ACC, 1.4) + T(ux + 115, uy + 81.5, 'Why is it black?', 12.5, TX, 600, a='middle')
    inner = ('<div class="row"><span>Output Picture</span><span>✕ Close</span></div><h2>Why is it black?</h2>'
             '<p>Nothing is broken. Field and Ring both wait for notes, and nothing is playing.</p>'
             f'<div class="cap">From the patch</div><ul><li>The picture path is whole: Field and Ring, Composite, Output.</li><li>Field Brightness is 0 % on its own. Only a wire from the sound plane lifts it: <b>ADSR Out</b>.</li><li>Ring draws one ring for each <b>Sequencer Step</b>.</li><li>The Sequencer is stopped.</li></ul>'
             f'<div class="cap">Measured, last 2 s</div><ul><li>Field, Ring and Composite: all black.</li><li>ADSR Out: 0.00. Sequencer Step: no hits.</li></ul>'
             f'<div class="cap">Could be (check next)</div><ul><li>Press Play. Each note should light Field, and each step should draw a ring.</li><li>Or raise Brightness by hand, to see Field without any sound.</li></ul>'
             '<div style="display:flex;gap:8px;margin:10px 0 4px"><span class="bt go">Inspect ADSR Out</span><span class="bt">Show Brightness</span></div>'
             f'<div class="box" style="margin-top:14px"><b>Checked, not the cause</b><p style="margin:3px 0 0;font-size:12.5px;line-height:18px;color:{TX2}">Fade 100 %, Dim 0.00, Black out off, Freeze off, picture engine running.</p></div>')
    d = drawer('Inspect', inner)
    write('L5-why-black', o + top(W, 'pict', title='Night Garden') + status(W, H, pict='Picture black', on=False), 'kabl, Why is it black?', d)
    parts.OUT = OUT


if __name__ == '__main__':
    l1(), l2(), l3(), l4(), l5()
