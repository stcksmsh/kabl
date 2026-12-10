# State 2026-12-10 (29)

## Goal
Make kabl easy to start, learn, understand and reuse, and bring it to Windows through VST3, without losing musical depth. Plan: `docs/ROADMAP.md` (canonical). 1.0 = Linux + Windows, CLAP + VST3 + standalone, with faces, composites and lessons L5-L8; macOS 1.1.

## Done
- Up to 12-06: see `git show 4d8abd65:docs/STATE.md` (cue groups 1-8 #325-#336, pad modes, CP1, Windows W6-W9c, lessons, composites).
- 12-06/07: #337 cue-followups 8cfe89ee (minors: 760 px crop can't show chip clearance; cues_editor scrollbar finder hard-coded size.x-44; cancel leaves group with no active cue while earlier cue plays, as #331). #338 slice 10 docs+acceptance 7abb6b05 (minor: README image = Acid Line with cues+groups added in memory; replace with Gantry capture after #323). #339 lesson-names 7494d8c6 (clean). #340 ids-wording 0241e7af (clean; open minor: automation.rs:518-523 double lock). #341 cue-cancel-active 6403cd09 (minor: cue_active now also holds fallback keys usize::MAX-g; docs lib.rs:332 and cues.rs:58 say "keyed (module, group)": cleaner = separate cue_back map). #343 mapped-knob 595feb73 (clean; Mapping.default Option<f32>, no schema bump; nothing writes defaults yet: no mapping editor). #342 route-knob 3443dc64 (clean; also fixed Escape after delete-mid-drag restoring the deleted cable via DragGrab::live).

## In flight (builders die on clear: resume from pushed branch + worktree, never redispatch)
- #323 Gantry @2679ff98: isolation round done. Master chain (glue+drive+limiter) is the main cause: stab ridden -3.5 dB per bass note, IMD 264/307/348 Hz at -24 dB, crest 14.5->8.2, mix hits master +0.8 dBFS. Clash (fifth = maj7 over bass) in house/dub 11/65 notes; beating not confirmed. Clips .claude/tmp/coord1207/gantry-isolate/ sent to Kosta.
- #346 Gantry length (claude/gantry-length @7790a57d): intro 8 bars, ending 8 bars to -20.8 dB + 2.5 s tail, 3:24; group cue CCs 53-60 -> 51-58. Verify ok, review minor (PIECE.md:203 says 2:41 drop, now 2:26: fix in stab slice), CI green 12/12. Clips .claude/tmp/coord1210/gantry14/ sent; merge on Kosta's "length ok". Then stab redesign.
- Record claude/gantry-song closed at shutdown (waiting on Kosta): re-register with the next Gantry brief. Pushing this state branch reopens record claude/state-1127d and eats a slot: `nonslop slice close claude/state-1127d closed` before `slice new`.
- #323 Gantry @877f1090: B clips done (GANTRY_CLIP=ref|master|human|vary render-only switch; write refuses it). Clips sent to Kosta: .claude/tmp/coord1207/gantry12/{1-ref,2-master,3-human,4-vary}.mp3 + notes.txt. Coordinator check: all -16.0 LUFS, no click outliers. Ref has two onsets ~5 ms late after bar 91/97 lines (not in the others): possible "sloppy" source. Not verified/reviewed yet at 877f1090.
- Round 2 (gantry11/): 13 sections; ending = End + Fade 2-4, 52 dB master fade over 16 bars, last 3-4 bars inaudible (risk: Kosta's "fade to nothing"; cheap fix: fade to ~-35 dB or reverb/delay tail); hats still 22-31 dB under mix (PIECE.md 32 dB floor fits data); sections 9-13 not on pads (bank A = 8); kick now on part-levels macro (factory_levels_hold_the_target must pass); click detector exempts drum onsets (weak). Stab unison 2 -> 1 fixed undertone; soft drive before limiter; I -10.2/-10.1 LUFS, LRA 5.4/5.2.
- Housekeeping: worktree agent-ab1ae524b8330dedd (#337, merged) hook refuses removal (unpushed local branch); other merged-slice worktrees removable when clean. Records claude/state-1127d / claude/gantry-song-N reopen on pushes: `nonslop slice close <b> closed` before `slice new` (limit 2). #285 state branch never merged. #203 promo parked.

## Next (Kosta 12-02 "continue implementation until v1.0.0")
0. Gantry stab redesign (own slice): measure stab dry/wet + note length first; short, dry, legible stab; full-mix clips on the fixed master. Then README Perform image = Gantry capture. Then per-family master fixes from docs/presets/MASTER-AUDIT.md per Kosta's A/B answer.
2. (done) Ids/wording #340.
3. Other 8 piece presets as full pieces on the Gantry recipe (docs/presets/PIECE.md "Mix and transitions"), one per PR, after Kosta accepts Gantry.
4. CP1 polish defects (#304 body); CM2 corpus migration (~7 PRs, needs Kosta to judge CP1 captures).
4b. Mapping editor (1.0): 3 slices as in Decisions 12-10. Gantry length in flight (claude/gantry-length, brief .claude/tmp/coord1210/brief-gantry-length.md), then stab redesign.
5. Minors: "IN" badge crowding; "No artwork" footer over cables; CI5 slider faint; #305 touch guard; WM_CLASS option A; shared-target build.rs factory repack race; CodeMeta::validate name cap; presets_piece.rs (4075 lines)/lib.rs size. v1.1 idea: performance timeline.

## Waiting on owner
- rc.3 / release: Kosta calls it; do not propose it.
- KeyLab checks (#288, #314, #335 E1-E8) from Mon 12-07 evening; icons after re-login; R4 acceptance; WA Windows pass.

## Decisions (Kosta)
- 12-10 Master vs voice (Kosta's rule): processing that changes a sound's voice/nature = part of the sound; processing so parts fit together = mixing (per part); processing on the summed mix = master (minimal, peaks only). One-part presets: post-voice compressor/bitcrusher = voice (option B). Next audit slice: reclassify, but flag voice compressors with heavy GR (> ~6 dB) as "check by ear". Starts after #346 merges (MASTER-AUDIT.md overlap).
- 12-10 Mapping editor is in 1.0: 3 slices (add target + per-target range; display range/unit/curve + "set default to current"; factory composite defaults with package version bump).
- 12-10 Gantry round 3: fixed master + current stab = best; house/dub/brass/big variants "smeared, barely legible, like MASSIVE verb then turned down; don't sound like a stab". Merged #323 with current stab ("ok for now"); stab may still need changing -> own slice. Variants stay clip-only.
- 12-08 isolation clips: "a clip I've never heard before, it doesn't sound good in none of these". Never send diagnostic/stripped clips again; decide from measurements (master chain = cause). Next Gantry round: rebuild master to the minimal rule (pass master_audit), then Kosta hears full-mix drop/song current vs fixed, with the 4 stabs on the fixed master. (memory feedback_no_diagnostic_listening)
- 12-07 "the master chain is shit ... a master chain should be minimal" -> fix everywhere and remember: rule = master only catches peaks, no whole-mix drive, gentle/no glue, gain-stage before it; every preset passes master_audit before a listening round. (memory feedback_minimal_master_chain)
- 12-07 stab variants: all 4 better than the old stab, none polished. In mix all have "the old mastering/level issues, this is recurrent". Still "dissonance/strange undertones/aftertones", maybe "reacting with the bassline". Next: isolation clips (master chain on/off, stab+bass note clashes, drift/unison off) before picking a variant.
- 12-07 mapped face knob double-click (#343): option C. A mapped knob is the composite's macro; macros reset to their own default, so Mapping stores its own default (optional serde field, older files without it fall back to the first target's default mapped back). Format change approved by this choice.
- 12-07 evening Gantry B clips: can't judge master/human/vary, all share the real problem: the stab itself is "too arcadey" and has been an issue the whole time; "the stab needs real work". Next Gantry step = stab sound variants (switch + clips), before mix/feel changes.
- 12-07 Gantry round 2 rejected ("sloppy ... inhuman", .claude/tmp/coord1206/gantry-feedback-3.md). Chose B first: 4 one-change clips (ref/master/human/vary) of A's 2:41 drop, brief .claude/tmp/coord1207/brief-gantry-clips.md, out to .claude/tmp/coord1207/gantry12/. A (reference track) still offered. Other 8 pieces on hold until Gantry is accepted.
- 12-07 same-named modules in Explain/reveal/path text: rack name; tie within one list/path -> rack order "VCA (1)", "VCA (2)" (row, x/UNIT, id); never '#id'. Done in #339.
- 12-06 Gantry by ear: round 1 verbatim .claude/tmp/coord1206/gantry-feedback.md, round 2 gantry-feedback-2.md ("MUCH better"; likes A groove intro, B buildup, A 2:41 drop; parts may be barely audible at times on purpose, the fault was ALWAYS ducked). Both variants stay behind GANTRY_VARIANT until he picks. Direction: ~3-4 min club track, intro/build/break/drop/peak/resolution; lessons feed other pieces ("POP", "WOW").
- 12-06: #323 merges only after a by-ear OK. 12-06 "full speed": kabl.slice MemoryMax=22G, no CPU cap; max 2 builders, each cargo 10G scope, -j 4.
- 12-06 pads: per-bank Cues/Notes switch (done #336). Grouped presets: Sections Capture skips group-owned targets.
- 12-05: no rc.3 after cue groups; release only when Kosta says. Piece presets become full pieces in place; Laundromat/Balcony keep character. Piece presets may have a 2nd macro module for part levels.
- Earlier: `git show 4d8abd65:docs/STATE.md` (Decisions 12-05 and before). Merge policy auto: coordinator merges when verify + review (current head) + CI green; gate-file PRs go to Kosta.

## Hard-won facts
- Builders working on an existing PR branch push from a local branch named claude/<x>-N: their done-check fails ("no PR"); accept the existing PR. Tell them `git push origin HEAD:<branch>`.
- Shared target races: crates/ui/build.rs repacks factory sounds; browser.rs tests fail when another worktree builds kabl-ui at once. CI unaffected.
- Builds: shared target `/secondary/Programming/Github/kabl-target`, cargo under `systemd-run --user --scope --slice=kabl.slice -p MemoryMax=10G -p MemorySwapMax=2G`, toolchain +1.100.0, `cargo +1.100.0 test -j 4 -p kabl-ui --test <name>` (`cargo kabl test` does not exist). `nonslop slice verify` = slop + scope + master merged; CI is the test gate.
- `nonslop status`: filter `grep -E 'record (open|released|blocked)|PR #[0-9]+ open|DIRTY|UNPUSHED'`. Old DIRTY worktrees (eng-reaper-bench, golden-corpus, lesson-format-docs, presets-piece, readme-v1): leave alone.
- GitHub: PR body `gh api -X PATCH repos/stcksmsh/kabl/pulls/N -F body=@file`; drafts need `gh pr ready`; `gh pr checks --watch` right after a push exits early (sleep 5 first).
- NEVER launch kabl-ui on Kosta's display: xvfb-run only, PIPEWIRE_NODE/PULSE_SINK=kabl_agents. Audio measurement: ffmpeg ebur128, sox. Install-from-master recipe: `git show 4d8abd65:docs/STATE.md`.
- Reviewers/builders report via handback; resume with SendMessage; a clear kills running builders (resume the branch, never redispatch).
