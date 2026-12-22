# kabl V2: build plan

Written 2026-12-22 from reading the documents and the code. Nothing was built or run for it. **FACT** was read in the code. **PROPOSAL** is not approved by the owner. Slice names are suggestions.

**Updated 2026-12-22 after the owner's rounds 2 and 3.** The decisions table below carries his answers. Two consequences for the slices:
- **S4** ships two pieces built in code: the ready Shape piece with its picture side on, and a sound-only copy with the same modules and the side off. The switch and `V` follow that stored yes or no, not the presence of a pillar; the second piece is how he judges the rule "Shape alone does not bring the switch". S4's second test reads: a piece whose picture side is off, and the plugin, show no switch, also with Shape in it.
- **`Add picture`** (the button in the top bar of a sound-only piece) arrives with S7, together with Field. Picking a picture module from the Add list counts as pressing it (PROPOSAL, asked).

**Merged first:** the master sync (#425), then #422, #419, #423, #424.

## Short answer
- **Four slices to something the owner can play:** S1 to S4. They need no picture process, no format change and no new column rule.
- **Why so few.** FACT: `Module::view` already copies a 128 point curve out of a voice, and `crates/engine/src/facetap.rs` already carries it to the module faces. The Shape proof has a ring of exactly 128 points. The editor can draw the real line today, on both planes.
- **The catch.** FACT: that path reports every 25 ms, and the editor repaints live displays every 33 ms. Together that may feel loose, and he noticed 100 ms in the blind clip. S2 must make it faster and measure it.
- **The picture process joins beside this path** (S5) and takes over the large picture in S6.

## 1. First playable build (S1 to S4)

| In it, real | Left out or simplified |
|---|---|
| Shape as a module in the real rack, one state, owned by the audio thread | Not in the Add list yet. It comes in a ready piece: MIDI In, Shape, ADSR, VCA, Reverb, Out |
| Its true line on the Sound plane and on the Picture plane | A chord sounds in full, but only the loudest voice's line is drawn |
| Bend the line with the mouse on either plane and hear it | The bend springs back and is not saved |
| Play a note from the keys or MIDI and see the line jump | No picture window, no Output picture, no other picture nodes, no crossing wires |
| `V` and Sound / Picture turn the piece over; Shape stays in its column | The turn is a short cross-fade. The tilt comes in S12 |
| Undo, save and sound as today | Shape's height on Picture is chosen for it. No name bar, no make room |

Nothing on the screen is a mock-up. It is incomplete, not faked.

## 2. Before code

### Owner decisions
"Default" is what builders assume until he answers. All defaults are PROPOSALS.

| Decision | Default | Needed by |
|---|---|---|
| Letting go of a held `V` | DECIDED 12-22: back where you were; a tap turns, a hold only looks. A setting can reverse it | S12 |
| When does the Sound \| Picture switch show? | DECIDED 12-22: only in a piece whose picture side is on. That is one stored yes or no, set by `Add picture` (which puts in one Field wired into Output). A pillar alone, Shape included, does not bring it; he judges that again in the first playable build | S4, S7 |
| May a full row widen both planes (make room)? | DECIDED 12-22: yes, tried first in the columns prototype | S11 |
| May Output move by itself? | DECIDED 12-22: yes, until dragged | S11 |
| Colours | DECIDED 12-22: C2c, see `concepts/d-planes/colours/` | S4 onwards |
| **New:** can Shape keep a bend, so that it is saved? The concept says it springs back, so a sound he likes would be lost | Springs back. Ask after he has played S3 | Stage B |
| In a chord, does the hand push one voice or all? | DECIDED 12-22: all sounding voices | S3 |
| **New:** does the picture have to run on Windows in the first public version? FACT: V1 has a Windows package, and `kabl-visual` ends at once on anything but Unix | Linux first, and say so | S8 |
| **New:** may recording need ffmpeg on the machine? | Yes at first | Stage F |
| First-minute piece | DECIDED 12-22: a small Shape piece; Signature is the second thing people open | Stage D |
| Crossfade: the tail, or two decks? | OPEN until Signature exists (his answer 12-22) | Stage E |
| Plugin answer for a piece with a picture | DECIDED 12-22: the sound half plays, picture wires hold a stored value, the panel says "The picture needs the kabl app" | S7 |
| "Library" and "Patch" as new words | DECIDED 12-22: yes to both | Stage C |

### Prototypes and measurements

| Name | What | Pass | Blocks |
|---|---|---|---|
| **P1 columns-proof** (M) | New `tools/examples/columns_proof.rs` with real shared columns, the name bar and make room, as pure functions with tests. He grows a patch from 2 to 10 pillars by hand, once from a list and once freely. It counts column drags, make-room steps and added width | At most 3 column drags, and he wants to go on | S11 only |
| **P2 turn-proof** (S) | Can the real rack be tipped? FACT: `planes_proof` draws its own dummy panels, so it does not answer this. Try squashing the finished shapes of the real rack | Runs smoothly on his laptop | S12 |
| **P3 path-proof** (M) | Throwaway clip and live tool: one drawn line played as a melody | He hears tunes, not scales | Path |
| **M1 delays** | Key to line in the editor (S2), sound to picture window (S6), picture to sound (S10). He films at 240 fps when asked | See section 6 | Wording of "late" |
| **M2 two pieces at once** | Block time of the heaviest shipped patch, doubled, now (`bench_patches` exists). Again with Signature, plus picture cost | Fits with room to spare | Two decks |
| **M3 shader hang** | Endless shader on his laptop (D19). Any time after S5 | Sound goes on | Nothing; decides the restart rule |

### Short design documents (one or two pages each, reviewed before the slice)
**A1, the patch with two planes** (before S7). Recommended answers:
- Sound position stays `pos`. The picture height is one stored value named like the `face.*` settings, which FACT never rebuild the sound. No new operation in the undo log.
- Picture kinds live in a second table beside `info_for`. A pillar is an ordinary module with an extra entry there. Its state is only ever in the audio thread, and crosses a live edit through `carry_from`.
- One function, `sound_part(patch)`, removes picture nodes and crossing wires. It must run before `runtime_changes`, which FACT asks for a full recompile when the module count differs. The place exists: `Control::expanded` in `crates/ui/src/control.rs`, where Sounds are expanded. `compile_scoped` calls it too, so the plugin, `kabl-render` and previews are covered.
- The file gets a new version number only if it uses a V2 module. FACT: the number is 12 today, on master too. Agree the next one with V1, or both lines will take 13.
- Where Path's 128 points are stored.

**A2, the picture process** (before S8). Recommended answers:
- `kabl-visual` runs the whole picture graph once. The editor sends it a plan (nodes, wires, values) on the stream that already carries the records, as a new record kind followed by text.
- Values come back on a second pipe and are checked for range and bad numbers.
- It has its own window. The editor starts it, restarts it once, and closes it. Small previews inside the editor are copied frames, and come later.
- It must stop waiting without limit for each frame, which FACT it does today (`finish` in `gpu.rs`).

**A3, recording** (before S6 fixes the record kinds). Recommended: record the sound as today plus the record stream, then draw the video afterwards from that file, at any size and frame rate. FACT: `--replay` already exists, but plays in real time. No frame is lost and the screen size does not matter.

## 3. The first twelve slices

**S1 shape-sound.** You can open a piece in which notes play Shape.
- Touches: `crates/modules/src/builtins/shape.rs` (new) and `mod.rs`, `registry.rs` (three lines, beside `sound`, outside the catalogue), engine tests, a piece built in code (not under `patches/`, which would change `golden_renders.txt`).
- Needs #423. Shown by its four tests moved over, one new test that an edit during a held note does not restart the ring, and a sound clip for him.
- Size M. Risk: high notes, and the cost of 8 voices twice during a crossfade.

**S2 shape-line.** You see the true line on Shape's panel move as you play.
- Touches: `displays.rs`, `rack/mod.rs` (panel size), the repaint line in `lib.rs`, `facetap.rs`, one line in `patch_engine.rs` for a faster report when Shape is shown.
- Needs S1. Shown by a test that the reported line equals the ring, a measured key-to-line time, and a clip.
- Size M. Risk: the delay. If the median is above 50 ms, stop and move the line to the picture process first.

**S3 shape-push.** You can drag the line and hear the tone bend with it.
- Touches: `module.rs` (one new method, empty by default), `shape.rs`, one new `Command` in `patch_engine.rs`, the panel's drag in `crates/ui`.
- Needs S2. Shown by a test that one push changes both line and sound, that a push held for 60 s stays bounded, and that nothing allocates. **He plays this build.**
- Size M. Risk: `patch_engine.rs` is shared with V1, so keep the slice short-lived. This method is the later door for all values from the picture.

**S4 two-sides.** You can turn the piece over and hold the same line from the other side.
- Touches: `crates/ui/src/planes/` (new), `lib.rs` (two hooks: the switch, and `planes::show` around `show_rack`), `keys.rs`, `main.rs` (a flag that opens the piece).
- The picture side takes Shape's left edge from the rack's finished layout. So the column is shared from the start, without a change to `layout`.
- Needs S3. Shown by a UI test: tap `V`, Shape's left edge is the same, a drag there bends the sound. A second test: a patch without a pillar, and the plugin, show no switch. **First playable build.**
- Size M. Risk: `lib.rs` has 7,490 lines and V1 edits it too. After this slice, V2 screens stay in `planes/`.

**S5 picture-join.** A separate picture window follows the music, and killing it does not touch the sound.
- The first half of `av-live.md`: ring, pump thread, child process, one restart. Touches `crates/ui/src/app/{av,audio,callback,mod}.rs`, `crates/visual`, both `Cargo.toml` files, `Cargo.lock`. Not the engine.
- Needs #419 and #422. Shown by the kill and freeze runs in release, and two 10 minute runs (picture off, picture on) with late callbacks and xruns.
- Size M. Risk: `audio.rs` and `callback.rs` are shared with V1.

**S6 shape-picture.** The picture window draws every voice's line at full quality, and opens with the piece.
- Touches: `crates/telemetry`, `crates/engine/src/telemetry.rs`, `crates/visual` (the line replaces the two test looks), `app/av.rs`. It also fixes the open minors of the feed.
- Needs S1, S5, A3. Shown by a test that the drawn points equal the ring for each voice, the sound-to-picture time, and his film.
- Size L. Risk: volume. Eight lines in every block would be about 132,000 records a second (calculated). Send each line about every 5 ms.

**S7 picture-nodes.** You can put Field and Output on the Picture plane, move them, undo and save, and the sound does not notice.
- Touches: the second table in `crates/modules`, `registry.rs` (Shape joins the Add list), `format.rs`, `sound_part` in `crates/engine` with its calls in `compile.rs` and `control.rs`, `planes/`.
- Needs S4 and A1. Shown by tests: adding a node causes no compile, the audio is identical sample by sample, save and load give the same patch, and the plugin opens it.
- Size L. If it passes twelve files, moving and heights become their own slice. Risk: many places call `info_for`; a missed one breaks a list.

**S8 field-picture.** What you wire on the Picture plane is what the picture window shows.
- Touches: `crates/visual` (plan reader, Field, Output), `app/av.rs`, wires in `planes/`.
- Needs S6, S7, A2. Shown by a headless image test (wire, no wire, another value) and a clip. Size L. Risk: the plan format grows. Keep it to three nodes.

**S9 crossing-wire.** You can drag ADSR `Out`, tap `V`, drop it on Field `Brightness`, and each note lights up.
- Touches: `engine/src/telemetry.rs` (the fixed `TAPPED` list becomes the wires that cross), `planes/` (wire in the hand, ring with name on both ends), `crates/visual`.
- Needs S8. Shown by a UI test of the whole gesture, an image test, and a clip. Size M. Risk: the wire must survive the turn while the button is held.

**S10 picture-to-sound.** You can wire Field `Light` to a filter; the wire says how late it is, and the sound goes on if the picture dies.
- Touches: `crates/visual`, `crates/telemetry`, `app/av.rs`, `patch_engine.rs`, `compile.rs`, `planes/`.
- Needs S9 and the method from S3. Shown by a test with bad and missing values (no click, last value holds), and the measured delay in the label.
- Size L. Risk: the riskiest engine change of the plan. Merge it right after a sync.

**S11 shared-columns.** You can move a pillar and grow a full row without a mess on the other plane.
- Touches: `rack/mod.rs` (`layout`), `rack_editor.rs`, `planes/columns.rs` from P1, the name bar.
- Needs S7 and his yes after P1. Shown by property tests (no overlap, order never changes, one undo) and P1's list replayed in the product. Size L, likely two slices. Risk: today's patches must look the same, so capture them before and after.

**S12 the-turn.** `V` tips the space over, and holding it lets you look at both planes.
- Touches: `planes/turn.rs`, `keys.rs`. Needs S4 and P2. Shown by a clip, a frame-time number, and a test that nothing can be edited while tilted. Size M. Risk: tipping real panels may be slow.

### What can run at the same time

| Together | Not together, and why |
|---|---|
| S1, S5, P1, P2, P3 | S2, S3, S4: one after the other (`lib.rs`, `patch_engine.rs`) |
| S2 or S3 with S5; S4 with S6 | S6, S9, S10: the record kinds and `engine/src/telemetry.rs` |
| S7 with S6 | S7, S10: `compile.rs`. S7, S11: positions |
| S8 with S11 or S12 | S9 with S11 or S12: `planes/` and the wire drawing |

`Cargo.lock`, the file version, the module list and the notices each have one owner at a time. S5 owns the lock, S7 the version and the list.

## 4. After that: stages

| Stage | Slices, coarse | Done when |
|---|---|---|
| **B. Path, Canyon, Signature** | P3 first. Path heard, with its line drawn by hand and saved. Path seen. Canyon heard. Canyon seen. Feedback and Composite nodes. Then Signature as a factory piece, and M2 again | He plays Signature for ten minutes and wants to go on |
| **C. Working on two planes** | Peek with `Space`. Far ends as cards. Right-click "Use in the picture". One name per thing. One-page drawer. "Why is it black?". Split with `B`. Previews inside the nodes | He builds a small piece from empty without help |
| **D. Lessons** | Engine: marks on the other plane, `look` beside `listen`, one field for a wire, the new checks (`plane_front`, `touched`, `picture_lit`), and a test that fails on a target nobody can see. Then the first-minute piece, lesson 09, lesson 12, and the rest | He gets through 09 and 12 without a question |
| **E. Perform with a picture** | Picture area and second display. Pillars as large controls. Pinned picture knobs. Then the crossfade he chose | He plays a set on two displays |
| **F. Ready for others (D10)** | Record video with sound. Picture size and frame rate, also upright. The plugin line. The `av` feature always on. Packages, notices, Windows as decided | He says so. Nothing goes public before |

- B comes before most of C, because the pillars are the reason for the program. Peek and the cards may move up if S9 shows that he needs them.
- The one-name slice waits until V1 has shipped its 15 touch-ups, because both change the same screens.
- Stage F needs his yes for packaging and workflow files. Collect those edits into one request.

## 5. Cut or postpone
- **Cut from this plan:** Scanner, Collide, Plate, Wildfire and the other ideas; several voices per collision; boxes that hold both planes; picture inside the plugin; projection mapping.
- **Postpone until after the first public version:** Syphon, Spout and NDI; images, video and camera; a shader module; OSC; two decks, unless M2 is clearly good; `Close gaps`; three or more pillars in one column.
- **If time gets short:** drop S12 and the split first. The program still works with a cross-fade and Peek.

## 6. The three biggest risks

| Risk | Earliest sign | Then |
|---|---|---|
| **It looks right and sounds dull.** Shape or Path is a nice picture and no instrument | S1's clip, then S3: he stops bending the line after a few minutes. For Path, P3 | Fix the sound before S6. If it stays dull, build good crossing wires and fewer pillars |
| **The link feels loose in the real program.** The proof was a small tool; the editor and a second process add delay | S2's number. Aim below 50 ms; he noticed 100 ms, and Recommendation ITU-R BT.1359-1 (1998, tests with newsreader pictures) puts the point where viewers notice sound leading picture at 45 ms and sound trailing it at 125 ms | Shorten the reports first. If the editor is the brake, bend the line in the picture window |
| **Two layouts fight.** Columns keep moving as a patch grows | P1: more than three column drags, or he avoids adding a pillar | Go back to P3 against P1 of `positions.md`. S1 to S10 are not lost, because none depends on the column rule |

Also watch the V1 line. S3, S5, S7 and S10 touch files it edits. Sync before each, and merge each soon after.

## 7. Where this plan differs from the documents
- **`PILLARS.md` section 6** puts the picture process before Shape in the program. Here Shape comes first, in the editor, because the path for its line exists. Scanner (step 3) and Particles (step 5) give way to Path and Canyon, as he decided. Its slice 1 is done.
- **`PILLARS.md` section 5** uses one position for both planes. With shared columns a pillar needs one height more. It asks for a split before compiling; A1 adds that the split must come before the comparison of two patch states as well.
- **`PILLARS.md` section 2** sends a line as 22 records per block. For eight voices that is too much, see S6.
- **`av-live.md`** is one slice with four long runs and a panic test. Here it is two (S5 and S10), with two long first runs and no panic test, as `PILLARS.md` section 3 advises. The feed's open minors move to S6, so S5 stays out of the engine.
- **`av-visual.md`**: its two looks end with S6, and the wait for every frame ends by S8.
- **`concept-v2.md`** says a piece without a picture still opens in today's versions. That holds only if it has no new module. A sound-only piece with Shape cannot open there and needs a clear refusal.
- **`concept-v2.md`** draws the tilt, name bar and cards as one design. Here the plain flip comes first, so he can judge the instrument before the space is finished.

## Not checked
- The delay in the real editor, Shape's cost inside the engine, and whether the real rack can be tipped. S2, S1 and P2 answer these.
- How every screen reacts to a kind outside the catalogue. `sound` is one today, which suggests it works.
- File counts per slice are estimates from reading. S6, S7 and S10 are the likeliest to need a split.

## Files this plan touches most
- `crates/engine/src/patch_engine.rs`
- `crates/engine/src/facetap.rs`
- `crates/ui/src/lib.rs`
- `crates/ui/src/control.rs`
- `crates/ui/src/rack/mod.rs`
