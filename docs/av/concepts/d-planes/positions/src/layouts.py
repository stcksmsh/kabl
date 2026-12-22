"""Where everything stands in each solution. Sound rows are in rack units from the left rail end; picture nodes are free (x, y). All placed by hand; gen.py checks for overlaps."""
from patch import UN, SOUND_MODS, PILLARS
X0, PH = 16, 362


def rows(spec, y0=70, pitch=406):
    """spec: one list per rack row of (first unit, names packed left to right from there)."""
    pos = {}
    for i, row in enumerate(spec):
        for u, names in row:
            for n in names:
                pos[n] = (X0 + u * UN, y0 + i * pitch)
                u += (SOUND_MODS.get(n) or PILLARS.get(n))[0]
    return pos


OWN_PICT = {  # a left-to-right graph with nothing holding it
    'MACROS A': (16, 70), 'MACROS B': (16, 476), 'COLLIDE B': (16, 882), 'Clip': (16, 1310), 'Field': (190, 70), 'Warp': (520, 70), 'SHAPE A': (436, 476),
    'Ring': (300, 890), 'Mirror': (620, 890), 'SCANNER A': (340, 1290), 'Mask': (680, 1300), 'Gradient': (960, 110), 'Composite': (960, 560), 'SHAPE B': (1000, 1290),
    'Blur': (1370, 1310), 'Tint': (1300, 440), 'COLLIDE A': (1300, 870), 'SHAPE C': (1700, 1290), 'Layers': (1720, 700), 'Feedback': (2080, 700), 'SCANNER B': (2480, 640), 'OUTPUT': (2460, 1200)}

BAND = rows([[(0, ['MACROS A', 'MACROS B', 'COLLIDE B', 'SCANNER A', 'SHAPE A', 'SHAPE B', 'COLLIDE A', 'SHAPE C', 'SCANNER B']), (84, ['OUTPUT'])]])

SOL = {}
SOL['P1'] = dict(
    name='Pillar row', rule='Everything that crosses stands in one steel row, the same on both planes. Below it each plane is laid out as it likes.',
    sound={**BAND, **rows([[(0, ['CLOCK', 'SEQ A', 'SEQ B', 'DRUM GRID', 'LFO 1', 'LFO 2', 'LFO 3', 'ADSR 1', 'ADSR 2', 'ADSR 3'])],
                           [(0, ['OSC BASS', 'OSC LEAD', 'MIX A', 'SVF A', 'VCA 1', 'DRIVE', 'OSC PAD', 'WAVETABLE', 'LADDER', 'VCA 2', 'CHORUS', 'REVERB'])],
                           [(0, ['KICK', 'SNARE']), (35, ['SVF B', 'DELAY']), (75, ['MIX B'])]], 566, 378)},
    pict={**BAND, 'Field': (70, 580), 'Ring': (70, 960), 'Clip': (70, 1340), 'Warp': (440, 580), 'Mirror': (440, 960), 'Mask': (800, 1250), 'Composite': (1140, 900),
          'Gradient': (1140, 580), 'Tint': (1500, 700), 'Blur': (1500, 1180), 'Layers': (1880, 860), 'Feedback': (2260, 860)})
SOL['P2'] = dict(
    name='Short lean', rule='A pillar’s two ends may stand up to one panel apart. The lean is drawn, and past that length one end pulls the other along.',
    sound=rows([[(0, ['MACROS A', 'CLOCK', 'SEQ A', 'SEQ B', 'DRUM GRID', 'COLLIDE A', 'LFO 1', 'LFO 2', 'LFO 3'])],
                [(0, ['MACROS B', 'OSC BASS', 'SHAPE A', 'OSC LEAD', 'MIX A', 'SVF A', 'ADSR 1', 'VCA 1', 'DRIVE'])],
                [(0, ['COLLIDE B', 'OSC PAD', 'WAVETABLE', 'SCANNER A', 'LADDER', 'ADSR 2', 'VCA 2', 'CHORUS', 'REVERB']), (82, ['SCANNER B'])],
                [(0, ['KICK', 'SNARE', 'ADSR 3', 'SHAPE B', 'SVF B', 'DELAY', 'MIX B']), (52, ['SHAPE C']), (83, ['OUTPUT'])]]),
    pict={'MACROS A': (16, 70), 'MACROS B': (16, 476), 'COLLIDE B': (16, 882), 'Field': (190, 80), 'Warp': (520, 80), 'SHAPE A': (470, 476), 'Clip': (300, 900), 'SCANNER A': (610, 882),
          'Ring': (190, 1310), 'Mirror': (520, 1310), 'Mask': (940, 890), 'SHAPE B': (840, 1288), 'Gradient': (860, 90), 'Composite': (1160, 490), 'Tint': (1500, 480), 'Blur': (1200, 1300),
          'COLLIDE A': (1740, 70), 'SHAPE C': (1560, 1288), 'Layers': (1930, 660), 'Feedback': (2250, 660), 'SCANNER B': (2570, 640), 'OUTPUT': (2490, 1160)})
SOL['P3'] = dict(
    name='Shared columns', rule='Both planes share left to right only. Up and down is free on each, so a pillar slides along its own steel post when you flip.',
    sound=rows([[(0, ['MACROS A', 'MACROS B', 'CLOCK', 'SEQ A', 'SEQ B', 'DRUM GRID', 'LFO 1', 'LFO 2', 'LFO 3'])],
                [(0, ['OSC BASS', 'OSC LEAD', 'SHAPE A', 'MIX A', 'SVF A', 'ADSR 1', 'VCA 1', 'DRIVE'])],
                [(0, ['COLLIDE B', 'OSC PAD', 'WAVETABLE', 'LADDER', 'ADSR 2']), (43, ['COLLIDE A', 'VCA 2', 'CHORUS', 'REVERB']), (82, ['SCANNER B'])],
                [(0, ['KICK', 'SNARE']), (11, ['SCANNER A', 'ADSR 3']), (33, ['SHAPE B', 'SVF B', 'DELAY']), (57, ['SHAPE C', 'MIX B']), (82, ['OUTPUT'])]], 122, 396),
    pict={'MACROS A': (16, 122), 'MACROS B': (166, 122), 'COLLIDE B': (16, 900), 'Field': (70, 530), 'Clip': (30, 1330), 'Warp': (500, 122), 'SHAPE A': (436, 510), 'Ring': (300, 930), 'Mirror': (620, 930),
          'SCANNER A': (346, 1310), 'Mask': (690, 1320), 'Gradient': (960, 140), 'Composite': (960, 580), 'SHAPE B': (1006, 1310), 'Blur': (1370, 1330), 'Tint': (1300, 460), 'COLLIDE A': (1306, 890),
          'SHAPE C': (1726, 1310), 'Layers': (1740, 720), 'Feedback': (2100, 720), 'SCANNER B': (2476, 660), 'OUTPUT': (2476, 1220)})
SOL['P4'] = dict(
    name='No rack', rule='The sound plane becomes a free canvas too. Both read left to right, so one order can suit both and a pillar stands in one spot.',
    free=True,
    sound={**{k: v for k, v in OWN_PICT.items() if k in PILLARS},
           'SEQ A': (210, 70), 'CLOCK': (210, 390), 'SEQ B': (710, 70), 'DRUM GRID': (300, 882), 'OSC BASS': (760, 370), 'OSC LEAD': (760, 600), 'MIX A': (1040, 470), 'ADSR 1': (1240, 90),
           'SVF A': (1300, 470), 'VCA 1': (1560, 470), 'DRIVE': (1760, 470), 'LFO 1': (16, 1310), 'LFO 2': (640, 1470), 'OSC PAD': (640, 1220), 'WAVETABLE': (800, 965), 'KICK': (1560, 70), 'SNARE': (1760, 70),
           'ADSR 3': (1960, 70), 'LFO 3': (2250, 70), 'ADSR 2': (1040, 750), 'LADDER': (1580, 735), 'VCA 2': (1830, 735), 'CHORUS': (1600, 1048), 'REVERB': (1850, 1000), 'SVF B': (1310, 1300), 'DELAY': (2010, 1330), 'MIX B': (2140, 700)},
    pict=dict(OWN_PICT))
SOL['P5'] = dict(
    name='Own places', rule='Each plane keeps its own positions. When you flip, the pillar you hold stays under your hand and the others glide to theirs.',
    sound=rows([[(0, ['MACROS A', 'MACROS B', 'CLOCK', 'SEQ A', 'SEQ B', 'DRUM GRID', 'LFO 1', 'LFO 2', 'LFO 3', 'COLLIDE A'])],
                [(0, ['OSC BASS', 'OSC LEAD', 'SHAPE A', 'MIX A', 'SVF A', 'ADSR 1', 'VCA 1', 'DRIVE', 'SHAPE B', 'SHAPE C', 'SVF B', 'DELAY'])],
                [(0, ['OSC PAD', 'WAVETABLE', 'SCANNER A', 'LADDER', 'ADSR 2', 'VCA 2', 'CHORUS', 'REVERB', 'COLLIDE B', 'SCANNER B'])],
                [(0, ['KICK', 'SNARE', 'ADSR 3']), (60, ['MIX B', 'OUTPUT'])]]),
    pict=dict(OWN_PICT))
