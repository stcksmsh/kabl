# State 2026-12-03 (18)

## Goal
Make kabl easy to start, learn, understand and reuse, and bring it to Windows through VST3, without losing musical depth. Plan: `docs/ROADMAP.md` (canonical). 1.0 = Linux + Windows, CLAP + VST3 + standalone, with faces, composites and lessons L5-L8; macOS 1.1. Faces plan: `docs/composites/FACES.md`.

## Done
- Up to 12-01: faces slices 1-11, CB2-CB5, CI5 mapping #294, breadth composites Tone Stage #295 / Amp Env #296 / Dual Osc #297 / Stereo Sum #298, CM1a-e migration #299-#303 (render hashes unchanged), W6-W9c Windows (VST3, editor, installer, icon), W8b-d keys, MIDI M1/M2 #287/#288, Composites browser #292, L5 lessons 1-3. Detail: `git show 22b81734:docs/STATE.md`.
- 12-02: CP1 captures #304 merged (91e4a2d2; review minor: chrome_capture.rs:1950 bare index panics if face composite absent; migrated_rack test checks hit rects, not painted shapes). Defect list for Kosta in the #304 PR body.
- 12-02: Linux icon #305 (`claude/linux-icon`, head 2adefbd2): window icon 256 px -> 128 px (256 px = 65538 longs, over the 65536 `_NET_WM_ICON` read limit), `with_app_id("kabl")`, test; install.sh always refreshes icon cache (-f -t) + desktop db. Merged 0a525959 (review minor: install.sh:29 `touch "$icons"` unguarded under set -e). Follow-up minor: when gtk-update-icon-cache fails it leaves a temp `.icon-theme.cache` in hicolor; install.sh should remove it.
- 12-02: master 0a525959 (incl. #305) built and INSTALLED on Kosta's machine (`~/.local/bin/kabl-ui`, `~/.clap/kabl.clap`, desktop entry + hicolor icons). Uninstall: `.claude/tmp/install/kabl-1.0.0-linux-x86_64/install.sh --uninstall` (folder kept for that).

## In flight
- L6 lessons 6+8: `claude/l6-lessons`, draft #306, builder fixing review must-fix round 1 (AutomationTarget/automation_moved must baseline lanes at step entry; default clap slots already hold macros). Brief .claude/tmp/coord1202/brief-l6.md. Captures .claude/tmp/l6b/cap/.
- #285 this state branch: open, never merged by design (state lives here).
- #203 promo v2: parked.

## Next (order; Kosta 12-02 "continue implementation until v1.0.0", hold lifted; one builder at a time)
1. Sample-rate cap 384 kHz (refuse above); re-run VST3 validator, drop the one-failure allowlist if a clean refusal passes.
2. Decision bundle: knob "Env Amt" -> "Env Depth"; Glue Bus duck -20 dB (golden change intended); remove legacy input passthrough.
3. CI5 slider fix (print range ends, stronger track).
4. Slot names: variant with descriptive slot names on one composite vs "Slot N", captures side by side for Kosta.
5. L7+L8 lessons as one slice.
6. CM2 corpus migration, one generator per PR (~7 PRs); needs Kosta to judge CP1 captures (regenerate them, send as files).
7. W10 Windows release job (+ VST logo check), W11a standalone ASIO (licence check first; required for 1.0), WA Kosta real-Windows pass.
8. R1 acceptance doc, rc.3 from master, R4 Kosta acceptance, R5 fixes + v1.0.0 tag.
9. Polish follow-ups: CP1 defect list (#304 body: cables over titles/labels, clipped "SEQUENCED PART + SUB", Lichen Random "BI" overflow, Willow Space label/pill overlap, rack gaps from stored positions); "IN" badge crowding; "No artwork" footer over cables; CI5 slider faint; #305 minor touch guard; WM_CLASS option A if icons still missing. Older minors: `git show 22b81734:docs/STATE.md` Next 5.

## Waiting on owner
- After rc.3: hold for Kosta before v1.0.0 (he may have more work).
- Judge CP1 captures (not yet sent as files): worktree captures were in .claude/worktrees/agent-a592949798c370e7c/.claude/tmp/cp1/captures/.
- Check icons on his Unity desktop (reinstalled 12-02 with #305; log out/in for search). If still missing: WM_CLASS option A slice.
- Plug in KeyLab Essential mk3 (User 1) to confirm #288 map.
- R4 acceptance; WA Windows pass.

## Decisions (Kosta)
- 12-02: Linux WM_CLASS option C: accept `"", "kabl"` (eframe 0.35 leaves instance empty on X11); option A (x11rb + raw-window-handle, already in lockfile, ~15 lines) if icons still missing.
- 12-02: hold lifted: "continue implementation until v1.0.0". 7 decisions: CI5 slider fix; rename Env Amt -> Env Depth (Moog/Sequential use "Env Amount" = our port); Glue Bus duck -20 dB; remove legacy passthrough (unreleased, breaking OK); slot names = show captures of both; cap sample rate at 384 kHz instead of allowlisting the validator's 1234567.8 Hz; rc.3 yes, then hold for Kosta before tagging.
- Earlier decisions: `git show 22b81734:docs/STATE.md` (Decisions). Merge policy auto: coordinator merges when verify + review (current head) + CI green; gate-file PRs go to Kosta.

## Hard-won facts
- Install from master: `git worktree add --detach .worktrees/install-master origin/master`; `ln -s /secondary/Programming/Github/kabl-target .worktrees/install-master/target` (package.sh hardcodes target/release); in it run `systemd-run --user --scope -p MemoryMax=10G -p MemorySwapMax=2G env OUT=<repo>/.claude/tmp/install packaging/linux/package.sh`; then `<OUT>/kabl-1.0.0-linux-x86_64/install.sh`; remove the symlink, `git worktree remove`.
- Kosta's ~/.local/share/icons/hicolor holds wine icons (110x58 dir): `gtk-update-icon-cache` there says "generated cache was invalid", writes no cache; GTK then scans dirs and finds kabl. Unity search needs a re-login.
- NEVER launch kabl-ui on Kosta's display (he objected 12-02): xvfb-run only, with PIPEWIRE_NODE/PULSE_SINK=kabl_agents. Session X11, Unity.
- `_NET_WM_ICON`: `xprop` truncates at 65536 longs; use `xprop -len 1000000` or python-xlib.
- Builds: shared target `/secondary/Programming/Github/kabl-target`, every cargo under systemd-run MemoryMax=10G; `cargo +1.99.0 test -p <crate>`. `nonslop slice verify` = slop + scope only; CI is the test gate.
- `nonslop status` lists ~200 legacy branches: filter `grep -E 'record (open|released|blocked)|PR #[0-9]+ open|DIRTY|UNPUSHED'`. Old DIRTY worktrees (eng-reaper-bench, golden-corpus, lesson-format-docs, presets-piece, readme-v1): leave alone.
- GitHub: PR body via `gh api -X PATCH .../pulls/N -F body=@file`; drafts need `gh pr ready`; `gh pr checks --watch` right after a push exits early.
- Reviewers/builders report via handback; a session end kills running builders (resume the branch, never redispatch).
