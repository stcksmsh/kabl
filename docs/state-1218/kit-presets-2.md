# Kit presets, part 2: the seven drum kits

## Task
Background. A kit preset holds one `kit` module and one `kit.slot` per drum. Each slot names a hit preset and stores the values it changes in it. The five factory hits (Kick, Snare, Clap, Hat, Tom) came with claude/kit-presets.

Add the seven factory kits of docs/presets/ORGANISATION.md 4.6: Groove Kit, Still Kit, Soft Kit, Drum Kit, Gantry Kit, Impact Kit and Dock Kit. Their values are those of the drum voices in today's presets. Prove it with a null test for each kit.

The presets that use those voices today are not changed. They move to the kits in later slices.

## Branch
claude/kit-presets-2, from origin/master

## Requires
kit-presets (claude/kit-presets) merged.

## Scope
In: tools/examples/presets_drums.rs, patches/presets/*-kit/**, crates/ui/tests/drum_presets.rs, crates/ui/tests/presets.rs, crates/ui/tests/library.rs, crates/ui/tests/factory_bank.rs, crates/ui/tests/golden_corpus.rs, crates/ui/tests/golden_corpus.txt, docs/decisions.md
Out: the five hits, every existing preset, composites/**, crates/engine/**, crates/modules/**, crates/core/**, crates/ui/src/**, the drum voices rim, snap, shaker, cowbell, cymbal and ride

## Facts
Read at 7cee6147 (claude/kit-nested-ui before its merge, and before the hits exist), nothing run. "Inferred" marks what no test or line states. Line numbers in crates/ui/tests will have moved with the hits.

Format:
- A kit preset is a Sound with exactly one `kit`, any number of `kit.slot`, one `out`, and no `midi.in` or `sound`. The ids of the kit and its slots stay below 65536 (`MAX_KIT_ID`, crates/core/src/sound_ref.rs:39, 196).
- A slot is in the kit through a cable from its `out` to the kit's `slots`.
- The hit of a slot is `PatchState.sounds[slot]`, set by `Op::SetSound { id, value: Some(SoundRef { preset, hash, name }) }`. `preset` is `factory:presets/kick` and so on. `hash` is `kabl_core::sound_ref::content_hash` of the hit's state, which is the SHA-256 of its checkpoint.json (sound_ref.rs:92-97). `name` is the hit's name in sound.toml. A file with such an op is written as schema version 12 (crates/core/src/format.rs:34-54).
- `factory_references_match_their_sounds` (crates/ui/tests/library.rs:1914) checks these hashes for the whole factory bank. The bank holds no reference before this slice.
- What a slot stores (`SLOT_PARAMS`, crates/modules/src/builtins/kit.rs:42-55): `note`, `pedal_note` and `open_note` (-1 is none), `level_db` -60 to 6, `pan`, `transpose`, `choke`, `mute`, `solo`, `velocity`. The `kit` stores `level_db` with the same range. The hit's values are `k.<module id in the hit>.<param>` and need a pin in the hit. The voice is module 2 in every hit.
- A slot's `level_db` adds to the hit's own `out` level (crates/engine/src/kit.rs:236-250).
- **A slot's module id is the name of its jacks** when the kit is a part of a piece: `gate.10`, `out.10` (docs/decisions.md, "Drum kits inside a piece").
- A route may end at a slot's `k.2.<param>`: the expansion moves it to the hit's module.
- Pan is exactly 1 on both sides at the centre (kit.rs of the modules, 21-22), so a kit with all pans at 0 is the plain sum of its slots.

Levels:
- Clap and Hat apply `level_db` inside a `tanh` (crates/modules/src/builtins/drums.rs:795, 1014). Their level must be set in the voice, as `k.2.level_db`, or the null fails. Kick, tom (401) and snare (629) apply it as a plain gain at the end, so for them the slot's `level_db` does the same job. The hits leave their voice at the default of -3 dB, so the slot stores today's level + 3.

Where the values come from: each voice's stored params in the checkpoint.json of these presets. corner-store and dune-buggy hold the same five voices, the only full set that two grooves share; the other grooves differ by a few dB and in the kick (decay 160-330 ms, drive 3-8). Still is still-water, Soft is lichen, Gantry is gantry, Impact is dead-calm, Dock is loading-dock, Drum is laundromat, whose voices equal composites/drum-kit/v1.json.

Differences between the documents and the presets, which the values below settle:
- 4.6 gives levels only for Soft Kit and one for Still Kit. The rest are read from the presets.
- 4.6 replaces `gantry-drums` and `kabl.drum-kit`; the presets mix those voices through mixers, and each piece has its own shares there. For example the hat enters corner-store's mix at 0.25 and the kick at 0.55. The kits store the voice levels without these shares, as 4.6 does.
- `kabl.drum-kit` filters only clap, hat and snare through its Bus Tone (a `filter.ladder` at resonance 0.2). A filter in a kit preset can only sit after the whole kit.
- The documents do not put Rim, Snap, Cymbal, Ride, Shaker or Cowbell in any of these kits (4.6: "Used by: none yet"). Leave them out. Rim and Snap also wait for the owner's verdict.

`filter.ladder` is mono, but the compiler runs it once per channel on a stereo signal (crates/engine/src/compile.rs:825-830, 1902-1935), so pans survive it. Even fully open it is not transparent: about -2.3 dB at resonance 0.2, and it rounds loud peaks (crates/modules/src/builtins/filter_ladder.rs:28-34; the figure is computed from the formula there).

Tests that must change or that walk the bank are listed in the facts of kit-presets. After that slice factory_bank.rs and golden_corpus.rs already expand a patch and strike its pads. crates/ui/tests/explain.rs:637 wants a destination for every pinned macro: a route into `k.2.*` of a slot shows there as "(unknown to this version)" (crates/ui/src/explain.rs:561-566), which passes. The app shows that text too until the kit card slice.

## Constraints
Module ids, the same in every kit: 1 `kit`, 2 `out`, 3 `macro`, 4 `filter.ladder`, 10 Kick, 11 Snare, 12 Clap, 13 Hat, 14 Tom. Leave out what a kit does not have. The equal ids let a piece swap one kit for another and keep its cables.

Slots in every kit:

| Slot | Note | Pedal, open | Pan | Choke |
|---|---|---|---|---|
| Kick | 36 | none | 0 | 0 |
| Snare | 38 | none | -0.10 | 0 |
| Clap | 39 | none | 0.10 | 0 |
| Hat | 42 | 44, 46 | 0.25 | 1 |
| Tom | 45 | none | -0.20 | 0 |

Stored values. "level" is the slot's `level_db`; every other name is `k.2.<name>`. The slot level of Clap and Hat is 0. Units are Hz, ms and dB. If a hit has an `out` level other than 0 dB, subtract it from every slot level of that hit. Values that equal the hit's own may be left out.

| Folder, name | Kick | Snare | Clap level_db | Hat level_db | Tom |
|---|---|---|---|---|---|
| groove-kit, Groove Kit | decay_ms 200, drive_db 4, level 0 | decay_ms 220, level -4 | -9 | -11 | level -3 |
| still-kit, Still Kit | decay_ms 500, drive_db 0, level -3 | decay_ms 220, level -9 | -14 | -2 | level -5 |
| soft-kit, Soft Kit | tune_hz 55, decay_ms 260, drive_db 8, level -7 | decay_ms 180, level -17 | -16 | -22 | tune_hz 180, decay_ms 170, level -17 |
| drum-kit, Drum Kit | tune_hz 55, decay_ms 250, drive_db 8, level -5 | decay_ms 200, level -5 | -10 | -16 | tune_hz 120, decay_ms 300, level -7 |
| gantry-kit, Gantry Kit | tune_hz 52, decay_ms 300, drive_db 10, level -4 | decay_ms 200, level -3 | -9 | -12 | tune_hz 120, decay_ms 300, level -5 |
| impact-kit, Impact Kit | tune_hz 40, decay_ms 1800, drive_db 6, level -9 | no slot | no slot | no slot | tune_hz 90, decay_ms 600, level -7 |
| dock-kit, Dock Kit | tune_hz 50, decay_ms 300, drive_db 10, level 0 | no slot | -9 | -10 | no slot |

Macros, only in two kits, named, pinned and on CC 20 and 21 as in every preset. A macro rests where it gives the table's value:
- Groove Kit: m1 "Decay" moves the kick's `decay_ms` from 160 to 330, m2 "Drive" its `drive_db` from 3 to 8. These are the ranges of today's grooves. Store the low end in the slot and compute the amount and the resting value from the `ParamInfo`: about 0.206 at 0.308, and 1/6 at 0.2.
- Drum Kit: m1 "Kick Tune" moves the kick's `tune_hz` from 45 to 65, resting at 55 (amount about 0.265, rest about 0.546). m2 "Bus Tone" moves the ladder's `cutoff_hz` from 1500 to 20000 (the range in today's pieces), resting at 1, which is open. The ladder sits between the kit's `out` and `out`, resonance 0.2, other params at their defaults.

Levels:
- No limiter, compressor or other master stage in any kit. The kit's own `level_db`, in whole dB, is the only trim. It is 0 unless `factory_levels_hold_the_target` fails; then use the smallest change that passes, up or down.
- If no whole-dB trim meets both the peak and the loudness rule, keep the peak rule and add the kit to `LOUD_EXCEPTIONS` with the measured numbers in the comment.

Texts and code:
- Category `Percussion`. Tags from the "Character" list in ORGANISATION.md 6.2. Description of one or two sentences, 61 to 160 characters, naming the macros where there are some.
- In presets.rs a kit (a state with a `kit`) gets its own rule: at most one macro module; if there is one, its macros follow the existing rule for names, pins, CCs and description; flags as `Meta::play_of`, which gives keys and sequence false.
- Extend the generator of the hits. It computes each hash from the hit's state as the generator builds it, never as a typed string. sound.toml comes from `FACTORY` through the ignored test `write_factory_library`, as for the hits.
- The existing lines of golden_corpus.txt stay byte-identical; seven are added. No other existing preset file changes.
- No new dependency. Least code that works.
- Cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4` (if that says heavy is unknown, call /home/stcksmsh/.claude/plugins/cache/nonslop/nonslop/0.2.114/cli/nonslop instead). Never set CARGO_TARGET_DIR, never cargo clean. Run tests per target. Send long output to a file and read its end.
- Every checkout has its own build folder (kabl-target/checkouts/<hash>). Build only the targets you need, and never delete another checkout's folder.
- `git commit -s`, every commit with a body that says why and a blank line before Signed-off-by. No Claude attribution and no session link. Set the PR body with `gh api`. Never `git add -A`, never force-push, never merge.
- Write nothing under /home or /tmp. Scratch goes in /secondary/Programming/Github/kabl/.claude/tmp/kit-presets-2/, deleted at the end. Run tests that use temporary folders with TMPDIR set to that folder.
- No audio playback, offline renders only. Do not start the app on the default output.

## Edges
- Notes without a slot are silent: Impact Kit ignores 38, 39 and 42, and every kit has only the one tom note 45.
- Hat notes 42 and 44 play closed, 46 open. All three are one slot, so a closed hit cuts the open one by the voice itself.
- An untuned kick or tom still goes through the pitch route, so its `tune_hz` can differ in the last bits. Over the 1800 ms of the Impact kick that drift alone can come near -112 dB (estimated, not measured). The null test therefore gives the reference the same rounded value.
- Without the factory folder, or with a hit missing, the kit opens and that slot is silent.

## Deliverables
One PR, no captures. One paragraph in docs/decisions.md after "Drum kits inside a piece": the fixed ids of kits and hits, why Clap and Hat set their level in the voice, and that a kit has no master stage. The PR body lists for each kit the peak, loudness, kit trim and measured null. Render each kit to a WAV in the scratch folder only if the coordinator asks for clips.

## Done means
1. Each of the seven folders links as a supported kit (`Linked.kit` is 1), and its slots, notes, pans, chokes and stored values equal the tables. Test `the_factory_kits_hold_the_documented_values` in crates/ui/tests/drum_presets.rs, with the expected values written out in the test. Fails on master: the presets do not exist.
2. The committed checkpoint.json and log.jsonl of each kit are byte for byte what the generator writes, hashes included. Test `the_committed_kits_are_what_the_generator_writes` in crates/ui/tests/drum_presets.rs. Fails when a hit changes and the kits are not written again.
3. Each kit nulls against today's voices. The test takes the kit with all pans and its trim at 0 and plays every note of its slots, alone and together, at velocities 127 and 60. The reference is the bare voices with the params of the source preset, voice level included, each on its own pad, summed; for Drum Kit the sum goes through the same ladder. Values that a kit reaches through a route are given to the reference after the same rounding, and the test asserts that this is within 1 ppm of the source value. The residual peak is at or below -120 dB relative to the reference's peak. Test `every_kit_is_todays_voices` in crates/ui/tests/drum_presets.rs. Fails if a level sits outside the clap or hat voice, or a value is wrong.
4. As stored, the hat is louder on the right, the tom and snare on the left, the kick equal on both sides, in a kit that has them all. Test `the_kits_are_panned` in crates/ui/tests/drum_presets.rs. Fails with the pans at 0.
5. The macros move what they name: Groove Kit's Decay at 0 and 1 gives the render of a kick at 160 and 330 ms, Drive at 0 and 1 of 3 and 8 dB, Drum Kit's Kick Tune at 0 and 1 of 45 and 65 Hz, each within -80 dB; Bus Tone at 0 lowers the energy above 5 kHz of the hat. Test `the_kit_macros_reach_their_drums` in crates/ui/tests/drum_presets.rs. Fails if a route is dropped by the expansion.
6. `factory_references_match_their_sounds` in crates/ui/tests/library.rs passes with 30 references in the bank, and the other tests there pass with seven new `FACTORY` entries. Fails if a stored hash is stale.
7. `factory_levels_hold_the_target` in crates/ui/tests/factory_bank.rs and `every_preset_keeps_to_the_brief` in crates/ui/tests/presets.rs pass with the kits.
8. `browser_corpus_renders_as_it_did` in crates/ui/tests/golden_corpus.rs passes with `COUNT` 141. `git diff origin/master -- crates/ui/tests/golden_corpus.txt` shows seven added lines and none removed; none of them says "compile-error".
9. `git diff --stat origin/master -- patches` shows only the seven new folders.
10. `grep -n "no master stage" docs/decisions.md` finds the paragraph.
11. `cargo +1.100.0 test -p kabl-ui`, `-p kabl-engine --test active_envelopes --test fx_partition --test golden_renders --test kit --test sound_ref`, `-p kabl-core --test kabl_format`, `-p kabl-clap`, `cargo +1.100.0 build -p kabl-tools --example presets_drums`, `cargo fmt --all -- --check` and `.github/scripts/clippy.sh` pass.
