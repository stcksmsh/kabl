# Concept D: two planes and pillars

**The idea.** Sound and picture are two parallel planes that share one set of positions, like the two layers of a circuit board.
Whatever crosses from one to the other, a pillar or a wire, stands at the same spot on both, so when you turn the space around it stays still and everything else changes.

| File | Shows |
|---|---|
| `1-audio-front`, `2-visual-front` | The same patch from each plane. Flip between them: the three steel pillars and the three eyelets do not move |
| `3-tilted` | Both planes, with the pillars and wires standing between them |
| `4-pillar` | One pillar, both sides open |
| `5-through-wire` | An ADSR on its way into the picture |
| `6-perform` | Live, 1280x800, picture on a second display |
| `7-more-pillars` (extra) | Scanner and Collide from both sides |
| `8-dense` (extra) | 27 sound modules, zoomed out |
| `9-large-screen` (extra) | 2560x1440: both planes flat, one above the other |

Nothing here is built. The rack, its modules, Perform and the look exist today; the picture plane, every pillar, the eyelets and the `Step` jack do not. Values are samples; the millisecond figures are the estimates of `../../PILLARS.md`, not measurements.

## The space and its views
One switch in the top bar: **Sound | Both | Picture**. Zoom, pan and selection belong to the space, so they stay when you switch.

- **Sound** and **Picture**: one plane flat in front, for building. The other shows dimmed wherever the front one is empty.
- **Both** (`3-tilted`): the space tilted. It is for seeing, following and *connecting*: drag from a jack on one plane to a socket on the other. Knobs do not turn here, because at this angle they cannot be read. Double-click anything to land flat on it. It is a plain affine projection: names are drawn upright on top, and the fronts of the pillars are ordinary rectangles.
- **Both on a large screen** (`9-large-screen`): the same view with the tilt taken out. Picture above, sound below, pillars lined up across the divider. Everything is editable. `B` again swaps tilted and flat; flat needs about 1200 px of height.

## Three kinds of thing, and how each looks
| | On its own plane | On the other plane | In Both |
|---|---|---|---|
| **Plain module** | Sound: dark rack panel with screws. Picture: rounded card with a live image | Dimmed, behind | A tile on its plane |
| **Through-wire** | A short wire from the jack to a steel **eyelet** on the rail below it, with a tag naming the far end: `Field Brightness` | The same eyelet at the same spot; the wire goes on from there to the socket. Tag: `ADSR Out` | A line between two eyelets, with an arrow |
| **Pillar** | Steel frame, solid steel cap, dark name | Exactly the same frame, cap and core | A column |

Steel means "goes through", on both. Pink and amber say which plane the other end is on. Socket shapes are the ones from B and C: level circle, hit diamond, picture square, with a note triangle when notes cross.

## A pillar from both sides
1. **Cap**: steel, name, the pillar sign. Drag it to move, double-click it to open both sides (`4-pillar`).
2. **Core**: the shared state and the knobs that act on it. Same place, same pixels, on both sides. It moves live and you can grab it on either side.
3. **Side band**: `SOUND SIDE` or `PICTURE SIDE`, and what the *other* side is plugged into.
4. **Face**: only what concerns this plane, in this plane's own language. Sound: jacks at the bottom. Picture: rows with sockets on the left edge, output on the right.

So shared knobs are in the core and show on both sides; Tune shows only on the sound side; Hue only on the picture side.

## Which modules are pillars
| Pillar | One state | Sound side | Picture side | Verdict |
|---|---|---|---|---|
| **Shape** | A closed line of 128 points that springs back | In: Pitch, Pluck, Push. Out: the line read round and round | In: Push, Push at, Size, Width, Hue. Out: the line drawn | The real one. What you see is the waveform |
| **Output** | Fade, and what leaves the instrument | In: sound. Level, Mute | In: Picture, Dim. Display 2, Freeze, Black out | Kept. One end for the whole piece; one fade |
| **Macros** | One number under your hand | Out: 4 levels | Out: the same 4 | Kept, as the thinnest pillar (see below) |
| **Scanner** | The last line read from a picture | In: Pitch, Line. Out: sound | In: Picture, Line, Angle. Out: picture, Light | Kept, second. Notes in time, tone late |
| **Collide** | About 64 moving dots | In: Throw, Pitch. Out: Hit, Note | In: Wind, Wind at, Dot size. Out: Picture, Crowd | Kept, second. The dots move on the sound's clock, so hits are exact |
| Clock, Sequencer, ADSR, LFO | | | | Dropped: they only make a signal. A through-wire is enough |
| Echo with a trail | Two memories, not one | | | Dropped: a Delay and a Feedback on one macro do the same |

Macros make the same signal on both planes, so by the strict test they fail, and `PILLARS.md` drops them for that reason. I keep them because a macro has no home plane: your hand must reach it from both. It needs no joint compute, only a place on both sides.

## What I changed in the coordinator's proposal
- **Through-wires also have a fixed spot.** The proposal gave that only to pillars. Now one rule covers everything that crosses, and "where does this come out?" has a visible answer.
- **Output is one pillar**, not Out plus Video Out. Two exits would say "two programs" at the exact point where the piece becomes one.
- **The other plane shows only through gaps, never through panels.** I drew it under the panels too; it looked like dirt.
- **The tilted view is for connecting, not only for overview.** It is the one view where a crossing wire can be drawn in a single move.

## The six hard questions
**1. Shared positions.** Pillars obey the stricter plane: they sit on rails. Picture nodes are free around them.
- Move a *sound module*: no picture node moves. Its eyelets go with it and their wires stretch.
- Move a *pillar*: it moves on both planes. Picture nodes in the way step aside, shown before you let go, one undo step.
- Today each rack row packs left to right, so a module that widens pushes its neighbours. A pillar must never be pushed by accident: rows pack *around* it, and a module that would hit one opens its extra controls as an overlay instead.
- Picture nodes and wires keep clear of pillars and eyelets.

**2. Seeing the other plane.** Panels and nodes are solid. The other plane appears only where the front one is empty, at about 40 %, and its wires stop at panels. With 27 modules (`8-dense`) little of it is left, and the pillars, eyelets and their tags carry the connection; hold `V` to look. On an empty patch both planes are an empty rail with Output standing in it. `Behind` in the top bar sets the strength, down to nothing.

**3. One object from two sides.** Same spot, same steel, same core, moving in step; only the lower half changes. In the two flat mockups the frame, cap and core match (three pixels differ slightly, by rounding).

**4. Through-wires.** See the table above and T2. The eyelet lands on the rail below the jack by itself and can be slid along the rail.

**5. Late signals.** A wire from picture to sound is drawn as beads, one per video frame, never as a solid line. Where it reaches the sound there is a tag with the real cost: `+64 ms` when the value is measured from the image, less when it is a plain number. Sound to picture has no tag. If the picture stops, the beads stop, the last value stays, and the sound goes on. Shape's Push carries the same tag, though its Pluck is in time.

**6. Audio only.** A piece without picture modules has one plane: no switch, no `Behind`, no eyelets, no steel. Shape is then an ordinary oscillator panel and Output has today's width. The way in is a `Picture` group at the end of the Add list, which a setting can hide. Output widens when the first picture module arrives; that is the one visible jump.

## The eight tasks
**T1 First minute.** Open "Slow Bloom" and press play. It opens in Both, tilted: the line in the Shape column jumps on each note and the picture jumps with it. Drag that line: sound and picture bend together. Double-click a plane to go in.

**T2 ADSR into brightness** (`5-through-wire`). (1) In Sound, pull a wire out of ADSR `Out`. (2) Tap `V` with the wire in your hand: an eyelet appears under the ADSR and the picture plane comes up. (3) Sockets that fit are lit; over `Brightness` the picture already tries it. (4) Let go. By mouse only: rest the wire on a dimmed node for half a second and that plane comes up. Or drag it straight across in Both.

**T3 Place a pillar.** (1) `A`, type "shape", Enter. A steel outline follows the pointer and snaps to the rail; what is behind that spot on the other plane shows brighter. (2) Click. (3) In Sound: Sequencer `Pitch` and `Gate` to Shape, `Out` to the mixer. You hear it. (4) `V`: Shape has not moved. Drag its `Picture` to Composite. You see it.

**T4 Picture changes the sound.** (1) In Picture, pull a wire out of Feedback `Light`. (2) `V`. The jacks that fit are lit. (3) Drop on Filter `Res CV`. The wire is beaded and says `+64 ms`. A brighter picture makes a sharper filter. Or without crossing at all: Field `Light` into Shape `Push`, both on the picture plane.

**T5 Start from the picture.** New piece, press `2` for Picture. Output stands alone. `A`, "field": it wires itself to Output and there is a picture. `A`, "collide", wire `Picture`; the dots hit each other. Tap `V`: on the sound side `Hit` and `Note` are waiting. Wire them to an oscillator and an ADSR, and the picture plays.

**T6 What does this signal do over there?** Read the tag at the eyelet, or the side band of the pillar. Click the wire: its whole path lights on both planes and the rest dims. Click the tag: you land at the far end. In Both you see the path in one look.

**T7 Live** (`6-perform`). The two planes fold away and the pillars become the big controls, because they are what touches both. Around them: scenes, sequencer, pinned knobs from either plane, and one switch per through-wire. The picture is full screen on Display 2.

**T8 Audio only.** Nothing to do; see question 6.

## Keyboard and mouse
| | |
|---|---|
| `V` | Other plane. Hold: look, release to return. With a wire in hand: go through |
| `1` `2` `B` | Sound, Picture, Both (Patch only) |
| `A`, `Del`, `Esc`, `Ctrl+Z` | Add (offers the front plane first), remove, cancel, one undo for the whole space |
| Drag a cap / double-click a cap | Move the pillar / open both sides |
| Wheel, empty drag, `Ctrl`+wheel | Pan and zoom the space, both planes together |

The interface code uses neither `V` nor `B` today, and neither is one of its note keys. PCB editors use `V` for the same thing: go through to the other layer while routing.

## What is weak
1. **Two layouts pull on one set of positions.** A rack wants its modules in signal order and a graph wants left to right. Three pillars satisfy both here because I placed them to. With ten, tidying one plane will untidy the other, and I have no fix, only "a pillar never moves by itself".
2. **Distance.** Two picture nodes around pillars that are three racks apart are far apart too. Zooming out is the only answer.
3. **Pillars are big in the graph.** A full-height panel takes the room of two picture nodes. Collapsing one on the picture side only would break "same shape on both".
4. **In a full rack the other plane is hardly visible.** It then lives in tags and in a key press. The claim "never simply gone" is thinnest there.
5. **The tilted view is lovely with 15 modules.** With 40 it needs hiding by selection. I did not draw that.
6. **The built-in picture is small** (230 px wide in Output) unless you have room for the large layout or a second display.
7. **Steel has to stay rare.** If every other module becomes a pillar, the still points are no longer points.
8. Not drawn: the light theme, the empty patch, the lit path of T6, a wire held in Both.

## What it reuses
- **kabl**: rack, faces, jacks, cables and colours, modulation rings, rail grid, Perform cards, macros, scenes, pins, Add search, undo log.
- **A**: pink for picture, link preview before release. **B**: socket shapes, wires running along the rails, picture on screen at all times, one switch per link. **C**: tags that name the far end, plates versus rounded cards, one id space.

## What the data model needs
- One patch, one id space, one undo log, one position per module. A module has a `plane`: sound, picture or both.
- Pillars: one module entry with two port lists and two face layouts; every parameter marked core, sound or picture. Its state lives with the sound; the picture draws a copy (`PILLARS.md`). Scanner is the exception: its line comes from pixels.
- Through-wires: an ordinary cable whose ends are on different planes, plus an eyelet offset along the rail, amount, range and on/off.
- Picture to sound: a fixed declared delay per cable, a held last value, and a check for bad numbers before the sound uses it.
- Rack packing that treats pillars as fixed. Sound compile that ignores picture modules, so adding one never touches the sound.
- View state, not undoable: front plane, tilt, `Behind`, zoom. A patch with no picture modules saves as today.
