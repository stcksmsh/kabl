"""Prints every number that colours.md quotes. Run in this folder: python3 figures.py"""
import sys
sys.dont_write_bytecode = True
from draw import CARD, FULL, IVORY, PANEL, PILLARS, STEEL, TROUBLE, TX2, TX3, over
from make import COL_OP, RP, RS
from measure import closest, contrast, distance, simulate
from systems import ALL

assert all(RS[n][0] == RP[n][0] and RS[n][2] == RP[n][2] for n in PILLARS), 'a pillar leaves its column'
print('pillar columns are the same on both sides:', len(PILLARS))
f = lambda a, b: f'{contrast(a, b):.1f}'
KN, PAPER, RACK_L = '#4A4C51', '#EAE8E4', '#DCD9D2'   # knob track; light theme: panel face (rack 40 % to white), rack
print('text on panel / node:', {n: (f(c, PANEL), f(c, CARD)) for n, c in (('main', FULL), ('second', TX2), ('off', TX3), ('trouble', TROUBLE), ('steel', STEEL), ('ivory arc', IVORY))})
print('ink on steel cap, darkest end', f('#17181B', '#A2A8B1'), ' ink on error', f('#1A0B0A', TROUBLE), ' warning on its box', f(TROUBLE, '#232529'), ' ivory arc on knob track', f(IVORY, KN))
for s in ALL:
    print('\n' + s.id, s.name)
    r = {**s.sig, 'selected': s.sel, 'live': s.live, 'driven': s.mod, **{'plane ' + k: c for k, c in s.plane.items()}}
    print('  dark, on panel / node / rack cable as drawn:', {k: (f(c, PANEL), f(c, CARD)) + ((f(over(c, COL_OP, PANEL), PANEL),) if k in s.sig else ()) for k, c in r.items()})
    print('  ink on live', f('#17181B', s.live), ' save', f(FULL, '#2B2E33') if s.id == 'C1' else f('#17181B', '#E8E4DA'), ' band word', {k: f(s.plane.get(k, FULL), over(s.plane[k], .16, PANEL) if s.plane else '#24262A') for k in ('sound', 'pict')})
    val = s.value('sound')
    for k in ('normal', 'deuteranopia', 'protanopia'):
        d = lambda a, b: f'{distance(simulate(a, k), simulate(b, k)):.0f}'
        e, a, b = closest(s.sig, k)
        x = {'value/driven': d(val, s.mod), 'value/live': d(val, s.live), 'live/trouble': d(s.live, TROUBLE), 'selected/live': d(s.sel, s.live), 'selected/steel': d(s.sel, STEEL), 'selected/sound': d(s.sel, s.sig['sound']), 'level/picture': d(s.sig['level'], s.sig['pict'])}
        if s.plane:
            x.update({'planes': d(s.plane['sound'], s.plane['pict']), 'pink/level': d(s.plane['pict'], s.sig['level']), 'amber/picture': d(s.plane['sound'], s.sig['pict'])})
        print(f'  {k}: closest signals {a}/{b} {e:.0f};', x)
    print('  light, on panel / rack:', {k: (c, f(c, PAPER), f(c, RACK_L)) for k, c in s.light.items()})
    print('  Look B panel, lightest part (#30333A), dark set / light set:', {k: (f(c, '#30333A'), f(s.light[k], '#30333A')) for k, c in s.sig.items()}, 'states', {k: f(c, '#30333A') for k, c in (('selected', s.sel), ('live', s.live), ('driven', s.mod), ('trouble', TROUBLE))})
    e, a, b = closest({k: s.light[k] for k in s.sig}, 'normal')
    print(f'  light: closest signals {a}/{b} {e:.0f}', [f"{q}: {closest({k: s.light[k] for k in s.sig}, q)}" for q in ('deuteranopia', 'protanopia')])
print('\ntoday, light, on panel / rack:', {k: (f(c, PAPER), f(c, RACK_L)) for k, c in dict(audio='#D9781C', cv='#12958A', gate='#7651D6', pitch='#2F7FD6', amber='#F2A33A').items()})
print('today: module name colours against signals', {k: f'{distance(a, b):.0f}' for k, a, b in (('modulation/hit', '#ABA2F5', '#A68BFA'), ('timing/note', '#7CC0EA', '#5BA8F7'), ('amp/sound', '#E5C76B', '#F59E3B'))})

# ================================================================ second round
from make2 import PAPER_OP, crossing_pal  # noqa: E402
from systems import PAPER, ROUND2  # noqa: E402
print('\n======== second round')
KINDS3 = ('normal', 'deuteranopia', 'protanopia')
d3 = lambda a, b: ' / '.join(f'{distance(simulate(a, k), simulate(b, k)):.0f}' for k in KINDS3)
for s in ROUND2:
    print('\n' + s.key, s.name)
    p = crossing_pal(s)
    print('  contrast on panel / node:', {k: (f(c, PANEL), f(c, CARD)) for k, c in p.items()})
    print('  rack cable as drawn, on panel:', {k: f(over(c, COL_OP, PANEL), PANEL) for k, c in s.sig.items() if k != 'pict'}, ' dark text on what plays:', {k: f('#17181B', s.lit(k)) for k in ('sound', 'pict')})
    print('  selected against playing (normal / deuteranopia / protanopia):', {k: d3(s.sel, s.lit(k)) for k in ('sound', 'pict')}, ' steel against selected', d3(STEEL, s.sel))
    print('  playing plate against the panel under it, step column:', {k: f(over(s.lit(k), .34, PANEL), PANEL) for k in ('sound',)})
    for k in KINDS3:
        e, a, b = closest(s.sig if s.sig['sound'] != s.sig['pict'] else {q: c for q, c in s.sig.items() if q != 'pict'}, k)
        e2, a2, b2 = closest(p, k)
        print(f'  {k}: closest signals {a}/{b} {e:.0f}; closest of all colours {a2}/{b2} {e2:.0f}')
    print('  picture wire against amber:', d3(s.sig['pict'], s.plane['sound']), ' against pink:', d3(s.sig['pict'], s.plane['pict']))
s = ROUND2[2]
q = {k: PAPER[c] for k, c in crossing_pal(s).items()}
print('\nC2c light, on panel / rack:', {k: (c, f(c, PAPER[PANEL]), f(c, PAPER['#0C0D0E'])) for k, c in q.items()}, ' text', f(PAPER[FULL], PAPER[PANEL]), f(PAPER[TX2], PAPER[PANEL]), ' steel', f(PAPER[STEEL], PAPER[PANEL]))
print('  cable as drawn, on panel / rack:', {k: (f(over(PAPER[c], PAPER_OP, PAPER[PANEL]), PAPER[PANEL]), f(over(PAPER[c], PAPER_OP, PAPER['#0C0D0E']), PAPER['#0C0D0E'])) for k, c in s.sig.items() if k != 'pict'})
print('  light text on what plays', f(PAPER['#17181B'], PAPER['#FFFFFF']), ' selected against playing', d3(PAPER[s.sel], PAPER[s.live]), ' closest', [(k, *closest(q, k)) for k in KINDS3])
print('  a lime frame on paper would be olive #5F6B00; against amber:', d3('#5F6B00', PAPER['#F2A33A']))
print('\nsteel, a frame or ring and never a wire or a plate (normal / deuteranopia / protanopia):')
print('  dark, against', {k: d3(STEEL, c) for k, c in {**crossing_pal(s), 'Knob value': '#D9D6D0'}.items()})
print('  light, against', {k: d3(PAPER[STEEL], c) for k, c in q.items()})
print('  C2c knob value #D9D6D0 against playing', d3('#D9D6D0', s.live), ' against selected', d3('#D9D6D0', s.sel))
