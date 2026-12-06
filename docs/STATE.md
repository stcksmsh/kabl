# State 2026-12-06 (9)

## Goal
Make kabl easy to start, learn, understand and reuse, and bring it to Windows through VST3, without losing musical depth. Plan: `docs/ROADMAP.md` (canonical). 1.0 = Linux + Windows, CLAP + VST3 + standalone, with faces, composites and lessons L5-L8; macOS 1.1. Faces plan: `docs/composites/FACES.md`.

## Done
- Up to 12-01: faces slices 1-11, CB2-CB5, CI5 mapping #294, breadth composites Tone Stage #295 / Amp Env #296 / Dual Osc #297 / Stereo Sum #298, CM1a-e migration #299-#303 (render hashes unchanged), W6-W9c Windows (VST3, editor, installer, icon), W8b-d keys, MIDI M1/M2 #287/#288, Composites browser #292, L5 lessons 1-3. Detail: `git show 22b81734:docs/STATE.md`.
- 12-04/05: #315-#320 (pad minors, Glue scene, slot names b, Exposed to DAW, expose hint, Rename for DAW); detail and review minors: `git show 3febc2de:docs/STATE.md`.

## In flight (12-05 evening)
- Done 12-05: #327 label-dim merged 79a9ec37 (MIN 0.24, review clean, CI 12/12). #326 cg1-layout merged 0fa1a952 (must-fix fixed: cues card sized per row, 20-cue test; review clean, CI 12/12; capture sent). #325 cg2-model merged 9b21c616. #324 CP1 polish merged 4bfbb16b (keep worktree agent-ac97d6a7498b7a014 until Kosta judges captures). #322 VST3 hidden 476d31cf, #321 Lesson 3 names cdcbc580: minors in `git show 06353e36:docs/STATE.md`.
- Done 12-05: #328 cg3-runtime merged 9e345190 (review minor after 1 must-fix round; minors in PR comment: UI infers landing from lagging clock report -> follow-up: engine reports per-cue morph state; clap seek-back reads as restart). Capture sent.
- Done 12-05 night: #329 cg4-picks merged 3507fada (review clean; adds cues::set_pick/picks/pick_fits API for slice 6; no picks UI yet; no captures: chrome_capture cannot show picks).
- Done 12-05 night: #330 selector-min merged 1daa6c46 (minor: inside-face check uses clip-intersected rect; 62% crops sent). #331 morph-cancel merged 0beaf468 (Command::CancelMacro{id,index}; minor follow-up: perform.rs:664 cancel-all sends Cancel(None) but leaves cue_active, so a waiting macro-only cue still shows Queued then Playing; pre-existing).
- Done 12-06: #332 cg5-card merged b45f208b (cues card lanes/Now-Next/beat dots/pick dots/hover; review clean after 1 round; group pads numbered by place in lane, consistent pad/dot/header; captures sent to Kosta; chrome_capture env KABL_CAPTURE_GROUPS=1, KABL_CAPTURE_HOVER_CUE=N; narrow capture cuts Stab lane: capture tool capped 1440x900).
- Done 12-06: #333 cg6-editor merged ac784616 (review minor; minors follow-up: Capture tooltip "Set every sequencer..." wrong in grouped presets (seq_editor.rs); drawer ScrollArea scrollbar over cue cards right border).
- Done 12-06: #334 cg7-pads merged f7847c8c (review minor, CI 12/12). Bank B = notes 48-51 top / 44-47 bottom ch10 (manual 1.0.0 §4.5 p.11, pad 2 typo 48->49). Minor: flat patch with cues module now swallows bank B notes (was: played notes) -> ASKED Kosta "bank B: a|b" (rec. b = only with part groups; small follow-up). NEXT: slice 8 mapping view + KeyLab defaults (verified rows only), 9 Gantry rework, 10 docs + acceptance (NO rc.3 tag).
- Done 12-06: #335 cg8-mapping merged 7c6e1670 (review clean after 1 must-fix round: badge contrast; CI 12/12). Only encoders 1-8 verified (already on master; source Spectrasonics template, not Arturia); E9, fader 9, transport dropped (no Arturia CC; transport = MCU/HUI port). Captures coord1205/cg8/ sent.
- Done 12-06: #336 pad-modes merged 4645b516 (review clean, CI 12/12; keys pads.a/pads.b 0 Cues 1 Notes, absent = default; "Pads" menu left of mapping toggle).
- In flight 12-06: slice 9 Gantry on claude/gantry-song (#323), opus builder, worktree agent-a34671a1abd25ff1d, brief coord1205/brief-gantry-groups.md. Then slice 10 docs + acceptance.
- 12-06 13:50 (after reboot + clear): gantry-song slice record closed (parked; #323 stays open draft; new record at slice 9). kabl.slice MemoryMax=22G reapplied.
- Captures/briefs: .claude/tmp/coord1205/ (brief-cg*.md, cg5/, cg6/). Worktrees agent-ae92579447033e6c2 (cg5), agent-a2052e63b89e1e04c (cg6) merged but locked by a dead agent pid: unlock + remove when convenient. gantry-song-resume record closed (its commits are in claude/gantry-song).
- Follow-ups from cg3: chrome_capture.rs sets only last_cue (Perform captures lose Playing/ties); cg1 "Next bar" text overlaps ? and ... icons on cues card; pending-window/stale-position bar-off display edge (cues.rs:622, needs bpm+sr).
- #323 Gantry song: parked draft; cue-groups slice 9 continues branch claude/gantry-song.
- Rust 1.100.0 installed 12-05 (matches CI); 1.93.0/1.98.1/1.99 removed (Kosta). 1.93.0 is pinned by sdk/template and reinstalls on first local template build. Kosta to change `.nonslop.toml` lint `+1.99.0` -> `+1.100.0` (gate file).
- Follow-ups: CodeMeta::validate no param-name length cap (pre-existing); lib.rs/state_bridge.rs/compile.rs split slice (advisory). #285 this state branch (never merged). #203 promo parked.

## Next (cue groups slices 1-10 first, see Decisions 12-05; then the old list) (order; Kosta 12-02 "continue implementation until v1.0.0"; one LOCAL-building builder at a time, a docs/CI-only one may run alongside)
1. Gantry pilot #323 (waiting on Kosta macro-module a/b), then the other 8 pieces as full pieces, one per PR, after Kosta approves the shape.
2. CP1 polish (defect list in #304 body: cables over titles/labels, clipped "SEQUENCED PART + SUB", Lichen Random "BI" overflow, Willow Space label/pill overlap, rack gaps from stored positions).
3. CM2 corpus migration, one generator per PR (~7 PRs); needs Kosta to judge CP1 captures (regenerate, send as files).
4. Follow-up slice: "#n" ids in other lessons (00,01,02,07,08,r1,r3) and explain.rs path text.
5. Kosta: KeyLab pad checks (#314 body, not before Mon 12-07 evening); WA real-Windows pass.
6. rc.3: NOT planned (Kosta 12-05 "Don't rc3 already"). Release steps (rc.3, R4, v1.0.0) wait for Kosta to call them.
7. Minors: "IN" badge crowding; "No artwork" footer over cables; CI5 slider faint; #305 touch guard; WM_CLASS option A if icons missing. v1.1 idea: performance timeline.

## Waiting on owner
- rc.3 / release: Kosta calls it; do not propose it unprompted.
- (none open; next: cue-groups slices continue)
- Check icons on his Unity desktop (reinstalled 12-02 with #305; log out/in for search). If still missing: WM_CLASS option A slice.
- Plug in KeyLab Essential mk3 (User 1) to confirm #288 map, and #314 pad checklist. KeyLab away until Mon 12-07 evening: do not ask before then.
- R4 acceptance; WA Windows pass.

## Decisions (Kosta)
- 12-06 Gantry slice 9 render (f949d17a, coord1205/gantry9/gantry-song.mp3): "the song is shit, unmusical in its composition ... you are definitely capable of making this better and polishing it". Kosta will eventually record his own; the factory piece must still be musically good. #323 does not merge until a composition pass is accepted by ear (2 variants as clips). Direction: a ~3-4 min club track (length flexible) with structure intro, build, break, drop, peak, resolution; lean into Gantry's club purpose. The ~2:46 Peak was only a sound he liked, not the centerpiece.
- 12-06 VM window over (Kosta "full speed"): kabl.slice back to MemoryMax=22G, no CPU cap; builders -j 4, 10G scopes.
- 12-06 "pads 2": KeyLab pads usable "however we like" (pads mostly used for drum kits). Per bank (A, B) a Cues/Notes switch in the mapping-view menu, stored per patch (new param key, schema 8). Unset default: bank A cues; bank B cues only with part groups, else notes. Replaces the open "bank B a|b" question. Slice after cg8 merge.
- 12-06 coordinator (from spec §1 "the editor prevents this anyway"; Kosta may override): in grouped presets, Sections Add cue/Capture skip targets a part group owns; part-group Capture stores only owned targets. Flat presets capture everything as before.
- 12-05 night: cancel b = per-morph cancel in the engine before 1.0 (one group's cancel must not drop other groups' queued cues); golden renders unchanged. selectors b = minimum ~10 px rack selectors at low zoom (#324 follow-up). rc3: "Don't rc3 already" = no rc.3 after cue groups; release only when Kosta says.
- 12-05: cg1: macro "MIDI learn" in "…" menu until mapping view; pinned control cards untouched (Kosta ok).
- 12-05: CAP B: one per-module stored-param limit 1536 for all kinds (sound_state.rs, composites.rs:41, rack_editor.rs); in cg2-model brief (item 5). Build order: cg1 -> cg2 -> label-dim.
- 12-05 17:20: Kosta "We can have multiple builds now, just check ram/cpu": parallel builders OK (shared target, cargo lock serializes compiles); check free/uptime first. kabl.slice limits gone after reboot (12-05 ~12:00); Kosta: perf no concern, only no OOM -> set kabl.slice MemoryMax=22G MemorySwapMax=2G, no CPU cap (runtime; redo after reboot). Max 2 builders, each cargo in a 10G scope.
- 12-05: kabl CLAUDE.md updated (Kosta yes): no caveman/ponytail; workflow = /nonslop:coordinator + nonslop builder/reviewer; checkpoints to kabl coordinator. Caveman note in local .nonslop.toml line 35 left in place (hook blocks agents; harmless, skills gone); Kosta deletes it when back at the machine, no rush.
- 12-05 evening: install Rust 1.100.0, delete old toolchains 1.93.0/1.98.1/1.99.
- 12-05: label_dim::MIN = 0.24 (from compare sheets). Dispatch label-dim item 2 after cg1-layout (serial builds).
- 12-05: "We want gantry to use the new perform stuff": #323 NOT merged as a flat song; parked as draft. Cue-groups slice 9 continues branch claude/gantry-song (#323: 8 cues, parts module Top/Toms/Stab/Pad, review minor: presets.rs:37 second module unpinned/off-CC unchecked; PIECE.md:30 general rules inside Clip bullet) and converts it to sections + Drums/Stab groups. Other 8 pieces after groups land.
- 12-05: CUE GROUPS SPEC (ships in 1.0, then rc.3): docs/cue-groups/HANDOVER.md on this branch (copy at .claude/tmp/coord1205/cue-groups-handover.md; mockup HTML .claude/tmp/coord1205/cue-mockup/, artifact XN6eiPDNFGunwS3h95fauL page "1.0"). 10 slices, order 1||2 -> 3 -> 4 -> 5||6 -> 7 -> 8 -> 9 -> 10. Briefs cg1-layout, cg2-model registered (coord1205/brief-cg*.md). Local builds stay serial.
- 12-05: cues: GROUPS IN 1.0 (cue redesign: sections > groups per part > alternative cues, cues below macros; ideation pack .claude/tmp/cue-ideation/). Design (data model, Perform layout, KeyLab pads, preset migration, slice plan) to settle with Kosta before any slice; format change. Gantry pilot proceeds on flat cues, migrated later.
- 12-05: Gantry b: piece presets may have a second macro module for part levels (Drums/Bass/Lead/Pads-style), cues morph them so parts fade; relax crates/ui/tests/presets.rs:29 to at most two for piece presets only (sound presets keep exactly one) + docs/presets/BRIEF.md. Engine per-part level/mute as cue target = later idea, not 1.0.
- 12-05 (after clear): "do it" = start CP1 polish while Gantry waits on Kosta.
- 12-05: "go" on the 5-slice order (VST3 hidden, Lesson 3, CP1 polish, CM2, rc.3).
- 12-05: VST3 hidden option a: ship clap-wrapper patch (kIsHidden follows RESCAN_INFO) + host.cpp test; document that REAPER 7.86 VST3 generic view lists all slots. No slot-count reduction.
- 12-05: piece presets become full pieces IN PLACE (no new "song" preset); golden hashes of reworked pieces change on purpose. Plan: Gantry pilot first (banks B-D, part-level macros, up to 8 cues as a song arc, 3-4 min offline render + clip for Kosta), then one piece per PR; Laundromat/Balcony (kabl sound identity) keep their character. Open: grouping/follow actions 1.0 vs 1.1.
- Earlier decisions (12-04 and before): `git show b3e19540:docs/STATE.md` and `git show 22b81734:docs/STATE.md`. Merge policy auto: coordinator merges when verify + review (current head) + CI green; gate-file PRs go to Kosta.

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
