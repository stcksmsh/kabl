# line-pitch: every line knows how high its note is

## Task
The picture draws one line for every sounding voice of a Shape and stands low notes low. It does not know a line's pitch: it guesses it from the newest note with the same voice number. That fails with two note sources (a bass and a lead sequence, each on a Shape of its own), after a restart of the picture while a note is held, and for a Shape that a drum grid plays. For the same reason it cannot tell a silent voice that the engine reports again after an edit from one that sounds. This slice puts both facts into the line's own records, so that the guess can go.

## Branch
claude/line-pitch, from origin/claude/av-main

## Requires
#471 (picture-opens) and the master sync #472 merged into `claude/av-main`.

## Scope
In: crates/telemetry/src/**, crates/engine/src/telemetry.rs, crates/engine/src/compile.rs, crates/engine/tests/telemetry.rs, crates/engine/examples/telemetry_dump.rs, crates/visual/src/lines.rs, crates/visual/src/scene.rs, crates/visual/src/gpu.rs, crates/visual/src/main.rs, crates/ui/src/app/av.rs
Out: `crates/modules/**`; `crates/ui/**` except the tests in `app/av.rs`; the look of the picture; the size of a record; the other record kinds; `docs/**`.

## Facts
Read on 2026-12-24. Check lines before you rely on them.
- `Line` and `LineReader`: `crates/telemetry/src/line.rs`. A line is 16 records of 8 points; `index` holds only the piece number 0 to 15, so 12 of its bits are free. `held` holds bit 0 gate, bit 1 resting; six bits are free.
- The engine makes lines in `crates/engine/src/telemetry.rs`: `LineTap::look` sees the module and its gate input at the end of a block every 4 blocks per voice; `send_lines` builds the `Line`. After a new table every voice that has played is reported at full rate for one second before it can rest again.
- Shape's inputs: `pitch` in semitones (0 is C4) and `gate`; its parameter `base_hz` (261.63 Hz) is what a pitch of 0 plays (`crates/modules/src/builtins/shape.rs`:29-52, 336-370).
- The picture's guess: `Lines::note`, `notes`, `played` and `feeder` in `crates/visual/src/lines.rs`; the calls and the recognition of a drum grid in `scene.rs`. Order: pitch, then the module's id.
- Nobody stores these streams yet, so the meaning of the free bits may change without a version.

## Constraints
- The pitch is the one that sounds: the pitch input at the end of the block plus `base_hz` against C4, in semitones, in steps of 1/16, from -128 to just under 128, the same in all 16 records of a line. A pitch that is not a number counts as 0. Read and written only in `crates/telemetry`.
- One more bit in `held`, "sounding": the voice has had its gate high, or its wired envelopes above 0, at a look since its last rest or, if it has never rested, since it first played. It survives a live edit. So a silent voice that is reported again after a new table does not have it, and a note still ringing across the edit does.
- The audio thread: no allocation, lock or wait; at most one logarithm per line sent.
- The picture takes order and entry from the line alone. `notes`, `played`, `feeder` and the drum grid rule in the picture go, unless something else needs them: the diff there should get smaller.
- A voice stands where its line says. A pitch that glides or is bent moves the voice only when it passes a neighbour, not at every record; the smooth move of at most 0.3 s stays.
- The picture looks the same as today in every case that was right before.

## Edges
- Two Shapes with a source each, equal voice numbers, both notes on the same sample; the lower one stands low whichever module id is higher.
- A picture started while notes are held or ring: each line comes in at once, at its place.
- A note shorter than 5 ms between two looks: its line comes in, ringing.
- A voice taken over by another note; the same note again; mono glide over an octave; pitch bend of 2 semitones across a neighbour and back.
- `base_hz` turned while a chord is held; a Shape with nothing in its pitch input.
- Two voices of exactly the same pitch keep their order.

## Deliverables
- PR to `claude/av-main`, with the cost per block of 8 held voices before and after, and a capture of the picture with a bass and a lead sequence on two Shapes, before and after, in scratch, paths in the report.

## Done means
1. A test in `crates/engine/tests/telemetry.rs` fails if a line's pitch differs from what the voice plays by more than 1/16 semitone, with a chord, a bend, a moved `base_hz` and an unconnected pitch input.
2. The same file: a test fails if a voice silent since long before a live edit is marked as sounding after it, or a ringing one is not, or a 3 ms note never is.
3. A test in `crates/telemetry` fails if pitch or the new bit is lost or mixed on the way through bytes and reader, or if pieces with different pitches make one line.
4. Tests in `crates/visual` for the edges above fail if a low note stands above a higher one, if a sounding voice does not come in at its first line, or if a silent one does; the existing tests for place and leftovers keep their assertions.
5. No guess is left: `notes`, `played`, `feeder` and the grid rule are gone from `crates/visual`, or the PR says what needs them.
6. The allocation and same-sound tests of the feed pass; the block cost is in the PR.
7. The resize test at `crates/visual/src/gpu.rs` near :883 no longer depends on the grain (it allows 1 level while the grain is up to 2.3).
8. Nothing else moved: `cargo tree -p kabl-ui | grep -c kabl-telemetry` prints 0; `cargo test -p kabl-telemetry -p kabl-visual`, `cargo test -p kabl-engine --features av --test telemetry --test shape`, `cargo test -p kabl-engine --test golden_renders`, `cargo test -p kabl-ui --features av --bin kabl-ui` pass; clippy with `-D warnings` is clean for the workspace, and for `kabl-ui` with `av`.
