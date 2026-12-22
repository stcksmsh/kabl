"""One dense patch, the same in every solution: 27 sound modules, 10 pillars, 12 picture nodes, 12 through-wires. Values are samples; no pillar or picture node exists today."""
from kit import C_SEQ, C_OSC, C_FLT, C_MOD, C_OUT

UN = 30  # one rack unit
SOUND_MODS = {  # name: (units wide, colour)
    'CLOCK': (4, C_SEQ), 'SEQ A': (15, C_SEQ), 'SEQ B': (15, C_SEQ), 'DRUM GRID': (16, C_SEQ), 'LFO 1': (6, C_MOD), 'LFO 2': (6, C_MOD), 'LFO 3': (6, C_MOD),
    'OSC BASS': (7, C_OSC), 'OSC LEAD': (7, C_OSC), 'OSC PAD': (7, C_OSC), 'WAVETABLE': (9, C_OSC), 'MIX A': (7, C_OUT), 'SVF A': (7, C_FLT), 'SVF B': (7, C_FLT), 'LADDER': (7, C_FLT),
    'KICK': (5, C_OSC), 'SNARE': (5, C_OSC), 'ADSR 1': (8, C_MOD), 'ADSR 2': (8, C_MOD), 'ADSR 3': (8, C_MOD), 'VCA 1': (5, C_OUT), 'VCA 2': (5, C_OUT),
    'DRIVE': (6, C_FLT), 'CHORUS': (7, C_FLT), 'DELAY': (7, C_FLT), 'REVERB': (7, C_FLT), 'MIX B': (9, C_OUT)}
# name: (units wide, kind, picture inputs, picture outputs)
PILLARS = {
    'MACROS A': (5, 'macro', [], ['M1', 'M2']), 'MACROS B': (5, 'macro', [], ['M1', 'M2']),
    'SHAPE A': (9, 'shape', [('Push', 'level', '0.44'), ('Size', 'level', '0.50'), ('Hue', 'level', '32°')], ['Picture']),
    'SHAPE B': (9, 'shape', [('Push', 'level', '0'), ('Size', 'level', '0.72'), ('Hue', 'level', '190°')], ['Picture']),
    'SHAPE C': (9, 'shape', [('Push', 'level', '0'), ('Size', 'level', '0.31'), ('Hue', 'level', '300°')], ['Picture']),
    'SCANNER A': (8, 'scan', [('Picture', 'pict', ''), ('Line', 'level', '0.62'), ('Angle', 'level', '12°')], ['Picture']),
    'SCANNER B': (8, 'scan', [('Picture', 'pict', ''), ('Line', 'level', '0.35'), ('Angle', 'level', '90°')], ['Picture']),
    'COLLIDE A': (8, 'dots', [('Wind', 'level', '0.10'), ('Dot size', 'level', '0.4')], ['Picture']),
    'COLLIDE B': (8, 'dots', [('Wind', 'level', '0.55'), ('Dot size', 'level', '0.2')], ['Picture']),
    'OUTPUT': (12, 'out', [('Picture', 'pict', ''), ('Dim', 'level', '0.00')], [])}
# name: (still, inputs, second output)
NODES = {
    'Field': ('field', [('Scale', 'level', '2.6'), ('Drift', 'level', '0.30')], 'Light'),
    'Ring': ('ring', [('Spawn', 'hit', ''), ('Size', 'level', '0.55')], None),
    'Clip': ('field', [('Restart', 'hit', ''), ('Speed', 'level', '1.00')], None),
    'Gradient': ('field', [('Step', 'hit', ''), ('Angle', 'level', '40°')], None),
    'Warp': ('field', [('Picture', 'pict', ''), ('By', 'pict', ''), ('Amount', 'level', '0.4')], None),
    'Mirror': ('ring', [('Picture', 'pict', ''), ('Flip', 'hit', '')], None),
    'Mask': ('shape', [('Picture', 'pict', ''), ('Matte', 'pict', '')], 'Area'),
    'Composite': ('comp', [('A', 'pict', ''), ('B', 'pict', ''), ('C', 'pict', '')], None),
    'Tint': ('comp', [('Picture', 'pict', ''), ('Map', 'pict', ''), ('Hue', 'level', '12°'), ('Mix', 'level', '80 %')], None),
    'Blur': ('shape', [('Picture', 'pict', ''), ('Amount', 'level', '0.2')], None),
    'Layers': ('comp', [('A', 'pict', ''), ('B', 'pict', ''), ('C', 'pict', ''), ('D', 'pict', '')], None),
    'Feedback': ('out', [('Picture', 'pict', ''), ('Amount', 'level', '0.74'), ('Zoom', 'level', '1.08')], 'Light')}
CABLES = [  # sound plane: from, to, kind
    ('CLOCK', 'SEQ A', 'hit'), ('CLOCK', 'SEQ B', 'hit'), ('CLOCK', 'DRUM GRID', 'hit'),
    ('SEQ A', 'OSC BASS', 'note'), ('SEQ A', 'ADSR 1', 'hit'), ('SEQ B', 'OSC LEAD', 'note'), ('SEQ B', 'SHAPE A', 'note'), ('SEQ B', 'ADSR 2', 'hit'),
    ('DRUM GRID', 'KICK', 'hit'), ('DRUM GRID', 'SNARE', 'hit'), ('DRUM GRID', 'COLLIDE A', 'hit'),
    ('OSC BASS', 'MIX A', 'sound'), ('OSC LEAD', 'MIX A', 'sound'), ('SHAPE A', 'MIX A', 'sound'), ('MIX A', 'SVF A', 'sound'), ('SVF A', 'VCA 1', 'sound'),
    ('ADSR 1', 'VCA 1', 'level'), ('MACROS A', 'SVF A', 'level'), ('VCA 1', 'DRIVE', 'sound'), ('DRIVE', 'MIX B', 'sound'),
    ('OSC PAD', 'LADDER', 'sound'), ('WAVETABLE', 'LADDER', 'sound'), ('SCANNER A', 'LADDER', 'sound'), ('LFO 2', 'LADDER', 'level'), ('LADDER', 'VCA 2', 'sound'),
    ('ADSR 2', 'VCA 2', 'level'), ('VCA 2', 'CHORUS', 'sound'), ('CHORUS', 'REVERB', 'sound'), ('REVERB', 'MIX B', 'sound'), ('MACROS B', 'REVERB', 'level'),
    ('COLLIDE A', 'SHAPE B', 'note'), ('SHAPE B', 'SVF B', 'sound'), ('SHAPE C', 'SVF B', 'sound'), ('LFO 1', 'SVF B', 'level'), ('SVF B', 'DELAY', 'sound'),
    ('COLLIDE B', 'SCANNER B', 'note'), ('SCANNER B', 'DELAY', 'sound'), ('DELAY', 'MIX B', 'sound'),
    ('KICK', 'MIX B', 'sound'), ('KICK', 'ADSR 3', 'hit'), ('SNARE', 'MIX B', 'sound'), ('MIX B', 'OUTPUT', 'sound')]
LINKS = [  # picture plane: from, output, to, input
    ('Field', 'Picture', 'Warp', 'Picture'), ('COLLIDE B', 'Picture', 'Warp', 'By'), ('Ring', 'Picture', 'Mirror', 'Picture'), ('Clip', 'Picture', 'SCANNER A', 'Picture'),
    ('SCANNER A', 'Picture', 'Mask', 'Picture'), ('SHAPE A', 'Picture', 'Mask', 'Matte'), ('Warp', 'Picture', 'Composite', 'A'), ('Mirror', 'Picture', 'Composite', 'B'),
    ('Mask', 'Picture', 'Composite', 'C'), ('Composite', 'Picture', 'Tint', 'Picture'), ('Gradient', 'Picture', 'Tint', 'Map'), ('SHAPE B', 'Picture', 'Blur', 'Picture'),
    ('Tint', 'Picture', 'Layers', 'A'), ('COLLIDE A', 'Picture', 'Layers', 'B'), ('Blur', 'Picture', 'Layers', 'C'), ('SHAPE C', 'Picture', 'Layers', 'D'),
    ('Layers', 'Picture', 'Feedback', 'Picture'), ('Feedback', 'Picture', 'SCANNER B', 'Picture'), ('SCANNER B', 'Picture', 'OUTPUT', 'Picture'),
    ('MACROS A', 'M1', 'Field', 'Scale'), ('MACROS B', 'M1', 'Tint', 'Mix'), ('Field', 'Light', 'SHAPE A', 'Push')]
WIRES = [  # through-wires: sound module, picture node, its socket, kind, direction, name of the sound jack
    ('LFO 2', 'Field', 'Drift', 'level', 'up', 'Out'), ('SEQ A', 'Ring', 'Spawn', 'hit', 'up', 'Step'), ('DRUM GRID', 'Clip', 'Restart', 'hit', 'up', 'Hit'),
    ('SEQ B', 'Gradient', 'Step', 'hit', 'up', 'Step'), ('ADSR 1', 'Warp', 'Amount', 'level', 'up', 'Out'), ('KICK', 'Mirror', 'Flip', 'hit', 'up', 'Hit'),
    ('LFO 3', 'Tint', 'Hue', 'level', 'up', 'Out'), ('ADSR 3', 'Blur', 'Amount', 'level', 'up', 'Out'), ('LFO 1', 'Feedback', 'Zoom', 'level', 'up', 'Out'),
    ('CHORUS', 'Mask', 'Area', 'level', 'down', 'Depth'), ('SVF B', 'Feedback', 'Light', 'level', 'down', 'Cutoff'), ('REVERB', 'Field', 'Light', 'level', 'down', 'Size')]
assert (len(SOUND_MODS), len(PILLARS), len(NODES), len(WIRES)) == (27, 10, 12, 12)
