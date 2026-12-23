# picture-opens: the picture opens and closes with the piece

## Task
A piece in kabl V2 can have a picture side. Its picture is drawn by a separate program, `kabl-visual`, which today starts only when the environment variable `KABL_AV` names it. This slice makes it open by itself with a piece that has a picture side, and go with it. Last part of slice S6 of `docs/av/BUILD-PLAN.md`.

## Branch
claude/picture-opens, from origin/claude/av-main

## Requires
`shape-picture` merged into `claude/av-main`.

## Scope
In: crates/ui/src/app/av.rs, crates/ui/src/app/audio.rs, crates/ui/src/app/session.rs, crates/ui/src/app/frame.rs, crates/ui/src/app/startup.rs, crates/ui/src/app/tests.rs, tools/av-soak.sh
Out: `crates/engine/**`, `crates/telemetry/**`, `crates/visual/**`, `crates/clap/**`; every screen of the editor; `Add picture`; the default build without the feature `av`, which must not change; Windows; `docs/**`.

## Facts
Read on 2026-12-23. Check lines before you rely on them.
- `app/av.rs`: `KABL_AV="<program> <arguments>"` starts the picture with the audio. A picture that ends is started once more, whatever ended it, also a closed window. Dropping the host returns within 1.5 s.
- The piece's picture side is `planes::has_picture_side(state)`, stored as `face.picture_side` on the Output module. `tools/examples/shape_piece.rs` writes a piece with it on and a sound-only copy.
- Release builds of `kabl-ui` with `av` and `kabl-visual` land in the same folder.
- CI does not build `kabl-ui` with `av`: local runs are the only proof.

## Constraints
- When a piece with its picture side on is loaded and `KABL_AV` is not set, the app starts the `kabl-visual` that lies beside its own executable; if there is none, one log line and nothing else. `KABL_AV` set wins. A sound-only piece starts no picture, and loading one ends a running picture that the piece had started.
- Coordinator's default, to be confirmed by the owner: a picture that ends with exit code 0 (its window was closed) stays closed until another piece with a picture side is loaded or the app starts again. A crash still gets its one restart.
- The audio callback is not touched and allocates nothing. The editor never waits for the picture.
- The repository is public: no home paths, e-mail addresses or private links in committed text.

## Edges
- Two pieces with a picture side loaded one after the other: one picture, not two.
- Undo or an edit that turns the picture side on or off while playing. An audio device change: the picture comes back with the sound.

## Deliverables
- PR to `claude/av-main`; in its body, "Try it": the commands that open the Shape piece with its picture.

## Done means
1. It opens with the piece: tests in the app with a stand-in program fail unless a piece with its picture side starts it once, a sound-only piece starts none and ends the running one, `KABL_AV` wins, and a missing program gives one log line.
2. Closed stays closed: a stand-in that ends with 0 is not started again until another such piece is loaded; one that is killed is started exactly once more.
3. The sound does not notice: the callback allocation test passes, and one-minute runs show no more late callbacks or xruns when a picture opens and closes than without.
4. Nothing else moved: `cargo tree -p kabl-ui | grep -c kabl-telemetry` prints 0; `cargo test -p kabl-ui --features av --bin kabl-ui`, `cargo test -p kabl-ui` pass; clippy with `-D warnings` is clean with and without `av`.
