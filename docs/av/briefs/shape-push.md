# shape-push: drag the line on Shape's panel and hear the tone bend

## Task
Shape is the first pillar of V2: a ring of 128 points on springs that is the waveform you hear and the line you see. S1 made it sound, S2 drew its true line on the panel. This slice lets the hand in: you drag the line with the mouse on Shape's panel, the ring is pulled towards the pointer, and the tone bends with it while you hold. When you let go it springs back.

It is slice S3 of `docs/av/BUILD-PLAN.md`. It is the first build the owner plays, so the feel of the drag matters more than anything else in it. The way a push reaches the audio thread is also the door every later value from the picture side will use, so keep it small and plain.

Decided by the owner on 2026-12-22: a push bends all sounding voices of the module, not one (R13). The bend is not kept and not saved; it springs back (he is asked again after playing this build).

## Branch
claude/shape-push, from origin/claude/av-main

## Requires
PR #436 (`shape-line`) and the second master sync of 2026-12-22 merged into `claude/av-main`. Fetch and check that `git log origin/claude/av-main` holds both before you branch.

## Scope
In: crates/modules/src/module.rs, crates/modules/src/view.rs, crates/modules/src/builtins/shape.rs, crates/modules/tests/shape.rs, crates/engine/src/patch_engine.rs, crates/engine/src/compile.rs, crates/engine/tests/shape.rs, crates/ui/src/lib.rs, crates/ui/src/displays.rs, crates/ui/src/control.rs, crates/ui/src/app/session.rs, crates/ui/src/rack_editor.rs, crates/ui/tests/shape_push.rs
Out: `crates/ui/src/app/**` except `session.rs`, `crates/visual/**`, `crates/ui/Cargo.toml`, `Cargo.lock` (the slice `picture-join` works there); `crates/clap/**` (it shares the command path and needs no change); `crates/ui/src/panels.rs` (closed composites do not get a push in this slice); the Add list; everything under `patches/`; `tools/**`.

## Facts
Found on 2026-12-22 at commit ea94d0d2; the master sync shifts lines in `patch_engine.rs` and `compile.rs` (after it `Command` is near 192, `command()` near 879, `drain` near 1477, `carry_state` in compile.rs near 3418). Check a line before you rely on it.
- The proof, `tools/examples/shape_proof.rs`: `Push { note, x 0..1, y -1..1 }` (:71-76). `Voice::step(cos, Option<Push>, dt)` (:196-216) pulls towards a held target: `a += near * (HAND_PULL*(p.y - y[i]) - HAND_GRIP*v[i])`, `near` a Gaussian over the wrapped distance; constants (:56-58) HAND_PULL 2500, HAND_GRIP 60, HAND_WIDTH 2.0 points; the ring is clamped to +-1 and centred. `act` (:352-358) turns a non-finite x or y into a release and clamps y. Release is `Push(None)` (:667-672). The target has no smoothing of its own; the spring, the grip and the table crossfade do that work. Its tests: `a_push_bends_line_and_sound` (:1196: line rms change above 0.1; sound-to-line ratio within 10 %; ring below 1.5 through a 60 s hold plus 2000 shakes of +-1e9 and NaN; dry output below 1.6), `nothing_allocates` (:1244), `high_notes_stay_clean` with pushed cases (:1302, -50 dB). The proof pushed only the voice of one note; this slice pushes all.
- Shape, `crates/modules/src/builtins/shape.rs`: `State` is `Copy` (:130-154: `ring`, `speed`, `clock`, `plucked`, `awake`); `swing` (:204-220) is the proof's step without the hand, at a fixed 750 steps a second, and the force belongs at :211-214; `step` (:246-254) is pluck, swing, band-limit, new table; `pluck` (:189-201) is a different thing (a one-off displacement at a note). `carry_from` (:379) copies all of `State`; `reset` (:375) clears it. Shape sees the gate, not the envelope, so it cannot tell which voices sound.
- The `Module` trait (`crates/modules/src/module.rs`:124-140) has no way to hand a value to an instance other than params and inputs. Today's other messages use downcasts (`transport` in compile.rs near :2319, `arm_bank` near :2464).
- Commands: `Command` (`crates/engine/src/patch_engine.rs`:190-216) is `Copy` and must stay at or below 544 bytes (`crates/engine/tests/param_morphs.rs`:224). It travels through the lock-free `ToAudio` queue (256 slots, `crates/ui/src/control.rs`:42), is applied in `drain` then `command` (the only exhaustive `match` over `Command`). The model for reaching every instance of one module is `Command::Faces` -> `face_taps` -> `set_faces` in compile.rs (near :2958), which scans all instances by id and kind through `module_origin: (ModuleId, Option<voice>)`. `module_mut` returns one instance only: do not use it. Look at `transport` (patch_engine.rs near :741-779) for how a message is applied to both the active and the incoming graph during a swap.
- Commands are never in the undo log. The non-logged path from the UI is `ui_state.launches: Vec<Command>` (`crates/ui/src/lib.rs`:310) -> `control::deliver` (control.rs:631) -> `flush` (:408) -> `drain`. The plugin uses the same path.
- When the queue is busy: while a graph compiles `flush` returns early (control.rs:410) and waiting actions pile up in `held_actions` (at most 64, :48, :507); past that they are refused and counted (:653-662). One push per frame fills that in about a second, and a refused release would leave the ring held for ever.
- Live edits: ids are stable; `carry_state` in compile.rs matches (id, voice), channel and kind; the fade is 15 ms; `pending` is carried at promotion (patch_engine.rs near :1202). A push kept outside `State` is lost in `carry_from`. A fresh Load carries nothing and may reuse ids: follow the fresh rules in `transport` and `cancel` (near :904).
- The panel: `displays::draw` (`crates/ui/src/displays.rs`:396) only paints and has no `ui`. Its caller `draw_module_shapes` (lib.rs:3425, display part :3645-3702) has `ui` and `ui_state`. The line is drawn inside `xf.r(r).shrink((5*zoom).max(3))` (displays.rs:410-416); x across it is the place on the ring, y is centre plus or minus half the height (`cycle_points`, :501). The drag must use the same rectangle and the same mapping, from one shared function.
- Moving a module: `rack_editor::body` (`crates/ui/src/rack_editor.rs`:277-317) senses click and drag over the whole face and is registered first (lib.rs:3444). Interactive things drawn after the body take the pointer: the osc.wt "Edit" chip (lib.rs:3674), the drum grid drag (`crates/ui/src/drum_grid.rs`:206), the fm6 envelope (`crates/ui/src/fm6.rs`:294).
- The face shows only the voice whose note began last (`crates/engine/src/facetap.rs`:274-282), and no line before the first note. It repaints about every 33 ms while a signal is live.
- Tests: pointer helpers in `crates/ui/tests/interaction.rs` (`move_to` :95, `button` :101, a drag :121, example :200); sent commands are read from `ui.launches` after `show` (as `tapped()` does, `crates/ui/tests/face_display.rs`:135); the full UI-to-engine rig under the allocation guard is `crates/ui/tests/runtime_controls.rs`:39-105; the engine-side Shape rig is `crates/engine/tests/shape.rs`:85 with `ring(voice)` at :143. A UI test finds a widget through a hit key in `ui_state.record` (pattern: `wt-display:` at lib.rs:3676); Shape's face has none yet.
- Left open by the last review: `crates/modules/src/view.rs`:14, the doc of `ModuleView::position` says "0 for sources without a table", which is wrong for Shape and for the drums. Correct the sentence.

## Constraints
- Audio thread: no allocation, lock or system call in anything a push runs. The new `Command` variant is small and `Copy`. Non-finite or out-of-range values are made safe on the audio side (a non-finite place or height is a release; height is clamped), whatever the UI sent.
- The new trait method has an empty default, so no other module changes. Nothing changes for a patch without Shape: `cargo test -p kabl-engine --test golden_renders` passes unchanged.
- A push is not an edit: nothing is added to the undo log, the patch is not marked changed, and saving during a held push saves the patch without the bend.
- Use the proof's force and constants unless a test shows they are wrong in the module; if you change one, say which and why.
- A push is applied to every instance of the module, awake or not, and is part of what `carry_from` carries. A voice that starts during a held push starts bent.
- A release must arrive. However the queue is loaded, a ring is never left held after the pointer is up. Choose the mechanism (keep only the newest waiting push per module, send the release again until it is taken, or both) and test it.
- The drag sends at most one push per frame and only when the value changed.
- Shape stays out of the Add list. No new dependency. The repository is public: no home paths, e-mail addresses or private links in committed text.

## Edges
- Pointer down inside the line's rectangle: the push starts there; the module does not move. Pointer down on the panel outside that rectangle: the module moves as today.
- Dragging out of the rectangle while holding: the push follows, clamped to the rectangle's edge; it does not end until the button is up.
- Button up, the window losing focus, the module deleted, the face scrolled off screen or the panel moved or closed, a patch loaded: each ends the push with a release.
- Before the first note (no line shown): a push is accepted and stored; the first note starts bent. Do not block the drag.
- A chord held, then a push: every sounding voice bends; the face shows the newest voice bending.
- A live edit elsewhere during a held push: the push holds across the swap with no jump in the ring and no click.
- A right click or a click without movement on the line: no push that sticks; a plain click still selects the module as today.
- Zoom below 0.7 (plain trace) and below 0.45 (frame only): no push; the panel behaves as today.
- A closed composite that contains a Shape: no push in this slice.
- The plugin: builds and passes its tests; the push works there through the shared path or is simply absent, but nothing breaks.

## Deliverables
- PR to `claude/av-main`.
- In the PR body, under a heading "Try it": the exact commands with which the owner writes the piece (`cargo run -p kabl-tools --example shape_piece -- --kabl <file>`) and opens it in `kabl-ui` on his own display and speakers, and five lines on what to try (hold a note and drag the line; drag fast; a chord; let go; drag before any note).
- In the PR body: the mechanism that guarantees the release, and the cost of a held push per block for 8 voices.

## Done means
1. A push bends line and sound together: a test in `crates/engine/tests/shape.rs` holds a note, sends the push command through the real engine, and fails unless the ring's rms change exceeds 0.1 and the change in the sound follows the line within the proof's 10 % ratio.
2. All voices, awake or not: a test holds three notes, pushes, and fails unless every one of the three rings changed by more than 0.1 rms; and a second test pushes first, then starts a note, and fails unless that voice's ring differs from an unpushed start by more than 0.1 rms within 0.1 s.
3. It springs back: a test releases a 2 s push and fails unless, 3 s later, the ring is within 0.05 rms of the ring of an identical run that was never pushed.
4. It stays bounded: a test holds a push for 60 s, then sends 2000 pushes of +-1e9 and NaN, and fails if any ring point leaves +-1.5, the output leaves +-1.6, or anything is not finite.
5. High notes stay clean while pushed: the band-limit tests in `crates/modules/tests/shape.rs` gain pushed cases and fail above the -50 dB bound.
6. Nothing allocates: the new engine tests run under the allocation guard, a push arriving every block included.
7. It survives a live edit: a test holds a push, makes an unrelated live edit, and fails if the ring jumps, the audio steps above the click bound, or the push is gone after the swap.
8. The release always arrives: a test fills the path the way a compile does (see `flush`), sends a drag of at least 200 pushes followed by a release, lets the queue drain, and fails if the engine's last word for that module is not a release.
9. The drag on the panel: a test in `crates/ui/tests/shape_push.rs` presses inside the line's rectangle, moves and releases, and fails unless `launches` holds pushes whose place and height match the pointer through the same mapping the line is drawn with (a pointer on the drawn point i gives place i/128 within one point), ending with a release; unless the module did not move; and unless the undo log is unchanged. A second test presses on the panel outside the rectangle, drags, and fails unless the module moved and no push was sent.
10. Ends without a button-up: a test fails unless deleting the module during a drag, and loading a patch during a drag, each send a release.
11. Nothing else moved: `cargo test -p kabl-engine --test golden_renders --test facetap --test param_morphs`, `cargo test -p kabl-modules`, `cargo test -p kabl-ui` pass; `cargo build -p kabl-clap` succeeds; the doc sentence at `crates/modules/src/view.rs`:14 is correct.
