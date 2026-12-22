# av-bus-start: the feed reports the first beat and the first step

## Task
The telemetry feed (PR #416) misses what happens at the very start of a graph, so a visual would miss the first beat of a song.
1. A gate that is high on the first sample of a freshly loaded graph is sent as a `GateOn`.
2. After each table, every sequencer says once where it stands.
3. CI builds, lints and tests the `av` feature; today nothing in CI does.

## Branch
claude/av-bus-start, from origin/claude/av-main

## Requires
PR #416 (av-bus) merged into `claude/av-main`.

## Scope
In: crates/engine/src/telemetry.rs, crates/engine/src/patch_engine.rs, crates/engine/tests/telemetry.rs, crates/telemetry/src/lib.rs, .github/workflows/ci.yml
Out: crates/modules, crates/visual, crates/ui, Cargo.lock, every other CI file

## Facts
True at b5ef33e9 (2026-12-21).
- `PatchEngine::move_probe` (patch_engine.rs, about :626) calls `new.telemetry.start(false)` for every incoming graph. A Load arrives there with `new.fresh == true`, and `carry_state` copies nothing into such a graph (compile.rs:3409), so it does start from rest. `Feed::start(silent)` (telemetry.rs) already has the right behaviour for `silent == true`.
- `Feed::feed` compares the sequencer's step with `steps[..]`, which is `None` after `start`. So the first reported block only sets the baseline and sends nothing. `Seq` starts parked on its last step and moves to step 0 at sample 0, so that move is lost.
- In a dump of patches/composition the first `Step` record has index 1 at pos 6400.
- `events` is allocated for `gates * BLOCK + sources.len()` records: one Step record per source and block fits.
- The one-step-per-move assertion in tests/telemetry.rs (about :239) looks only at successive records, so it cannot see a missing first one.
- `DrumGrid::pattern()` leaves out the pattern input on purpose (it feeds the cue display). A cable on that input therefore makes `aux` differ from what plays. That stays as it is: state it in the contract comment of `Kind::Step`.

## Constraints
- No change to a record's fields, size or values. In crates/telemetry only comments change: `Kind::Step` says that one is also sent after each table with the step now playing, and that a drum grid's `aux` leaves out a cable on its pattern input.
- Audio thread: no allocation, lock or system call. The sound stays bit-identical.
- CI: add the `av` commands to the existing `lint` and `test` jobs as plain steps. No new job.
- Work in the kabl-av clone. No editor UI. Least code that works.
- Cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4` (nonslop 0.2.109 or later). Never set CARGO_TARGET_DIR, never `cargo clean`. Send long output to a file.
- The shared target dir can hand you another checkout's compiled code (cargo decides by file time). Right before each local test, clippy or binary run you report, run `git ls-files -z '*.rs' | xargs -0 touch` in your worktree. CI builds from scratch and is the proof; say which items only a local run covers.
- `git commit -s`, with a body that says why and a blank line before Signed-off-by. No Claude attribution, no session link. PR body through `gh api`. Never `git add -A`.
- Write nothing under /home or /tmp. Scratch is /secondary/Programming/Github/kabl-av/.claude/tmp/av-bus-start/, deleted at the end.

## Edges
- An edited graph (not fresh) swapped in under a held gate: unchanged, counted in `held`, no `GateOn`.
- A Load while another graph is still fading: the fresh graph still reports its first gate.
- A ring attached in the middle of playback: a gate already high is not a `GateOn`; the sequencers still say where they stand.
- The table has to wait for room in the ring: the first Step comes after the table, never before it.
- An engine reset: new table, then the steps again.

## Deliverables
PR to `claude/av-main`, never master.

## Done means
1. Loading a graph whose clock is high at sample 0 sends a `GateOn` at the first sample of that graph for the clock and the sequencer: `cargo test -p kabl-engine --features av --test telemetry a_load_reports_its_first_beat` fails without the change.
2. After a table (attach, swap, reset) each `seq` and each grid's row 0 sends exactly one Step record with the step and bank now playing, before any later move: test `sequencers_say_where_they_stand`.
3. An edited graph swapped in under a held gate still sends no `GateOn` for it: the existing test `a_new_graph_and_a_reset_start_over` passes with that assertion unchanged.
4. The feed still allocates nothing and does not change the sound: tests `nothing_allocates` and `the_sound_is_the_same`, and `cargo test -p kabl-engine --test golden_renders` with and without `--features av`.
5. The PR's `lint` job runs clippy for `kabl-engine` and `kabl-telemetry` with `av` on, and its `test` job runs the telemetry tests: both visible in the job logs, all green.
