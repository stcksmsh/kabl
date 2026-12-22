# shape-sound: Shape as a real module you can play

## Task
kabl V2 is one audiovisual instrument: a Sound plane and a Picture plane joined by "pillar" modules with one shared state. The first pillar is **Shape**: one closed line that is heard as a waveform and seen as a line. The owner judged a throwaway proof of it (`tools/examples/shape_proof.rs`) and picked the true line in a blind clip, so Shape goes into the product.

This slice is the first of four that lead to a build he can play (`docs/av/BUILD-PLAN.md`, S1 to S4). It makes Shape a real module in the real engine, heard only: notes play it in a patch that compiles and renders like any other. Its picture, the mouse push and the second plane are later slices and are out of scope here.

## Branch
claude/shape-sound, from origin/claude/av-main

## Requires
PR #423 merged into `claude/av-main` (it adds `tools/examples/shape_proof.rs`, the reference for the sound).

## Scope
In: crates/modules/src/builtins/shape.rs, crates/modules/src/builtins/mod.rs, crates/modules/src/registry.rs, crates/modules/tests/shape.rs, crates/engine/tests/shape.rs, tools/examples/shape_piece.rs
Out: tools/Cargo.toml and Cargo.lock (examples in `tools/examples/` are found automatically), patches/** and crates/engine/tests/golden_renders.txt (a new factory patch would change the golden list), crates/ui/**, crates/engine/src/** (if the engine itself must change, stop and report BLOCKED with the reason), crates/telemetry, crates/visual, the module catalogue and its counts (`KNOWN_KINDS`, `ALL_INFOS`), CI files, `tools/examples/shape_proof.rs` (leave the proof as it is)

## Facts
- On 2026-12-22 `docs/av/BUILD-PLAN.md`, `docs/av/concepts/d-planes/concept-v2.md` and `docs/av/concepts/first-start.md` are not in `origin/claude/av-main` yet (they come with the next docs pull request). Read them in the main checkout, `/secondary/Programming/Github/kabl-av/docs/av/`; do not copy them into this branch.
Read on 2026-12-22 at claude/av-main 388a830d plus PR #423 (5eb213a5).
- `docs/av/PILLARS.md` sections 1 and 2 and `docs/av/BUILD-PLAN.md` section 3 (S1) are the reasoning. `docs/av/concepts/d-planes/concept-v2.md` section "Pillars" says what Shape is for the owner. In this checkout these are under the main checkout's `docs/av/`; read them there if your worktree does not have them yet.
- The proof: `tools/examples/shape_proof.rs`. `struct Voice` (line 122) holds one ring of `RING = 128` masses, stepped once per `BLOCK = 64` samples, read through a smoothed table (`TABLE = 256`, `fn read` line 109) at the note's pitch. Constants `TENSION`, `HOME`, `LOSS`, `SMOOTH`, `REST` (lines 40 to 48) give the sound he accepted. Its tests (from line 1183): `the_line_is_the_sound`, `a_push_bends_line_and_sound`, `nothing_allocates`, `high_notes_stay_clean`, `a_takeover_does_not_click`.
- The proof runs its own eight voices, envelope and space. In the product the engine owns voices, and ADSR, VCA and Reverb are separate modules; Shape is only the oscillator. Read `crates/modules/src/builtins/osc_va.rs` and its test `crates/modules/tests/osc_va.rs` for how an oscillator module takes pitch and writes audio, and `crates/modules/src/module.rs` line 124 for the `Module` trait.
- A kind outside the catalogue already exists: `"sound"` in `crates/modules/src/registry.rs` line 175, exported in `builtins/mod.rs` lines 76 and 132. Register Shape the same way, so no list, count or Add menu changes.
- `Module::view` (`module.rs` line 136) and `VIEW_CYCLE = 128` (`view.rs` line 7) are how the next slice will show the line. Keep the ring at 128 points so that it fits, but do not implement `view` here.
- `Module::carry_from` and `save_state` / `load_state` are how state crosses a live edit. `crates/engine/tests/live_edit.rs` and `patch_engine_swap.rs` show how tests drive an edit while a note is held.
- Review of #423 left three notes on the proof that matter if you carry its code over: a voice taken over while its envelope is at 0 lost its note (needs 9 notes at once); `LATE_BLOCKS = 75` assumes 48 kHz; one test compared against a voice that never played. Do not copy those.

## Constraints
- Audio thread rules as for every module: no allocation, lock or system call in `process`, `view`, `carry_from`; all buffers sized in `prepare`.
- The ring's step must not depend on block size or sample rate: the same notes at 44.1, 48 and 96 kHz and at block sizes 32, 64 and 512 give the same motion in time (the proof stepped once per 64 samples at 48 kHz; make the step rate explicit).
- No new dependency. Nothing in the default feature set of any crate changes behaviour for existing patches: `cargo test -p kabl-engine --test golden_renders` passes unchanged.
- Shape has one audio output and takes pitch the way `osc_va` does. Name its ports and parameters in plain words; it will get one input called Push in a later slice, so leave that name free.
- The piece is built in code, not saved under `patches/`: MIDI In, Shape, ADSR, VCA, Reverb, Out.

## Edges
- Note off while the ring still moves: the ring keeps moving under the envelope's release; no click.
- A voice reused for a new note: the ring carries on from where it is (no reset to rest), as in the proof; no click.
- Very high notes (above C7): band-limited read, no audible aliasing; the test below sets the bound.
- A live edit elsewhere in the patch during a held note: the ring is not restarted.
- Silence in, nothing playing: output is exactly 0 and the module costs no more than an idle `osc_va`. If that is not practical, say what it costs.

## Deliverables
PR against `claude/av-main`. A sound clip (WAV, about 30 s, mono or stereo, peak below -1 dBFS) rendered offline by `tools/examples/shape_piece.rs` from the piece built in code: single notes low to high, a chord, a fast run. Never play audio on the default output; render offline. Put the clip under the scratch folder and give its path in the report; do not commit it. Report Shape's measured cost per voice (one line, from a release build) next to `osc_va`'s.

## Done means
1. A patch MIDI In, Shape, ADSR, VCA, Reverb, Out, built in code, compiles through the normal engine path and plays notes: `cargo test -p kabl-engine --test shape` renders A2, A3 and A4 and fails unless each has its strongest partial within 1 % of 110, 220 and 440 Hz and the render is not silent.
2. The line is the sound: a test in `crates/modules/tests/shape.rs` fails unless one period of the output, resampled to 128 points, matches the ring's own points at that moment within a stated tolerance (the proof's `the_line_is_the_sound`, against the module).
3. High notes stay clean: a test fails if, for a note at or above C7, energy above the band limit exceeds the bound the proof's `high_notes_stay_clean` used.
4. No click on reuse: a test fails if the largest sample-to-sample step when a voice is taken over, or at note off, exceeds the proof's bound, including the case of a takeover while the envelope is at 0.
5. Nothing allocates: `process` runs under the repository's allocation guard for audio code (see `crates/engine/tests/compile_rt_safety.rs`) and the test fails on any allocation.
6. An edit during a held note does not restart the ring: a test in `crates/engine/tests/shape.rs` holds a note, makes an unrelated live edit, and fails if the ring's points jump or the audio shows a step above the click bound.
7. Rate and block independence: a test renders the same note at 44.1, 48 and 96 kHz and block sizes 32 and 512 and fails if the ring's position after 1 s differs by more than a stated small tolerance.
8. Existing behaviour is untouched: `cargo test -p kabl-engine --test golden_renders` and `cargo test -p kabl-modules --test registry` pass with no change to their expected files, and Shape does not appear in the Add list (no change to `KNOWN_KINDS` or `ALL_INFOS`).
