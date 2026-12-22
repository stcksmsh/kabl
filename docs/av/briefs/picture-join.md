# picture-join: a picture window follows the music and cannot stop it

## Task
kabl V2 draws its picture in a separate process, `kabl-visual`, so that a crash or a hang there never touches the sound. Both halves exist: the engine can report what it plays (the `av` feature and `kabl-telemetry`), and `kabl-visual` can draw such a stream. This slice joins them inside the running program and proves the separation:
1. `kabl-ui`, built with the feature `av`, starts `kabl-visual`, sends it the engine's records, and restarts it once if it dies.
2. In a release build, killing and freezing the picture leaves the sound alone, with numbers.

It is slice S5 of `docs/av/BUILD-PLAN.md` and replaces the first half of the older brief `av-live.md`. Values coming back from the picture are a later slice (S10).

## Branch
claude/picture-join, from origin/claude/av-main

## Requires
PRs #419 (`crates/visual`) and #422 (sequencer start in the feed, CI lines) merged into `claude/av-main`. The laptop with its GPU and the `kabl_agents` sink.

## Scope
In: crates/ui/Cargo.toml, crates/ui/src/app/mod.rs, crates/ui/src/app/av.rs, crates/ui/src/app/audio.rs, crates/ui/src/app/callback.rs, crates/visual/Cargo.toml, crates/visual/src/*.rs, tools/av-soak.sh, Cargo.lock
Out: crates/engine/**, crates/telemetry/**, WGSL files, kabl's screens and settings, CI files, THIRD-PARTY-NOTICES.md

## Facts
- On 2026-12-22 `docs/av/BUILD-PLAN.md`, `docs/av/concepts/d-planes/concept-v2.md` and `docs/av/concepts/first-start.md` are not in `origin/claude/av-main` yet (they come with the next docs pull request). Read them in the main checkout, `/secondary/Programming/Github/kabl-av/docs/av/`; do not copy them into this branch.
Line numbers read on 2026-12-21 at 388a830d or before: check them, master has been merged since.
- `AudioHost::start` (`audio.rs:219`) builds the engine (about `:346`) and `OutputCallback` (`:406`). It runs again on a device change (`retry.rs:58`), with a new engine.
- `OutputCallback::process` is at `callback.rs:73`. Call `telemetry_clock` just before the render loop.
- `PatchEngine::telemetry()` can free an old ring whose consumer is gone: call it off the audio thread.
- `crates/visual/src/record.rs` is a copy of the record types in `kabl-telemetry`. Run `cmp` on the two, then replace the copy by the dependency.
- `KABL_STATS_FILE` gives callbacks, late, arrival late, xruns and p50/p99/p99.9 once a second. It is written only while the UI draws, which it does under `xvfb-run`.
- kabl-ui flags: `--patch DIR`, `--rate`, `--frames`, `--size`. `startup.rs` reopens a remembered output by name: set `KABL_CONFIG_DIR`, `KABL_USER_DIR` and `KABL_LOG_DIR` to scratch, or kabl may play on real speakers.
- `patches/composition` has a clock, two sequencers, cues, macros and `midi.in`: it plays by itself.
- Release is `panic = "abort"`. A dev build would pass the kill test falsely.
- Intel windows need DRI3, which Xvfb lacks. For real GPU load use `kabl-visual --headless`.
- Open small faults in `crates/visual` from the review of #419, in scope here: `main.rs:214` counts frame pacing while nothing can be drawn, and `--metrics` is not rewritten then; `gpu.rs:296` prints no metrics after a lost GPU; `main.rs:123` the latency map grows without limit when a writer sends broken events.
- Open small faults of the feed (an edit swapped in before the first block loses the first `GateOn`; the `Drops` comment) are in the engine and telemetry crates. They belong to slice S6: do not fix them here, but do not be surprised by a missing first gate.

## Constraints
- Everything in `crates/ui` is behind the feature `av`. Without it, kabl-ui is unchanged and contains no code of this slice. With it, `KABL_AV="<path to kabl-visual> <args>"` turns it on; unset means no ring, no thread, no child.
- Split `KABL_AV` on spaces and start the program directly, without a shell.
- The pump is a normal thread: read the ring, write bytes to the child's stdin, sleep about 1 ms. It never blocks or signals the audio thread. On a write error it logs once.
- One child per `AudioHost`. When the engine goes, the ring is abandoned, the pump ends, stdin closes, the child exits, and the pump reaps it.
- Restart: if the child dies while the engine lives, start it once more, and send the tables again so that the picture resumes. If it dies a second time, log one line and leave it off.
- Nothing is drawn in kabl's own window. No new setting, button or text.
- Any run that opens audio: check `pactl list short sinks | grep kabl_agents` first (missing = BLOCKED, never create it), run with `env PIPEWIRE_NODE=kabl_agents PULSE_SINK=kabl_agents`, confirm with `pactl list sink-inputs`. Never the default output, never the owner's display.
- Work on a scratch copy of the patch. Stop only processes you started, by pid.
- One 10-minute run at a time, on a quiet machine: `nonslop machine` must show `running 0` before and after. If other builds are running, wait; a run that a build overlapped is repeated. If the machine does not get quiet within an hour, open the pull request without the two long runs and return BLOCKED saying so.
- Report the numbers as measured, bad ones too. Do not tune the engine.
- Least code that works; no new dependency besides `kabl-telemetry`.
- Cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4`. Never set CARGO_TARGET_DIR, never `cargo clean`. Send long output to a file.
- The shared target dir can hand you another checkout's compiled code. Right before each local test, clippy or binary run you report, run `git ls-files -z '*.rs' | xargs -0 touch` in your worktree. CI builds from scratch and is the proof; say which items only a local run covers.
- `git commit -s`, with a body that says why. No Claude attribution, no session link. PR body through `gh api`. Never `git add -A`. The repository is public: no home paths, e-mail addresses or private links.
- Write nothing under /home or /tmp. Scratch is /secondary/Programming/Github/kabl-av/.claude/tmp/picture-join/.

## Edges
- `KABL_AV` names a missing binary: one log line, sound plays on, no retry loop.
- The child dies at start, during a patch swap, or while the pump writes: sound plays on, one restart.
- The child is frozen: the pump blocks and events are dropped and counted. After it continues, the drop count arrives and the picture recovers. A frozen child is not killed and not restarted.
- kabl-ui quits while the child is frozen: kabl-ui must still exit within 2 s, and must not leave the child behind.
- kabl-ui is killed: the child sees the end of its input and exits.
- The patch is edited or the audio device changes during playback: a new table arrives, or a new child for the new engine, and the picture follows.

## Deliverables
- PR to `claude/av-main`.
- `tools/av-soak.sh`: runs one arm (picture off or on), refuses to start without `kabl_agents`, checks that the stream is on it, prints the stats and metrics files.
- In the PR body: the table of the kill and freeze runs; a table for the two 10-minute release runs on `patches/composition` (picture off, picture on) with callbacks, late, arrival late, xruns, callback p50/p99, events, drops, event to GPU done p50/p99, missed frames; and the exact command with which the owner opens it on his own display and speakers.

## Done means
1. A default build has none of this and sounds the same: `cargo tree -p kabl-ui | grep -c kabl-telemetry` prints 0, and `cargo test -p kabl-engine --test golden_renders` passes unchanged.
2. The audio callback allocates nothing with the ring attached: `cargo test -p kabl-ui --features av --bin kabl-ui av_callback_does_not_allocate` fails on any allocation.
3. The restart rule holds: a test in `av.rs` with a stand-in child that exits at once fails unless it was started exactly twice, one line was logged for the end, and the pump stopped.
4. Quitting never hangs: a test with a stand-in child that never reads its input fails if closing the host takes more than 2 s or leaves the child running.
5. Music reaches the picture: `tools/av-soak.sh` with the picture on reports more than 0 events and 0 drops on `patches/composition`.
6. In release, after `kill -9` of the child, and after a 10 s SIGSTOP followed by SIGCONT, the callback count in `KABL_STATS_FILE` keeps rising for 30 s with no more xruns or late callbacks than in the 30 s before; after the kill the picture is drawing again.
7. Both 10-minute runs are in the PR with full numbers, and the difference in xruns and late callbacks is stated.
8. No `kabl-visual` process is left after kabl-ui exits or is killed: `pgrep -f` on the scratch binary path finds nothing.
9. The three open faults of `crates/visual` listed under Facts are fixed; the latency map one has a test that fails when the map grows past a fixed limit.
10. Clippy with `-D warnings` is clean for `kabl-ui` with and without `--features av`, and for `kabl-visual`.
