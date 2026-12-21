# kabl V2 (audiovisual) state, 2026-12-21

You are the coordinator for V2 only. The V1 coordinator works in `/secondary/Programming/Github/kabl` and does no V2 work; you do no V1 work and never write in that checkout.

## Goal (Kosta, 12-21)
"For V2 we want it done completely separately from V1 work, we need to design the UI/UX perfectly so it makes sense, the idea was `synth` like for audio and `patchgraph like blender or whatever` like for video right? With shared data/nodes/whatever"

## Set up
- This clone (`/secondary/Programming/Github/kabl-av`) has its local `origin/HEAD` pointed at `claude/av-main`, so nonslop compares against that branch. If it reads `origin/master`, run `git remote set-head origin claude/av-main`.
- `claude/av-main` started at master 14fe0696. Every V2 PR targets it, never master. Nothing goes to master until Kosta says so.
- The full tests (ci.yml and the graphical recovery check) run for PRs to `claude/av-main` since cd5b669d and c7d7dbf6. Before trusting a green PR, check that `test`, `lint`, `windows` and `recovery` are listed, not only `strip`.
- Local, untracked files copied from V1: `CLAUDE.md` (paths adapted), `.cargo/config.toml` (shared target dir).
- `.nonslop.toml` is edited locally by Kosta (this state file, `max_in_flight = 6`); the committed copy still has V1's values. The `nonslop` command is not on PATH: run `cli/nonslop` in the plugin's cache folder.
- `nonslop status` lists every V1 branch as "behind claude/av-main": ignore all but `av-*`.

## In flight
- `claude/av-visual` (first visuals window, separate process `kabl-visual`): pushed @a8f3831f, no PR yet. Its builder runs under the V1 session, which forwards the report. Do not start a second copy.
- `claude/av-docs-2`: this folder.
- `claude/av-bus` (engine to visuals data feed): PR #416 @b5ef33e9 (`claude/av-main` merged in), slice registered, verify ok, review and CI running. Its builder is gone: send findings to a fresh builder with the brief and the branch name. From its report:
  - The ring adds 10.33 us to the composition patch's median block (limit 27), measured on a busy machine; the p99.9 numbers are less certain.
  - `telemetry()` can free an old ring whose consumer is gone, so av-live must call it off the audio thread.
  - An engine reset sends a new Table; the first step after a new table sends no Step record; a gate already high when a graph is swapped in counts in `held` and is not a GateOn.
- When the av-visual PR is open: `nonslop slice new docs/av/briefs/av-visual.md` (`--force` if av-bus is still open: both change Cargo.lock on purpose), verify, review. av-bus merges first; av-visual then merges `claude/av-main` and regenerates THIRD-PARTY-NOTICES.md.
- Temporary remote branch `claude/av-briefs` only served the av-visual cloud builder: delete it once that PR is open.

## Next
0. `docs/av/` goes to `claude/av-main` through `claude/av-docs-2`. The concept PNGs are git-ignored and stay on this disk only.
1. Kosta picks or mixes a UI concept. All three were sent to him on 12-21, no answer yet: `docs/av/concepts/{a-workspaces,b-side-by-side,c-shared-nodes}`, each with `concept.md` and PNGs. No V2 editor UI is built before he picks.
   - A, two workspaces: rack and graph each fill the screen, `V` switches, links are "sends". Weak: cause and effect never in one view.
   - B, side by side: a bridge strip between rack and graph carries every link. Weak: space, tight at 1280x800. Its rack folds rows, against today's rule that modules never move between views. Home view is `5-both.png`.
   - C, one patch, two views: control modules appear in both views, pure sound modules fold into one plate. Weak: a shared knob changes sound and picture together. Asks whether the graph may edit rack-to-rack cables.
   - In A and B links go from sound to picture only.   - C shows a `Step` jack on the Sequencer that does not exist, and its rule "no audio port means shared" was not checked against every module.
2. `docs/av/briefs/av-live.md`, after both slices above. Section 3 of `av-revision.md` is already applied to it.
3. Later slices only once the UI is chosen. `docs/av-audit/KABL_V2_PLAN.md` lines 43, 88 and 95 (node view as a second view of the same patch, bindings inspector) are out of date.

## Open questions for Kosta (none blocking the slices in flight)
- Which UI concept, or which mix.
- Which two looks come first (planner: lattice and rings), and which piece for the live test.
- A 240 fps phone video to measure true latency.
- Do all visuals ship as V2 (recommended), or does V1.1 still get first visuals?

## Decisions (Kosta)
- 12-21: V2 is fully separate from V1: own repo copy, own branch line, own agent. UI/UX design comes first.
- 12-21: Usage is doubled until Tuesday 12-22, then resets: use as much as possible, in parallel.
- Nothing public (tags, releases, videos) without him. He alone accepts work as finished.

## Hard-won facts
- The merge guard compares a PR with GitHub's default branch, `master`. A V2 PR that lacks master's current tip is refused. Take master in through a branch `av-sync/<date>` cut from `origin/claude/av-main`, `git merge origin/master`, PR to `claude/av-main`, merged with a merge commit and never squashed (a squash loses the ancestry). The slice then merges `origin/claude/av-main` and is verified again.
- Likely sync conflicts: Cargo.lock, THIRD-PARTY-NOTICES.md (regenerate), compile.rs, patch_engine.rs, audio.rs, callback.rs. For `golden_renders.txt` take master's.
- V1 is about to change `compile.rs`, `patch_engine.rs` and `registry.rs` for the drum kit, so sync often.
- The laptop builds one thing at a time, shared with V1: every cargo command goes through `flock /tmp/heavy-build.lock systemd-run --user --scope --slice=kabl.slice -p MemoryMax=10G -p MemorySwapMax=2G cargo +1.100.0 ... -j 4`. Never `cargo clean`, never a second target dir. Only the V1 coordinator clears the shared target dir.
- Cloud builders (Agent with `isolation: "remote"`) avoid that queue but have no display, GPU or audio.
- No Claude attribution or session links in commits, PRs or comments.
