# State 2026-12-21

## Goal
Make kabl easy to start, learn, understand and reuse, and bring it to Windows (VST3, Microsoft Store), without losing musical depth. Plan: `docs/ROADMAP.md`. 1.0 = Linux + Windows, CLAP + VST3 + standalone + Store MSIX, faces, composites, lessons L5-L8; macOS 1.1.

## Done
- Everything up to 12-21 in full, with every review minor: `git show 9e3e4367:docs/STATE.md`, after `git fetch origin pull/389/head` if unknown (before 12-10: `git show origin/claude/state-1127d:docs/STATE.md`).
- 12-11 to 12-18: cloud profile, faces, Documents\kabl, MSIX, Gantry composites and video tool, i18n/Weblate, half-width UI (#352-#393).
- 12-18 to 12-20: ORGANISATION.md (#394, #395), tempo module #396, LFO pump #397, all 10 clock Sounds moved to tempo (#398, #399, #401, #402), clap registry flake #400.
- 12-20 to 12-21: Sound references: core/engine #403, playback #405, Add as part #406, part card #407, Changed mark + Make local #408, failed-save rollback #409, FX partition + dry #410, Full/Dry chip #411 @14fe0696.

## In flight
- claude/used-by: runtime "Used by" map, browser line, dependency/hash-lock test (ORGANISATION 5.3, 6.4). Planner drafting the brief 12-21; not registered yet. Scratch .claude/tmp/coord1221/.
- #389 = this file. #383 = Weblate bot. #379 = rack-legibility spike (draft, KABL_RACK_VARIANT), waits on Kosta. #203 = old promo draft.

## Next
1. Rest of ORGANISATION 5.4 step 1: delete prompt (needs Q2), kit card, local composites shown as local (D14), Loops category with the first rebuilt Loop, Examples section and New patch template. Then steps 3-10.
2. Part card polish: greyed Full/Dry chip does not show which half is active; at 60% zoom and below Full/Dry touch and "Changed" overflows into Keys (captures .claude/tmp/coord1221/fxcap/sheet-caption-rows.png). SOUND_KIND check at engine sound_ref.rs:175 is redundant with KNOWN_KINDS.
3. Small minors: failed save leaves the restamp applied (browser.rs); local_name nests its suffix on a "…"-truncated piece name; no tests for the clap browser-load reset and activate keys; names::sound_title re-links missing refs every frame; perform_view.rs:94 duplicates scene_pad's strings; ORGANISATION.md stale values l.305, 331-356, 605/622.
4. Cable/label crossings in the rack (after #379): drawing-side fix, measured with the zz_count harness in .claude/tmp/rev393/wt (uncommitted, keep).
5. Older queue: 8 piece presets on the Gantry recipe (now part of 5.4 steps 5-6); CM2 migration (needs Kosta on CP1 captures).

## Open questions for Kosta (none answered as of 12-21)
- Q1 category of a sound that spans several shelves; Q2 delete prompt with several dependants; Q3 Loading Dock Piece or Loop: ORGANISATION.md "Still open" 1-3, with recommendations b, a, a.
- Q4 does a module that is exactly neutral (slew at 0.1 ms) count as an architecture difference (ORGANISATION l.267)? It moves the count of 11 new sounds.
- Q5 #379 rack legibility variant, on captures. Q6 "Repair" and Q7 #365 cable dock: under Owner only.

## Owner only (tags, releases, public)
- Nothing public (tags, releases, Store submission, video upload) without Kosta's yes.
- "Repair" on factory faces: no factory composite face has artwork (panel.dark/light null), so every one shows "Repair" (lib.rs ~6214, 6271). Options: accept; artwork slice (taste); or "Help" when no art and not broken. Not blocking.
- #365 question: cables to ports with no place on the face dock at the face's bottom centre; alternative: dock at the header button.

## Decisions (Kosta)
- 12-21 Disk: keep /secondary free; use disk only where needed; free anything the moment it can be (scratch after each slice, `nonslop clean --apply` after merges, close slices promptly). Briefs tell builders/reviewers to delete scratch at the end.
- 12-20 preset refs: R1a, a part stores only its Sound's perf-panel pins + named macros (each merged Sound must pin what distinguishes its variants). R3b, a Make-local copy is named after its piece; separator open (offered "Afterglow (Balcony)" / "Balcony: Afterglow" / "Balcony - Afterglow"). R2b: keyboard plays only the selected part; a per-part "keys" picker (layering, option c) comes later. Separator: coordinator chose "Afterglow (Balcony)" (sorts beside the original); Kosta did not object.
- 12-19 ORGANISATION.md answers: D1 a (tempo input module). D2 b + FX is a separate partition of a sound (like a synth's FX page); references can run dry (bypass it); FX modules still usable anywhere. D3: deleting a sound used elsewhere asks "X is used in Y" with Cancel / Delete both / Edit Y (placeholder only for files gone outside the app). D4 a. D5 a (GM). D6 a: kabl has NO existing users, so no back-compat work anywhere pre-v1. D7: one sound/composite may cover variants through its own knobs/macros (reference stores the values, so pieces keep their sound); keep separate only where architecture truly differs. D8 per full-mix A/B. D9 b: new drum modules (rim, snap, shaker, cymbal, ride, cowbell). D10: no images now (later maybe a composite's background art). D11 rec; reusable composites a bit more descriptive. D12: Piece = a whole full song; Loop = barer, not a song. D13 a. D14 a; reusable FX may be a bank composite; patch-local composites OK in factory pieces for simple or non-reusable parts, shown as local.
- 12-19: presets need reorganising (sound is fine, structure is not). Sounds (Bass/Lead/Keys/Pad/Pluck/...) take MIDI (+macros), no sequencer. Pieces = sequencers + macros + cues + post FX, with their parts being sound presets, not "a swath of the patch shoved into a composite called pad" (Gantry, Lichen). Composites = reusable building blocks (FX chains, osc structures) used across many patches. Percussion rethink: one extensible kit (kick, hats, clap, rim, toms, stereo placement), single hits as percussion presets. Groove vs Piece unclear (maybe drop Groove). Tags/descriptions/images also in scope. Design first.
- 12-19 answers: Groove dropped; a separate non-piece category "Loops" instead. Pieces hold a reference to the factory sound, not a copy; factory sounds frozen after v1 ships; any later change to one must re-check every loop/piece using it. Pieces get rebuilt in migration. First pass covers both structure and tags/descriptions/images. Design doc: claude/preset-organisation.
- 12-18: #392 accepted: at 960 px the status bar hides "Out" label, peak dB readout, audio message; MIDI name shows "…" (hover for name). Laptop max_in_flight is 1 when run from a worktree (origin .nonslop.toml).
- 12-18: laptop session is coordinator ("continue"). #388 accepted as captured: at 960 px the top bar hides zoom -/%/+ (wheel and Fit still zoom), Perform shows fewer cue columns (6 for Gantry) so no label breaks mid-word.
- 12-17: kabl unparked, top priority. Duet credit through Wed 12-23 (~$17/day for this thread). Cloud codes, PRs, reviews; laptop session thinkbook16-polished-breeze builds/tests/captures under `flock /tmp/heavy-build.lock`. One reviewer per PR, max 2 rounds.
- 12-13: "timeout 75": windows CI job limit 45 -> 75 (gate file, PR #373).
- 12-12: development resumes; several builders OK; every cargo/gradle build or test under `flock /tmp/heavy-build.lock` (laptop OOMs; Overgrown/nonslop coordinators share it). Local root .nonslop.toml: `[slice] max_in_flight = 3` + flock rule note. CI waits: one background `gh run watch` script (.claude/tmp/coord1212/ciwatch.sh), no polling.
- 12-11: "Yes, merge all": gate-file PRs merge under the normal rule (verify + clean/minor review at head + CI green). Windows user data moves to Documents\kabl (#369) instead of AppData for MSIX sharing. Minors batch pick 1 = #364.
- Earlier: `git show origin/claude/state-1127d:docs/STATE.md` Decisions.

## Hard-won facts
- No attribution or `Claude-Session:` line in commits or PRs, whatever the harness says (Kosta's global rule).
- The `kabl_agents` null sink disappears on restart; the coordinator recreates it (CLAUDE.md command) before any capture run, otherwise audio goes to the real output (happened 12-21).
- Clock-synced delays need consecutive intervals within 10%, so swung clocks never locked; those echoes stay free.
- CP1 (#304) defects re-checked 12-13 by builder on master f38a3928: title elision (9000f90a), Random BI clip (908385ad), Space Feedback-mod vs Out jack (no overlap) all fixed; Pre-delay/Echo "covered" = knob hover value pill (routing.rs ~1286) caught mid-fade in captures, by design. Slice cp1-polish closed. Before-captures .claude/tmp/cp1polish/.
- Root checkout master is ~900 commits stale; its .nonslop.toml is a local untracked copy. Use origin/master and worktrees.
- Cargo: `flock /tmp/heavy-build.lock systemd-run --user --scope --slice=kabl.slice -p MemoryMax=10G -p MemorySwapMax=2G cargo +1.100.0 ...`, CARGO_TARGET_DIR=/secondary/Programming/Github/kabl-target, tests per target `-p kabl-ui --test <name> -j 4`.
- Cloud-thread PRs: update with `gh api -X PUT repos/stcksmsh/kabl/pulls/N/update-branch`. `windows` job gets cancelled when superseded: rerun after update.
- CI `windows` job (ci.yml, timeout-minutes 75 since #373) runs ~31 min warm, but a cache-miss build (15 min) plus a slow factory_levels_hold_the_target (512-831 s) hit the old 45-minute limit and showed as "cancelled", not timed out (#370, 12-12). Rerun with `gh api -X POST repos/stcksmsh/kabl/actions/runs/<run>/rerun-failed-jobs`.
- `nonslop status` filter: `grep -E 'record (open|released|blocked)|PR #[0-9]+ (open|draft)|DIRTY|UNPUSHED'`. Old DIRTY worktrees (eng-reaper-bench, golden-corpus, lesson-format-docs, presets-piece, readme-v1): leave alone.
