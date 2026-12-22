# Concept C: one patch with shared nodes

**The idea.** There is one patch. The Rack draws its sound cables, the Graph draws its picture cables, and the modules that serve both sides are the same faceplate in both places.
**The rule everything follows.** Every cable is *drawn* in exactly one view and appears as a small *tag* in the other; click a tag to go there.

All behaviour below is proposed. Numbers in the mockups are sample values from the shared example patch.

## Screen layout

Top bar, unchanged, with one more scene: `Rack | Graph | Perform | Sounds`. `Ctrl+G` flips Rack and Graph.

| Region | Rack (`1-audio.png`) | Graph (`2-video.png`) |
|---|---|---|
| Main area | Rails, panels, jacks, hanging cables | Free canvas, data flows left to right |
| Right drawer, `Picture` tab | Live picture, "What moves it", the selected module's links | The same drawer in the same place with the same contents |
| Right edge of canvas | - | The drawer's picture *is* the Video Out node: its square socket sits on the canvas edge, so the last cable plugs into the screen |
| Bottom edge | Rack continues | A strip of rack rail: rack modules that do not move the picture yet, folded |

The drawer does not move when you flip. The picture, the list of links and the selected module stay where your eyes were; only the drawing on the left changes.

## What is shown where

| Kind | Rule | In the Rack | In the Graph |
|---|---|---|---|
| **Shared**: Sequencer, Clock, ADSR, LFO, Macros, Cues, Drum Grid, MIDI In | No audio port | Full panel. Each picture link leaves its jack as a short cable into a pink tag: `Field Brightness` | Linked to the picture: a node on the canvas. Not linked: a folded plate on the rail |
| **Sound**: oscillators, filters, VCA, drums, effects, Out | Has an audio port | Full panel | Together, one `SOUND` plate on the rail. When something inside is linked, `SOUND` becomes a node with only those rows, e.g. `Kick · hit` |
| **Video**: Field, Ring, Composite, Feedback | Only picture ports | No panel. Exists only as the tags on whatever drives it | Rounded card with its own live picture |

**Why a dense patch stays quiet.** The canvas holds video nodes plus *linked* shared modules. 27 sound modules are one plate, six unlinked LFOs are one plate `LFO ×6` (`6-dense-kick.png`). Sound cables are never lines here, only orange tags such as `VCA CV`. Unused outputs fold to "+3 unused by picture". The graph grows with the picture, not with the rack.

**The reverse.** An LFO added in the Graph lands in the first free rack space. If it only moves the picture it is a narrow folded panel there, `LFO #9 · picture only`; a click opens it.

## How "it is the same thing" is obvious (`5-same-module.png`)

1. **It looks like the rack part.** Shared nodes keep the faceplate: screws, printed coloured name, `env.adsr · #4`, the same display, the same knobs in the same order with the same values. Video nodes are rounded cards without screws. Hardware or image: visible at a glance.
2. **You see it travel.** On `Ctrl+G` shared panels slide and shrink from their rack spot to their node spot (about 300 ms), sound panels fold into `SOUND`, and pink tags stretch into cables. Reduced motion: cross-fade.
3. **It behaves as one.** The playhead runs in both. A knob turned in one view is turned in the other.
4. **Selection carries over.** Same amber frame, scrolled into view. A selected sound module flips to `SOUND` with its name lit. A selected video node has no panel, so the Rack lights the modules that move it, and flipping back restores the selection.

**Undo** is one history for the whole patch. If the undone step is not visible in this view, the view does not jump; a toast names it: `Undid Cutoff 1.20 kHz → 1.00 kHz · Show in Rack`.

**Delete** is the one deliberate difference. `Del` on a shared node in the Graph removes its picture links and it folds back to the rail; the sound cannot break by accident. "Remove from patch…" in its menu names what will stop sounding.

**Changing sound by accident.** Turning Decay in the Graph changes the sound too. While you turn, the orange tags light up (`VCA CV`). To change only the picture, use the link's own Range and Smooth in the drawer, or "Copy for picture", which adds an ADSR on the same gate that moves only the image.

## Sockets and cables

| Signal | Colour | Socket | Cable in the Graph | Examples |
|---|---|---|---|---|
| Sound | orange | double ring | heavy double line | Osc Out |
| Level | teal | circle | thin solid | ADSR Out, Bloom, LFO |
| Hit | violet | diamond | dots | Sequencer Step, Gate, Clock, Cue |
| Note | blue | triangle | thin dashed | Sequencer Pitch |
| Picture | pink | square | wide ribbon | Field, Ring, Feedback |

The first four colours are kabl's existing ones; pink is new. Rack jacks stay round: they are hardware. Colour is not enough there, so the hover label also shows the shape.
When shapes differ, the cable gets a small part that says how the signal was turned, and it opens on click: Hit to Level `Pulse 180 ms`, Level to Hit `Above 50 %`, Sound to Level `Loudness`. A Picture socket only takes Picture.
A driven parameter shows its range as a teal band and the live value as a line.

## The seven tasks

**T1 First minute.** Open "Acid Bloom": it opens in the Rack with the `Picture` tab open, because the piece has visuals. Press play: the picture moves. Below it, "What moves it" lists three links with live meters: `Macros Bloom → Field Scale`, `ADSR Out → Field Brightness`, `Sequencer Step → Ring Spawn`. Hover a row: its module lights up in the rack. Click a row: module selected, link settings below. No view change needed.

**T2 Ring from the kick** (`6-dense-kick.png`; assumes the piece has a Kick). In the Graph click the diamond at `Ring · Spawn`. A list opens: "Ring Spawn is moved by". Type `kick`, press Enter on `Kick · each hit`. Hovering an entry previews it. The Sequencer folds to the rail (it moved nothing else), a `SOUND` node with one row `Kick · hit` takes its place, one undo step. From the Rack: right-click Kick, "Move the picture with ▸ each hit ▸ Ring Spawn".

**T3 From an empty graph.** Open the Graph on an audio patch: rail at the bottom with your modules, a dark screen at the right edge, one line in the middle: "Add something to see" with `Field`, `Ring` and `Browse`. Click `Field`: it lands already wired to the screen, so there is a picture after one click. Drag a plate's socket from the rail to `Brightness`: it moves. Add `Ring`: dropped on the pink cable, it inserts a Composite by itself.

**T4 One macro, both sides.** Turn Bloom, in any view. In the Rack its cable goes to Filter Cut CV and its tag says `Field Scale`; the filter's cutoff ring and the picture move together. To build it: drag the Bloom jack to Cutoff, then right-click the jack, "Move the picture with ▸ Field Scale".

**T5 Black picture, or a ring that does not move.** The screen never goes black without a word: a banner on it says where the picture stops, e.g. "Composite gets nothing at Front", with `Show`. In the Graph each node has its own live picture, so you read left to right to the first dark one. For the ring: the `Spawn` diamond flashes on each hit. No flash means the problem is upstream; the row in "What moves it" reads "no hits for 8 bars", and clicking a label such as `Gate ← Sequencer` walks back through the rack. Same mechanism as today's "Why no sound?".

**T6 Perform** (`4-perform.png`, 1280x800). `Show on Display 2` sends the clean picture there; the laptop shows Perform. Macros name their targets on both sides, and any knob can be pinned from either view: Resonance (sound), Decay (both), Feedback Amount (picture). Picture card: preview, Freeze, Black out, Fade. "What moves it" has a switch per link. If the display goes away the picture returns to the card and the sound does not stop.

**T7 Audio only.** A patch without video nodes has no Graph scene, no Picture tab, no tags and no pink. The way in is one `Video` category at the end of the Add list; `Settings ▸ Hide video` removes that too and opens pieces with the picture off. Nothing in the Rack changes shape.

## Keyboard and mouse

| Action | Input |
|---|---|
| Flip Rack / Graph, keeping the selection | `Ctrl+G`; click a tag to flip and land on that link |
| Link | Drag from a socket; sockets that fit light up and the picture previews the link before you let go (`3-link.png`). Or click a socket and pick from the list |
| Leave it out / keep both | `Esc` while dragging / hold `Shift` to add to a driven parameter instead of replacing |
| Add / remove | `Ctrl+Space` or right-click empty canvas / `Del` |
| Pan, zoom, fit, focus | As in the Rack: drag empty space, `Ctrl`+wheel, `Fit`, focus selection |
| Fine turn, type a value, reset | As in the Rack: `Shift`+drag, double-click the value, `Alt`+click |
| Freeze, Black out | `F9`, `F10`; plain letters stay free because they play notes |

## Where this concept is weak

1. **Shared knobs can change the sound while you work on the picture.** The tags warn, but a video person will still do it. This comes with "the same object" and cannot be fully designed away.
2. **You cannot see the whole path in one picture.** Bloom to filter and Bloom to field are never drawn as two cables in one view. The drawer lists both; someone who thinks spatially will flip often.
3. **Tags add clutter in the rack.** One tag per jack is fine; a clock that drives nine things needs `9 picture links` and a list. The gap between two rails fits one line of tags.
4. **"No audio port" is a rule for us, not for users.** Envelope followers, code modules and composites with both kinds inside need a manual decision. A wrong guess means someone cannot find their module.
5. **Two layouts to look after.** A node's place says nothing about its rack place. The slide helps, but not in a 60-module patch where most panels are off screen.
6. **Weaker for pure video work.** Two hundred video nodes with little sound still carry a rail, and every picture-only LFO sits in the rack.
7. **Nodes are larger than Blender's**, because they keep knobs and faceplate. A collapsed form is needed early.

**Open for Kosta:** may the Graph edit rack-to-rack cables (proposed: yes, they become tags), or only the Rack?

## What it reuses

Rack, panels, jacks, cable display modes and cutoff-style modulation rings; the drawer with Routing, Explain and Inspect; the click-a-jack, pick-a-source flow; Explain's list of what a macro moves; pins, scenes and macros in Perform; undo log; Add search; graphite and paper themes. New: Graph canvas, rail strip, video node card, tag, Picture tab.

## What the data model needs

- One patch, one id space, one undo log. Video nodes are modules with a video domain; picture links are cables with type, range, curve, smoothing and on/off.
- A new port type, Picture, and a `Step` output on the Sequencer. "Kick · hit" is read from the Kick's gate input, "loudness" from its output.
- A side table for view layout: rack place, graph place, folded. It is saved, and moving a node is undoable, but it never changes the sound.
- A derived `side` per module (shared, sound, video) from its ports, with an override in the module's info.
- Timed values from the audio side (level, hits with sample position, notes, an audio ring), as in V2 plan R1 to R5. Nothing on the picture side can hold up the audio.
- Old patches load unchanged: no video nodes, so no Graph.
