# columns-proof: grow a patch on shared columns, by hand

The PNG pictures are not in the repository; make the ones named here with `KABL_BROWSER=/path/to/chrome SCRATCH=/some/dir sh docs/av/concepts/d-planes/positions/src/shoot.sh P3-sound P3-picture`.

## Task
kabl V2 has two parallel planes, Sound (a rack with rows) and Picture (a free graph), joined by "pillars": modules that stand in both. The owner decided that a pillar keeps its **column** on both planes (left to right is shared) while its height is free on each. Nobody has tried that by hand: the first prototype (`planes_proof`) keeps pillars at fixed spots.

The open risk is that columns must move as a patch grows. Build a throwaway, clickable prototype in which the owner grows a patch from 2 to 10 pillars and the tool counts how often a column had to be dragged. He decided to try the rule "make room" here, and that Output may move by itself until he drags it.

The result decides whether shared columns go into the product (slice S11 of `docs/av/BUILD-PLAN.md`). The layout rules written here are meant to be carried into the product later, so they are pure functions with tests; everything around them is throwaway.

## Branch
claude/columns-proof, from origin/claude/av-main

## Requires
Nothing.

## Scope
In: tools/examples/columns_proof.rs
Out: tools/Cargo.toml, Cargo.lock, tools/examples/planes_proof.rs (another slice is fixing it), crates/**, every existing tool

## Facts
Read on 2026-12-22. The documents are not in your branch: read them at these absolute paths.
- /secondary/Programming/Github/kabl-av/docs/av/concepts/d-planes/concept-v2.md, section "Where things stand (P3)", is the specification of the rules: getting a column, dragging, what gives way, the preview, rows around a pillar, two pillars in one column, the name bar, make room, Close gaps. Sections "The space and how you move in it" and "Names" give the rest. Lines marked PROPOSAL there are what this prototype tests.
- /secondary/Programming/Github/kabl-av/docs/av/concepts/d-planes/positions/positions.md and `positions/P3-sound.png`, `P3-picture.png` show the layout drawn for a stress patch (27 sound modules, 10 pillars, 12 picture nodes).
- /secondary/Programming/Github/kabl-av/docs/av/concepts/d-planes/colours/src/systems.py holds the chosen colour system, C2: amber `#F2A33A` is the sound side, pink `#F472B0` the picture side, steel `#B4BAC3` a pillar; signal colours are in the same file. `colours/C2-sound.png` and `C2-picture.png` show the look. Copy the handful of values; do not spend effort on faceplates.
- The first prototype is on `origin/claude/planes-proof` as `tools/examples/planes_proof.rs` (3,323 lines, egui): its window setup, capture mode under `xvfb-run`, pointer-driven tests and flip are a pattern you may copy from. Do not depend on it: one self-contained file.
- `tools` already depends on egui and eframe (glow) 0.35. Examples in `tools/examples/` are found automatically; `cargo test -p kabl-tools --example columns_proof` runs its tests without a manifest change.
- Today's rack (`crates/ui/src/rack/mod.rs`, `layout`) allows gaps and pushes a module right when it overlaps its left neighbour. That push would move a pillar; the rules here replace it. Read it for the grid unit and panel widths so the prototype's numbers are realistic.
- Owner decisions that apply: letting go of a held `V` returns to where you were (a tap turns, a hold only looks); the words are Patch and Library; a push or drag is undone by one `Ctrl+Z` for both planes.

## Constraints
- One example file. No engine, no audio, no new dependency. Dummy modules: a titled panel with one or two knobs and a few sockets; picture nodes with a flat thumbnail. Pillars get the steel cap.
- **Layout rules are pure functions** over a plain patch value (no egui types): place a pillar, move a column, move a height on one plane, make room, close gaps, Output's rule. Each returns the new patch or a refusal with a reason. The window code only calls them.
- Views: a Sound | Picture switch; tap `V` turns over with a short cross-fade (no tilt needed); hold `Space` shows the other plane for as long as it is held, also during a drag. The name bar with the pillars' names and the posts stay still across the turn.
- Adding: `A` opens a small list (sound modules of three widths, picture nodes, pillars). A sound module goes to the row under the pointer; a picture node where you click; a pillar as an outline that follows the pointer and snaps to the grid, with its height on the other plane chosen as the concept says.
- Dragging a pillar: the first movement picks the direction (up or down: this side only; left or right: the column on both planes); `Shift` frees both; dragging a name in the bar moves only the column. While dragging, outlines show the new places on the plane in front and one line of text says what happens on the other (`Picture: Field and Ring step down`). `Esc` cancels.
- Make room happens only when a row is full in front of a pillar, moves that pillar and everything that starts at its column or further right, on both planes, by exactly the missing width, is shown in the preview before the drop, and is one undo step. A command `Close gaps` (a key and a button) removes strips that are empty on both planes.
- Output stands at the right end, just past the last thing on either plane, and follows as the patch grows, until it is dragged once.
- **Counting.** A panel shows, live: pillars, column drags by hand, make-room steps, width added by make room (grid units), Close gaps uses, undos. `--log FILE` appends one line per action with these numbers, so a session can be read afterwards.
- **Two modes**, switched by a key and shown on screen. *List*: the patch starts with 2 pillars and some modules, and a fixed list of about 20 steps is shown one at a time ("Add a Shape left of Mixer", "Wire LFO 2 to Field Scale", ...) that ends at 10 pillars, about 27 sound modules and 12 picture nodes; a step is ticked when the patch satisfies it. *Free*: the same start, no list. A third built-in patch is the finished stress patch, for captures and tests.
- Wires: drag from an output to an input, same plane or across (drag, tap `V` or hold `Space`, drop). A crossing wire shows a ring on its socket with the far end's name. No more is needed; do not rebuild the first prototype's views.
- Window sizes 1280x800 and 1440x900 both work. An on-screen help line lists the keys; `H` hides it.
- Windows only under `xvfb-run` when an agent runs it, never on the real display. No audio.
- Cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4`; if the command is not on PATH use ~/.claude/plugins/cache/nonslop/nonslop/0.2.109/cli/nonslop. Never set CARGO_TARGET_DIR, never `cargo clean`. Send long output to a file.
- The shared target dir can hand you another checkout's compiled code. Right before each local test, clippy or binary run you report, run `git ls-files -z '*.rs' | xargs -0 touch` in your worktree. CI builds from scratch and is the proof; say which items only a local run covers.
- `git commit -s`, with a body that says why and a blank line before Signed-off-by. No Claude attribution, no session link. PR body through `gh api`. Never `git add -A`.
- Write nothing under /home or /tmp. Scratch is /secondary/Programming/Github/kabl-av/.claude/tmp/columns-proof/. Leave only the captures there at the end; the coordinator collects them.

## Edges
- A pillar dropped on a column that already holds a pillar: allowed if the two do not touch on either plane; otherwise it lands on the nearer free side. The bar shows two lines for one column, and `2 more` from the third.
- A module dropped onto a pillar lands on its nearer side. A module never jumps over a pillar by itself.
- Make room with Output at the right end: Output moves with the rest, and keeps following if it was never dragged.
- Removing a pillar or module (`Del`) leaves its gap; nothing else moves until `Close gaps`.
- Undo after a make room restores both planes exactly, including Output's "still follows" state.
- A column drag by hand may change the left-to-right order: it is the only cure for a pillar that stands in the wrong place, so never refuse it for that reason. The preview line says what it passes (`now right of Mixer`). Only the thing that is dragged changes its order; everything else keeps its order among itself. (Corrected 2026-12-22: the first version of this brief refused such a drag.)
- A pillar early in the sound and late in the picture: nothing cures it; the wire runs backwards. Draw it; do not move anything.
- Zoomed out on the stress patch: names in the bar shorten as the concept says or simply clip with the full name on hover; say which you built.

## Deliverables
- `columns_proof` (interactive) and `columns_proof --capture DIR` (PNG of each plane for the start patch and the stress patch at 1440x900, the start patch at 1280x800, one capture of a column drag with its preview, and a before and after pair of a make room on both planes).
- PR to `claude/av-main` with the captures listed, the exact command for the owner's run (with `--log`), what he should do (List mode once, Free mode once, about ten minutes each) and what to send back (the last line of the log).
- An honest paragraph in the PR: your own run of List mode driven through the pointer-event path, with the counts it gave, and every place where a rule in the concept was unclear or could not be built as written.

## Precepts
None in this checkout's rules; the concept document above is the design source.

## Done means
1. A pillar has one column on both planes after every operation: a property test applies 2,000 random valid operations (add, move column, move height, make room, close gaps, delete, undo) to the three built-in patches and fails if any pillar's left edge differs between Sound and Picture.
2. Nothing overlaps and no order changes by itself: the same property test fails if two things overlap on either plane, or if the left-to-right order changed, in an operation that was not a column drag of one of them, for two things that share a row on Sound or both stand on Picture (so for every pair of pillars), and for every pair in a make room, Close gaps or delete. A module that slides along free rail may pass something in another row: that order means nothing to the eye. (Reworded 2026-12-22 on the builder's question; the first wording said "any two things".)
3. Make room is exact: test `make_room_is_exact` fills a row in front of a pillar, adds one more module, and fails unless the pillar and everything starting at or right of its column, on both planes, moved right by exactly the missing width and nothing left of it moved.
4. One undo takes back both planes: test `undo_restores_both_planes` fails unless the patch after undo equals the patch before, for a column drag, a make room and a Close gaps.
5. Close gaps removes only strips empty on both planes: test `close_gaps_keeps_shared_columns` fails if a strip occupied on either plane was removed or an empty one was left.
6. Output follows until dragged: test `output_follows_until_dragged` grows the patch past Output and fails unless Output stays just past the last thing; then drags it once and fails if it moves by itself afterwards.
7. The name bar and posts stand still across the turn: test `bar_stands_still` compares the screen x of every pillar name and post in the Sound and the Picture view, within half a pixel, for the three patches.
8. The counters count what the hand did: test `counters_follow_the_hand` drives pointer events for one column drag, one make room and one undo and fails unless the panel's numbers and the `--log` line match.
9. List mode can be finished: test `the_list_can_be_done` drives every step through the same pointer events the window gets, ends with 10 pillars, and prints the counts; it fails if a step cannot be satisfied.
10. `columns_proof --capture DIR` under `xvfb-run` writes all captures (count stated in the PR), none blank: each has more than 50 distinct colours. Two runs give identical files.
11. `cargo clippy -p kabl-tools --example columns_proof -- -D warnings` is clean.
