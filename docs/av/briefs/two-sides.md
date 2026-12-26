# two-sides: turn the piece over and hold Shape's line from the picture side

## Task
kabl V2 is one instrument with two parallel planes, Sound and Picture. A pillar is a module that stands in both, with one state. Shape is the first: a ring on springs that is the waveform you hear and the line you see. Today it stands only in the rack. This slice adds the second plane: tap `V` and the rack gives way to the Picture plane, where the same Shape stands in the same column with its line drawn large; drag it there and the same tone bends.

It is slice S4 of `docs/av/BUILD-PLAN.md` and completes the first playable build (section 1 there: what is real and what is left out). The owner plays it and judges two things: whether turning over makes sense, and whether his working rule for the switch is right.

Decided by the owner on 2026-12-22 (`docs/av/concepts/d-planes/concept-v2.md`): the switch `Sound | Picture` and `V` follow one stored yes or no of the piece, its picture side, and never the presence of a Shape. A sound-only piece shows no switch and `V` does nothing in it.

## Branch
claude/two-sides-2, from origin/claude/av-main

## Requires
#447 (shape-push), #454 (shape-line-fast) and the master sync `av-sync/2026-12-23` in `claude/av-main`. Fetch and check that all three are there before you branch.

## Scope
In: crates/ui/src/planes/**, crates/ui/src/lib.rs, crates/ui/src/displays.rs, crates/ui/src/keys.rs, crates/ui/src/rack/mod.rs, crates/ui/src/rack_editor.rs, crates/ui/tests/two_sides.rs, tools/examples/shape_piece.rs
Out: `crates/engine/**`, `crates/modules/**`, `crates/visual/**`, `crates/ui/src/app/**`, `crates/clap/**` (it must build and show no switch); the Add list; `Add picture`, Field, Output's picture, wires between the planes, the name bar, make room and the tilt (all later slices); renaming Rack or Sounds; `docs/**`; `patches/**`.

## Facts
Read on 2026-12-23 in the merged sync tree. Lines in `lib.rs` shift; check them.
- `show_rack(editor, ui_state, ui, th)` in `crates/ui/src/lib.rs` draws the whole canvas and is called from `show`. V1 edits this file every day, so keep the hooks there to a few lines and put everything else in `planes/`.
- The hand on the line: `push_at(p, rect)` (`displays.rs`:537) and `cycle_points(curve, rect)` (:522) are the shared mapping; the hold logic is in `lib.rs` near :3540-3580 (`pushed_line`, `HAND_FRAME`, `UiState::hand_abandoned`). It ends a push with a release when the line's rectangle moves, the panel goes away, a patch loads or the button is up. `UiState::launches` carries `Command::Push` to the engine and is not logged for undo.
- The faces' data comes through `Displays` and `Wants`; `Wants::shape()` is true while a Shape's line is shown and gives the faster report rate and the wake on a MIDI note. The Picture plane needs the same.
- The face shows the voice whose note began last. The plan speaks of the loudest voice; keep the newest, as the rack does.
- Per-module `face.*` settings are stored in the patch, go through the undo log and never rebuild the sound (`set_presentation`).
- `V` and `B` are free in the editor. Text fields and the computer-key piano read keys too (`keys.rs`).
- `tools/examples/shape_piece.rs --kabl <file>` writes the Shape piece. UI test helpers: `crates/ui/tests/shape_push.rs` and `interaction.rs`.
- Colours decided: C2c in `docs/av/concepts/d-planes/colours/` (Sound's plane owns amber, Picture's plane owns pink, pillars are steel). Only what this slice draws takes them; do not recolour the rack.

## Constraints
- The stored yes or no uses an existing mechanism, with no new file version and no new operation in the undo log. Recommended: one `face.*` setting on the piece's Output module. A file with it must open without error in a build that does not know it. If that cannot be done, report BLOCKED with what you found.
- One state: the Picture plane draws the same report the rack's face draws, and sends the same command. No second copy, no smoothing, no animation of its own.
- Column: Shape's left edge on the Picture plane is its left edge in the rack's finished layout, at the same zoom and pan. Its height there is chosen for it.
- Turning changes nothing in the sound, the undo log or the saved patch, and does not mark the patch as changed.
- The turn is a cross-fade of at most 0.25 s. No tilt.
- The Picture plane must not look like a rack: no rails, no screws, no jacks. Dark ground, Shape as a steel post with its name, its line large. Nothing on it pretends to work that does not. No new dependency.
- The repository is public: no home paths, e-mail addresses or private links in committed text.

## Edges
- `V` in a text field types a v. `V` while a line is held: the hold ends with a release, then the piece turns.
- `V` held down (key repeat) turns once.
- Two Shapes: both stand on the Picture plane in their columns, each with its own line; two in the same column stand at different heights.
- Shape deleted, undone or loaded away while Picture is shown: the plane follows. A piece with its picture side on but no Shape shows an empty plane with one line of text that says so, and the switch stays.
- Loading a sound-only piece while Picture is shown returns to Sound.
- Shape inside a closed composite: not shown on the Picture plane in this slice.
- Rack-only actions while Picture is in front (delete, add, cable drags, wheel on knobs): none of them may act on something that is not visible. Undo, save, transport and the computer-key piano work as on Sound.
- The plugin: no switch and no `V`, whatever the piece says.
- A small window and zoom below 0.45: the line may turn into a plain mark, but nothing panics.

## Deliverables
- PR to `claude/av-main`.
- Real captures of the running editor, not mock-ups: Sound and Picture of the same piece at the same moment, a push held on the Picture plane, the empty plane, the sound-only piece, at 1440x900; and one clip of about 10 s: play, turn, drag, turn back. Put them in scratch and give the paths; do not commit them.
- `shape_piece` writes both pieces: with the picture side on, and a sound-only copy with the same modules.
- In the PR body, under "Try it": the commands for both pieces and five lines on what to try.

## Done means
Tests are in `crates/ui/tests/two_sides.rs` unless another place is named.
1. The switch follows the stored value: a test fails unless a piece with its picture side on shows `Sound | Picture`, and the same piece with it off shows no switch although it holds a Shape, and `V` does nothing there.
2. Tapping `V` or clicking the switch turns the piece over and back: a test fails if key repeat turns it twice or a `v` typed into a text field turns it.
3. Same column: a test fails if Shape's left edge differs by more than half a pixel between the planes, at two zoom levels and after a pan.
4. Same line: a test fails if the points drawn on the Picture plane are not those of the report the rack's face draws, through the plane's own rectangle.
5. The hand works there: a test presses on the line on the Picture plane, drags and lets go, and fails unless `launches` holds pushes that match the pointer and end with a release, the undo log is unchanged and the patch is not marked changed.
6. Turning while holding lets go: a test fails unless `V` during a hold sends a release.
7. Nothing hidden reacts: a test fails if Delete, or a drag where a rack module or jack would be, changes the patch while Picture is in front.
8. Saved and loaded: a test fails if the yes or no is lost through save and load, or if turning it on or off causes a compile.
9. The plugin shows no switch and ignores `V` for a piece with its picture side on.
10. Nothing else moved: `cargo test -p kabl-ui` passes, `cargo test -p kabl-engine --test golden_renders` passes, `cargo build -p kabl-clap` succeeds, clippy with `-D warnings` is clean.
