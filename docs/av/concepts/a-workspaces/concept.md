# Concept A: two workspaces

**The idea.** Sound is built in Rack, picture is built in Video; each fills the screen, shows only its own modules, and one key (`V`) swaps them.
What crosses is a short named list of signals (*sends*, like a mixer send: a copy goes to the picture, the sound does not change), plus the controls that belong to the whole piece: clock, macros, cues.

Mockups: `1-audio.png`, `2-video.png`, `3-link.png` (link from Video, the main route), `3b-link-from-rack.png` (extra: carry a cable across), `4-perform.png`.

## Screen layout
| Region | Rack | Video |
|---|---|---|
| Top bar | today's bar. The one new control is the word `Video` in the existing switch: Rack, Video, Perform, Sounds | same bar; "Add module" becomes "Add node" |
| Centre | the rack, unchanged | node graph, data flows left to right, every picture node shows a live thumbnail |
| Right | today's drawer (Routing, Explain, Inspect) | live picture on top, same drawer below (Node, Explain, Inspect) |
| Strip above the status bar | play, tempo, macros, cues | **the same strip, same place, same size** |

The strip is the anchor. When you press `V` the room changes and the floor stays, so it reads as one piece and not two programs.
Perform is the strip made big, plus the picture. The strip collapses to the status bar.
`B` puts the picture behind the graph at full size, for patching while watching.

## What is shared
| Thing | In Rack | In Video |
|---|---|---|
| **Send**: one output of one module (ADSR Level, Sequencer Step) | small count chip with a pink square in the module header; pink corner on the jack if the signal has one; a `TO VIDEO` list in Routing | a small source node with a strip of rack rail down its left edge, the module's name in the module's own colour, a live trace, and a jump arrow; the same list, called `FROM THE RACK` |
| **Piece controls**: macros, cues, beat, incoming notes | strip and Perform | strip and Perform, and as source nodes *without* the rail (they do not live in the rack) |
| Everything else | Rack only | Video only |

Pink square always means "picture". It is the only new mark in the rack and it never moves or blinks.

**How a signal becomes shared.** Sharing is never a separate step. Three ways, one result:
1. *From Video (main).* Drag from a parameter's socket into empty space, or click its source chip. "What moves Brightness?" lists piece controls first, then every
   module in the rack that has a usable signal, each with a live trace. Hovering a row previews it in the real picture. Enter links. The send and its node are made for you.
2. *From Rack, carrying.* Drag a cable from a jack onto the word `Video` and pause. The workspace opens with the cable still in your hand; sockets that fit light up; drop it. Esc returns you and the cable.
3. *From Rack, for later.* Right-click a jack or module, "Send to Video". It waits in the list as "not used yet".

**Naming.** Automatic: module name plus signal, "ADSR Level". It follows the module if you rename the module. Double-click to give your own name ("Breath"); the origin stays
underneath in small type. Names are unique in the piece; a second ADSR gives "ADSR 2 Level". Links use ids, so renaming never breaks one.
A send disappears with its last use, unless you made it by hand or renamed it.

**Jumping.** `V` follows the selection. Select the ADSR Level node, press `V`: the rack opens centred on that ADSR, selected, its jack ringed. Press `V` again: back on the
node, same zoom. Select a module with a pink chip and press `V`: its source nodes are selected and what they drive is lit. With nothing shared selected, `V` returns to
where you last were. The jump arrow does the same by mouse. **Hold** `V` to peek; release to return.

**Macros.** One macro, one knob, in the strip. Its target list is one list: `SVF Cutoff`, pink `Field Scale`. Link it on either side with the same gesture as any other target.
**Cues.** A cue already stores patterns and macro values, so it already changes both sides through its macros. In Video there is also a Cue node: an event when a cue lands, and
a "Switch by cue" node that picks which picture input is used. No second cue list.

**Deleting.** Removing a module that feeds the picture says so ("ADSR moves 1 thing in Video", with Undo). Its source node stays, dashed, holding its last value, and can be pointed at another signal.
**Undo** is one history. Undoing something on the other side names it in a toast and marks that tab; it does not throw you across.

## Socket and cable language
Rule: **shape says what fits, colour says what it carries**. Signals keep their rack colour in Video.
| Kind | Socket | Cable | Examples |
|---|---|---|---|
| Value | circle, teal (pitch: circle, blue) | thin solid | envelope level, macro, beat phase |
| Event | diamond, violet | dots that travel | step, gate, note, cue landed |
| Sound | upright pill, amber | thick solid | VCA Out, for scope and spectrum nodes |
| Picture | square, pink | double line | between video nodes only |

Hollow means free, filled means connected. Same shapes connect directly. Different shapes connect through a small converter that stays visible on the cable and can be clicked:
event to value "pulse" (with a decay), value to event "rises past", sound to value "loudness", sound to event "hits". Picture never converts to a value in the first version.
The rack keeps its round jacks. The shapes appear there only in the `TO VIDEO` list.
A linked parameter keeps its base value: white tick = base, teal span = how far the signal may push it, bright tick = now. That is the knob ring, laid flat.

## The seven tasks
**T1 First minute.** (1) Sounds: open the piece, press play. `Video` in the switch has its pink square. (2) Press `V`. The picture is moving and the left column answers
the question: ADSR Level, Bloom and Sequencer Step, each with a live trace and a cable to what it moves. (3) Click Noise Field: "Moved by sound" lists Brightness by ADSR Level, Scale by Bloom.
(4) Select ADSR Level, press `V`: you are on the real ADSR. Turn Attack, hold `V` to see it.

**T2 Ring from the kick** (the rack needs a Kick; kabl has one). (1) Click `Spawn` on the Ring node. (2) "What moves Spawn?" opens. Hover `Kick Hit`; the ring already follows it.
(3) Enter. The sequencer source leaves, "Kick Hit" takes its place, the Kick gets a pink chip in the rack. If the kick is only audio, the row reads "as hits" and a converter
with a threshold appears on the cable.

**T3 From an empty graph.** (1) `V`. Empty state: "No picture yet", with *Add a node* and *Start from a look*. Video Out is already there. (2) `A`, type "noise", Enter.
The first picture node wires itself to Video Out, so there is a picture now. (3) `A`, "ring", drop it on the cable: a Composite is inserted to hold both.
(4) Drag from Brightness into empty space, pick a signal: it moves.

**T4 One macro, both sides.** (1) `+ Macro` in the strip, name it Bloom. (2) In Rack, drag from the macro to Cutoff. (3) `V`, drag from the same macro in the same place to Scale.
(4) Turn it. In Video you see the picture and hear the filter; in Rack you hear it and see the Cutoff ring move. The strip names both targets.

**T5 Black picture, dead ring.** Read the thumbnails from Video Out leftwards; the first dark one is the cause. Or press "Why is it black?", which appears under a black
picture and opens Inspect with the chain in words: "Noise Field is dark. Brightness is 0. It is moved by ADSR Level, which has been still since you pressed stop", with *Play* and
*Show in Rack*. For the ring: select it, and Spawn reads "no event for 12 s". Follow its cable to the source: a flat trace means the rack is quiet (press `V`), a live trace means the fault is on this side.

**T6 Live, 1280x800.** (1) Perform. (2) In Picture choose "Display 2, full screen". The output window has no chrome and stays up whatever you do on the laptop. (3) Play: Bloom, cues 1 to 4, pinned
controls from either side, Freeze, Blackout. If the visual side stops, the sound goes on and the Picture card says so. You can go to Rack or Video mid-set; the audience sees only the output.

**T7 Audio only.** Open, patch, save. No chips, no list, no badges, and the visual side is not started. The strip is there, but it holds only play, macros and cues,
and it collapses. One word remains in the switch;
right-click it, "Hide Video", and it is gone on this machine for good. A piece that has visuals then just plays, with one quiet line in the status bar.

## Keyboard and mouse
`V` switch, hold to peek (free today: it is not one of the note keys). `A` add (as in the rack; `Shift+A` while the computer keyboard plays notes). `M` mute node. `B` picture behind. `F` frame selection (off while the keyboard plays notes, like `A`), `Del` remove, `Ctrl+Z` undo, `Esc` cancel.
`1` to `4` cues in Perform. Drag socket to socket: link. Drag a linked socket away: unlink. Drop a node on a cable: insert. Double-click a value: type it.
Middle-drag or empty drag: pan. Ctrl+wheel: zoom. As in the rack: Shift-drag is fine, double-click a name renames.

## What is weak, honestly
1. **You cannot see cause and effect in one view.** You turn Attack in Rack and the picture is elsewhere. Peek, `B`, the live traces and a second display soften it; they do not remove it. With one laptop screen and no
   second display, tuning a tight link means pressing `V` a lot. This is the price of the concept.
2. **Long causes are cut in half.** "Sequencer, gate, ADSR, brightness" is a rack half and a video half. Video shows only the last sound step. Inspect states the whole chain in words, not as a drawing.
3. **A signal has two homes**: a jack and a source node. The name, colour, rail and jump carry the identity. If users read the source node as a second ADSR, the concept has failed; test this first.
4. **Sound to picture only.** A picture moving a filter has no natural place here; it would need the mirror image of a send in the rack.
5. **Hidden breakage.** An edit in Rack can stop the picture where you do not see it. The delete warning covers removal, not "you turned Sustain to 0".
6. **Polyphony.** One ADSR is several voices. Proposal: the loudest voice drives a value, every voice fires events, and the source node can change that. Untested.
7. The strip takes 64 px from the rack at 1440x900. At 1280x800 the rack may need it collapsed.
8. It departs from the older "two projections of one patch" plan: rack modules never appear in the graph. Simpler to learn, less powerful for tracing.

## Existing kabl UI it reuses
Top bar and its switch; rack, faces, cables; the drawer kit and its Explain and Inspect tabs; route cards, range bar and base/amount/now language; module search on `A`; empty-state and toast kit; "Why no sound?" as the
model for "Why is it black?"; Perform cards, macros, cues, Pin to Perform; type and colour tokens. New: node canvas, picture panel, output window, signal picker, strip, one colour (`#F07BA6`).

## What the data model needs
- `video` graph in the same patch file and op log: nodes, picture links, positions. Rack compile ignores it, so a patch without it is unchanged.
- `sends`: id, source (module id + signal name), optional custom name, keep flag, voice rule. This table is the only place the two sides meet.
- `links` into video parameters: source (send id, or macro / cue / beat / note), target (node, parameter), amount, curve, optional converter with its settings. Not cables.
- Macro targets that may name a video parameter.
- Modules declare readable signals (name, kind: value, event, sound). Jacks are listed by default; extras such as Step or Kick Hit are declared.
- View state, not undoable: per-workspace pan, zoom, selection; output display; "Hide Video" is an app setting, not patch data.
- Engine: fixed-size one-way telemetry for the sends in use only, as in the V2 plan. No send, no cost beyond a check.
