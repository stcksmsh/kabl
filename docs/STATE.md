# State 2026-12-06 (10)

## Goal
Make kabl easy to start, learn, understand and reuse, and bring it to Windows through VST3, without losing musical depth. Plan: `docs/ROADMAP.md` (canonical). 1.0 = Linux + Windows, CLAP + VST3 + standalone, with faces, composites and lessons L5-L8; macOS 1.1. Faces plan: `docs/composites/FACES.md`.

## Done
- Up to 12-01: faces slices 1-11, CB2-CB5, CI5 mapping #294, breadth composites Tone Stage #295 / Amp Env #296 / Dual Osc #297 / Stereo Sum #298, CM1a-e migration #299-#303 (render hashes unchanged), W6-W9c Windows (VST3, editor, installer, icon), W8b-d keys, MIDI M1/M2 #287/#288, Composites browser #292, L5 lessons 1-3. Detail: `git show 22b81734:docs/STATE.md`.
- 12-04/05: #315-#320 (pad minors, Glue scene, slot names b, Exposed to DAW, expose hint, Rename for DAW); detail and review minors: `git show 3febc2de:docs/STATE.md`.

## In flight (12-06 evening, before clear)
- Cue groups slices 1-8 merged: #325-#334 (detail and minors: `git show 5ee29721:docs/STATE.md`), #335 cg8-mapping 7c6e1670 (only encoders 1-8 verified, from a Spectrasonics template; E9/fader 9/transport dropped: no Arturia CC, transport is MCU/HUI), #336 pad-modes 4645b516 (keys pads.a/pads.b 0 Cues 1 Notes; "Pads" menu).
- #323 slice 9 Gantry, branch claude/gantry-song @815d3532: verify ok, review minor @815d3532 (fix: docs/presets/BRIEF.md "One macro module" bullet names part levels Drums/Bass/Pad, Gantry's are Top/Toms/Stab/Pad; advisory: cue_named asserts unique names for all pieces in `clips`). CI was 8 pass / 3 pending at clear. Draft. Worktree agent-a280a34734965ce27 (local branch claude/gantry-song-9, clean, pushed); old worktree agent-a34671a1abd25ff1d also holds claude/gantry-song (clean, behind). Builder ended with the clear: a fix goes to a fresh builder in agent-a280a34734965ce27 with the brief + this line.
- 12-06 polish pass pushed: #323 head af5d1925, verify ok, review minor @af5d1925 (GANTRY_MUTE read in gantry() also under `write patches`: guard it; >100-char doc comments presets_piece.rs:1192; PIECE.md 12 dB rule on section means, single bars -16/-17). Spec::master (glue comp + limiter) Gantry only. A -10.6 / B -10.4 LUFS, -1.4 dBTP, LRA 3.8/2.5 (maybe flat). Clips sent: .claude/tmp/coord1206/gantry10/variant-{a,b}.mp3. Builder worktree agent-a55d1d4f95e64aea4 (local claude/gantry-song-10). Waiting Kosta by ear; fold the minors into the pick commit.
- Gantry composition (before polish): variant A (driving, 120 bars, committed default) and B (deeper/rolling, 128 bars, GANTRY_VARIANT=b in tools/examples/presets_piece.rs). Clips + launch maps sent: .claude/tmp/coord1205/gantry9/variant-{a,b}.mp3. After Kosta picks: commit the pick as default (drop the switch if he wants), fix the BRIEF.md minor, verify, re-review delta, CI, merge (auto policy) only after his by-ear OK.
- Briefs/captures: .claude/tmp/coord1205/ (brief-cg8-mapping, brief-pad-modes, brief-gantry-groups; cg8/, padmodes/, gantry9/).
- Housekeeping: worktrees of merged slices (cg5 agent-ae92579447033e6c2, cg6 agent-a2052e63b89e1e04c, cg8, pad-modes) removable when clean. #285 this state branch (never merged). #203 promo parked.
- Follow-ups: cg3 chrome_capture sets only last_cue; "Next bar" text overlaps ?/... icons; cues.rs:622 bar-off edge; #333 Capture tooltip wrong in grouped presets, drawer scrollbar over cue cards; #331 cancel-all leaves cue_active; Gantry capture shows no Sequences card (check if pre-existing); CodeMeta::validate name cap; lib.rs/perform_view.rs/presets_piece.rs size advisories.

## Next (Kosta 12-02 "continue implementation until v1.0.0")
1. Gantry #323: polish pass (mix balance, transitions, intro/outro) on both variants, brief .claude/tmp/coord1206/brief-gantry-polish.md -> Kosta by ear -> pick, merge.
1b. DONE #337 cue-followups merged 8cfe89ee (review minor: 760 px crop can't show chip clearance (cg5_card test is the evidence); cues_editor scrollbar finder hard-coded size.x-44; cancel leaves group with no active cue while earlier cue plays, same as #331). Worktree agent-ab1ae524b8330dedd: hook refuses removal (local branch unpushed, content merged).
2. Slice 10 claude/cg10-docs: builder running (sonnet), brief coord1206/brief-cg10-docs.md: docs + acceptance (README/composition media, lessons and E3 text on the Perform page, ACCEPTANCE-V1.md items: groups, pads, pad modes, mapping view, migration). NO rc.3 tag.
3. Other 8 piece presets as club/full pieces on the Gantry recipe, one per PR, after Kosta accepts Gantry.
4. CP1 polish defects (#304 body); CM2 corpus migration (~7 PRs, needs Kosta to judge CP1 captures); "#n" ids in other lessons.
5. Minors: "IN" badge crowding; "No artwork" footer over cables; CI5 slider faint; #305 touch guard; WM_CLASS option A if icons missing. v1.1 idea: performance timeline.

## Waiting on owner
- Gantry: by-ear verdict on the polish-pass clips of A and B (builder running).
- rc.3 / release: Kosta calls it; do not propose it.
- Icons on Unity desktop (log out/in); KeyLab checks (#288 map, #314 pads, #335 E1-E8) not before Mon 12-07 evening; R4 acceptance; WA Windows pass.

## Decisions (Kosta)
- 12-06 late Gantry A/B by ear (verbatim: .claude/tmp/coord1206/gantry-feedback.md): both "good compositions", "diamond in the rough", same issues: mix/mastering unbalanced (stabs and bass illegible/muffled, some parts too loud: A ~1:55, B ~1:58 spikes; B pad shrill), transitions jumpy/sloppy, outros (and intros) "drop everything and leave the percs". B ~2:55 "a nice moment". No pick yet: coordinator keeps both behind the switch for the polish pass. Lessons from the polish feed the other pieces and the project ("POP", "WOW factor").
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
