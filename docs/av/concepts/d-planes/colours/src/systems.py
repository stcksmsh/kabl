"""The three colour systems. Everything that differs between the variants is in this file or asks for `s.id`; the patch, the places and the drawing are shared."""
KINDS = ('sound', 'level', 'hit', 'note', 'pict')
KNAME = {'sound': 'Sound', 'level': 'Level (CV)', 'hit': 'Hit (gate)', 'note': 'Note (pitch)', 'pict': 'Picture'}
IVORY, STEEL, TROUBLE = '#D9D6D0', '#B4BAC3', '#F2695E'


class System:
    def __init__(s, id, name, principle, sig, sel, live, mod, light, **k):
        s.id, s.name, s.principle, s.sig, s.sel, s.live, s.mod, s.light = id, name, principle, dict(zip(KINDS, sig)), sel, live, mod, light
        s.plane = k.get('plane', {})
        s.key, s.rev = k.get('key', id), 'key' in k   # rev: the second round, C2a to C2c
        s.lights, s.own_value, s.own_trace, s.save = k.get('lights'), k.get('own_value', True), k.get('own_trace', False), k.get('save', 'outline' if id == 'C1' else 'filled')
        s.ground = k.get('ground', {'sound': '#0C0D0E', 'pict': '#0E0F11'})

    def value(s, owner):
        """A knob's value. owner: 'sound', 'pict', or 'both' (the shared core of a pillar)."""
        return s.plane.get(owner, STEEL if s.plane else IVORY) if s.own_value else IVORY

    def lit(s, owner):
        """What plays now. owner as above."""
        return (s.lights or {}).get(owner, s.live)

    def trace(s, kind):
        """The curve in a small display; kind: the signal that the module gives out."""
        return s.sig[kind] if s.own_trace else {'C1': s.sig[kind], 'C2': s.plane.get('sound'), 'C3': '#AEB4BD'}[s.id]


# light: the same roles on the paper theme; figures.py measures them
C1 = System('C1', 'Signals keep their colours', 'A colour names a signal, and selection gets one no signal uses; the planes are told apart by how they are built.',
            ('#F59E3B', '#38C6B2', '#A68BFA', '#5BA8F7', '#F472B0'), '#D6F04A', '#FFFFFF', '#38C6B2',
            dict(sound='#B55C08', level='#0B7A70', hit='#7651D6', note='#1F6DC2', pict='#C2307C', value='#4A4742', mod='#0B7A70', sel='#5F6B00', live='#1A1917', trouble='#C2362B'))
C2 = System('C2', 'Planes own amber and pink', 'Amber means the sound side and pink means the picture side; every signal moves to a colour that is neither.',
            ('#C9F1FF', '#2FBF8F', '#9A6BFF', '#6FB4FF', '#D8E04E'), '#FFFFFF', '#FFFFFF', '#2FBF8F',
            dict(sound='#0F6E8C', level='#0E7A55', hit='#4E22B0', note='#2F78D8', pict='#6B6E00', value='#A94F00', mod='#0E7A55', sel='#1A1917', live='#1A1917', trouble='#C2362B', amber='#A94F00', pink='#B52A72'),
            plane={'sound': '#F2A33A', 'pict': '#F472B0'})
C3 = System('C3', 'Form says what, colour says now', 'Line and socket shape say what a signal is, so colour is left for what is happening: amber plays, blue is selected, teal is driven.',
            ('#E8E4DA', '#AEB4BD', '#AEB4BD', '#C9CED6', '#E8E4DA'), '#6DB1FF', '#F2A33A', '#38C6B2',
            dict(sound='#2E2C28', level='#545962', hit='#545962', note='#3F444C', pict='#2E2C28', value='#4A4742', mod='#0B7A70', sel='#1F63C4', live='#A94F00', trouble='#C2362B'),
            ground={'sound': '#0C0D0E', 'pict': '#17191D'})
ALL = (C1, C2, C3)

# ---------------------------------------------------------------- second round: C2, with playing and selected kept apart
# Rule of form in all three: playing is a filled plate without an outline, selected is an outline without a fill.
_AMBER, _PINK, _WHITE, _LIME, _CYAN = '#F2A33A', '#F472B0', '#EEF0F2', '#E8FF5A', '#5CEBFF'
_CONTROL = ('#2FBF8F', '#9A6BFF', '#6FB4FF')
_PL = {'sound': _AMBER, 'pict': _PINK}
C2A = System('C2', 'The side lights up', 'What plays is filled with its side’s own colour, amber or pink; what you selected has a cyan frame.',
             (_WHITE, *_CONTROL, _WHITE), _CYAN, '#FFFFFF', _CONTROL[0], {}, plane=_PL, key='C2a', lights=_PL)
C2B = System('C2', 'Playing has a colour of its own', 'What plays is filled with lime, on both sides; what you selected has a cyan frame.',
             (_WHITE, *_CONTROL, _WHITE), _CYAN, _LIME, _CONTROL[0], {}, plane=_PL, key='C2b')
C2C = System('C2', 'Wires wear their side', 'Sound wires are amber and picture wires pink, like their sides; so what plays is filled with white, and what you selected has a cyan frame.',
             (_AMBER, *_CONTROL, _PINK), _CYAN, '#FFFFFF', _CONTROL[0], {}, plane=_PL, key='C2c', own_value=False, own_trace=True, save='outline')
ROUND2 = (C2A, C2B, C2C)

# The light theme of C2c: dark colour -> light colour, for every flat colour in the drawing. Mixed tints are mixed again from these.
PAPER = {
    # meanings
    _AMBER: '#A94F00', _PINK: '#B52A72', '#2FBF8F': '#2A8A4A', '#9A6BFF': '#4E22B0', '#6FB4FF': '#2F78D8', _CYAN: '#00839B', '#FFFFFF': '#1A1917', TROUBLE: '#B3001E',
    # steel, and the ink on steel and on what plays
    STEEL: '#666D76', '#DADDE1': '#727982', '#A2A8B1': '#59606A', '#17181B': '#F7F6F2', '#3B3F46': '#B5B0A6', '#7D838C': '#8E8A83',
    # surfaces
    '#0C0D0E': '#DCD9D2', '#0E0F11': '#DCD9D2', '#111213': '#EAE8E4', '#15171A': '#EAE8E4', '#1A1B1E': '#FBFAF7', '#232529': '#FFFFFF', '#1E2023': '#FFFFFF', '#1B1C1F': '#C9C5BC',
    '#2B2E33': '#FFFFFF', '#0F1012': '#E4E1DA', '#0B0C0D': '#E0DCD4', '#07080A': '#E0DCD4', '#050506': '#FFFFFF', '#101214': '#FFFFFF', '#0B1F18': '#FFFFFF', '#3A3C41': '#FFFFFF', '#17181A': '#DDD9D0',
    # lines, text, knobs
    '#2A2C31': '#CFCBC2', '#393C42': '#C0BBB1', '#45484E': '#B0ABA1', '#4B4D52': '#A39E94', '#4A4C51': '#BDB8AE', '#26282D': '#C9C5BC', '#08090A': '#FBFAF7',
    '#ECEAE6': '#1A1917', '#A29F99': '#5F5C56', '#7E7B75': '#8E8A83', IVORY: '#4A4742', '#F4F2EE': '#1A1917', '#FFF1DC': '#2A2825', '#B9B4AA': '#8E8A83',
    # stay: the edge of a still, the shade under a card
    '#040509': '#040509', '#000000': '#000000'}
