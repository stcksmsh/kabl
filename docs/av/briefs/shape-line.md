# shape-line: you see the true line on Shape's panel move as you play

## Task
The owner's idea of V2 is one synth with two sides joined by pillars. Shape is the first pillar: a ring of 128 points that is the waveform you hear and the line you see. Slice S1 (`shape-sound`, PR #433) made it a real module, heard only. This slice makes the same ring visible: Shape's panel in the editor draws the ring of the note you just played, and it is the true ring, not a drawing made from parameters.

It is slice S2 of `docs/av/BUILD-PLAN.md`, first half. How fast the line follows a key is the next slice (`shape-line-fast`), which measures and shortens the path. Here the path stays as slow as it is today; do not change any rate.

It also closes the two findings a reviewer left open on S1 (Done means 6 and 7).

## Branch
claude/shape-line, from origin/claude/av-main

## Requires
PR #433 (`claude/shape-sound`) merged into `claude/av-main`.

## Scope
In: crates/modules/src/builtins/shape.rs, crates/modules/tests/shape.rs, crates/engine/src/facetap.rs, crates/engine/tests/facetap.rs, crates/engine/tests/shape.rs, crates/ui/src/displays.rs, crates/ui/src/rack/mod.rs, crates/ui/src/style/mod.rs, crates/ui/tests/shape_line.rs, tools/examples/shape_piece.rs, tools/examples/cable_glow_clip.rs
Out: `crates/engine/src/patch_engine.rs`, `crates/ui/src/lib.rs` and `crates/ui/src/app/**` (the next slice and the slice `picture-join` work there); `crates/clap/**`; `crates/visual/**`; the Add list (`KNOWN_KINDS`, `ALL_INFOS` in `crates/modules/src/registry.rs`: Shape stays out of it); everything under `patches/`.

## Facts
All found on 2026-12-22 at commit 8ab986c0 plus PR #433; check a line number before you rely on it.
- The path exists. `Module::view(&self, out: &mut ModuleView)` (`crates/modules/src/module.rs`:136, audio thread, no allocation) fills `ModuleView { valid, position, cycle: [f32; 128] }` (`crates/modules/src/view.rs`:7-20). Shape has no `view` yet; it has `pub fn ring(&self) -> &[f32; VIEW_CYCLE]` (`shape.rs`:274-277) and `RING = VIEW_CYCLE`. Patterns: `osc_wt.rs`:240-250, `lfo.rs`:443-446. Tests of views: `crates/modules/tests/view.rs`.
- `crates/engine/src/facetap.rs` carries it: every window (19 blocks of 64 samples at 48 kHz, 25.3 ms, set in `patch_engine.rs`:1177-1188) it sends a `FaceReport` with up to 16 `FaceEntry`; each holds `cycle: [i8; 128]`, quantised as `(c.clamp(-1,1) * 127).round()` (:271-273) and decoded as `/127` (:94-96). A test that compares the shown line with the ring must allow for that rounding.
- Which voice is shown: `feed` (`facetap.rs`:199-221) keeps the instance with the highest peak in the window, and only that voice's view is read, once, at the window's end. This is wrong for Shape: a Shape voice never goes silent after its first note (the ring keeps moving; the tap reads Shape's output before the VCA), so after a chord the "loudest" voice can be a released one, and a new key press may not move the shown line. `crates/engine/tests/facetap.rs`:135 (`views_follow_the_loudest_voice`) plays only one note.
- Drawing a face needs the kind in three places that must agree: `has_display` (`crates/ui/src/displays.rs`:370-382), the draw `match` (:395-424), and the `match` in `crates/ui/src/rack/mod.rs`:762-781 that gives a kind its display rectangle (without it no face is drawn and no tap is requested). `crates/ui/src/style/mod.rs`:529-541 `section_of` gives the colour family; a kind not listed gets the effect colour.
- A face in code: `scope` (`displays.rs`:513-553, for osc.wt) uses `live.tap(m.id, 0, now).filter(|t| t.view.valid)`, `cycle_points` (:498-509) and `paint` (:439-455). `cycle_points` spreads 128 points edge to edge and does not join point 127 to point 0.
- Panel and face size: `PANEL_H = 340` (`rack/mod.rs`:32); width is `width_units * 30` (Shape: 6 units, 180); the display is at `DISPLAY_TOP 52` with `DISPLAY_H 64` (:43-44, :786-789); there is no per-kind display height today. Below zoom 0.45 only the frame is drawn, below 0.7 a plain trace (`displays.rs`:353-361). A face older than 0.6 s falls back to its idle drawing (`displays.rs`:232).
- Shape is registered for the engine and the rack (`registry::info_for` finds it) but is not in the Add list. A `.kabl` file that contains it loads and shows; `kabl-ui --patch <file.kabl>` opens one (`crates/ui/src/app/startup.rs`:49; a folder does not open).
- The piece: `tools/examples/shape_piece.rs` builds a `kabl_core::PatchState` in code. It can be written for the editor with `PatchEditor::seed_from(&PatchState)` (`crates/ui/src/editor.rs`:49), `.log()` (:215) and `kabl_core::format::save_kabl(path, &log)` (`crates/core/src/format.rs`:433); `kabl-tools` already depends on `kabl-ui` and `kabl-core`.
- UI tests drive egui by hand (no kittest): harness in `crates/ui/tests/keys.rs`:23-83; `crates/ui/tests/face_display.rs`:64-153 shows how a test sees the taps a face asks for; `displays.rs`:872-886 has a private `lines()` that returns the painted points.
- The clip tool: `tools/examples/cable_glow_clip.rs` renders the real engine offline, feeds face reports back to the UI in virtual 60 fps time and writes a webm with ffmpeg under xvfb; its patch list is hard-coded (:31-49). Do not copy it into a new file: the repository's duplicate-code check fails a copy. Give it the piece with the smallest change.
- Tests that list all kinds use `KNOWN_KINDS` or `all_infos()` and so skip Shape; adding Shape to only one of those lists fails `crates/modules/tests/registry.rs`:25-31. Leave both alone.
- S1's review, for Done means 6: `shape.rs`:322, the kernel and tables refresh only at the next step and then crossfade from the old table, so a note started high on a voice that last played low reads an unfiltered line for up to 2.7 ms (legato A2 to C8: residue -12 dB, then -20 dB, settling at -59 dB). The proof (`tools/examples/shape_proof.rs`) rebuilt kernel and table in `start()`. The test `high_notes_stay_clean` waits 0.5 s on a fresh voice and cannot see it.
- S1's review, for Done means 7: `crates/engine/tests/shape.rs`:235, the comment "The same voice from envelope 0, on a ring that never stopped" is false: `keyboard.rs`:539 gives a new note to the voice released longest ago, so the second note goes to a voice that never played, and `again < 1.3 * first` compares two equal numbers.

## Constraints
- Audio thread rules: no allocation, lock or system call in `view`, `process`, `carry_from`, or in anything `facetap.rs` runs per block. Whatever chooses the voice must cost a bounded, small amount per window with 8 voices; say what it costs.
- No rate changes: the report window and the editor's repaint stay as they are. `cargo test -p kabl-engine --test golden_renders` and `--test facetap` (sound bit-identical with taps on) pass unchanged in meaning.
- The voice rule must not change what any existing face shows: for every module other than Shape the reported voice is the one it is today. If you change `facetap.rs` in a general way, show with a test that an existing face (osc.wt) reports the same voice as before.
- The ring is a closed loop. Draw it so that the line has no false jump between point 127 and point 0 (how is yours to choose: an edge-to-edge line whose two ends meet at the same height, or a closed figure; look at how `tools/examples/shape_proof.rs` draws it and stay recognisably the same picture). The owner judges the look later, in the build he plays; do not polish it.
- The face must be large enough to be grabbed with the mouse in the next slice but one: at least twice the standard display height, without making the panel wider than it is and without overlapping Shape's knob. State the size you chose.
- Shape stays out of the Add list. No file under `patches/`. No new dependency.
- The repository is public: no home paths, e-mail addresses or private links in committed text.

## Edges
- Before the first note: the ring is all zeros and the view is not valid; the face shows its idle drawing (a flat line), not garbage.
- A chord, then all keys released, then one new key: the shown line is the new note's ring within two report windows, not a released voice's.
- Several keys held: the shown line is the ring of the note that started last and does not jump between voices from window to window while no new note starts.
- A note released with no other note held: its ring keeps being shown while it moves, until the face goes stale or a new note starts.
- A live edit elsewhere in the patch during a held note: the shown line does not jump (the ring is carried over, S1 Done means 6).
- Zoom below 0.7 and below 0.45: the existing fallbacks apply; nothing panics.
- The same patch in the plugin: nothing in this slice may break `crates/clap` building; you do not have to show the line there.

## Deliverables
- PR to `claude/av-main`.
- `shape_piece` can write the piece as a `.kabl` file (a flag; its default behaviour, the WAV, stays). The PR body gives the two commands with which the owner writes the file and opens it in `kabl-ui`.
- A clip of about 10 s, made offline with `tools/examples/cable_glow_clip.rs`, showing Shape's panel while the piece plays notes, low and high, single and chord. Put it under /secondary/Programming/Github/kabl-av/.claude/tmp/shape-line/ and name the path in your report; it is not committed.
- In the PR body: the face size chosen, the voice rule in one sentence, and its cost per window.

## Done means
1. The reported line is the ring: a test in `crates/engine/tests/shape.rs` plays a note through the real engine with a face tap on Shape and fails unless the report's 128 decoded points equal that voice's ring at the window's end within the rounding of the `i8` step (state the tolerance; it must be below 0.01).
2. The right voice: a test fails unless, after three notes are played and released and a fourth is then played, the reported ring is the fourth note's voice's within two windows; and a second test fails if, with two notes held, the reported voice changes between consecutive windows while no note starts. Both fail with today's "loudest" rule (show that once, by running them against the unchanged `facetap.rs`, and say so in the PR body).
3. Other faces are untouched: a test fails if `osc.wt` with two voices of different level reports a different voice than the loudest; `cargo test -p kabl-engine --test facetap` passes, and its existing assertions are not weakened.
4. The panel draws it: a test in `crates/ui/tests/shape_line.rs` (or in `displays.rs`'s test module) gives the UI a report whose `cycle` is a known shape and fails unless the painted points follow it, in the right order and scaled into the face rectangle, with no jump larger than the largest step of the input between neighbours, the wrap from point 127 to point 0 included; and a second test fails if the three kind lists disagree for `shape` (face present in one, missing in another).
5. Idle and stale: a test fails if, with no valid view, the face paints anything but its idle line, or panics at zoom 0.4 and 0.6.
6. High notes are clean from their first sample: a test in `crates/modules/tests/shape.rs` plays A2, then without a gap C7, and C8, on the same voice, and fails if stray energy in the first 4096 samples of the high note exceeds the -50 dB bound that `high_notes_stay_clean` uses, measured by the same method. It fails on the code as merged in #433.
7. Reuse is really tested in the engine: the test at `crates/engine/tests/shape.rs`:235 is replaced by one that makes a new note land on a voice that has played and been released while its ring still moves (for example on a one-voice engine), and fails if the largest sample-to-sample step exceeds 1.3 times the reference step. Its comment says what it does.
8. Nothing allocates and nothing else moved: the new engine tests run under the allocation guard; `cargo test -p kabl-engine --test golden_renders`, `cargo test -p kabl-modules --test registry` and `cargo test -p kabl-ui` pass; `cargo build -p kabl-clap` succeeds (use the package name the workspace gives `crates/clap`).
9. The piece opens: `cargo run -p kabl-tools --example shape_piece -- <the flag> <file>` writes a `.kabl` file; a test or the example itself loads it back with the editor's loader and fails unless it holds the six modules and seven cables. The clip exists and shows the line moving with the notes.
