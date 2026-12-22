# Colour study: three systems on one patch

The PNG pictures are not in the repository; make them from this folder with `KABL_BROWSER=/path/to/chrome SCRATCH=/some/dir sh src/shoot.sh C2c-sound c2-compare` (name the sheets you want). Rebuilding the HTML itself does not work on a fresh clone: first run `python3 picture.py` in `../src/` (needs numpy, SciPy and Pillow), because the generators in `src/` read JPEG stills from there that git ignores; `shoot.sh` works on the committed HTML as it is.

Proposal, not built. **You chose C2, and of its three ways C2c (wires wear their side).** The second round, C2 drawn in three ways, is at the end of this file; start there with `c2-compare.png`. Two things you settled hold for all of it: module families have no colour, and kabl has no users yet. So what a change would cost them is no argument, and I took every such line out.

## First round
Start with `compare.png`. Then flip `Cn-sound.png` and `Cn-picture.png` (same patch, same pillar columns), then read `Cn-roles.png`, which shows every role at 100 %.
Patch and places are layout P3 of `../positions`. In all six pictures the wire from LFO 1 to Feedback Zoom is selected, and step 3 or 5 is playing.

**How I measured.** Contrast is the WCAG ratio, worked out by `src/figures.py`: text needs 4.5, lines and marks need 3. "Panel" is `#111213`, "node" is `#1A1B1E`, "cable" is the rack cable as drawn, at 74 % strength over a panel.
Colour blindness is simulated with the Machado 2009 model at full strength (red-green blindness, two kinds). "Distance" is CIEDE2000: 0 is the same colour, and under about 10 I count two thin lines as hard to tell apart. That limit is my rule of thumb.

## The same in all three
| Role | Colour | Contrast panel / node | What else says it |
|---|---|---|---|
| Text: main, second, switched off | `#ECEAE6` `#A29F99` `#7E7B75` | 15.6 / 14.3, 7.1 / 6.5, 4.4 / 4.1 | Off text is a little under 4.5 on purpose |
| Pillar | steel `#B4BAC3` | 9.6 / 8.8 (name on steel 7.4) | Steel cap, thick frame, pillar sign |
| Warning | `#F2695E` outline | 6.2 / 5.7 | Triangle, words |
| Error | `#F2695E` filled | dark text on it 6.3 | Octagon, filled, words |
| Wire to the other side | its own signal | see below | Steel ring, plane sign, name of the far end |
| Wire back, with delay | its own signal | see below | Broken or ticked line, clock, `+64 ms` |
| Far end behind | dim, 42 % | not for reading | Dashed outline, selection frame around it |
| Several sources on a knob | the "driven" colour | see below | One arc piece for each source, and the count |

Three choices sit under all of them:
- **Warning and error share one red.** A yellow warning would be amber again.
- **Every modulation arc has one colour**, instead of eight that go by cable number. That setting exists today ("One modulation colour").
- **Module families have no colour.** Today six family colours stand in the name, or in the stripe and knob arcs of Look B. Two nearly equal a signal: modulation against gate cables (distance about 7), timing against pitch cables (about 9). You agreed to drop them.

## C1 Signals keep their colours
A colour names a signal, and selection gets one no signal uses; the planes are told apart by how they are built.

| Role | Colour | Contrast panel / node / cable | What else says it |
|---|---|---|---|
| Sound, level, hit | `#F59E3B` `#38C6B2` `#A68BFA` | 8.8 / 8.1 / 5.3, 8.8 / 8.1 / 5.3, 6.9 / 6.3 / 4.3 | Double ring and thicker rope, round, diamond |
| Note, picture | `#5BA8F7` `#F472B0` | 7.5 / 6.9 / 4.6, 7.0 / 6.5 / 4.3 | Triangle; square and wide ribbon |
| Knob value | `#D9D6D0` | 12.9 / 11.9 | Inner arc, pointer |
| Driven by something | the colour of the signal that drives it: `#38C6B2` on knobs | 8.8 / 8.1 | Outer arc; on a node the source's name replaces the value |
| Selected | `#D6F04A` | 14.7 / 13.5 | Frame outside, heavy corners |
| Live now | `#FFFFFF`, filled | 18.8 / 17.2 (dark text on it 17.8) | Lit plate, play mark |
| Sound side, picture side | none | | Rails and double edge, or dot grid and dotted edge; wave or frame sign |
| Save | outline `#ECEAE6` | text 11.3 | Fixed place, only bright outline |

- **Light theme:** sound `#B55C08`, level `#0B7A70`, hit `#7651D6`, note `#1F6DC2`, picture `#C2307C` measure 3.8 to 4.4 on the light panel. Selection must turn olive `#5F6B00` (4.8), because green-yellow is invisible on paper. Live turns from white to black `#1A1917` (14.4).
- **Weak:** without colour vision it leans fully on the sockets. Simulated, hit and note are 1 apart, and level and picture 2; that is already so today. White has two jobs that only filling separates: the playing plate, and the ivory values (9 apart). Selection looks quite different in light and dark.

## C2 Planes own amber and pink
Amber means the sound side and pink means the picture side; every signal moves to a colour that is neither.

| Role | Colour | Contrast panel / node / cable | What else says it |
|---|---|---|---|
| Sound, level, hit | `#C9F1FF` `#2FBF8F` `#9A6BFF` | 15.6 / 14.4 / 8.8, 8.0 / 7.4 / 4.8, 5.3 / 4.9 / 3.4 | As in C1 |
| Note, picture | `#6FB4FF` `#D8E04E` | 8.6 / 7.9 / 5.2, 13.1 / 12.0 / 7.5 | As in C1 |
| Knob value | the plane's colour; steel on a pillar | 9.0 / 8.3 amber, 7.0 / 6.5 pink | Inner arc, pointer |
| Driven by something | as in C1, `#2FBF8F` on knobs; the source's name in its plane's colour | 8.0 / 7.4 | As in C1 |
| Selected | `#FFFFFF`, outline | 18.8 / 17.2 | Frame outside, heavy corners |
| Live now | `#FFFFFF`, filled | 18.8 / 17.2 (dark text on it 17.8) | Lit plate, play mark |
| Sound side, picture side | `#F2A33A`, `#F472B0` | 9.0 / 8.3, 7.0 / 6.5 (word on its band 6.8, 5.6) | Edge, band, tag and switch; rails or dots; sign |
| Save | filled `#E8E4DA` | text 14.0 | Fixed place, only filled button |

- **What breaks: there is no colour left for selected and live.** Two planes, five signals and red use up the circle, so both had to be white. In `C2-sound` LFO 1 (selected) and step 3 (playing) look like the same state.
- **Second break: five signals crowd into half the circle.** Sound had to become ice blue and the picture yellow. Simulated, yellow picture cables and the amber plane are 7 apart.
- **Light theme:** sound `#0F6E8C`, level `#0E7A55`, hit `#4E22B0`, note `#2F78D8`, picture `#6B6E00` measure 3.6 to 7.9. Amber as text must be `#A94F00` (4.5), pink `#B52A72` (4.8). Selected and live are then both black. It works, with the same break.
- **Good:** the best answer to "which side am I on", and once tuned the safest signal colours: no two are closer than 12 in either simulation.

## C3 Form says what, colour says now
Line and socket shape say what a signal is, so colour is left for what is happening: amber plays, blue is selected, teal is driven.

| Role | Colour | Contrast panel / node / cable | What else says it |
|---|---|---|---|
| Sound | `#E8E4DA` | 14.8 / 13.6 / 8.4 | Double line, double ring |
| Level | `#AEB4BD` | 9.0 / 8.3 / 5.4 | Thin plain line, round |
| Hit | `#AEB4BD` | 9.0 / 8.3 / 5.4 | Row of dots, diamond |
| Note | `#C9CED6` | 11.9 / 10.9 / 6.9 | Long dashes, triangle |
| Picture | `#E8E4DA` | 14.8 / 13.6 / 8.4 | Wide ribbon, square |
| Knob value | `#D9D6D0` | 12.9 / 11.9 | Inner arc, pointer |
| Driven by something | `#38C6B2` | 8.8 / 8.1 | As in C1 |
| Selected, and its wire | `#6DB1FF` | 8.4 / 7.7 | Frame outside, heavy corners |
| Live now | `#F2A33A`, filled | 9.0 / 8.3 (dark text on it 8.5) | Lit plate, play mark |
| Sound side, picture side | ground `#0C0D0E`, `#17191D` | | Rails or dot grid; wave or frame sign |
| Save | filled `#E8E4DA` | text 14.0 | Fixed place, only filled button |

- **Light theme: simplest.** Signals are dark greys `#2E2C28` to `#545962` (5.8 to 11.4). Live `#A94F00` (4.5), selected `#1F63C4` (4.7), driven `#0B7A70` (4.3) keep their names.
- **Weak:** at rest the rack is grey, and some charm goes. You must learn five line styles. Where many wires run together, dots and dashes are slower to follow than a colour. Hit and level share one grey, so a very small zoom loses the difference. In the simulation driven (teal) and value (ivory) are 13 and 7 apart; the outer arc must carry it. C1 has the same.

## Side by side
| | C1 | C2 | C3 |
|---|---|---|---|
| Meanings on amber | sound signal | sound side, knob value | playing |
| Closest two signals: normal / the two simulations | 21 / 1 / 5 | 20 / 12 / 16 | by shape, not colour |
| Selected against live, normal sight | 29 | 0 | 50 |
| Which side am I on | weakest: detail only | strongest | middle: ground brightness, a small step |

**Not settled by any of them.** Look B, the default, keeps dark panels in the light theme. The light signal colours above are for light panels; on Look B's they fall to between 1.1 and 2.9, so its panels must keep the dark set, with a dark edge on the cable where it crosses the pale rack, as today.
A theme file can set its own accent, which would break "one colour, one meaning". Perform and the four part groups were missing here; the second round draws them for C2.

## What I recommended then
**C3.** Three reasons:
1. It is the only one where the things you look for while playing (what sounds, what I hold, what moves by itself) each have their own colour. C1 comes close; C2 cannot.
2. The picture plane is full of coloured pictures. Grey wires leave the images as the only colour there, and you judge their colours better.
3. It still works for colour-blind users and maps to the light theme almost without changes.

C1 was the runner-up. I advised against C2 because selected and playing looked the same. The second round removes that reason.

## Second round: C2 in three ways
Start with `c2-compare.png`. Then flip `C2x-sound.png` and `C2x-picture.png`, look at `C2x-perform.png` (1280x800), and read `C2x-roles.png` (x is a, b or c). Same patch, same places, same way of measuring; `src/figures.py` prints the numbers. Three numbers in a row are always: normal sight / no green cones / no red cones.

**The same in all three.** Amber `#F2A33A` is the sound side, pink `#F472B0` the picture side, steel a pillar. The rest:
- **Filled is playing, framed is selected, never the other way round.** Playing is a filled plate with a play mark and no outline. Selected is a cyan `#5CEBFF` frame outside the thing, with heavy corners and no fill. Something can be both. Waiting is neither: a strip at its foot fills up, with "in 3 beats".
- **A part group is a die with one to four pips**, in steel. Cues already use numbers and sequencer banks letters, so pips cannot be mistaken for either.
- **The far end of the selection is a solid card on a shelf** at the canvas edge. A tag or a row says "from LFO 1" or "to Ring Spawn", and a wire back says "64 ms late".

| | C2a The side lights up | C2b Playing has a colour of its own | C2c Wires wear their side |
|---|---|---|---|
| Playing | its side's colour; a section that does both is half and half | lime `#E8FF5A` | white `#FFFFFF` |
| Sound wire, picture wire | white `#EEF0F2`, both | white, both | amber, pink |
| Knob value | its side's colour, steel on a pillar | as C2a | ivory `#D9D6D0` everywhere |
| Save | filled ivory | filled ivory | bright outline |
| **Selected against playing** | amber 47 / 47 / 43, pink 64 / 17 / 22 | 43 / 52 / 47 | 25 / 19 / 13 |
| Closest two signals | 26 / 12 / 16 | 26 / 12 / 16 | 25 / 12 / 15 |
| Closest two of all colours | 21 / 11 / 11 | 21 / 11 / 11 | 21 / 11 / 13 |
| Contrast of what plays, on a panel | 9.0, 7.0 | 16.9 | 18.8 |
| Weak point | amber means side, value and playing at once, so a lit step stands out least | a third loud colour, on every screen | playing and selected are nearest here |

In C2a and C2b sound and picture wires share one white, counted as one; the socket and the wide ribbon tell them apart. In the first C2, selected against playing was 0.
"All colours" leaves out steel and ivory. Steel and pink are 5 apart without green cones, but steel is only ever a frame, a ring or a die. Ivory values and the white plate in C2c are 9 apart; one is a thin arc, the other a filled plate. The closest pairs are pink and trouble red (21), amber and trouble red (11, no green cones), and cyan with white (11 or 13, no red cones). Trouble always has a triangle or an octagon, and words.

**Why each signal has its colour**
| Signal | Colour | Why |
|---|---|---|
| Sound | C2c amber; C2a, C2b white | Its own side's colour; or white, all of what you hear |
| Level | green `#2FBF8F` | Like a level meter |
| Hit | violet `#9A6BFF` | Like an electric spark (the weakest of these) |
| Note | blue `#6FB4FF` | A blue note |
| Picture | C2c pink; C2a, C2b white | Its own side's colour; or white, all of what you see |

- **Yellow against amber is gone.** No wire is yellow any more. White picture wires are 31 / 31 / 33 from amber; the pink ones of C2c are 47 / 31 / 44. The lime of C2b is 33 / 13 / 18 from amber, and it is a filled plate with a play mark, never a wire.
- **Why the wire may share its side's colour in C2c:** sound wires exist only on the sound side and picture wires only on the picture side. Only level, hit and note cross. So amber still says "sound" and nothing else, and you learn three wire colours instead of five. C1 also had an amber sound wire and a pink picture wire.
- **On colour blindness:** you felt C1 is the better one. I measured the opposite: the closest two signals in C1 are 1 apart, in every C2 here at least 12. The socket shapes help equally in both.

**Light theme** (`C2c-sound-light.png`, sound side only): sound `#A94F00`, picture `#B52A72`, level `#2A8A4A`, hit `#4E22B0`, note `#2F78D8`, selected `#00839B`, playing black `#1A1917`, trouble `#B3001E`. These replace the light colours listed for C2 above.
- Contrast is 3.6 to 14.4 on a panel and 3.1 to 12.5 on the pale rack. Level and note cables as drawn fall to 2.9 on the rack, just under the 3 I aim for.
- Selected against playing is 38 / 35 / 38. The closest two colours are 19 / 6 / 11; the 6 is amber and trouble red, where only the sign and the words help.
- Cyan was chosen for this theme too: a lime frame would have to turn olive on paper, 5 and 3 from amber in the simulations.

**Not settled**
- Look B, the default, keeps dark panels in the light theme. The capture has pale panels.
- The shelf cards cover part of the lowest row at 50 % zoom: jacks of Mix B on the sound side, rows of Blur and Shape C on the picture side.
- The picture side, Perform, C2a and C2b are not drawn in light. Nothing was tested with a colour-blind person, only simulated.

## My recommendation (you choose)
**C2c.** Three reasons:
1. It is the most descriptive. A sound wire and a picture wire say which side they belong to, and the small displays take the colour of the signal they show.
2. White is the brightest thing on the screen and, as a filled plate, means only "playing", on both sides and in Perform.
3. Only three wire colours are left to learn. The other two are the colours of the sides, which you know already.

Its price is the smallest colour distance between selected and playing, 13 without red cones. The fill and the frame have to carry it there; look at the bottom right corner of `C2c-roles.png` and judge that by eye.
**C2b is the runner-up**: take it if a white plate does not feel like "playing" to you. C2a is the calmest, but amber has too many jobs in it.
