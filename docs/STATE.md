# State 2026-12-17

## Goal
Make kabl easy to start, learn, understand and reuse, and bring it to Windows (VST3, Microsoft Store), without losing musical depth. Plan: `docs/ROADMAP.md`. 1.0 = Linux + Windows, CLAP + VST3 + standalone + Store MSIX, faces, composites, lessons L5-L8; macOS 1.1.

## Done
- Up to 12-10: `git show origin/claude/state-1127d:docs/STATE.md` (state branch #285, never merged; superseded by this file).
- 12-11 (cloud threads): #352 cloud profile, #353-#359, #361, #362, #365 face Public controls button, #366 cable dimming.

- 12-12: #364 face IN/OUT cue merged (minor: "Out/L"/"In-L" keep cue, whitespace split). #369 Documents\kabl merged @286b74c1 (minors -> claude/paths-harden). #367 cloud profile auto merged @0bf4fc56.
- #363 MSIX Documents edition merged @d9edd4a0 (review minor; open minors for a later docs slice: PATHS.md:46 "nothing in %APPDATA% is used" false, migration reads it; stage.sh:59/61 README Log button described twice). CI parse fix: PowerShell `"$log:"` needs `${log}`.
- #370 paths hardening merged @8afc6bb2 (review minor; Windows clippy never run, CI windows builds+tests only).
- #371 default face stays inside its card merged @f38a3928 (review minor: default face never drew cables to scrolled-out ports, unchanged).
- 12-13: #373 windows CI timeout 75 merged @2de2a2e4. #368 Gantry seven composites merged @fd9485cf (Kosta: captures "ok I guess", merge without #373 update; review minor: jack labels touch at 54% zoom, gantry.rs:416).
- 12-13 park note #375 superseded by this file (12-17).
- Coordinator scratch (laptop): .claude/tmp/coord1212/ (briefs, ciwatch.sh <sha>..., this STATE draft). Agents: #368 builder a7cd401e, reviewer adb69e35 (#368), a73d9fa4 (#363).

## In flight (12-17: cloud coordinator thread; builds/listening/KeyLab on laptop session)
- #374 and #360 both wait on Kosta (asked 12-17): Corner Store lift/no lift; full-cut verdict (= Gantry accepted?).
- claude/preset-repack: PR #374 @5f182275, verify ok, review minor (unplaced helper hides moved modules in the flat-vs-migrated test; documented). Scope widened to crates/ui/tests/support/rack_rows.rs. CI green. Corner Store lift (moves Clock + seq part to row 2; no-lift = master) on private page https://claude.ai/artifact/TUXdWtacchUmEhnyj9h9k8; merge waits on Kosta's lift call.
- #360 Gantry video (draft) @8d3235e8: grouped-rack rough cut rendered (.claude/tmp/gv1213/r3/rough-cut.mp4, 31 s bars 31-48); verify ok, review minor. Shots frame composite faces (opening one not reachable from tools). Kosta to judge: Acid six cables now arrive as one cable into STAB card IN Acid, so "One knob, six destinations" shows one cable; split rack at 71 %. Follow-up UI candidates (half width 960 px): top-bar search icon overlaps "Sounds" tab; Perform labels wrap ("Playin", "Brea k", "Groo ve"); "Hat tone" crossed by cable. Shown to Kosta on private page https://claude.ai/artifact/A2h24uFfcXLuHEo3x8Q992 (12-13). Kosta 12-13 "Video ok so far": full cut rendered (206.6 s, 18 shots; master .claude/tmp/gv1213/full/gantry.mp4; song -19.95 LUFS, gain +3.29 dB); private page https://claude.ai/artifact/6vgCcLMBWR5rz4JxRwfJa8 (12-13), awaiting Kosta. Notes: whole-patch shots 2/16/17/18 small with margin; shot 14 spans whole rack. Follow-up: gantry_video.rs leaves ~207 MB scratch in /tmp tempdir (move under job dir). Merge of tooling PR after Kosta judges.


## Next (Kosta 12-17: kabl top priority; coding in cloud, builds on laptop)
1. Small fixes, no owner input: docs minors from #363 (PATHS.md:46, stage.sh:59/61); half-width UI (search icon over Sounds tab, Perform labels wrap mid-word); gantry.rs:416 jack labels at 54% zoom; gantry_video.rs tempdir under job dir (on #360).
2. Older queue: 8 piece presets on Gantry recipe (after Kosta accepts Gantry); CM2 migration (needs Kosta on CP1 captures). Mapping 3 already merged (fbf69fa8).

## Owner only (tags, releases, public)
- Nothing public (tags, releases, Store submission, video upload) without Kosta's yes.
- "Repair" on factory faces: no factory composite face has artwork (panel.dark/light null), so every one shows "Repair" (lib.rs ~6214, 6271). Options: accept; artwork slice (taste); or "Help" when no art and not broken. Not blocking.
- (decided 12-13: timeout 75, merged #373 @2de2a2e4)
- #365 question: cables to ports with no place on the face dock at the face's bottom centre; alternative: dock at the header button.

## Decisions (Kosta)
- 12-17: kabl unparked, top priority. Duet credit through Wed 12-23 (~$17/day for this thread). Cloud codes, PRs, reviews; laptop session thinkbook16-polished-breeze builds/tests/captures under `flock /tmp/heavy-build.lock`. One reviewer per PR, max 2 rounds.
- 12-13: "timeout 75": windows CI job limit 45 -> 75 (gate file, PR #373). #368 captures shown via private artifact https://claude.ai/artifact/6xuxmYNkwvuac8CHMe8BRp; awaiting "ok 368".
- 12-12: development resumes; several builders OK; every cargo/gradle build or test under `flock /tmp/heavy-build.lock` (laptop OOMs; Overgrown/nonslop coordinators share it). Local root .nonslop.toml: `[slice] max_in_flight = 3` + flock rule note. CI waits: one background `gh run watch` script (.claude/tmp/coord1212/ciwatch.sh), no polling.
- 12-11: "Yes, merge all": gate-file PRs merge under the normal rule (verify + clean/minor review at head + CI green). Windows user data moves to Documents\kabl (#369) instead of AppData for MSIX sharing. Minors batch pick 1 = #364.
- Earlier: `git show origin/claude/state-1127d:docs/STATE.md` Decisions.

## Hard-won facts
- CP1 (#304) defects re-checked 12-13 by builder on master f38a3928: title elision (9000f90a), Random BI clip (908385ad), Space Feedback-mod vs Out jack (no overlap) all fixed; Pre-delay/Echo "covered" = knob hover value pill (routing.rs ~1286) caught mid-fade in captures, by design. Slice cp1-polish closed. Before-captures .claude/tmp/cp1polish/.
- Root checkout master is ~900 commits stale; its .nonslop.toml is a local untracked copy. Use origin/master and worktrees.
- Cargo: `flock /tmp/heavy-build.lock systemd-run --user --scope --slice=kabl.slice -p MemoryMax=10G -p MemorySwapMax=2G cargo +1.100.0 ...`, CARGO_TARGET_DIR=/secondary/Programming/Github/kabl-target, tests per target `-p kabl-ui --test <name> -j 4`.
- Cloud-thread PRs: update with `gh api -X PUT repos/stcksmsh/kabl/pulls/N/update-branch`. `windows` job gets cancelled when superseded: rerun after update.
- CI `windows` job (ci.yml, timeout-minutes 45) runs ~31 min warm, but a cache-miss build (15 min) plus a slow factory_levels_hold_the_target (512-831 s) hits 45 and shows as "cancelled", not timed out (#370, 12-12). Rerun with `gh run rerun <run> --failed`; raising the timeout is a gate change and needs Kosta.
- `nonslop status` filter: `grep -E 'record (open|released|blocked)|PR #[0-9]+ (open|draft)|DIRTY|UNPUSHED'`. Old DIRTY worktrees (eng-reaper-bench, golden-corpus, lesson-format-docs, presets-piece, readme-v1): leave alone.
