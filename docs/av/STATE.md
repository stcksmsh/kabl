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
- `claude/av-visual` (first visuals window, separate process `kabl-visual`): PR #419 @59296275, review 1 must-fix (lost GPU device swallowed). Fresh builder of this session on it since 12-21, list in `.claude/tmp/av-visual/findings-1.md`. The V1 session's builder is stopped. After its report: merge `claude/av-main` in, verify, diff-only review since 59296275. Clips of both looks are in `.claude/tmp/av-visual/`.
- `claude/av-docs-2` (this folder): PR #418 @a1cf8294, verify ok, review minor, CI running. The minors are fixed in the local files and go in with the next state PR (left: `shoot.sh` hardcodes a browser path).
- V1 holds its master merges until #416 is in, at the latest until 23:00 UTC on 12-21. Tell the "Kabl" session the moment it merges. #418 then needs `claude/av-main` merged in and new CI; add the later docs/av edits, PILLARS.md, SPEC-D.md and d-planes to it at the same time (re-verify, re-review).
- `claude/av-bus` (engine to visuals data feed): PR #416 @b5ef33e9 (`claude/av-main` merged in), verify ok, review minor (all items run and passed), CI running. The three minors are `docs/av/briefs/av-bus-start.md`, a slice to run after this merges and before av-live. Its builder is gone: send findings to a fresh builder with the brief and the branch name. From its report:
  - The ring adds 10.33 us to the composition patch's median block (limit 27), measured on a busy machine; the p99.9 numbers are less certain.
  - `telemetry()` can free an old ring whose consumer is gone, so av-live must call it off the audio thread.
  - An engine reset sends a new Table; the first step after a new table sends no Step record; a gate already high when a graph is swapped in counts in `held` and is not a GateOn.
- `claude/shape-proof`: builder dispatched 12-21, brief `docs/av/briefs/shape-proof.md`. Proves the smallest pillar (one curve heard and seen). Its clip goes to Kosta: he judges A, B, C blind. If he cannot tell or does not care, pillars shrink to through-wires.
- Concept D (`docs/av/concepts/d-planes/`, 9 PNGs) and its learning layer (`d-planes/learn/learning.md`, 5 PNGs: lessons 09 to 14 on today's engine, Explain on a wire, "Why is it black?") were sent to Kosta 12-21. Designers' own verdict: tilted Both is a teaching and turning view, not a workspace; the dimmed other plane misleads on a full rack (show only what is connected to the selection); shared positions are the unsolved part. planes-proof got both ideas as switches.
- `docs/av/PILLARS.md`: the two-way study. Advice: audio thread owns a pillar's state, the picture reads a copy and pushes latched values; pixels stay on the picture side; keep the separate process and let it also paint previews; section 3 lists six changes for av-live; order of work in section 6. Its latencies are estimates.
- The two looks (lattice, rings) test the renderer, they are not the V2 design: say so when showing them. V1 gives a quiet machine for av-live with 30 minutes' notice.
- av-bus merges first; av-visual then merges `claude/av-main` and regenerates THIRD-PARTY-NOTICES.md.
- CI never builds or tests `--features av`; av-bus-start adds that step. Timing runs need `taskset` to one core, or the numbers are noise.

## Next
0. `docs/av/` goes to `claude/av-main` through `claude/av-docs-2`. The concept PNGs are git-ignored and stay on this disk only.
1. Concept D follow-ups, all started 12-21 after his answer: `claude/planes-proof` (clickable prototype, Both-view variants behind a switch, ten-pillar stress; he tries it by hand), a designer on the learning layer (`docs/av/concepts/d-planes/learn/`), and a V1 UI audit from real captures (`docs/av/V1-UI-AUDIT.md`; fixes belong to the V1 session). No V2 editor UI in kabl-ui before he has tried the prototype.
2. `docs/av/briefs/av-bus-start.md`, then `av-live.md` after applying section 3 of `docs/av/PILLARS.md` (two-way). The shader-hang run in it can freeze Kosta's desktop: ask him first.
3. Later slices only once the UI is chosen. `docs/av-audit/KABL_V2_PLAN.md` lines 43, 88 and 95 (node view as a second view of the same patch, bindings inspector) are out of date.

## Open questions for Kosta (none blocking the slices in flight)
- Concept D, after he has tried planes-proof: may `Both` become the turning motion (tap or hold `V`) plus a flat split; may the other plane show only what is connected (his words were that it is never simply gone); first run on a piece with a picture or sound first; one Output pillar; Macros as a pillar; pillars fixed in the rack. Recommended yes to all, picture-first for the first run.
- Which two looks come first (planner: lattice and rings), and which piece for the live test.
- A 240 fps phone video to measure true latency.
- Do all visuals ship as V2 (recommended), or does V1.1 still get first visuals?

## Decisions (Kosta)
- 12-21, on concept D: "Overall the idea is what I had in mind, and it looks nice". Doubts: is it doable with a tight, usable UI; the tilted "Both" view and the pillars in it look "unusable somewhat". V2 must have learning elements like V1. He wants to hear where V1's UI/UX needs touch-ups, replacements or rethinks. The three sub-questions (one Output pillar, Macros as pillar, pillars fixed in the rack) are not answered.
- 12-21, direction: kabl V2 is one true AV synth, "its own suite", "one program"; not audio that drives a video, "not video bolted on top as a visualizer". A alone is rejected: "two separate tabs ... isn't my idea". His picture: two parallel planes stacked on each other, one audio, one visual. Some modules are pillars through both, with inputs and outputs on both sides and joint compute or state. Pillars are not mandatory: an ADSR on the audio plane can also just be piped into video. He called the details "unsure".
- 12-21: V2 is fully separate from V1: own repo copy, own branch line, own agent. UI/UX design comes first.
- 12-21: Usage is doubled until Tuesday 12-22, then resets: use as much as possible, in parallel.
- Nothing public (tags, releases, videos) without him. He alone accepts work as finished.

## Hard-won facts
- The merge guard compares a PR with GitHub's default branch, `master`. A V2 PR that lacks master's current tip is refused. Take master in through a branch `av-sync/<date>` cut from `origin/claude/av-main`, `git merge origin/master`, PR to `claude/av-main`, merged with a merge commit and never squashed (a squash loses the ancestry). The slice then merges `origin/claude/av-main` and is verified again.
- Likely sync conflicts: Cargo.lock, THIRD-PARTY-NOTICES.md (regenerate), compile.rs, patch_engine.rs, audio.rs, callback.rs. For `golden_renders.txt` take master's.
- V1 is about to change `compile.rs`, `patch_engine.rs` and `registry.rs` for the drum kit, so sync often.
- Builds share the laptop with V1 (Kosta 12-21, nonslop 0.2.109): every cargo command goes through `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4`. Never `cargo clean`, never a second target dir. Only the V1 coordinator clears the shared target dir.
- Cloud builders (Agent with `isolation: "remote"`) avoid that queue but have no display, GPU or audio.
- No Claude attribution or session links in commits, PRs or comments.
- Stale builds (found by V1, 12-21 22:10 UTC): the shared target dir can give one checkout another checkout's compiled code, since cargo decides by file time. A fresh worktree's first build is safe (inferred: its files are newer). Otherwise `git ls-files -z '*.rs' | xargs -0 touch` right before a local run, and trust CI. A target dir per checkout needs Kosta's OK; V1 asked him 12-21, mirror his answer.
