# Shape leftovers: a flaky test, a stale line, a silent refusal

## Task
Three small things the review and CI of #482 left behind.
1. The test `turning_ends_what_a_hand_had_begun` fails now and then on a fast runner.
2. The module text of Shape says it is not in the catalog. Since #482 it is.
3. A plugin given a state saved by a newer kabl refuses it and tells nobody why. The text exists already ("made with a newer kabl"), but `load` drops it.

## Branch
claude/shape-leftovers, from origin/claude/av-main

## Requires
#482 (merged as 9e1739ac).

## Scope
In: crates/ui/tests/two_sides.rs, crates/modules/src/builtins/shape.rs, crates/clap/src/state_bridge.rs, crates/clap/src/lib.rs
Out: everything else. In shape.rs only the comment changes.

## Facts
- (9e1739ac) `crates/ui/tests/two_sides.rs`, last part of the test ("The same without a turn does something"): the hand returns to where it began, so for "a knob" the value is the same as in `log` and the entries are coalesced (`crates/core/src/log.rs`, `append_inner`). Only the entry's `t_ms` can then differ; when both fall in one millisecond `assert_ne!` fails. Seen in CI run 52024185319, "a knob", 12-26.
- (9e1739ac) `crates/clap/src/state_bridge.rs`, `load`: `let Ok(state) = SoundState::decode(&data) else { return false; }`, and the same for `b.shared.load(state)`. It runs on the main thread.
- CLAP has a host extension for messages, `clap.log`. A host may lack it. Look at how this file fetches other host extensions.
- Rust 1.100.0 is installed; use `cargo +1.100.0`.

## Constraints
- Every cargo run goes through `/secondary/Programming/Github/kabl-av/.claude/tmp/main/gentle` with `-j 3` (example: `gentle cargo +1.100.0 test -j 3 -p kabl-clap`). One at a time. Never `cargo clean`, never set `CARGO_TARGET_DIR`. Touch the changed `.rs` files before a run that counts.
- Start no kabl program and play nothing. Never use the `kill` command with a negative pid; single pids of your own only.
- Scratch only under `/secondary/Programming/Github/kabl-av/.claude/tmp/shape-leftovers/`, nothing in /home or /tmp.
- No Claude attribution in commits or the PR. Do not merge.

## Edges
- The host has no `clap.log`, or its function pointer is null: write to stderr, still return false, never crash.
- The text holds a NUL byte: no panic across the C border.
- The test must still prove for every entry of `BEGUN` that the hand does something when nobody turns the piece; dropping the check or the knob from it is no fix. No added retry.

## Deliverables
PR, ready, not draft.

## Done means
1. The last part of `turning_ends_what_a_hand_had_begun` no longer depends on the clock: it passes when all entries carry one and the same `t_ms`, and still fails when a drag without a turn does nothing; `cargo test -p kabl-ui --test two_sides` (or the target that holds it) shows it.
2. Loading a state with a too new number through the C `load` returns false and hands the host one message that holds "made with a newer kabl"; a test with a fake host fails when the message is not sent.
3. The same load with a host without `clap.log` returns false and does not crash; a test shows it.
4. The comment in shape.rs no longer says that Shape is not in the catalog; `grep "Not in the catalog" crates/modules/src/builtins/shape.rs` finds nothing.
5. `cargo test -p kabl-clap` passes; `cargo fmt --all -- --check` and workspace clippy with `-D warnings` are clean.
