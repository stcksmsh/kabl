"""Takes the helpers, the patch and the places from the position study, so that both studies draw the same thing."""
import importlib.util
import os
import sys
sys.dont_write_bytecode = True
POS = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'positions', 'src')
sys.path.append(POS)   # after this folder: patch, layouts, kit, parts and gen are its modules
from kit import T, R, L, P, C, G, tw, pol, arc, bez, picture, ic, page, DEFS, LOGO, BAR, SURF, RAISED, LINE, LINE2, TX, TX2, TX3, RAIL  # noqa: E402,F401
from parts import pillar_glyph, rc  # noqa: E402,F401
from patch import SOUND_MODS, PILLARS, NODES, CABLES, LINKS, WIRES, UN  # noqa: E402,F401
from layouts import SOL, PH  # noqa: E402,F401
from gen import rects, sound_jacks, pict_sockets, eyelets, lanes, Z, VX, VY  # noqa: E402,F401
W, H = 1440, 900
