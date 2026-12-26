# shape-line-fast: Shape's line follows the key within 50 ms

## Task
Shape is a ring of points on springs that is the waveform you hear and the line you see on its panel. The line works (#436) and can be dragged (#447), but it reaches the screen by the path all live displays use, which reports about every 25 ms and repaints every 33 ms. In a blind test the owner noticed a line that was 100 ms late: "C is the same/lagged one". This slice measures the time from a key to the line in the real editor, then shortens it.

It is the second half of slice S2 of `docs/av/BUILD-PLAN.md`. The target there: a median of 50 ms or less. If the median stays above 50 ms after the fixes below, stop and report the numbers; the line then moves to the picture process, which is another slice.

## Branch
claude/shape-line-fast, from origin/claude/av-main

## Requires
#435 (picture-join), #436 (shape-line) and #447 (shape-push) in `claude/av-main`: tip 309268e3 or later.

## Scope
In: crates/engine/src/patch_engine.rs, crates/engine/src/facetap.rs, crates/engine/tests/facetap.rs, crates/ui/src/lib.rs, crates/ui/src/displays.rs, crates/ui/src/app/audio.rs, crates/ui/src/app/session.rs, crates/ui/src/app/midi.rs, crates/ui/src/app/timing.rs, crates/ui/src/app/frame.rs, crates/ui/src/app/startup.rs, crates/ui/src/app/tests.rs, crates/ui/tests/face_display.rs
Out: `crates/ui/src/app/{callback,av}.rs` and `crates/visual/**` unless the measurement cannot be done without them (then report BLOCKED with `needs: scope`); `crates/clap/**` (it shares `lib.rs`; it must build and behave, no change of its own); `crates/modules/**`; how the line looks; `docs/**`.

## Facts
Read at commit 309268e3 on 2026-12-22. Check a line before you rely on it.
- Reports: `PatchEngine` ends a face window every `probe_window / 2` blocks (`patch_engine.rs`:1233), 19 blocks or 25.3 ms at 48 kHz, one rate for every live display. `probe_window` comes from `window_blocks` (:1279). `FaceReport` is in `facetap.rs`:108 and is taken by `take_face_report` (:713). It travels through an `rtrb` queue of 4 (`app/audio.rs`:369) and is accepted in `app/frame.rs` near :241 by `Displays::accept` (`displays.rs`:237).
- Repaint: while a tapped signal moves the editor asks for a frame after 33 ms, else after `cable_life::WATCH_REPAINT_MS` = 100 ms (`lib.rs`:1394-1403). The standalone asks for one every 50 ms while a stream exists (`app/frame.rs`:342). So a note after silence can wait up to 50 ms for the first frame.
- Notes: a MIDI note goes to the audio thread in `on_message` (`app/midi.rs`:66-99) with its arrival time and requests no repaint; a CC does, through `s.ctx`. Computer keys go through `keys::input` and are stamped later, in `send_keys` (`app/midi.rs`:243-263), after the frame that saw them.
- `KABL_LATENCY_FILE` (`app/timing.rs`:301-336) is the pattern for a p50, p90, p99 file. `KABL_MIDI_PIPE=PATH` (`app/midi.rs`:101) feeds MIDI bytes without a device.
- A report carries `end_sample`; the face shows the voice whose note began last, and its age travels in `ModuleView::position`.
- The piece: `cargo run -p kabl-tools --example shape_piece -- --kabl <file>`, then `kabl-ui --patch <file>`. `tools/av-soak.sh` shows how to run the app on a virtual display and the silent sink; copy what you need into scratch.
- A virtual display has no real refresh rate. The measured end point is therefore the end of the UI pass that painted the line, not light on a screen; say so with the numbers.

## Constraints
- Audio thread: no allocation, lock or system call. The faster report must not make a patch without a visible Shape cost more: only the rate for a shown Shape changes.
- An idle rack must stay as quiet as today: no new frames when nothing sounds and no key is pressed.
- Smallest change that reaches the target. Fix in this order, measure after each, and stop when the median is at or below 50 ms and the next step buys less than 5 ms: wake the editor on a MIDI note; stamp a computer key in `keys::input`; report faster for a shown Shape; repaint faster while a shown Shape sounds.
- The measurement is off unless its environment variable is set, and costs nothing then.
- No new dependency. The repository is public: no home paths, e-mail addresses or private links in committed text.

## Edges
- A chord: each note counts once, from its own arrival; the line shows the newest.
- A note while the window is hidden or Shape is scrolled away: not counted, and no frames are forced for it.
- Notes faster than the reports (a run at 20 notes a second): a note whose line was never shown because a newer one replaced it is counted as skipped, not as late, and the number of skipped notes is printed.
- The first note after 10 s of silence is the worst case: measure it on its own.
- The plugin: a host paints at its own pace; do not force more than today beyond the shared repaint rule.

## Deliverables
- PR to `claude/av-main`.
- In the PR body: a table with the time from key to line before and after each fix (p50, p90, p99, max, notes, skipped), for steady playing and for the first note after silence, MIDI and computer keys apart; the machine load during the runs; the CPU use of the editor while Shape sounds and while idle, before and after.
- The commands that repeat the measurement. Each run takes about a minute.

## Done means
1. The measurement exists: with its environment variable set, playing notes through `KABL_MIDI_PIPE` writes p50, p90, p99, max, the count and the skipped notes from a note's arrival to the end of the UI pass that painted its line; a unit test feeds it known times and fails if the figures or the skipped count are wrong.
2. The numbers from before any fix are in the PR, at least 200 notes in steady playing and 20 first notes after silence.
3. The median from key to line is at or below 50 ms in both cases after the fixes, in a release build; or the slice stops and says so with the numbers.
4. A MIDI note wakes the editor without the MIDI thread ever waiting for the UI: a test fails if a note-on on an idle editor with a shown Shape requests no repaint.
5. Dropped after review round 1 (no gain shown): computer keys are stamped and handled exactly as before this slice. Instead: the standalone's face queue holds at least as much time as before the faster rate, and a test fails if reports are lost with UI passes 100 ms apart.
6. Only a shown Shape is faster: a test in `crates/engine/tests/facetap.rs` fails if the report rate of a patch without Shape changes, or if a shown Shape's does not.
7. Nothing allocates on the audio thread at the faster rate: the test runs under the allocation guard.
8. Idle stays idle: a test fails if a silent rack with a Shape asks for frames sooner than today.
9. Nothing else moved: `cargo test -p kabl-engine --test golden_renders --test facetap --test shape`, `cargo test -p kabl-ui` pass, `cargo build -p kabl-clap` succeeds, clippy with `-D warnings` is clean.
