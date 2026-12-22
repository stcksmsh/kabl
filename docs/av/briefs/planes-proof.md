# planes-proof: try the two planes by hand

The PNG pictures are not in the repository; make the ones named here with `KABL_BROWSER=/path/to/chrome SCRATCH=/some/dir sh docs/av/concepts/d-planes/src/shoot.sh 3-tilted 5-through-wire` (name the mockups you want).

## Task
The owner likes concept D (two parallel planes, sound and picture, joined by pillars and through-wires) but doubts it can stay tight and usable. He finds the tilted "Both" view and the pillars in it "unusable somewhat". Mockups cannot answer that; hands can.
Build a throwaway, clickable prototype of the space only: dummy modules, no sound, no real picture. He must be able to flip planes, turn knobs, drag wires across, and compare ways of seeing both planes at once.

## Branch
claude/planes-proof, from origin/claude/av-main

## Requires
Nothing.

## Scope
In: tools/examples/planes_proof.rs
Out: tools/Cargo.toml, Cargo.lock (another slice is changing them), crates/**, every existing tool

## Facts
Read on 2026-12-21. The concept is not in your branch: read it at these absolute paths.
- /secondary/Programming/Github/kabl-av/docs/av/concepts/d-planes/concept.md, and the PNGs beside it: `3-tilted`, `1-audio-front`, `2-visual-front`, `5-through-wire`, `8-dense`, `9-large-screen`. `SPEC-D.md` one folder up has the owner's words.
- `tools` already depends on egui and eframe (glow) 0.35 and on kabl-ui; examples in `tools/examples/` are found automatically, so no manifest change is needed. `tools/examples/chrome_capture.rs` shows how a tool renders frames to PNG under `xvfb-run`.
- Use kabl-ui's theme colours and fonts if they are public and cheap to reach; otherwise copy the handful of colours from the mockups. Do not spend effort on faceplate detail: flat panels with a title, a few knobs and jacks are enough. Pillars get the steel frame.
- Known weak point of the concept: a pillar has one position for both planes, so tidying one plane can untidy the other.

## Constraints
- One example file. No engine, no audio, no GPU code beyond what egui does, no new dependency. It will be thrown away: least code that works.
- Two built-in patches, switched by a key: the small one from the mockups (3 pillars, 3 through-wires, one of them picture to sound), and a stress one (about 27 sound modules, 12 picture nodes, 10 pillars, 12 through-wires).
- Front views: Sound and Picture, `V` flips with a short animation through the tilted view; pillars and wire eyelets end where they started and never jump (Done means 1). The other plane shows through with a "Behind" amount from 0 to 1.
- "Both" exists in three variants behind a visible switch, so they can be compared within a second:
  1. **Tilted**: as in `3-tilted.png`.
  2. **Split**: picture plane above, sound plane below, flat, pillars lined up in the same columns, one shared horizontal pan and zoom.
  3. **Peek**: the front view, and holding a key shows the other plane in front for as long as it is held.
- In every view and variant: knobs turn by dragging, modules move by their title (a pillar moves on both planes at once), a wire is made by dragging from an output to an input on the same plane or the other one, and a click on a wire lights its whole path. If something cannot work in a variant (for example knobs in Tilted), leave it out there and show one line saying so.
- An on-screen help line lists the keys; `H` hides it. Window sizes 1280x800 and 1440x900 both work.
- Windows only under `xvfb-run` when an agent runs it, never on the real display. No audio.
- Cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4`; if the command is not on PATH use ~/.claude/plugins/cache/nonslop/nonslop/0.2.109/cli/nonslop. Never set CARGO_TARGET_DIR, never `cargo clean`. Send long output to a file.
- The shared target dir can hand you another checkout's compiled code (cargo decides by file time). Right before each local test, clippy or binary run you report, run `git ls-files -z '*.rs' | xargs -0 touch` in your worktree. CI builds from scratch and is the proof; say which items only a local run covers.
- `git commit -s`, with a body that says why and a blank line before Signed-off-by. No Claude attribution, no session link. PR body through `gh api`. Never `git add -A`.
- Write nothing under /home or /tmp. Scratch is /secondary/Programming/Github/kabl-av/.claude/tmp/planes-proof/. Leave only the captures there at the end; the coordinator collects them.

## Edges
- A wire dropped on nothing, or on a socket of the wrong kind: it goes back, nothing is created.
- Moving a pillar onto another module: the prototype may simply allow overlap, but say in the PR what a real rule would need.
- Zoomed far out on the stress patch: labels may hide, hit targets must still work.
- Flip pressed during a flip or while a wire is held: the wire stays in the hand, as in `5-through-wire.png`.

## Deliverables
- `planes_proof` (interactive) and `planes_proof --capture DIR` (writes one PNG per view and variant for both patches at 1440x900, and the small patch at 1280x800).
- PR to `claude/av-main` with the captures listed, the exact command for the owner's run, and an honest paragraph per Both variant: what your own use of it showed (hit sizes in pixels at 100 % zoom, what could not be done).

## Done means
1. A pillar stands still across a flip: `cargo test -p kabl-tools --example planes_proof pillars_stand_still` checks every pillar and eyelet of both patches. Each is at the same screen position, within half a pixel, in the Sound and the Picture front view (the start and the end of the flip). While the flip passes through the tilted view, none jumps: between two frames of the animation at 60 fps, none moves more than 40 px.
2. Pointing works in the tilted view: test `tilted_hits_what_it_shows` maps every socket of both patches to the screen and back and gets the same socket.
3. A wire can be made across the planes in each of the three Both variants and in the front views with a flip in the hand: test `a_wire_crosses_in_every_view` drives the same pointer events the window gets and finds the new through-wire in the patch.
4. Moving a pillar moves it on both planes and moves no other module: test `a_pillar_moves_as_one`.
5. `planes_proof --capture DIR` under `xvfb-run` writes all captures (count stated in the PR), none blank: each has more than 50 distinct colours.
6. `cargo clippy -p kabl-tools --example planes_proof -- -D warnings` is clean.
7. The Behind switch does what it says: test `behind_shows_what_is_connected` checks that All draws every module of the other plane, Connected draws only those wired to the selection plus pillars and eyelets (nothing selected: pillars and eyelets only), and Off draws none.

## Added 2026-12-21 (sent to the builder)
- The see-through layer has a three-way switch beside the "Behind" amount: All, Connected and Off (Done means 7).
- The flip animation passes through the tilted view (Done means 1 as reworded). Both are in the captures and judged in the PR.
