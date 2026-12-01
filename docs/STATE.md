# State 2026-12-01 (15)

## Goal
Make kabl easy to start, learn, understand and reuse, and bring it to Windows through VST3, without losing musical depth. Plan: `docs/ROADMAP.md` (canonical). 1.0 = Linux + Windows, CLAP + VST3 + standalone, with faces (FACES.md slices 5-11), composites CB2-CB5 and lessons L5-L8; macOS 1.1. Composite faces plan: `docs/composites/FACES.md` (§9 = slice plan).

## Done
- Up to 11-27 morning: see git history (state #272, #278). Highlights: W6 VST3 #264, W7 #267, W8 editor #274, CB2-CB5 #268 #271 #273 #275, L5 #269, faces slices 1-7.
- 11-27 day: state #278, cable-param controls #277 (Env Amt knob on Analog Voice), W9 Windows installer #276 (Inno Setup + zip; CI install/launch/upgrade/uninstall; kabl.exe not shipped), faces slice 8 engine morph #279 (ca337fe5), W9b #280 (4dba6cba: windows_subsystem; notices union linux+windows-msvc), state #281, W9c icon #282 (c5b18da0: embed-resource, kabl.ico in exe + installer), faces slice 9 snapshots #283 (2d87517b; captures + recall WAV sent to Kosta, copies in .claude/tmp/cap283/), faces slice 10 whole blocks + Pin to Perform #284 (57ca23fe; review minor: new too_many_arguments allows on draw_transport, face_menu; captures sent), faces slice 11 compact face #286 (merged 11-27; minors: chip-overlap check unreachable given footer band, kept per FACES §6.3; cables of covered modules draw over an expanded face, shown to Kosta). Faces slices 1-11 complete. MIDI M1 knob profiles #287 (merged 11-27, review clean after one minor round), MIDI M2 built-in knob maps #288 (merged 11-27; 25 families from research, P/S per model in PR body; Alesis only V49 mkII; Linux port names unconfirmed). W8b Windows editor #289 (merged 9855c726: DPI -> host resizeView/request_resize once, refusal not repeated; unused keys retargeted to host; review minor, both minors folded into W8c).
 11-28/29: composite breadth audit #291 (docs/composites/BREADTH.md: recommends Tone Stage, Amp Env, Stereo Sum, Dual Osc; coverage 47.6% -> 56.9%), W8c key policy #290 (dfaadc39), composites in the Sounds browser #292 (82de199a: Library -> Composites row, search name/description/module kinds, Insert from browser = only insert UI (side rail links there), rename/delete user composites, unreadable files listed; review clean after one minor round).
 11-30: W8d keys #293 (merged, head fe19a66c: focus counts as text unless egui drew it as a non-text widget; review minor: Composites-filter key handoff was a bonus fix, accepted).
 11-30: CI5 mapping #294 (merged 3b009ebc: `Exposure::mapping`, schema 11, package schema 4 when mapped; snapshot values rescaled when the first target is removed; review clean after one must-fix round). Open for Kosta: range ends not printed, slider track faint (captures sent).
 11-30: Tone Stage #295 (merged; drive always included, 9 drive-less instances stay flat; review clean). Disk: kabl-target cleared twice (Kosta OK); .cargo/config.toml now debug line-tables-only + incremental off (Kosta chose 11-30): cache ~7.5 GB vs ~100 GB.
 11-30: Amp Env #296 (merged d2099560; review clean; defaults 5 ms / 400 ms / 0.6 / 300 ms).
 11-30: Dual Osc #297 (merged 9fe35365; review clean; multi-target controls via generator workaround: wrap with first targets, restore mapped controls with composites::set; Unison only in More controls; open taste: empty band mid-face).
 11-30: Stereo Sum #298 (merged c4ba01a2; review clean; Dry In mono fan-in; defaults return 1 dry 0.6). All four BREADTH composites done. UI follow-ups: "IN" badge on fan-in jack labels crowds face labels (Pitch, Dry In); "No artwork" footer overlaps cables on faces.
 12-01: CM1a Lichen #299 (merged 6ae5d6e4; review clean after one minor round: cued!=uncued assertion, unknown slug panics). 8 instances, 76 -> 53 top-level objects; render_hash 31e590a3145158ad before/after; method in docs/composites/MIGRATION.md. Left flat: Drum Kit (focus routes), Bus (unity mixers), drive-less Tone Stage, echo order, single-osc voices.
 12-01: CM1b Laundromat #300 (merged 6f592ae2; review clean; 6 instances incl. Drum Kit, 52 -> 24 top-level; render_hash e189ad8056f23205 before/after). Shared `piece_composites(log, groups)` (slopstop blocked a copy). macro_reveal.rs:144 now branches flat vs composite targets (coordinator decision; :330 pins composite naming).
 12-01: CM1c Balcony #301 (merged f2a687b1; review minor: doc comment wrap piece.rs:69; 9 instances incl. Sequenced Part Sub, 77 -> 35 top-level; render_hash e383204ad324a26f before/after).
- 12-01: CM1d Corner Store #302 (merged acc97a39; review minor; 5 instances, 49 -> 29 top-level; render_hash 66a18df86484c0f8 before/after; no cues: macro-moved clip compared; new composite_gen/groove.rs + migrate.rs). Minors: `presets_groove write` with no slug rewrites every groove log; `db()` emulates glibc log10f on f64 ln.
- 12-01: CM1e Willow #303 (merged f3e8a364; review minor: schema 10 is correct per schema_for; `write` no-slug resets t_ms on all keys presets; Tone Stage + Space, 11 -> 7 top-level; render_hash 23c98cde50718475 before/after; keys generator reuses composite_gen/groove.rs). CM1 complete.
## In flight (builders die on restart: resume from the pushed branch, never redispatch from scratch)
- CP1 captures (`claude/cp1-captures`, opus builder dispatched 12-01; brief .claude/tmp/coord/brief-cp1.md): fix composite card overlap + chrome_capture "Acid Line" header, then captures of the 5 migrated patches + faces for Kosta. Then CM2 per generator (ROADMAP: needs CP1 judged).
- Old worktrees agent-a8bcfa20edca41fea (#302) and agent-a6f3c7869e155fea3 (#303, captures in .claude/tmp/cm1e) kept: first is git-locked by its dead agent.
- #203 promo v2: parked.
- Every merge moves master: update-branch the other open PRs, re-verify, delta re-review, CI.

## Next
1. Composites (Kosta 11-29: build all four; browser section DONE #292). Order: CI5 (ROADMAP CI5: presentation mapping on Exposure, one control -> several targets, display range/unit/curve via param_editor, never clamps stored values; may be an on-disk Exposure change -> check, ask Kosta if format changes) -> Tone Stage, Amp Env, Dual Osc, Stereo Sum (one PR each; BREADTH.md §2-3 for wiring, exposures, patches) -> migrate factory patches per generator (BREADTH §3 counts; ROADMAP CM1/CM2 proofs: structural identity, golden hashes unchanged, cues/MIDI/automation unchanged), lessons stay flat. W8d and CI5 have disjoint files but ONE builder at a time unless Kosta says "parallel ok" (asked 11-29).
2. L6 lessons 6 + 8: brief READY .claude/tmp/coord1127/brief-l6.md -> `nonslop slice new`, dispatch opus. Then L7+L8 as one slice (write brief from ROADMAP L7/L8 + firstrun-learning-design §4-5; D5: lessons 4+5 around composites).
3. Windows: W10 release job (+ VST logo guidelines check), W11a standalone ASIO (required for 1.0), WA Kosta VM pass (list in PR #276 body / packaging/windows/README.md).
4. Before v1.0.0: rc.3 from master + short re-check (proposed, Kosta to confirm).
5. Follow-ups (minors): #277 route knob: own drag code (panels.rs:322) without Escape cancel and losing pre-threshold pixels, no macro pulse ring / double-click reset on authored face (lib.rs:6086); core format does not refuse two exposures on one target (only encapsulate_with/add_exposure do). #276: launch check stops kabl-ui before the window is up (test-install.ps1:221); Inno fallback pins 6.4.3 vs runner 6.7.1. #283: macro held-cue test checks `morph_from` directly, not through `recall`. Older minors: git show c224539d:docs/STATE.md (Next 6).

## Waiting on owner
- Plug in KeyLab Essential mk3 (User 1): coordinator reads port name (aconnect -l) and knob CCs (aseqdump) to confirm the #288 built-in map.
- CI5 #294 slider: range ends not printed, track faint (captures sent 11-30); fix or accept?
- Delete leftover scratch .claude/worktrees/agent-a4badcf88d0bb0813/.claude/tmp/ci5d (builder rm was denied).
- Morning review list: .claude/tmp/coord1126/kosta-review.md (captures, composite interface questions, VST3 id notation, validator allowlist, legacy input passthrough, lesson deviations).
- #277 knob label "Env Amt" (labels must be unique vs port "Env Amount"): question in ANALOG-VOICE.md. Captures: .claude/tmp/coord1126/cap277/.
- R4 acceptance pass on rc.2; rc.3 re-check before v1.0.0 (proposed).

## Decisions (Kosta)
- 11-29: plugin Tab / focused-button Space+Enter go to the host (no keyboard nav in plugin, nav A); browser Space while host plays goes to host (space A); CI5 scheduled (one exposure drives several targets + display range/unit) before Stereo Sum.
- 11-28: composite breadth is IN 1.0: first understand which blocks recur across many patches (breadth audit, `claude/composite-breadth`, brief .claude/tmp/coord1127/brief-breadth.md, dispatched), then build those composites, make the library searchable/saveable (rename, delete, search; placement insert-only vs browser section: asked), then migrate factory patches per generator with golden hashes unchanged.
- 11-27: plugin key policy: kabl keeps its keys (note keys, Z/X, its shortcuts in the current view, text fields) while focused; every other key goes to the host only (W8c). Merge #289 first.
- 11-27: MIDI built-in maps only from sourced research (P maker / S Spectrasonics); unsourced models excluded.
- 11-27: MIDI auto-mapping after faces. Setup = turn knobs 1-8. Before a user profile exists: built-in per-device maps (M2).
- 11-27: Windows icon option A: add build-only `embed-resource`, kabl.ico in exe/installer/Start menu. Keep Inno Setup (licence permits commercial use; authors ask commercial users to buy): Kosta buys a licence if kabl revenue passes 5k.
- 11-27 coordinator: faces briefs must include design_page.rs + snapshots.rs (list UI lives there); refusal-test inversion approved when a slice lifts "not supported yet". Shared target dir cleared 11-27 (11 GB free -> 144 GB).
- 11-27 coordinator: W9 does not ship kabl.exe (Linux doesn't; its self-test path is build-time); recall behind a fresh pending Load lands (FACES §3.3 "a recall morph always lands"), cue macros there are dropped.
- 11-26 night: D5 lessons 4+5 around composites; composites merge without waiting; ASIO GPLv3-only Windows binary OK; gate-tampered disabled until production (#265). VST3 bundle layout; validator allows one failure (Process Format 1234567.8 Hz).
- 11-26: OD-W4 Inno Setup + zip; OD-W5 VST3 id bda9c239b42389589c969403a7b9d23e; OD-W6 VST compatible logo; OD-W7 ship kabl.clap; OD-W8 ASIO in first Windows release; OD-W9 native MSVC; macOS 1.1; faces, composites, lessons all in 1.0. Merge policy `[merge] coordinator = "auto"`.
- 11-25: 1.0 includes Windows + VST3. Vertical face slider default. ONE builder at a time (shared target dir). Acceptance on rc.2.
- Earlier: git show c224539d:docs/STATE.md.
- Coordinator merges itself once verify, review (current head) and CI are green. Gate-file PRs (.github, .nonslop.toml) go to Kosta ("merge" from Kosta lets the coordinator merge them).
- Communication: say "N decisions pending"; give them in full when asked.

## Hard-won facts
- Migration (12-01): generators must give bit-identical floats on Windows: f32 log10/powf etc. differ 1 ulp MSVC vs glibc (migration tests compare generator output with committed files; Windows CI catches it). slopstop blocks renamed copies of migration code: reuse piece_composites/log_jsonl (now in composite_gen/migrate.rs). Worktree guard refuses builder writes to shared .claude/tmp: builders use their worktree .claude/tmp. A patch whose test fixture assumes flat modules (macro_reveal.rs) needs a non-weakening per-target branch.
- Builds through shared `/secondary/Programming/Github/kabl-target`, every cargo under `systemd-run --user --scope -p MemoryMax=10G -p MemorySwapMax=2G`, tests per crate -j 2. `cargo kabl test` does not exist; use `cargo +1.99.0 test -p <crate>`. Stale kabl_core errors = another worktree's artifacts: `touch crates/core/src/lib.rs`.
- `nonslop slice verify` has no gates (slop, scope, master merged). CI is the test gate. slopstop blocks test names with v8/v9/v10.
- `nonslop status` lists ~200 legacy `claude/*` branches with "no PR": ignore; filter with `grep -E 'record (open|released|blocked)|PR #[0-9]+ open|DIRTY|UNPUSHED'`.
- `nonslop slice new` reads the stale root checkout ("paths do not exist": harmless). Declared-only overlap: check the real diff, then `--force`.
- `gh pr checks --watch` right after a push exits early: wait until checks exist. GitHub: PR body `gh api -X PATCH .../pulls/N -F body=@file`; update branch `gh api -X PUT .../pulls/N/update-branch`; drafts need `gh pr ready`.
- Reviewers have no SendMessage: their report comes as handback; a resumed reviewer can re-review a new head (cheap).
- Captures: `xvfb-run -a -s "-screen 0 1440x900x24" cargo run --release -p kabl-tools --example chrome_capture -- OUT scene`. Silent.
- Subagent reports can be lost after one SubagentHandback: ask it to answer via SendMessage. A session end kills running builders: worktree stays DIRTY; resume the same agent, not a fresh dispatch. Root checkout `master` is stale.
