# State 2026-12-18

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
- Coordinator scratch (laptop): .claude/tmp/coord1212/ (12-12/13 briefs, ciwatch.sh). Cloud thread scratch: .claude/tmp/c1217/ (its container only). Agents: #368 builder a7cd401e, reviewer adb69e35 (#368), a73d9fa4 (#363).

- 12-17 (cloud thread): #374 preset repack merged; #378 Gantry video tool merged (supersedes draft #360, closed); #380 i18n base; #381 cable stubs; #382 Weblate stubs.
- 12-18 (laptop coordinator): #384 README Translations/Weblate section @ab28661d (for Weblate Libre hosting request, sent by Kosta). #386 PATHS.md/msix stage.sh minors from #363 @7f547274 (minor: PATHS.md:46 over wrap width). #387 Gantry jack boxes 84->70 px @339cd8c5, render bit-identical (minor: test comment "4 screen px" means 16 design px; "IN Stab level" ellipsizes at min zoom). #388 half-width top bar + Perform @06ad950d (minor: perform_view.rs:94 duplicates scene_pad's "Playing"/"Queued"; :1228 stale 8-column comment). Scratch .claude/tmp/coord1218/. #390 review minors cleared @032f06ad (one must-fix round).
- Commit/PR attribution: no `Claude-Session:` line either (Kosta's global rule overrides the harness); #384's merged commit still carries one.

## In flight
- Hat tone (#393) PARKED 12-18: no placement-only layout clears it without crossing another label (1080 indent combos + per-object search; best adds "IN Kick level"). Gantry has ~226 label crossings over 10 views (5 selections x 960/1920); fix belongs in rack cable drawing (#379 or follow-up). Reviewer's counting harness `zz_count` in .claude/tmp/rev393/wt (uncommitted; hook kept the worktree).
- #379 rack-legibility spike (draft, KABL_RACK_VARIANT): taste call for Kosta on captures. #383 Weblate translations (bot).

## Next
1. Cable/label crossings in the rack (after Kosta's #379 call): a drawing-side fix, measured with the zz_count harness. Status bar fit merged #392 @7943e5be. 12-18 review minors cleared by #390 @032f06ad.
2. Older queue: 8 piece presets on Gantry recipe (after Kosta accepts Gantry); CM2 migration (needs Kosta on CP1 captures). Mapping 3 already merged (fbf69fa8).

## Owner only (tags, releases, public)
- Nothing public (tags, releases, Store submission, video upload) without Kosta's yes.
- "Repair" on factory faces: no factory composite face has artwork (panel.dark/light null), so every one shows "Repair" (lib.rs ~6214, 6271). Options: accept; artwork slice (taste); or "Help" when no art and not broken. Not blocking.
- #365 question: cables to ports with no place on the face dock at the face's bottom centre; alternative: dock at the header button.

## Decisions (Kosta)
- 12-18: #392 accepted: at 960 px the status bar hides "Out" label, peak dB readout, audio message; MIDI name shows "…" (hover for name). Laptop max_in_flight is 1 when run from a worktree (origin .nonslop.toml).
- 12-18: laptop session is coordinator ("continue"). #388 accepted as captured: at 960 px the top bar hides zoom -/%/+ (wheel and Fit still zoom), Perform shows fewer cue columns (6 for Gantry) so no label breaks mid-word.
- 12-17: kabl unparked, top priority. Duet credit through Wed 12-23 (~$17/day for this thread). Cloud codes, PRs, reviews; laptop session thinkbook16-polished-breeze builds/tests/captures under `flock /tmp/heavy-build.lock`. One reviewer per PR, max 2 rounds.
- 12-13: "timeout 75": windows CI job limit 45 -> 75 (gate file, PR #373).
- 12-12: development resumes; several builders OK; every cargo/gradle build or test under `flock /tmp/heavy-build.lock` (laptop OOMs; Overgrown/nonslop coordinators share it). Local root .nonslop.toml: `[slice] max_in_flight = 3` + flock rule note. CI waits: one background `gh run watch` script (.claude/tmp/coord1212/ciwatch.sh), no polling.
- 12-11: "Yes, merge all": gate-file PRs merge under the normal rule (verify + clean/minor review at head + CI green). Windows user data moves to Documents\kabl (#369) instead of AppData for MSIX sharing. Minors batch pick 1 = #364.
- Earlier: `git show origin/claude/state-1127d:docs/STATE.md` Decisions.

## Hard-won facts
- CP1 (#304) defects re-checked 12-13 by builder on master f38a3928: title elision (9000f90a), Random BI clip (908385ad), Space Feedback-mod vs Out jack (no overlap) all fixed; Pre-delay/Echo "covered" = knob hover value pill (routing.rs ~1286) caught mid-fade in captures, by design. Slice cp1-polish closed. Before-captures .claude/tmp/cp1polish/.
- Root checkout master is ~900 commits stale; its .nonslop.toml is a local untracked copy. Use origin/master and worktrees.
- Cargo: `flock /tmp/heavy-build.lock systemd-run --user --scope --slice=kabl.slice -p MemoryMax=10G -p MemorySwapMax=2G cargo +1.100.0 ...`, CARGO_TARGET_DIR=/secondary/Programming/Github/kabl-target, tests per target `-p kabl-ui --test <name> -j 4`.
- Cloud-thread PRs: update with `gh api -X PUT repos/stcksmsh/kabl/pulls/N/update-branch`. `windows` job gets cancelled when superseded: rerun after update.
- CI `windows` job (ci.yml, timeout-minutes 75 since #373) runs ~31 min warm, but a cache-miss build (15 min) plus a slow factory_levels_hold_the_target (512-831 s) hit the old 45-minute limit and showed as "cancelled", not timed out (#370, 12-12). Rerun with `gh api -X POST repos/stcksmsh/kabl/actions/runs/<run>/rerun-failed-jobs`.
- `nonslop status` filter: `grep -E 'record (open|released|blocked)|PR #[0-9]+ (open|draft)|DIRTY|UNPUSHED'`. Old DIRTY worktrees (eng-reaper-bench, golden-corpus, lesson-format-docs, presets-piece, readme-v1): leave alone.
