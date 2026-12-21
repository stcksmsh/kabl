# Side by side with a bridge

**The idea.** The rack is on the left, the video graph is on the right, and one strip between them, the bridge, holds everything they share.
Nothing gets from sound to picture any other way, so "what drives this?" always has one place to look, and you can see it moving there.

| File | Shows |
|---|---|
| `1-audio.png` | Rack open, video folded. The bridge stays and carries the live picture as a thumbnail |
| `2-video.png` | Video open, rack folded. One link is opened for editing on the bridge |
| `3-link.png` | ADSR Out being dragged across the bridge onto Field Brightness |
| `4-perform.png` | Perform at 1280x800: the bridge opened to the full screen |
| `5-both.png` (extra) | Both sides at rest, 1440x900. This is the home view |
| `6-twenty.png` (extra) | Stress test, not the shared patch: twenty signals at 1280x800, following one of them |

The shared patch gained a Clock, a Kick and a Mixer (T2 needs a kick) and four cues. Nothing here is built.

## Screen layout

| | Rack | Bridge | Video |
|---|---|---|---|
| Both, 1440x900 | 516 | 236 | 688: graph 498 high, picture 576x324 below it |
| Both, 1280x800 | 506 | 214 | 560: graph 470 high, picture 448x252 below it |
| Rack only | 1176 | 236 | 28 px tab "Video" |
| Video only | 28 px tab "Rack" | 236 | 1176, picture docked bottom right |

- **The bridge is the divider.** Drag its header sideways to resize. It snaps to three stops: rack, both, video. The arrows in its header push it one stop.
- **A folded side turns into words.** With no wire to look at, a row says `→ Ring Spawn` or `← Sequencer`. Click the words to open that side at that spot.
- **The rack folds its rows** when it gets narrow: a long row continues on the next rail, in the same order. This keeps the whole example patch on
  screen beside the video. It changes today's rule that module positions never move between views, so it needs the owner's yes. The fallback is panning.
- **The picture is always on screen** in Patch: full size on the video side, thumbnail on the bridge when that side is folded.

## What is shared, and how it looks on each side

| On the bridge | From the rack | To the video |
|---|---|---|
| **Macros** (play both sides) | Cable runs *from* the bridge *to* a knob | Wire to a slider |
| **Cues** (play both sides) | Switch sequencer banks, as today | A hit when the cue lands |
| **Hits**: step, gate, drum, beat, bar | Purple jack, or the module's bridge handle | Diamond |
| **Levels**: envelope, LFO, velocity | Teal jack | Circle |
| **Notes** | Blue jack | Triangle |
| **Sound** | Orange jack | Double ring |

- Each row is an adapter plate: a **round jack on the left edge**, a **video socket on the right edge**, two seconds of the signal in between.
  All rows share one time axis, so you can see that the envelope rose on step 5.
- Macros and cues are always there. A sound signal appears when you drag it in, and stays until you remove it, so rows never move by themselves.
- Things without a jack, such as the running step, leave from the **bridge handle**, the small purple tab in a module's header.
- Module kinds that exist on both sides (LFO, noise, random) are separate copies. To use *the same* LFO in both, put its signal on the bridge.
- Sound and picture never share a node. They share signals. That is the whole model.

## Sockets and cables

| Type | Shape | Colour | Video wire |
|---|---|---|---|
| Level | circle | teal | solid thin |
| Hit | diamond | purple | dotted, a diamond travels along it on each hit |
| Note | triangle | blue | dashed |
| Sound | double ring | orange | double line |
| Picture (video only) | square | pink | wide band |

- Rack cables hang, video wires are flat curves. You can tell which side you are on from the line alone.
- A cable sags while you hold it. Once it lands on the bridge it runs **along the rails and up a gutter**, so it never lies over the knobs in between.
- Colours are today's rack colours; pink is the only new one. A sixth type would need a very good reason.
- **Mismatches convert, visibly.** Hit onto a level makes a short pulse (its length is on the link). Level onto a hit fires when it rises past a mark.
  Sound onto a level uses loudness. Anything else dims and refuses.
- A driven slider shows its range as a band and the present value as a tick, like modulation rings on rack knobs.

## Twenty signals, and following a link

- Up to ten rows are tall, with a wide strip. Above ten they become one line of 22 px, grouped as Hits, Levels, Notes, Sound. Four macros, cues, twenty
  signals and one opened row fit in 728 px, which is 1280x800. More than that scrolls inside the groups; macros and cues stay put.
- Rows nobody uses go grey but keep moving. The number on a row is how many places it goes in the video.
- **Follow:** click a jack, a bridge row or a slider. The whole path lights from rack to picture and the rest dims. It works from either end.
- If an end is out of view, a tag with its name sits on the bridge edge; click it and that side scrolls there. `Shift+F` frames both ends.
- Clicking a row also opens its links in place: amount, which steps, pulse length, mute, remove. No separate routing window for video links.

## The seven tasks

**T1 First minute.** Open "Slow Bloom" from Sounds: it opens on Both, playing, with the picture moving (`5-both`). Look at the strip in the middle: rows
move in time with the picture. Click the ring in the picture: node, wire, bridge row and Sequencer light up. One click, one answer.

**T2 Kick instead of the sequencer.** Drag the Kick's Gate jack across the bridge onto Ring *Spawn*. The tip says `Kick hit > Ring Spawn, replaces
Sequencer step`. Release. One drag, one undo step. The bridge gains the row "Kick hit"; "Sequencer step" goes grey and stays. Inputs can be dragged
too: the bridge takes what arrives there.

**T3 Empty graph to first picture.** The empty graph holds only Video Out and one line, "Add something to see". 1: `Add node`, pick Ring; the first node wires
itself to Video Out and is visible at once. 2: add Noise field; dropped on the wire, it brings a Composite with it. 3: drag any bridge row onto a slider.
It moves.

**T4 One macro, both sides.** Turn Bloom on the bridge. A cable leaves it to the left (Filter Cutoff) and a wire to the right (Field Scale), and both range
bands move. To add a target, drag from its left jack to a knob or from its right socket to a slider.

**T5 Black picture, or a ring that does not move.** The bridge splits the question in two. *Row is still:* the problem is in the sound, and the row says why
("no hits for 8 s, Sequencer is stopped"). *Row moves:* the problem is in the video. Every node shows its own small picture, so look right to left for the last
one that is not black. When the picture stays black, "Why black?" appears in the picture panel and jumps to that node.

**T6 Live, 1280x800, second display.** Press Perform (`4-perform`). It is the bridge at full width: sound ends left, shared controls in the middle, video ends
right. `Display 2` sends the picture there; a monitor stays on the laptop. Large targets: cues, Bloom, Black out, Freeze, and one row per link with On and amount.

**T7 Audio only.** A patch without video has no bridge, no layout buttons and no new sockets: it is today's rack, pixel for pixel. The one entrance is
`Add video` in the Add menu; a setting hides that too. Removing the last video node offers to put the bridge away.

## Keyboard and mouse

- `1` rack, `2` both, `3` video. Hold `` ` `` to peek at the folded side. (Letters already play notes; these keys are free today.)
- Drag jack to socket: link. Drag jack to bridge: share for later. Click then click does the same without dragging.
- Drag with one side folded: hold over the folded tab and it opens.
- `A` adds a module or a node, by the side the pointer is on. `Del` removes, `Esc` cancels. One undo list for both sides.
- Wheel, pan and zoom act on the side under the pointer. The `All / Focus / Hidden` switch covers rack cables and video wires together.

## What is weak

1. **Space.** With both open, neither side is comfortable for long work. At 1280x800 the rack shows about nine modules and the graph three columns.
   Both is for linking and watching; building happens with one side folded. A user who refuses to fold will feel cramped.
2. **One more thing to learn.** Rack, graph *and* bridge. For a patch with one link the strip costs 236 px to say one line.
3. **The bridge can become a junk drawer.** Unused rows stay by design. Past about 25 it scrolls, and scrolling breaks the "one glance" promise.
4. **Two lines per link.** Every link is a cable plus a wire. That is clear, but it is more ink than a direct assignment.
5. **Left to right only.** Video driving sound has no natural place yet. It would need rows that point the other way; I left it out.
6. **Row folding moves modules** between layouts, which costs some muscle memory.
7. **Small windows and plugin hosts.** At 1180x680 Both would be too tight; only the folded layouts would work.
8. Not drawn: the edge tags, "Why black?", the empty graph, the light theme.

## Reused from today's kabl

Module faces, jacks, port colours, sagging cables, the `All / Focus / Hidden` switch, macros and cues, route cards (now inside a bridge row), range bands,
the step strip and scene cards of Perform, the Add menu, one undo log, theme tokens and Plex type. New: the bridge, the node graph, the picture panel, rail routing.

## What the data model needs

- `shared` list in the patch: id, source (module + port, or module + named signal such as `step`), type, name, order.
- `video graph`: nodes and picture wires, separate from the module graph, with its own compile step.
- `link`: shared id → node + parameter, with amount, conversion (pulse length, threshold), step filter, mute. Many links per shared item.
- Macros and cues are ordinary shared items whose source is the existing `macro` and `cues` modules. No second copy of their state.
- Named signals per module kind (step, stage, hit, level) with timestamps, from the planned telemetry bus. Cue landings must be reported as events.
- View state, not patch data: bridge stop and width, folds, zoom of each side. A patch with no `video graph` saves exactly as today.

## Borrowed ideas

- Blender: sockets left, picture out right, values on the socket rows; shape as well as colour ([node parts](https://docs.blender.org/manual/en/3.5/interface/controls/nodes/parts.html)).
- Bitwig: drag a source to a target and see the range on the control ([guide](https://polarity.me/posts/bitwig-guides/2022-04-12-the-modulation-system-bitwig-modulator-guide/)).
- TouchDesigner, as a warning: users ask how to find everything a channel drives ([thread](https://forum.derivative.ca/t/finding-all-references-to-channel-or-creating-chop-exports-with-python/922536)). The bridge answers that.
