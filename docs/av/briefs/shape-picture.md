# shape-picture: the picture window draws every voice's line, and opens with the piece

## Task
kabl V2 is one instrument with two sides. Shape's ring is the waveform you hear and the line you see. The editor draws one voice of it; the picture is a separate program, `kabl-visual`, which today draws two test looks from gates and levels. Since `line-records` the engine sends it the true line of every voice. This slice makes the picture out of those lines, and lets a piece that has a picture side open its picture by itself.

It is the second half of slice S6 of `docs/av/BUILD-PLAN.md`. The owner will play it and film it. What he has liked so far is the clip of `tools/examples/shape_proof.rs`: thin glowing lines on near-black with faint trails; the line itself carries the picture.

## Branch
claude/shape-picture, from origin/claude/av-main

## Requires
`line-records` (#466) merged into `claude/av-main`.

## Scope
In: crates/visual/**, crates/ui/src/app/av.rs, crates/ui/src/app/audio.rs, crates/ui/src/app/session.rs, crates/ui/src/app/frame.rs, crates/ui/src/app/startup.rs, tools/av-soak.sh, Cargo.lock
Out: `crates/engine/**` and `crates/telemetry/**` (a fault found there: report it); `crates/ui/src/lib.rs`, `crates/ui/src/planes/**` and every other screen of the editor; `crates/clap/**`; `Add picture`, Field, Output's settings (later slices); the default build without the feature `av`, which must not change; Windows; `docs/**`.

## Facts
Read on 2026-12-23. Check lines before you rely on them.
- `LineReader` in `crates/telemetry/src/line.rs` turns records into whole `Line`s: `pos`, `source`, `voice`, `held`, 128 points in -2 to 2. A sounding voice sends one every 4 blocks (5.3 ms); a voice at rest sends about 10 a second, marked as resting, and should fade from the picture. When a voice goes to rest, the first resting line can come up to 101 ms after the last ordinary one: treat a voice as gone only after a longer gap. Shape's slot in the table has `Role::Line`.
- `kabl-visual`: `scene.rs` holds the state and packs it into one uniform block; `gpu.rs` draws strokes into an HDR image with trail, bloom and compose passes, from WGSL built with `format!`; `--look lattice|rings`, `--headless` (1920x1200), `--replay FILE`, `--metrics FILE`, `--synthetic`. The time from an event to the GPU's end is measured with the clock records.
- `app/av.rs`: `KABL_AV="<program> <arguments>"` starts the picture with the audio. A picture that ends is started once more, whatever ended it, also a closed window. Dropping the host returns within 1.5 s.
- The piece's picture side is `planes::has_picture_side(state)`, stored as `face.picture_side` on the Output module. `tools/examples/shape_piece.rs` writes a piece with it on and a sound-only copy.
- Release builds of `kabl-ui` with `av` and `kabl-visual` land in the same folder.
- CI does not build `kabl-ui` with `av`: local runs are the only proof for that half.

## Constraints
- The points drawn are the points received. No smoothing over time, no invented movement; between two lines of a voice the newest one is shown. Trails and glow come from the drawing, not from a second copy of the motion.
- Every sounding voice has its own line. A lone voice fills the picture's width and most of its height; more voices share the height in an order that stays put while notes come and go, low notes low. Which voice is which must be readable at 8 voices.
- One look, calm and dark. Colour: lines light on near-black, the plane's pink of C2c (`docs/av/concepts/d-planes/colours/`) at most as an accent. The two test looks stay reachable through `--look` and are not the default any more when lines arrive.
- A picture is never black by accident: with a Shape and no note yet, its line at rest or a quiet mark is there; without any Shape the picture says so in one line of text or shows the old look, your choice, named in the PR.
- The audio callback is not touched. The editor never waits for the picture.
- When a piece with its picture side on is loaded and `KABL_AV` is not set, the app starts the `kabl-visual` that lies beside its own executable; if there is none, one log line and nothing else. `KABL_AV` set wins. A sound-only piece starts no picture, and loading one ends a running picture that the piece had started.
- Coordinator's default, to be confirmed by the owner: a picture that ends with exit code 0 (its window was closed) stays closed until another piece with a picture side is loaded or the app starts again. A crash still gets its one restart.
- No new dependency without BLOCKED first. The repository is public: no home paths, e-mail addresses or private links in committed text.

## Edges
- 1, 8 and 16 voices (two Shapes); a run of 20 notes a second; a voice taken over by a new note.
- A push held for a long time; points at the limits; a line with values that are not numbers.
- Live edit, piece loaded while playing, engine reset (`pos` back to 0), audio device change: no leftover lines of the old piece after 0.5 s.
- Window resized, moved to another display, hidden, 4K, portrait format.
- The pump falls behind or the ring is over half full: lines get rarer, never torn.
- Two pieces with a picture side loaded one after the other: one picture, not two.

## Deliverables
- PR to `claude/av-main`.
- Captures from the real program on a stream the engine sent: one voice, a pushed line, a chord of 4, 8 voices, before any note, at 1920x1080; and a clip of about 15 s with sound that plays, holds a chord, pushes and releases. In scratch, paths in the report.
- In the PR body, "Try it": the commands that open the Shape piece with its picture.
- Numbers: engine to GPU done for lines (p50, p99), frame rate at 8 and 16 voices at 1920x1080 and 3840x2160, late callbacks and xruns in a one-minute run with the picture on and off.

## Done means
1. The points drawn are the ring: a test feeds lines and reads back what the shader is given for each voice; it fails if a point differs from the received one by more than 1/10000, or if a voice is missing or shown twice.
2. Voices keep their place: a test fails if a held voice's place changes when another starts or ends in the same Shape, other than by a smooth move that is finished within 0.3 s.
3. No leftovers: a test fails if a line of the old table or of a voice at rest is still at full light 0.5 s after a new table, its first record marked as resting, or its last record.
4. Broken input is harmless: a test with values that are not numbers, 16 voices, a flood and a stream cut in the middle fails on a panic or a value that is not a number in the uniform or buffer.
5. It opens with the piece: tests in the app with a stand-in program fail unless a piece with its picture side starts it once, a sound-only piece starts none and ends the running one, `KABL_AV` wins, and a missing program gives one log line.
6. Closed stays closed: a stand-in that ends with 0 is not started again until another such piece is loaded; one that is killed is started exactly once more.
7. The sound does not notice: the callback allocation test passes, and the one-minute runs show no more late callbacks or xruns with the picture than without.
8. Fast enough: p50 from the engine's block to GPU done is at or below 20 ms at 60 Hz with 8 voices, or the PR says what stops it.
9. Nothing else moved: `cargo tree -p kabl-ui | grep -c kabl-telemetry` prints 0; `cargo test -p kabl-visual`, `cargo test -p kabl-ui --features av --bin kabl-ui`, `cargo test -p kabl-ui` pass; clippy with `-D warnings` is clean with and without `av`.
