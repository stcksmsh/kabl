# Learning concept D: two planes and pillars

**The idea.** Every step is one hand movement, one thing to hear and one thing to see, on the real instrument. Three rules carry the whole concept: *steel means one thing you can hold from both sides; an eyelet means a wire goes through; `V` turns the piece over.* The learner meets each rule by doing it, and the first two minutes need no wiring.

**Can it be learned?** The three rules, yes, in about five minutes. The shared positions, not as drawn: what stands behind what means nothing unless it is steel, and people will read meaning into it. Section 5 has the fixes. This is judgement from reading and drawing; nobody has been tested.

**What exists today:** the lesson engine, lessons 00 to 08, the Start card, the anchor ring, Explain, "Why no sound?". **Everything about the picture plane, pillars and eyelets, and everything below that is not marked "today", is a proposal.** Values in the mockups are samples. 64 ms is the estimated fixed delay of `../../../PILLARS.md` section 5, not a measurement.

| Mockup | Shows |
|---|---|
| `L1-first-run` | The first card on a piece that has a picture |
| `L2-lesson-through-wire` | A wire in the hand; the ring marks its socket on the other plane |
| `L3-lesson-pillar` | The Shape lesson: guess, listen, look |
| `L4-explain` | Explain on a wire from picture to sound |
| `L5-why-black` | The diagnosis: the picture is black because the sound is stopped |

## 1. The first five minutes

Both paths open in **Sound**, flat, with the picture running inside Output. Not in the tilted view, as `concept.md` T1 says: a newcomer should not land on the one view where no knob turns. The card docks where it covers neither Output nor the ring. Esc or Skip ends it for good, as today.

**A. Knows the rack, never saw the picture plane.** The card appears once, the first time they open any piece with a picture (`L1`, on "Slow Bloom").

| Time | On screen | The hand | Hears | Sees |
|---|---|---|---|---|
| 0:00 | Ring on Shape's line, brackets on Output's picture | Drags the line, lets go | The tone changes | The star in Output bends with it |
| 1:00 | Ring on `V` | Presses `V` | No change: turning is only looking | Steel stays still, everything else changes |
| 2:00 | Ring on the tag `ADSR Out` under Field | Clicks the tag, lands at the ADSR, turns Release | Longer notes | Field fades more slowly |
| 3:30 | Ring on Bloom | Turns Bloom | A brighter filter | The pattern changes size |
| 4:30 | "Over to you" | Saves a version, or opens Learn | | |

**B. New to both.** This is lesson 00 in V2. It needs a smaller piece than Slow Bloom, called "First line" here: Macros, Sequencer, Shape, Filter, Output; Field and Composite behind.

| Time | Step | The hand | Hears | Sees |
|---|---|---|---|---|
| 0:00 | **Hear it, see it** (today's Sound check strip) | Picks an output, if needed | A line of notes | A star that jumps on each note |
| 0:45 | **Drag the line** | As above | The tone changes | The star bends |
| 1:30 | **One knob for both**: Bloom | Turns it | A brighter filter | The pattern changes size |
| 2:30 | **Turn it over**: `V`, then `V` again | Presses it twice | No change | What makes the picture |
| 3:30 | **Find more** (as today) | Opens Sounds | Previews | A small still per piece |

No wires in path B. A cable is a rack idea, and lessons 03 and 04 teach it. If the `Picture` group is hidden, lesson 00 stays exactly as it is today.

**Safety.** No factory or lesson picture may flash more than three times a second. With reduced motion on, the turn is a cross-fade.

## 2. A lesson path for sound and picture

Six lessons, 09 to 14, in a second group of the Learn tab, "Sound and picture". That group is hidden with the `Picture` group. All are `where = "standalone"`, because PILLARS.md keeps visuals out of the plugin. All run on the docked card, not in the drawer: the drawer would cover Output, the thing they must look at. All keep today's rules: optional, never lock, never edit the patch.

Lesson patches hold 3 to 8 modules, and **nothing a step points at stands behind a panel.** In Slow Bloom, Field and Ring both do: from Sound, two of its three through-wires lead to something you cannot see.

| Lesson and goal | Steps | Proof (**bold** = new) | Kept patch |
|---|---|---|---|
| **09 Two planes.** Turn the piece over and know what stays | 1 Press `V`: what stayed? 2 Turn Fade from this side: both fade. 3 Hold `V`: see how the planes stand. 4 Click a tag: land at the other end | 1, 4 **`plane_front`** 2 `param_moved` 3 **`plane_lifted`** | A small moving piece with a pillar |
| **10 A light on each note.** Take a sound signal into the picture | 1 Turn Release up: longer notes, the picture does not care. 2 Take a wire through (`L2`). 3 Turn Release again: now the light follows. 4 Click the tag to come back | 1, 3 `kind_moved` 2 `modulates` 4 **`plane_front`** | A voice that lights a field |
| **11 A first picture.** Build one from an empty plane, no sound needed | 1 `2`, then `A`, "field": it wires itself to Output. 2 Turn Drift. 3 Add Ring and Composite: two pictures, one result. 4 Put Feedback in front of Output: trails | 1, 3 `path`, **`picture_lit`** 2 `kind_moved` 4 `path` | A silent moving picture |
| **12 One line.** Know what a pillar shares | 1 Drag the line. 2 Tune: only the sound. 3 `V`. 4 Corners: guess, then turn (`L3`). 5 Hue: only the picture | 1 **`touched`** 2, 4, 5 `param_moved` 3 **`plane_front`** | Shape with your own corners |
| **13 The picture plays back.** Let the picture change the sound, and hear that it is late | 1 Field Light to Filter Cut CV. 2 Turn Brightness: the filter opens a moment later. 3 Open Explain on the wire. 4 Press Freeze: the sound goes on with the last value | 1 `connected` 2 `kind_moved` 3 **`explain_open` on a wire** 4 `param_moved` | A piece that listens to its picture |
| **14 Play it live.** One hand on both, picture on its own display | 1 Open Perform, turn Bloom. 2 Send the picture to Display 2, or full screen. 3 Switch a through-wire off and on. 4 Pull Fade down: sound and picture end together | 1 `perform_open` 2 **`picture_out`** 3 **`wire_switched`** 4 `param_moved` | A piece ready to play live |

09 comes first. After it, 10 suits someone from the rack and 11 someone from pictures; neither needs the other. 13 needs 10. The strongest lesson is 12, because of the *guess*: the prompts ask ("does the tone change?") and the card fills in the answer after the turn. "Sound only, picture only, both" is the pillar explained without the word pillar.

**What works as it is.** `connected`, `modulates`, `path`, `kind_moved` and `param_moved` need no change if picture modules live in the same patch with the same id space, as concept D plans. So **"the wire crosses" needs no new condition** when the lesson names both ends; crossing follows from the kinds.

**What the lesson format lacks today:**

| Need | Why |
|---|---|
| `listen`, `look` (text) | Today both would be buried in `text`. Two fixed rows teach where to put the attention |
| `watch` (a second anchor) | "Do here, look there" is the basic shape of every step. Corner brackets, not a ring, so it never says "click me" |
| Anchors on the other plane | `UiState::hits` holds what is drawn this frame. It must also hold the plane behind. The ring is then dashed, with the tag "On the picture plane. Turn over with V". If a panel covers the target, that patch of panel turns see-through |
| `wire = { from, to }` | One field for "make this wire". The runner rings the jack, then `V`, then the socket as the hand moves on, and falls back if the wire is dropped. It would serve lesson 04 too |
| `start.view` | Which plane is in front when the lesson opens |
| `reveal` (text after `done`) | The answer to a guess |
| Conditions | `plane_front`, `plane_lifted`, `touched` (dragging the line is a gesture and leaves no edit), `picture_lit` (Output not black for half a second), `picture_out`, `wire_switched`, `explain_open` on a wire |
| Card placement | Dodge the ring and the brackets, instead of always bottom right |
| Guard test | Resolve each anchor on its own plane, and fail if a lesson target stands behind a panel |

A lesson never turns the space by itself. The learner presses `V`; only a Show button may turn it, and Back returns.

## 3. Understanding without lessons

**Explain for a pillar** (a `?` on the cap): "One line. The sound reads it round and round; the picture draws it." Then three lists that match lesson 12: *Changes both* (Tension, Damping, Force, Corners), *Only the sound* (Tune, Level), *Only the picture* (Size, Width, Hue). Then what feeds it and where it goes, on both planes.

**Explain for a through-wire** (`L4`; click the wire, its eyelet or its tag): one sentence of effect, "The brighter the picture in Feedback, the sharper the filter rings"; the value now, the base and the range; the way it goes, as chips with a steel `through` at the crossing; Show and Switch off. Today Explain knows controls and modules, so a wire is a new subject.

**Following a signal.** Click a wire: its two ends stay lit, the rest dims, and the end on the other plane shows *in front of* what covers it, in a dashed frame. You see both ends without turning anything. This does better what the tilted view was for.

**The delay tag.** Write `64 ms late`, not `+64 ms`: a plus sign does not say of what. On hover: "Measured from the finished picture, so it arrives 64 ms late, the same every time. Good for slow changes; for a beat, use a wire that starts in the sound." Explain draws it as frames. A plain number has a shorter delay (about 21 ms, estimated), and the same words. The mockups still show the concept's `+64 ms` on the tag.

**"Why is it black?"** (`L5`) is a twin of "Why no sound?", with its three headings: *From the patch*, *Measured*, *Could be (check next)*. It walks back from Output and stops at the first black picture. It checks in this order: the picture engine has stopped (offer Restart, and say the sound goes on); nothing plugged into Output; Black out, Fade, Dim; the first black node; why that node is black (a value at 0, no hit yet, a silent sound signal). Then it lists what it checked and cleared. Black often starts on the *other* plane, so it must cross over: in `L5` the Sequencer is stopped, and nothing on the picture plane says so.
- It opens from Output's black picture, after two seconds of black, and from `Picture black` in the status bar.
- Its words appear in the editor only. **Never on Display 2**: black can be part of the show.

**Empty states**
- Picture plane, empty: "No picture yet. Press A and type field."
- Output with nothing plugged in: the words "Nothing plugged in", not black. Black must mean a picture that is dark.
- Sound plane, empty: "This piece is silent. Press A to add a sound." If Collide is there, its `Hit` and `Note` stand ready.
- Ring with nothing in `Spawn`: draws one steady ring. The concept does not say; if it stayed black, the second thing a beginner adds would look broken.

## 4. The tilted view: a teaching tool, not a workspace

The owner is right. By task:

| Task | Tilted | Flat |
|---|---|---|
| Understand that two planes share one space | **Best**: one look | Needs a turn and a memory |
| Read or turn a knob | No: `concept.md` itself forbids it | Yes |
| Hit a socket | Poor: picture rows sit 27 px apart flat and 10 px apart tilted (scale 0.37) | Yes |
| Make a crossing wire | One drag, at 10 px targets | One drag and a tap on `V`, at full size, with the picture trying it |
| Follow a signal | Good up to about 15 modules | Better with the lit far end (`L4`) |
| Place and tidy | No: moves are skewed | Yes |

It is best at exactly one task, and that task happens a few times in a lifetime. A third button beside Sound and Picture promises a third place to work.

**What I would do:**
1. Take `Both` out of the switch. Keep **Sound | Picture**.
2. Make the tilt *the way it turns*. Tap `V`: the space tips through the tilt and lands on the other plane, in about 0.4 s. Hold `V`: it stays tilted while you hold, names readable, nothing editable; click a thing to land on it. Every turn then teaches the model again, for free.
3. Give `B` to the flat split of `9-large-screen`, both planes editable. That is the real "both at once" workspace. A plane needs about 400 px for one rack row, so even 1440x900 may fit one row of each; not drawn or tried.
4. Use the tilt as a still in lesson 09 and in the manual.

The cost: holding `V` no longer shows the other plane flat. A tap there and a tap back does that.

## 5. Where concept D is hard to learn, and what to change in it

1. **"Behind" looks like it means something.** Field stands behind the ADSR, and the ADSR drives Field, by chance. Move either and it stops being so. Only steel is the same place. *Change:* do not show the whole other plane dimmed by default. Show only what is connected to the thing under the pointer or selected, plus the pillars. Then whatever shines through always has a reason. `Behind` turned up gives today's drawing back.
2. **The cause is on the side you are not looking at.** A dark Field gives no hint that the Sequencer stopped. *Change:* every driven control names its driver on its own face, with its live level (`ADSR Out`, and a small meter), not only at an eyelet that can be a rack away.
3. **Three kinds of crossing, and the test for a pillar does not hold.** Macros fail it and are kept anyway; the learner sees steel that breaks the rule. *Change the rule, not the module:* "Steel is one thing you can hold from both sides." Macros, Output and Shape all pass, an ADSR does not, and it fits in one sentence.
4. **Shape has two inputs called Push**, one on each side, with different delays. *Change:* one Push. The wire decides whether it is late.
5. **Names that collide.** `Sounds` and `Sound` stand about 100 px apart in the top bar and mean different things. *Change:* call `Sounds` something else, for example `Library`; it will hold pieces with pictures anyway.
6. **Amber does four jobs**: the sound plane, sound cables, every knob's value, and selection or lesson ring. On the picture plane an amber ring could mean any of them. *Change:* keep amber for values and selection, and mark the plane with its word and icon. Not tried in the mockups.
7. **Two grammars.** A knob on one side is a bar with a socket on the other. That is the owner's wish ("synth like", "blender like") and I would keep it, but it costs a beginner a second set of habits. Lesson 11 exists for that.

If only one thing changes, make it number 1. Without it the lessons must explain away what the screen suggests.

## Not checked
- No one has tried any of this. The five-minute timings are guesses.
- Shape has never been heard. Every Listen prompt for it must be written again with the real sound; if Shape is dull, card 1 loses its moment and Bloom must take its place.
- Not drawn: the light theme, the window at 1180x680, Explain on a pillar, the see-through panel, the held tilt.
