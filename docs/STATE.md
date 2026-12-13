# State 2026-12-13

## Goal
Make kabl easy to start, learn, understand and reuse, and bring it to Windows (VST3, Microsoft Store), without losing musical depth. Plan: `docs/ROADMAP.md`. 1.0 = Linux + Windows, CLAP + VST3 + standalone + Store MSIX, faces, composites, lessons L5-L8; macOS 1.1.

## Done
- Up to 12-10: `git show origin/claude/state-1127d:docs/STATE.md` (state branch #285, never merged; superseded by this file).
- 12-11 (cloud threads): #352 cloud profile, #353-#359, #361, #362, #365 face Public controls button, #366 cable dimming.

- 12-12: #364 face IN/OUT cue merged (minor: "Out/L"/"In-L" keep cue, whitespace split). #369 Documents\kabl merged @286b74c1 (minors -> claude/paths-harden). #367 cloud profile auto merged @0bf4fc56.
- #363 MSIX Documents edition merged @d9edd4a0 (review minor; open minors for a later docs slice: PATHS.md:46 "nothing in %APPDATA% is used" false, migration reads it; stage.sh:59/61 README Log button described twice). CI parse fix: PowerShell `"$log:"` needs `${log}`.
- #370 paths hardening merged @8afc6bb2 (review minor; Windows clippy never run, CI windows builds+tests only).
- #371 default face stays inside its card merged @f38a3928 (review minor: default face never drew cables to scrolled-out ports, unchanged).
- Coordinator scratch: .claude/tmp/coord1212/ (briefs, ciwatch.sh <sha>..., this STATE draft). Agents: #368 builder a7cd401e, reviewer adb69e35 (#368), a73d9fa4 (#363).

## In flight
- claude/cp1-polish: 5 CP1 face defects (brief .claude/tmp/coord1212/brief-cp1-polish.md), opus builder a2017ef9 dispatched 12-13.
- #368 Gantry seven composites @3e79fce7 (master merged into ac2ce562, review minor there: jack labels touch at 54% zoom, gantry.rs:416). Authored faces, 4 rows, help texts; render_hash 6ade7cdf6a385fd1. WAITS FOR KOSTA's ok on captures .claude/tmp/b368/gantry-rack-3/ (vs gantry-rack/). CI running.

## Next (Kosta 12-12: resume in this order; several builders OK)
1. Preset repack: commit 63163485 on claude/project-thread-lgm625 (Laundromat/Balcony/Corner Store rows pack left; overlaps #368 on piece.rs, MIGRATION.md: after #368). Open owner question: Corner Store lifts its y=620 items onto row 1's end.
2. #360 Gantry video (draft, round 2 rough cut): continue to full length after #368 (grouped rack).
3. Older queue: 8 piece presets on Gantry recipe (after Kosta accepts Gantry); CM2 migration (needs Kosta on CP1 captures). Mapping 3 already merged (fbf69fa8).

## Owner only (tags, releases, public)
- Nothing public (tags, releases, Store submission, video upload) without Kosta's yes.
- "Repair" on factory faces: no factory composite face has artwork (panel.dark/light null), so every one shows "Repair" (lib.rs ~6214, 6271). Options: accept; artwork slice (taste); or "Help" when no art and not broken. Not blocking.
- #365 question: cables to ports with no place on the face dock at the face's bottom centre; alternative: dock at the header button.

## Decisions (Kosta)
- 12-12: development resumes; several builders OK; every cargo/gradle build or test under `flock /tmp/heavy-build.lock` (laptop OOMs; Overgrown/nonslop coordinators share it). Local root .nonslop.toml: `[slice] max_in_flight = 3` + flock rule note. CI waits: one background `gh run watch` script (.claude/tmp/coord1212/ciwatch.sh), no polling.
- 12-11: "Yes, merge all": gate-file PRs merge under the normal rule (verify + clean/minor review at head + CI green). Windows user data moves to Documents\kabl (#369) instead of AppData for MSIX sharing. Minors batch pick 1 = #364.
- Earlier: `git show origin/claude/state-1127d:docs/STATE.md` Decisions.

## Hard-won facts
- Root checkout master is ~900 commits stale; its .nonslop.toml is a local untracked copy. Use origin/master and worktrees.
- Cargo: `flock /tmp/heavy-build.lock systemd-run --user --scope --slice=kabl.slice -p MemoryMax=10G -p MemorySwapMax=2G cargo +1.100.0 ...`, CARGO_TARGET_DIR=/secondary/Programming/Github/kabl-target, tests per target `-p kabl-ui --test <name> -j 4`.
- Cloud-thread PRs: update with `gh api -X PUT repos/stcksmsh/kabl/pulls/N/update-branch`. `windows` job gets cancelled when superseded: rerun after update.
- CI `windows` job (ci.yml, timeout-minutes 45) runs ~31 min warm, but a cache-miss build (15 min) plus a slow factory_levels_hold_the_target (512-831 s) hits 45 and shows as "cancelled", not timed out (#370, 12-12). Rerun with `gh run rerun <run> --failed`; raising the timeout is a gate change and needs Kosta.
- `nonslop status` filter: `grep -E 'record (open|released|blocked)|PR #[0-9]+ (open|draft)|DIRTY|UNPUSHED'`. Old DIRTY worktrees (eng-reaper-bench, golden-corpus, lesson-format-docs, presets-piece, readme-v1): leave alone.
