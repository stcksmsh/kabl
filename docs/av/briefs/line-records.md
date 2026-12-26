# line-records: the engine sends every voice's line to the picture

## Task
Shape is a ring of 128 points on springs that is both the waveform you hear and the line you see. The editor shows one voice of it. The picture is a separate program (`kabl-visual`), fed by the engine through a ring of fixed 32-byte records; today it gets gates, steps and levels, and no lines. This slice sends the true line of every voice of every Shape down that same feed, and gives the reading side one function that puts the lines together again. The next slice (`shape-picture`) draws them.

It is the first half of slice S6 of `docs/av/BUILD-PLAN.md`. The records are also what a recording will be made from later: the video is drawn afterwards from the stored record stream, at any size (design note A3, decided this way by the coordinator on 2026-12-23). So the stream must be complete in itself: no value that only the live program knows.

## Branch
claude/line-records, from origin/claude/av-main

## Requires
#463 (picture-smooth) merged into `claude/av-main`.

## Scope
In: crates/telemetry/src/**, crates/telemetry/tests/**, crates/engine/src/telemetry.rs, crates/engine/src/patch_engine.rs, crates/engine/src/compile.rs, crates/engine/tests/telemetry.rs, crates/engine/examples/telemetry_dump.rs, crates/visual/src/scene.rs, crates/ui/src/app/av.rs
Out: drawing the lines (`crates/visual` may only learn to pass the new kind by without an error); `crates/modules/**`; `facetap.rs` and the editor; `crates/clap/**`; the default build, which must not change; `docs/**`.

## Facts
Read on 2026-12-23. Check lines before you rely on them.
- `Record` (`crates/telemetry/src/lib.rs`): `pos` u64, `data` u64, `value` f32, `aux` f32, `source` u16, `index` u16, `kind`, `role`, `voice`, `held`; 32 bytes, checked at compile time, written byte by byte in `to_bytes`. An unknown kind makes `from_bytes` return `None`.
- `Feed` (`crates/engine/src/telemetry.rs`): one tap per instance, reads outputs right after the instance's step; `block_end` sends table, sources, steps, events, then levels every `SCALAR_BLOCKS` = 4 blocks (5.3 ms) and only while the ring is less than half full (`under_half`). What does not fit is counted in `dropped`.
- A module shows its line through `Module::view` into a `ModuleView` (`cycle`: 128 f32, `valid`, `position`: age of the note in Shape). `facetap.rs` finds the voices of a Shape through its kind; a voice that never played is not valid.
- The ring in the app holds 8192 records (`app/av.rs`), emptied every millisecond; `remember` keeps the table for a restarted picture.
- `kabl-visual` reads the records in `scene.rs` and `source.rs`; the metrics count unknown records.
- Tests: the rig in `crates/engine/tests/telemetry.rs`, which also checks that nothing allocates and that the sound is the same. Shape's rig with the ring of each voice: `crates/engine/tests/shape.rs`.

## Constraints
- Audio thread: no allocation, lock, wait or clock.
- Recommended form, change it only with a reason: a new kind `Line`; 8 points per record as 16-bit integers in the 16 bytes of `data`, `value` and `aux`; `index` the number of the piece, 0 to 15; `voice` the voice; `held` 1 while its gate is high; `source` the Shape's slot in the table. Read and written through functions in `crates/telemetry`, never by casts elsewhere. All pieces of one line carry the same `pos`.
- A line goes out whole or not at all, every 4 blocks per voice, spread over the blocks so that not all voices fall on one. Lines give way to everything else: they are sent only while the ring is under a quarter full (levels: under half), and a line left out is not counted as a dropped event.
- A voice that has never played sends nothing. One whose gate is low, whose wired envelopes are at 0 and whose line stands almost still is resting: it sends about 10 lines a second instead, marked as resting (a bit beside the gate in `held`), never none. So a line that is still heard, or that a restarted picture waits for, is never stale for long. (Decided after review round 1.)
- Shape gets a place in the table with a role of its own, so that a reader knows which module a line belongs to. The table of a patch without Shape stays as it is, record for record.
- `av` off: nothing compiled in. `av` on without a Shape: no extra cost beyond noise.
- Existing kinds keep their numbers; new ones are added at the end.

## Edges
- A live edit and its cross-fade: the graph that fades in reports, as for the other kinds. A new table makes the reader forget half-read lines.
- An engine reset sets `pos` back to 0. Voices taken over by a new note: the line continues.
- Two Shapes, 8 voices each: state what the ring and the pump then carry per second.
- A piece missing, doubled or out of order in a stored stream: the reader gives no line, never a mixed one.
- Shape inside a composite: reported like any other.

## Deliverables
- PR to `claude/av-main`, with the cost per block for 1, 4 and 8 held voices, `av` on, before and after, and the records per second.
- `telemetry_dump` prints a count of whole lines per voice.

## Done means
1. The lines are the ring: a test in `crates/engine/tests/telemetry.rs` holds a chord, pushes it with `Command::Push`, reads the records back through `to_bytes`, `from_bytes` and the new reader, and fails if any voice's points differ from its ring at that `pos` by more than 1/10000, or if a sounding voice is missing.
2. Often enough: the same test fails if a sounding voice's lines are more than 4 blocks apart while the ring is under a quarter full, also across live edits at any block.
3. Whole or not at all: a test with a ring that fills up fails if a line arrives in part, if an event was lost because of a line, or if a left-out line raises the drop count.
4. The reader refuses broken streams: a test in `crates/telemetry` removes, doubles and swaps pieces and mixes two voices, and fails if it returns a line made of two.
5. Silence costs little: a test fails if a voice that has rung out sends more than 12 lines a second or lines not marked as resting, or if a patch without Shape sends other records than before.
6. Nothing allocates, and the sound is the same with and without the feed: the two existing tests gain a Shape patch.
7. A restarted picture knows the Shape again: the test of `remember` in `app/av.rs` covers the new source, and stored lines are not kept.
8. `kabl-visual` runs with the new records: its tests pass, and a run on a stream with lines reports 0 unknown records.
9. Nothing else moved: `cargo tree -p kabl-ui | grep -c kabl-telemetry` prints 0; `cargo test -p kabl-telemetry -p kabl-visual`, `cargo test -p kabl-engine --features av --test telemetry --test shape`, `cargo test -p kabl-engine --test golden_renders`, `cargo test -p kabl-ui --features av --bin kabl-ui` pass; clippy with `-D warnings` is clean with and without `av`.
