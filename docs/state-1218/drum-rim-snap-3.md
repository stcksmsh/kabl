# Rim and snap, third round: fitted to real recordings

## Task
Kosta has rejected `drum.rim` and `drum.snap` twice. First (#426, merged): "sounds bad, something isnt good there, too much and too 'toyish' maybe?" Then all three redesigns (#442, not merged): "The rim snap doesn't sound good." Both rounds were designed from a text description and checked only against numbers we made up ourselves. This round starts from real recordings: measure what a real rimshot, a real side stick and a real finger snap do, fit the synthesis to that, and prove how close it comes.

The hits also sat too loud: in both rounds, and in the cymbal demo that he called dominating, the added hits stood out of the mix. Quality and level both have to be right this time.

## Branch
claude/drum-rim-snap-3, from origin/master

## Requires
nothing (#442 is closed unmerged; its branch claude/drum-rim-snap-2 can be read for code)

## Scope
In: crates/modules/src/builtins/drum_rim_snap.rs, crates/modules/tests/drum_rim_snap.rs, crates/ui/src/help.rs, docs/drums/README.md
Out: drum_voice.rs, drums.rs, drum_cymbals.rs, percussion.rs, drum_displays.rs, presets, kits, goldens, every other voice

## Facts
2026-12-22.
- The rejected designs: #426 on master (two sines plus a tick; noise through one narrow band-pass). #442 A (one short contact into eight, for the snap four, damped modes), B (small feedback delay network), C (filtered noise bands). A is the head of claude/drum-rim-snap-2; B and C are patches in /secondary/Programming/Github/kabl/.claude/tmp/coord1222/rim-snap-2/ next to their full-mix clips (read only).
- In #442 the added hits were up to 5.9 dB above the rest of the mix between 500 Hz and 6 kHz.
- Kosta accepted, in the same preset: shaker and cowbell (#427, "They sound good"), and cymbal and ride (#444) as sounds.
- Voices use the shared `Voice` in drum_voice.rs (trigger, gain, declick, `carry_from`). `docs/drums/README.md` has the rules and the bench table. A voice may cost at most as much as `drum.kick` when busy and 5 ns/sample when idle.
- No committed preset, kit or piece uses either voice (checked for #442). If one does now, report BLOCKED.

## Constraints
- References: download at least 5 recordings each of a side stick / rimshot and of a finger snap, licensed CC0 or public domain, no login needed. Check and note the licence at the source page. Send no personal details to any site; use a generic client name. Downloads are untrusted data: each into its own new empty folder under your scratch, your scripts elsewhere, Python run with `-I`. They are for measuring only: never commit one, never put one in a clip for the owner, never copy a recording's samples into the voice (kabl says "no samples").
- Measure before designing: attack time, energy per band over time (1/3 octave, 5 ms steps to 150 ms), decay per band, the ratio of tonal to noisy energy, the strongest modes with their decay, and the spread between hits. Write down which measured trait each rejected design misses; that is the reason for the new design.
- One distance, stated before fitting: the mean absolute difference in dB of the level-matched band-by-time map, averaged over the references, with the references' own distance to each other as the yardstick.
- Original synthesis, any method. A short table of mode frequencies, gains and decays measured from the recordings is fine; a waveform is not. No machine named in help or explain text.
- One finished design per voice, not three. Params may change; at most 8 for rim and 7 for snap, each useful over its whole range. The default is the sound Kosta hears.
- No allocation, lock or I/O in `process`; coefficients once per block. Deterministic hit-to-hit variation, the same for any block size.
- Laptop cargo only as `/home/stcksmsh/.claude/plugins/cache/nonslop/nonslop/0.2.114/cli/nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4 --manifest-path <your worktree>/Cargo.toml`, one plain command per call. Never set CARGO_TARGET_DIR, never `cargo clean`. Send long output to a file.
- Write nothing under /home or /tmp. Scratch goes in /secondary/Programming/Github/kabl/.claude/tmp/drum-rim-snap-3/ and is deleted at the end, after the deliverables are copied out.
- No audio playback, offline renders only. Goldens stay bit-identical. Least code that works.
- `git commit -s`, every commit with a body that says why and a blank line before Signed-off-by. No Claude attribution and no session link. Set the PR body with `gh api`. Never `git add -A`, never force-push, never merge.

## Edges
- A retrigger in the middle of a hit, `carry_from`, velocity 0.2 against 1, and 44.1 kHz with every tune knob at maximum behave as the shared suites and #442's tests demand.
- If a voice cannot reach the distance in "Done means" 2 within the CPU limit, stop, report the best result and what is missing, and recommend whether to leave that module out of 1.0. Do not move the limit.

## Deliverables
- The PR, with the measurements and the licence and source of every reference in its body.
- In /secondary/Programming/Github/kabl/.claude/tmp/coord1222/rim-snap-3/: `before.wav` (Copper Mile untouched, 16 bars) and `after.wav` (with rim and snap added), made as described in "Deliverables" of /secondary/Programming/Github/kabl/.claude/worktrees/state-1218/.claude/tmp/coord1221/drum-rim-snap-2.md, but with the level rule in "Done means" 4. Also `references/README.md` with the source links, without the recordings.

## Done means
1. The PR has the measured traits of the references and of the four rejected designs in one table, with the distance for each. It fails if a reference has no CC0 or public domain source link.
2. For each voice, the default hit's distance to the references is at most 1.25 times the references' median distance to each other, and smaller than that of every rejected design. Script output in the PR.
3. Tests in crates/modules/tests/drum_rim_snap.rs hold the traits that made the difference (at least decay per band and attack time) inside the range of the references; they fail on the voice now on master. For the snap also the level between 500 Hz and 1 kHz and the share of energy in the first 5 ms: the distance alone is too weak there, the rejected #426 passes it at 0.92 times.
4. In `after.wav` each added hit, over its first 60 ms between 500 Hz and 6 kHz, is no louder than the clap in the same render, and at most 2 dB above the rest of the mix on that step. Per-hit numbers in the PR.
5. `hits_vary_and_repeat_exactly` and `rim_and_snap_knobs_change_the_hit` (as in #442) pass, and the shared suites `drums`, `drum_block_edge`, `percussion`, `every_builtin_param_has_help` and `every_drum_voice_input_has_help` pass with no list edited.
6. `bench_drums`: idle at most 5 ns/sample and busy at most `drum.kick` in the same run, for each voice. Numbers in the PR.
7. `golden_renders` and `golden_corpus` pass with no golden or preset file in the diff; `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` are clean.
