# State 2026-12-04 (21, saved for clear)

## Goal
Make kabl easy to start, learn, understand and reuse, and bring it to Windows through VST3, without losing musical depth. Plan: `docs/ROADMAP.md` (canonical). 1.0 = Linux + Windows, CLAP + VST3 + standalone, with faces, composites and lessons L5-L8; macOS 1.1. Faces plan: `docs/composites/FACES.md`.

## Done
- Up to 12-01: faces slices 1-11, CB2-CB5, CI5 mapping #294, breadth composites Tone Stage #295 / Amp Env #296 / Dual Osc #297 / Stereo Sum #298, CM1a-e migration #299-#303 (render hashes unchanged), W6-W9c Windows (VST3, editor, installer, icon), W8b-d keys, MIDI M1/M2 #287/#288, Composites browser #292, L5 lessons 1-3. Detail: `git show 22b81734:docs/STATE.md`.
- 12-02: CP1 captures #304 merged (91e4a2d2; review minor: chrome_capture.rs:1950 bare index panics if face composite absent; migrated_rack test checks hit rects, not painted shapes). Defect list for Kosta in the #304 PR body.
- 12-02: Linux icon #305 (`claude/linux-icon`, head 2adefbd2): window icon 256 px -> 128 px (256 px = 65538 longs, over the 65536 `_NET_WM_ICON` read limit), `with_app_id("kabl")`, test; install.sh always refreshes icon cache (-f -t) + desktop db. Merged 0a525959 (review minor: install.sh:29 `touch "$icons"` unguarded under set -e). Follow-up minor: when gtk-update-icon-cache fails it leaves a temp `.icon-theme.cache` in hicolor; install.sh should remove it.
- 12-02: master 0a525959 (incl. #305) built and INSTALLED on Kosta's machine (`~/.local/bin/kabl-ui`, `~/.clap/kabl.clap`, desktop entry + hicolor icons). Uninstall: `.claude/tmp/install/kabl-1.0.0-linux-x86_64/install.sh --uninstall` (folder kept for that).

- 12-03: #311 lessons 4/5/7 merged 7034b5df (lessons 00-08 complete); #312 cue click morphs (unset = 4 beats), double-click jumps macros only (banks untouched), scripted renders use cues::launch_stored; merged f38a12de.
- 12-03: #309 CI5 slider merged c0b847e5; #310 ASIO (W11a) merged 88107ac7 by Kosta.
- 12-03: #307 decisions bundle merged 5c616ea9; #308 R1 acceptance doc merged af10a309 (§9-13 added).
- 12-03: #313 W10 Windows installer+zip in release merged 654e2ab9 (Kosta's gate edits 1cae04ca: linux timeout 150, version via env). master has no branch protection or rulesets.
- 12-03: #314 KeyLab mk3 pads launch cues 1-8 (double-tap 0.3 s = jump) + note learn (standalone and plugin) merged 146c1242. Review minor: app/midi.rs:71 tap path no request_repaint (other notes dropped up to ~50 ms after a learn); clap notes.rs:148 apply_midi runs CCs before notes within one 5 ms batch.
- 12-03: L6 lessons 6+8 #306 merged fe15b9c3 (review clean after 1 must-fix: lanes baselined at step entry).

- 12-04: #315 pad-minors (#314 review minors) merged by coordinator (verify ok, review clean, CI 12/12).

- 12-04: #316 Glue Bus capture scene merged 41b5b7ca (two-row layout, glue face pan (-704,-740); captures .claude/tmp/glue-scene-captures/, sent to Kosta). Review minor: bus Out cable grazes top of Duck display; kit-into-In guard is an assert in the generator, not a cargo test; cables cross other faces (Drum Kit, Clock labels).

- 12-04: #317 slot names b (always "Slot N: <target>") merged cf86416e. Review minor: no test of rescan count at instance start; VST3 rename unverified.

## In flight (12-04)
- `claude/expose-daw`: builder dispatched 12-04, brief `.claude/tmp/coord/brief-expose-daw.md` (PR 1 of 2: 1024 sticky slots, category setting, hidden flag; captures .claude/tmp/expose-daw-captures/). Builder BLOCKED once: engine overlay arrays fixed at 16 (patch_engine.rs:68, compile.rs:599; clap schedule.rs:171 automate per lane per block). Coordinator chose option a: scope widened (record --force) to crates/engine/src/{patch_engine,compile}.rs + crates/engine/tests/**: engine constant 1024, overlay re-applied on graph swap, automate only changed slots, golden renders bit-identical. Same builder resumed 12-04 in worktree .claude/worktrees/agent-a7478c26921181ecb. On restart: `nonslop status` for the branch; if builder gone and no PR, fresh builder with the brief (it already holds option a) + "continue from pushed commits". PR 2 after: "not exposed" hint + link (crates/ui).
- Worktrees to remove (merged; check clean first): agent-acfcdab8210b10f61, agent-a7cd34d59c0209c9f, agent-aca239fddc53dd21c (#315), agent-af8451584a88e4d0a + agent-a425249b6642c8d53 + agent-a3a6142dd001405ae (WIP, obsolete) (#316).
- #285 this state branch (never merged). #203 promo parked.

## Next (order; Kosta 12-02 "continue implementation until v1.0.0"; one LOCAL-building builder at a time, a docs/CI-only one may run alongside)
1. Kosta: KeyLab pad check list in #314 body (standalone + plugin note learn).
2. Slot names: Kosta to answer "slots a/b" (host automation names of the 16 slots: "Slot N" static vs showing bound target; needs vendor/nice-plug change).
- NEXT: slot-name captures of both variants (Kosta 12-02 asked to judge them).
5. Lesson 3 text says "Osc #2" (rack shows no ids): polish.
- v1.1 ideas (Kosta 12-03): performance timeline (record cue launches/macros/notes, replay, edit; standalone users; DAW covers it for plugin users).
6. CM2 corpus migration, one generator per PR (~7 PRs); needs Kosta to judge CP1 captures (regenerate them, send as files).
7. W10 Windows release job (+ VST logo check), W11a standalone ASIO (licence check first; required for 1.0), WA Kosta real-Windows pass.
8. rc.3 from master, R4 Kosta acceptance, R5 fixes + v1.0.0 tag.
9. Polish follow-ups: CP1 defect list (#304 body: cables over titles/labels, clipped "SEQUENCED PART + SUB", Lichen Random "BI" overflow, Willow Space label/pill overlap, rack gaps from stored positions); "IN" badge crowding; "No artwork" footer over cables; CI5 slider faint; #305 minor touch guard; WM_CLASS option A if icons still missing. Older minors: `git show 22b81734:docs/STATE.md` Next 5.

## Waiting on owner
- After rc.3: hold for Kosta before v1.0.0 (he may have more work).
- Open asks: "slots a/b" (after captures).
- Judge CP1 captures (not yet sent as files): worktree captures were in .claude/worktrees/agent-a592949798c370e7c/.claude/tmp/cp1/captures/.
- Check icons on his Unity desktop (reinstalled 12-02 with #305; log out/in for search). If still missing: WM_CLASS option A slice.
- Plug in KeyLab Essential mk3 (User 1) to confirm #288 map, and #314 pad checklist. KeyLab away until Mon 12-07 evening: do not ask before then.
- R4 acceptance; WA Windows pass.

## Decisions (Kosta)
- 12-04: mod wheel: engine has it (CC1 -> midi.in "wheel" port) but most patches (incl. Gantry) don't cable it. Kosta: "wheel 1, later" = cable the wheel to something musical per factory patch, content work, after 1.0-critical items. No default CC1->macro.
- 12-04: slots b ("names should reflect what is going on, MAXIMUM LEGIBILITY"): bound names always on, switch removed.
- 12-04: "Exposed to DAW" design (next slice after #317 merges): plugin declares 1024 slots always (IDs fixed; Kosta "be generous"; builder checks REAPER load with 1024, falls back to 512 only if a host chokes, report); per-patch multi-select categories (pins+macros, face controls on; advanced, seq/cue off) fill them; unused slots flagged hidden (DAW support varies: "check and try to make them happy, it is what it is"; if a host needs reload, the setting says so). Sticky slots: a target keeps its slot forever; category off = hidden + reserved, back on = same slot; new targets take first never-used slot; reusing a reserved slot only after a warning naming it; "free hidden slots" button with warning. Unexposed control in UI -> "Not exposed to DAW, check Exposed to DAW" with link that opens the setting. 2 PRs: (1) setting + 256 + fill + sticky + hidden, (2) not-exposed hint + link. Captures of dropdown and hint.
- 12-04: mid-morph cue behaviour stays as is (jump cue interrupts; morph cue respects). Cue redesign idea (sections > groups per part > alternative cues; cues below macros; Gantry as whole-song demo): Kosta ideating with a web agent; zip `.claude/tmp/cue-ideation/kabl-cue-ideation.zip`. 1.0 vs 1.1 open.
- 12-03: sample rate keep 1 kHz-768 kHz (no 384 cap); Glue Bus capture scenes fix; unmapped vertical slider without end labels accepted; 4-beat default cue morph ok; double-click keeps launch quantization; Arturia PDF deleted.
- 12-03: #314 pad notes option a: learned notes stored in the existing btn.<action> param as 2048 + ch*128 + note (no new param).
- 12-02: Linux WM_CLASS option C: accept `"", "kabl"` (eframe 0.35 leaves instance empty on X11); option A (x11rb + raw-window-handle, already in lockfile, ~15 lines) if icons still missing.
- 12-02: hold lifted: "continue implementation until v1.0.0". 7 decisions: CI5 slider fix; rename Env Amt -> Env Depth (Moog/Sequential use "Env Amount" = our port); Glue Bus duck -20 dB; remove legacy passthrough (unreleased, breaking OK); slot names = show captures of both; cap sample rate at 384 kHz instead of allowlisting the validator's 1234567.8 Hz; rc.3 yes, then hold for Kosta before tagging.
- Earlier decisions: `git show 22b81734:docs/STATE.md` (Decisions). Merge policy auto: coordinator merges when verify + review (current head) + CI green; gate-file PRs go to Kosta.

## Hard-won facts
- Shared target dir races: crates/ui/build.rs repacks factory sounds into $OUT_DIR/factory; browser.rs tests fail when another worktree builds kabl-ui concurrently; stale workspace rlibs seen too. CI unaffected. Candidate small fix slice.
- Project RAM: `systemctl --user set-property --runtime kabl.slice MemoryMax=12G MemorySwapMax=2G CPUQuota=800%` (whole project; recreate after reboot); all agent cargo under `systemd-run --user --scope --slice=kabl.slice`, -j 4.
- ASIO licence (12-03 check): SDK dual Steinberg/GPLv3-only; Windows ASIO binary GPLv3-only; never vendor SDK.
- Install from master: `git worktree add --detach .worktrees/install-master origin/master`; `ln -s /secondary/Programming/Github/kabl-target .worktrees/install-master/target` (package.sh hardcodes target/release); in it run `systemd-run --user --scope -p MemoryMax=10G -p MemorySwapMax=2G env OUT=<repo>/.claude/tmp/install packaging/linux/package.sh`; then `<OUT>/kabl-1.0.0-linux-x86_64/install.sh`; remove the symlink, `git worktree remove`.
- Kosta's ~/.local/share/icons/hicolor holds wine icons (110x58 dir): `gtk-update-icon-cache` there says "generated cache was invalid", writes no cache; GTK then scans dirs and finds kabl. Unity search needs a re-login.
- NEVER launch kabl-ui on Kosta's display (he objected 12-02): xvfb-run only, with PIPEWIRE_NODE/PULSE_SINK=kabl_agents. Session X11, Unity.
- `_NET_WM_ICON`: `xprop` truncates at 65536 longs; use `xprop -len 1000000` or python-xlib.
- Builds: shared target `/secondary/Programming/Github/kabl-target`, every cargo under systemd-run MemoryMax=10G; `cargo +1.99.0 test -p <crate>`. `nonslop slice verify` = slop + scope only; CI is the test gate.
- `nonslop status` lists ~200 legacy branches: filter `grep -E 'record (open|released|blocked)|PR #[0-9]+ open|DIRTY|UNPUSHED'`. Old DIRTY worktrees (eng-reaper-bench, golden-corpus, lesson-format-docs, presets-piece, readme-v1): leave alone.
- GitHub: PR body via `gh api -X PATCH .../pulls/N -F body=@file`; drafts need `gh pr ready`; `gh pr checks --watch` right after a push exits early.
- Reviewers/builders report via handback; a session end kills running builders (resume the branch, never redispatch).
