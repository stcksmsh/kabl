# State 2026-12-05 (2, saved for clear)

## Goal
Make kabl easy to start, learn, understand and reuse, and bring it to Windows through VST3, without losing musical depth. Plan: `docs/ROADMAP.md` (canonical). 1.0 = Linux + Windows, CLAP + VST3 + standalone, with faces, composites and lessons L5-L8; macOS 1.1. Faces plan: `docs/composites/FACES.md`.

## Done
- Up to 12-01: faces slices 1-11, CB2-CB5, CI5 mapping #294, breadth composites Tone Stage #295 / Amp Env #296 / Dual Osc #297 / Stereo Sum #298, CM1a-e migration #299-#303 (render hashes unchanged), W6-W9c Windows (VST3, editor, installer, icon), W8b-d keys, MIDI M1/M2 #287/#288, Composites browser #292, L5 lessons 1-3. Detail: `git show 22b81734:docs/STATE.md`.
- 12-04/05: #315-#320 (pad minors, Glue scene, slot names b, Exposed to DAW, expose hint, Rename for DAW); detail and review minors: `git show 3febc2de:docs/STATE.md`.

## In flight (12-05, after clear)
- DONE 12-05: #325 cg2-model MERGED 9b21c616 (CI 10/10), review minor (comment on PR) (cues 9-32 addable/learnable w/o Perform pad until slices 1/5; no-op calls cg2_model.rs:276). Merge (auto) when review clean/minor + CI green.
- label-dim: #327 (MIN 0.24, DIMMED 0.25) head 43f7f74d: verify ok, review clean (recorded); CI running -> merge when green (needs master merged again if #326 lands first). cg1 #326 also updated -> head 2b854372, same. Next: cg3-runtime brief written (coord1205/brief-cg3-runtime.md), register after #326 merges (scope overlap).
- cg1-layout: #326 MUST-FIX round 1 at 2b854372 (master merged in): cues card sized for 1 row, 9-32 cues overflow (perform_view.rs:319 flowing, :282 columns; cues_card :1045). Builder fixing (test with 20 cues + capture + card_material doc fix). If killed by clear: fresh builder, brief coord1205/brief-cg1-layout.md + "continue branch claude/cg1-layout, fix must-fix" (text above). Then verify, review, CI, merge. Earlier: review minor (card_material doc comment stale perform_view.rs:531; reveal_overlay still shows destinations while turning; no test for footer hints/borders; hover tools cover "Next bar" = pre-existing). Captures sent to Kosta. CI running; auto-merge when green. After first of #325/#326 merges, the other needs master merged + CI again.
- Done 12-05: #324 CP1 polish merged 4bfbb16b (CI 12/12, review minor; minors in PR comment). Kosta to judge captures (sent): label_dim::MIN 0.12 and zoom-scaled selectors (~6 px at 50%). Keep worktree agent-ac97d6a7498b7a014 until judged, then remove. Kosta 12-05: dimming "a bit too much maybe" -> slice claude/label-dim registered (brief coord1205/brief-label-dim.md: captures at MIN 0.12/0.18/0.24, Kosta picks); dispatch after Gantry builder finishes (one local build). label_dim::MIN 0.3->0.12 = taste call for Kosta on captures (worktree agent-ac97d6a7498b7a014 .claude/tmp/cp1-polish/captures/{before,after}). Gantry builder resumed 12-05 on #323 with brief-gantry-song-resume.md. Brief .claude/tmp/coord1205/brief-cp1-polish.md (cables over titles/labels, clipped SEQUENCED PART + SUB, BI overflow, Space/Willow label overlaps; rack gaps from stored positions excluded: need patch edits, after Gantry). Then verify, review, CI, merge.
- Done 12-05: #322 VST3 hidden flag merged 476d31cf (CI 12/12, review minor: PATCH_COMMAND not idempotent if stamp lost (guard with git apply --check -R); mixed line endings on Windows autocrlf; "inactive" host pass does one activate/deactivate cycle). REAPER VST3 generic view still lists all slots (REAPER limitation, documented).
- claude/gantry-song: #323 head 77ff001c (master merged via update-branch), verify ok, review + CI running; 8 cues, parts module Top/Toms/Stab/Pad; render sent to Kosta (worktree agent-a2500f3704e6a146f .claude/tmp/gantry-song/gantry-song.mp3). Old locked worktree agent-a34671a1abd25ff1d stale. Merge needs Kosta OK on the shape (other 8 pieces follow it).
- claude/label-dim: builder dispatched 12-05 (sonnet): side-by-side sheets at MIN 0.12/0.18/0.24, then BLOCKED for Kosta pick.
- Done 12-05: #321 Lesson 3 names merged cdcbc580 (CI 12/12, review clean). Also renamed ids in r2-filter-movement.toml (included by Lesson 3). Follow-up: other lessons (00,01,02,07,08,r1,r3) and explain.rs "Why no sound?" path text still use "#n" ids the rack lacks.
- Follow-ups: CodeMeta::validate has no param-name length cap; knob on a >128-byte code param name fails save (pre-existing on master, crates/modules). Advisory: lib.rs 2212, state_bridge.rs 1565, compile.rs 3420 lines (split slice). Locked worktree agent-a9cfd9467533dab86 (slot-names, merged).
- #285 this state branch (never merged). #203 promo parked.

## Next (cue groups slices 1-10 first, see Decisions 12-05; then the old list) (order; Kosta 12-02 "continue implementation until v1.0.0"; one LOCAL-building builder at a time, a docs/CI-only one may run alongside)
1. Gantry pilot #323 (waiting on Kosta macro-module a/b), then the other 8 pieces as full pieces, one per PR, after Kosta approves the shape.
2. CP1 polish (defect list in #304 body: cables over titles/labels, clipped "SEQUENCED PART + SUB", Lichen Random "BI" overflow, Willow Space label/pill overlap, rack gaps from stored positions).
3. CM2 corpus migration, one generator per PR (~7 PRs); needs Kosta to judge CP1 captures (regenerate, send as files).
4. Follow-up slice: "#n" ids in other lessons (00,01,02,07,08,r1,r3) and explain.rs path text.
5. Kosta: KeyLab pad checks (#314 body, not before Mon 12-07 evening); WA real-Windows pass.
6. rc.3 from master, R4 Kosta acceptance, R5 fixes + v1.0.0 tag.
7. Minors: "IN" badge crowding; "No artwork" footer over cables; CI5 slider faint; #305 touch guard; WM_CLASS option A if icons missing. v1.1 idea: performance timeline.

## Waiting on owner
- 12-05: (1) Gantry macro module a/b (above); (2) cues: "8 for now" vs "pads 9-16" vs "groups in 1.0"; (3) listen to Gantry song render. Next local slice after Gantry: CP1 polish.
- After rc.3: hold for Kosta before v1.0.0 (he may have more work).
- (none open; next: cue-groups slices continue)
- Check icons on his Unity desktop (reinstalled 12-02 with #305; log out/in for search). If still missing: WM_CLASS option A slice.
- Plug in KeyLab Essential mk3 (User 1) to confirm #288 map, and #314 pad checklist. KeyLab away until Mon 12-07 evening: do not ask before then.
- R4 acceptance; WA Windows pass.

## Decisions (Kosta)
- 12-05: cg1: macro "MIDI learn" in "…" menu until mapping view; pinned control cards untouched (Kosta ok).
- 12-05: CAP B: one per-module stored-param limit 1536 for all kinds (sound_state.rs, composites.rs:41, rack_editor.rs); in cg2-model brief (item 5). Build order: cg1 -> cg2 -> label-dim.
- 12-05 17:20: Kosta "We can have multiple builds now, just check ram/cpu": parallel builders OK (shared target, cargo lock serializes compiles); check free/uptime first. kabl.slice limits gone after reboot (12-05 ~12:00); Kosta: perf no concern, only no OOM -> set kabl.slice MemoryMax=22G MemorySwapMax=2G, no CPU cap (runtime; redo after reboot). Max 2 builders, each cargo in a 10G scope.
- 12-05: kabl CLAUDE.md updated (Kosta yes): no caveman/ponytail; workflow = /nonslop:coordinator + nonslop builder/reviewer; checkpoints to kabl coordinator. Caveman note in local .nonslop.toml line 35 left in place (hook blocks agents; harmless, skills gone); Kosta deletes it when back at the machine, no rush.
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
