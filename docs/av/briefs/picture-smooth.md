# picture-smooth: a clean line on Picture, and a view that stays put

## Task
On the Picture plane (#461) Shape's line is drawn large, and its nearly flat stretches show small stairs: the engine reports the line in steps of 1/127. This slice makes the line smooth at that size, and mends two faults of the view that the last review of #461 found: the picture jumps back to the rack's framing after Fit, and the post of a Shape at the right end can stand off screen after a turn.

## Branch
claude/picture-smooth, from origin/claude/av-main

## Requires
#461 (two-sides) merged into `claude/av-main`.

## Scope
In: crates/engine/src/facetap.rs, crates/engine/tests/facetap.rs, crates/engine/tests/shape.rs, crates/ui/src/displays.rs, crates/ui/src/lib.rs, crates/ui/src/planes/**, crates/ui/tests/two_sides.rs, crates/ui/tests/face_display.rs
Out: `crates/modules/**`, `crates/visual/**`, `crates/telemetry/**`, `crates/clap/**`, `crates/ui/src/app/**`, `docs/**`; the look of the plane; the rack's own fit rules.

## Facts
Read on 2026-12-23 at 506d83e8. Check lines before you rely on them.
- `FaceEntry::cycle` is `[i8; FACE_CYCLE]` (`crates/engine/src/facetap.rs`:91), written at :325 as `(c * 127).round()`, read through `cycle_f32` (:108). One step is about 1.6 px on the plane at 1440x900. `ModuleView::cycle` itself is `f32`.
- A `FaceReport` holds a fixed number of entries and is copied whole on the audio thread each half window; the standalone's queue holds 16 (`app/audio.rs`), the plugin's 256.
- `crates/engine/tests/facetap.rs`:151 and `tests/shape.rs`:355 read `cycle` directly.
- Until the user zooms, `auto_fit` is true, and a drawer toggle or a resize calls `frame_patch(fit_world(lay.bounds))` (`lib.rs`:3018, reached from `settle` in `planes/mod.rs`:285), also with Picture in front. The Fit button on Picture fits the posts.
- `standing` (`planes/mod.rs`:377) gives a post up to four columns of width, past the bounds the rack's camera fits.

## Constraints
- Audio thread: no allocation, lock or system call. State the size of a report and the cost of a block with a Shape shown before and after.
- The line is not smoothed, filtered or interpolated in time: it is the ring the engine played, only reported more finely.
- The column rule stands: Shape's left edge on Picture is its left edge in the rack, at the same zoom and pan. The camera may move when the piece turns only if a post would otherwise not be visible, and turning back returns the rack exactly as it was left.
- No file format change, no new dependency. The repository is public: no home paths, e-mail addresses or private links in committed text.

## Edges
- A piece as wide as the window with Shape as its last module; several Shapes, some off screen because the user panned there on purpose: only a view the user has not touched is changed.
- A push held while the camera would move: the existing rule stands, a line that moves ends the push. Turning already ends it.
- Values at exactly -1 and 1, and a silent module, report as before.

## Deliverables
- PR to `claude/av-main`, with captures of the same held note on Picture before and after at 1440x900 and full size, put in scratch, paths in the report.

## Done means
1. The line is reported finely: a test in `crates/engine/tests/facetap.rs` or `shape.rs` fails if a reported point differs from the ring by more than 1/10000.
2. A report still costs little and allocates nothing: the existing allocation tests pass, and the PR states size and block cost before and after.
3. Fit on Picture stays: a test fails if a drawer toggle or a resize after Fit on Picture goes back to the rack's framing.
4. A turn never hides the post: a test fails if, with an untouched view and Shape last in a row as wide as the window, its post is not wholly on screen after `V`; and if turning back does not give the rack the zoom and pan it had.
5. The column rule tests of `two_sides.rs` pass unchanged wherever the camera did not have to move.
6. A module drag and a knob drag cut by the turn: a test compares patch and undo log with those from before the turn (module put back with no entry, knob value kept as one undo step).
7. `cargo test -p kabl-ui`, `cargo test -p kabl-engine --test facetap --test shape --test golden_renders` pass, `cargo build -p kabl-clap` succeeds, clippy with `-D warnings` is clean.
