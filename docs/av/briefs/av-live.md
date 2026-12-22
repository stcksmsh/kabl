# av-live: join, kill test and numbers

## Task
1. Connect `kabl-ui` to `kabl-visual` behind the feature `av`: ring, pump thread, child process.
2. Run the kill test in release and record what happens to the audio.
3. Run the soak and latency measurements, and write the owner's session sheet.

## Branch
claude/av-live, from origin/claude/av-main, created with `--no-track`. The PR targets `claude/av-main`, never master.

## Requires
av-bus and av-visual merged into `claude/av-main`. Laptop with the Iris Xe and the `kabl_agents` sink.

## Scope
In: crates/ui/Cargo.toml, crates/ui/src/app/mod.rs, crates/ui/src/app/av.rs, crates/ui/src/app/audio.rs, crates/ui/src/app/callback.rs, crates/visual/Cargo.toml, crates/visual/src/*.rs, tools/av-soak.sh, Cargo.lock
Out: crates/telemetry, crates/engine, WGSL files, kabl UI controls, settings, CI files, THIRD-PARTY-NOTICES.md

## Facts
- `AudioHost::start` (audio.rs:219) builds the engine (~:346) and `OutputCallback` (:406). It runs again on a device change (retry.rs:58), with a new engine.
- `OutputCallback::process` is at callback.rs:73. Call `telemetry_clock` just before the render loop.
- `KABL_STATS_FILE` gives callbacks, late, arrival late, xruns and p50/p99/p99.9 once a second. It is written only while the UI draws, which it does under `xvfb-run`.
- Useful kabl-ui flags: `--patch DIR`, `--rate`, `--frames`, `--size`.
- `startup.rs` reopens a remembered output by name. Set `KABL_CONFIG_DIR`, `KABL_USER_DIR` and `KABL_LOG_DIR` to scratch, or kabl may play on real speakers.
- `patches/composition` has a clock, two sequencers, cues, macros and `midi.in`: it plays by itself and takes a keyboard.
- Release is `panic = "abort"`. A dev build would pass the kill test falsely.
- Intel windows need DRI3, which Xvfb lacks. For real GPU load in agent runs use `kabl-visual --headless`.

## Constraints
- Work in the kabl-av clone. No editor UI, node view, bindings inspector or change to any existing kabl screen.
- `crates/ui` is touched only because kabl-ui is the one live audio host. The changes are the ring, the pump and the child process, all behind `av`. Nothing is drawn.
- `PatchEngine::telemetry()` can free an old ring whose consumer is gone: call it off the audio thread.
- `KABL_AV="<path to kabl-visual> <args>"` turns it on. Unset: no ring, no thread, no child. Without the feature, kabl-ui is unchanged.
- The pump is a normal thread: read the ring, write bytes to the child's stdin, sleep about 1 ms. On a write error it logs once and stops. It never touches the audio thread.
- One child per `AudioHost`. When the engine goes, the ring is abandoned, the pump ends, stdin closes, the child exits, and the pump reaps it.
- `KABL_AV_PANIC=1` panics the pump thread after 5 s. It is the in-process control.
- Replace `crates/visual/src/record.rs` by the `kabl-telemetry` dependency; `cmp` the two files first.
- Any run that opens audio: check `pactl list short sinks | grep kabl_agents` first (missing = BLOCKED, never create it), run with `env PIPEWIRE_NODE=kabl_agents PULSE_SINK=kabl_agents`, confirm with `pactl list sink-inputs`. Never the default output, never the owner's display.
- Work on a scratch copy of the patch. Stop only processes you started, by pid.
- One 10-minute run at a time, on a quiet machine: `nonslop machine` must show `running 0` before and after each run, and the coordinator arranges the quiet window with the V1 session first. A run that another build overlapped is repeated.
- Report the numbers as measured, bad ones too. Do not tune the engine.
- Least code that works; no abstraction beyond the proof.
- Cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4`. Never set CARGO_TARGET_DIR, never `cargo clean`. Run tests per target. Send long output to a file.
- The shared target dir can hand you another checkout's compiled code (cargo decides by file time). Right before each local test, clippy or binary run you report, run `git ls-files -z '*.rs' | xargs -0 touch` in your worktree. CI builds from scratch and is the proof; say which items only a local run covers.
- `git commit -s` with a blank line before Signed-off-by. No Claude attribution, no session link. PR body through `gh api`. Never `git add -A`.
- Write nothing under /home or /tmp. Scratch is /secondary/Programming/Github/kabl-av/.claude/tmp/av-live/, deleted at the end.

## Edges
- `KABL_AV` names a missing binary: one log line, audio plays on.
- The child dies at start, during a swap, or while the pump writes: audio plays on.
- The child is frozen: the pump blocks and events drop. After it continues, the drop count arrives and the picture recovers.
- kabl-ui quits or is killed: the child sees EOF and exits. No orphan remains.
- The patch is edited during playback: a new table arrives and the picture follows.

## Deliverables
- `tools/av-soak.sh`: runs one arm, refuses to start without `kabl_agents`, checks the stream is on it, prints the stats and metrics files.
- In the PR body, a table for the four 10-minute arms on patches/composition: visuals off; visuals on; both again under 2x CPU load (say how the load was made). Columns: callbacks, late, arrival late, xruns, callback p50/p99, events, drops, event to GPU done p50/p99, frame interval p50/p99, missed frames.
- The kill-test table, and a D-04 recommendation for the output window only, with one paragraph on what it would cost to show frames inside the editor.
- The owner's session sheet, in the PR body: exact commands for both looks on their display and speakers, fullscreen on a second display, a 10-minute soak on the real output, playing with the keyboard, and the 240 fps phone recording of flash plus click with how to count the frames.

## Done means
1. A default kabl-ui build has no AV code and golden renders are unchanged: `cargo test -p kabl-engine --test golden_renders`, and `cargo tree -p kabl-ui | grep -c kabl-telemetry` prints 0.
2. The audio callback allocates nothing with the ring attached: a test in `av.rs` using the existing callback allocation counter, `cargo test -p kabl-ui --features av --bin kabl-ui av_callback_does_not_allocate`.
3. Music reaches the picture: `tools/av-soak.sh` with visuals on reports more than 0 events and 0 drops on patches/composition.
4. In release, after `kill -9`, after a 10 s SIGSTOP plus SIGCONT, and after `--crash-after`, the callback count in `KABL_STATS_FILE` keeps rising for 30 s, with no new xruns or late callbacks compared with the 30 s before.
5. In release, `KABL_AV_PANIC=1` ends kabl-ui with SIGABRT; the exit status is in the PR.
6. All four 10-minute arms ran and their full numbers are in the PR, with the xrun and late deltas stated.
7. No `kabl-visual` process is left after kabl-ui exits or is killed: `pgrep -f` on the scratch binary path finds nothing.
8. Clippy with `-D warnings` is clean for `kabl-ui` with and without `--features av`, and for `kabl-visual`.
9. No drawing code changed: `git diff --name-only origin/claude/av-main -- crates/ui` lists only Cargo.toml and src/app/{mod,av,audio,callback}.rs.
