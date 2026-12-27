# Kit presets, part 1: the five drum hits

## Task
Background. A hit is a preset with one `drum.pad`, one drum voice and one `out`. A drum kit names a hit per slot. The engine and the app can already play both, but the factory bank holds no hit and no kit.

Add the five factory hits: Kick, Snare, Clap, Hat and Tom. Write a small generator for them, enter them in the library, and make the tests that walk the factory presets play them. Prove that each hit is today's drum voice.

The seven kits built from these hits are the next slice, claude/kit-presets-2. Do not add any kit here.

## Branch
claude/kit-presets, from origin/master

## Requires
kit-nested-ui (claude/kit-nested-ui, PR #450) merged.

## Scope
In: tools/examples/presets_drums.rs, patches/presets/kick, patches/presets/snare, patches/presets/clap, patches/presets/hat, patches/presets/tom, crates/ui/tests/drum_presets.rs, crates/ui/tests/presets.rs, crates/ui/tests/library.rs, crates/ui/tests/factory_bank.rs, crates/ui/tests/golden_corpus.rs, crates/ui/tests/golden_corpus.txt
Out: any kit preset, every existing preset, crates/engine/**, crates/modules/**, crates/core/**, crates/ui/src/**, docs/**, the drum voices rim, snap, shaker, cowbell, cymbal and ride

## Facts
Read at 7cee6147 (claude/kit-nested-ui before its merge), nothing run. "Inferred" marks what no test or line states.

What makes a hit:
- crates/core/src/sound_ref.rs:87-89: `Linked.hit` is true for a supported Sound with exactly one `drum.pad`, no `midi.in` and no kit. Supported needs exactly one `out`.
- A hit in `patches/presets/kick` has the id `factory:presets/kick` (`Linker::path`, same file). Its name comes from `sound.toml`.
- A slot or part can set a hit's value only when the hit pins it: `pin.<param>` on the module (crates/engine/src/sound_ref.rs:340-350, `exposed`). The value is stored as `k.<module id>.<param>`, so **the module ids of a hit are part of its interface** and must not change later.
- crates/engine/tests/kit.rs:77-101 (`hit`) builds exactly the needed graph: pad 1, drum 2, out 3; `gate`, `velocity`, `accent` cabled; the hat takes `gate` to `closed` and `open` to `open`; the kick has a route from the pad's `pitch` to `tune_hz` with amount 2.5.

The drum voices, crates/modules/src/builtins/drums.rs:
- `level_db` is -24 to 6 dB, default -3 (89). `vel_sens` defaults to 0.6, `accent_db` to 4.
- Kick: `tune_hz` 30-120 exponential, default 50; `decay_ms` 60-2000, default 420; `drive_db` default 8 (255-266). Tom: `tune_hz` 60-500 exponential, default 140; `decay_ms` default 380 (from 268). Snare: `tune_hz` 100-400 exponential, default 185; `decay_ms` 60-1200, default 260 (484-493). Hat: `tune_st` -12 to 12 linear, default 0; `open_ms` 100-2000 exponential, default 480 (850-858).
- **In the clap (795) and the hat (1014) `level_db` acts inside a `tanh`.** Lowering the level after the voice therefore does not sound the same as lowering it in the voice. In the kick and tom (401) and the snare (629) it is a plain gain at the end. The plan did not notice this. It is why Clap and Hat pin `level_db`, which ORGANISATION.md 4.6 does not list.

The pad, crates/modules/src/builtins/drum_pad.rs: with its default `note` of -1 any key plays it, and the mod wheel at 0.5 or more plays `open` instead of `gate`. Its `wheel` output is the wheel then, and a constant 1.0 in a kit. `pitch` is `tune` in semitones; a pitch route's full scale is 60.

A route's result is `norm(base) + source * amount / full scale`, clamped to 0..1 and mapped back. A routed parameter with a source of 0 still makes that round trip, so `tune_hz` can differ from the stored value in its last bits.

`PatchEditor::set_route_amount` clamps to -1..1 (crates/ui/src/editor.rs:512-523). Write the ops into a `PatchLog` directly, as `save_sound` does (crates/engine/tests/kit.rs:107-141): `append_new(Op::Group { ops }, 0, ..)` also keeps the time at 0, so every run writes the same bytes.

Generators and library entries:
- Existing generators are examples such as tools/examples/drum_kit_composite.rs, run with `cargo run -p kabl-tools --example ... -- write <dir>`. crates/ui/tests/composites_drum_kit.rs:9 includes one as a module and compares its output with the committed file (76-89). Copy that pattern.
- A preset folder holds meta.toml, checkpoint.json and log.jsonl, written by `kabl_core::save`, and sound.toml. The texts of sound.toml live in `FACTORY` (crates/ui/tests/library.rs:34); the ignored test `write_factory_library` (1027) writes the files from it, for all presets.
- `Meta::play_of` (crates/ui/src/library.rs:123) gives `keys = false, sequence = false` for a hit: it has no `midi.in` and no `clock`.

Tests that must change:
- crates/ui/tests/presets.rs `every_preset_keeps_to_the_brief` wants a macro module, `keys = true` and macro names in every folder of patches/presets.
- crates/ui/tests/library.rs: `every_factory_sound_is_discoverable_categorized_and_loads` (1160) and the search test (1230) compare the bank with `FACTORY`.
- crates/ui/tests/factory_bank.rs `factory_levels_hold_the_target` (696) renders every folder with `render_raw` (283), which plays keys only when a patch has a `midi.in`. A hit is silent there, which fails. Limits: peak -1 dBFS, loudness -19 +-5.5 dBFS (680-683).
- crates/ui/tests/golden_corpus.rs: `COUNT` is 129 (24) and golden_corpus.txt lists every patch. It plays a chord straight into the voices, which no pad hears. Outside Linux it refuses a near-silent render (`assert_clean`), and CI runs these tests on Windows (.github/workflows/ci.yml:228), so a hit must be struck there. `CompiledPatch::for_each_drum_pad` (crates/engine/src/compile.rs:2502) and `DrumPad::note_on(offset, note, velocity)` (drum_pad.rs:154) are public.

Tests that walk the bank and should pass unchanged; run them: crates/ui/tests/explain.rs, cable_stubs.rs, cg2_model.rs, browser.rs, crates/engine/tests/active_envelopes.rs, fx_partition.rs, golden_renders.rs, crates/core/tests/kabl_format.rs.

`factory_references_match_their_sounds` (crates/ui/tests/library.rs:1914) already checks that every stored hash in the bank matches its preset. Nothing to add for that.

The browser cannot audition a hit yet: crates/ui/src/sound_preview.rs:145 answers "makes no sound on its own". The kit browser slice changes that.

## Constraints
The hits. Module ids are 1 `drum.pad`, 2 the voice, 3 `out` in all five. Everything not listed stays at its module default, and the pad's note stays -1.

| Folder | Name | Voice | Pinned, in this order | Routes from the pad |
|---|---|---|---|---|
| kick | Kick | drum.kick | tune_hz, decay_ms, drive_db | pitch to tune_hz, amount 2.5 |
| snare | Snare | drum.snare | decay_ms | none |
| clap | Clap | drum.clap | level_db | none |
| hat | Hat | drum.hat | level_db | pitch to tune_st, amount 2.5; wheel to open_ms, see below |
| tom | Tom | drum.tom | tune_hz, decay_ms | pitch to tune_hz, amount 60 / (12 * log2(500 / 60)), about 1.635 |

- Compute the amounts from the `ParamInfo` ranges, not as typed decimals.
- Hat wheel route: store `open_ms` 150 and set the amount to `norm(480) - norm(150)` (about 0.388), so the wheel at 1 gives today's 480 ms. In a kit the wheel is always 1, so a kit's open hat is today's. At wheel 0.5 the open hat rings about 268 ms.
- Snare and Clap have no pitch route, so a slot's Tune does nothing on them: the plan names routes for kick, hat and tom only.
- The hit's `out` stays at 0 dB, unless item 5 fails; then change `out.level_db` in whole dB. Never add a limiter, compressor or any other module to pass a level rule.
- Category `Percussion`. Tags only from the "Character" list in docs/presets/ORGANISATION.md 6.2, one or two each. Description one or two sentences, 61 to 160 characters: what it is and what its knobs do; the hat's says that the mod wheel opens it.
- In presets.rs, give a hit (a state with a `drum.pad` and no `kit`) its own rule beside the existing one: no macro needed, flags as `Meta::play_of`, category Percussion, name, tags and description as above. The rule for all other presets stays as strict as it is.
- In factory_bank.rs and golden_corpus.rs, compile the expansion (`kabl_engine::sound_ref::expand` with a linker on the factory folder), which is the document itself when it holds no reference. When it holds a `drum.pad`, also strike it. In factory_bank.rs, repeat this at velocity 127, half a second apart: notes 36 and 42 together, 38 and 39 together, 45, 46. In golden_corpus.rs any fixed blocks do. The next slice's kits use the same code.
- The existing lines of golden_corpus.txt stay byte-identical; five are added. No other existing preset file changes: check with `git status` after `write_factory_library`, and restore any other sound.toml it rewrote.
- No new dependency. Least code that works.
- Cargo only as `nonslop heavy --size 8G -- cargo +1.100.0 ... -j 4` (if that says heavy is unknown, call /home/stcksmsh/.claude/plugins/cache/nonslop/nonslop/0.2.114/cli/nonslop instead). Never set CARGO_TARGET_DIR, never cargo clean. Run tests per target. Send long output to a file and read its end.
- Every checkout has its own build folder (kabl-target/checkouts/<hash>). Build only the targets you need, and never delete another checkout's folder.
- `git commit -s`, every commit with a body that says why and a blank line before Signed-off-by. No Claude attribution and no session link. Set the PR body with `gh api`. Never `git add -A`, never force-push, never merge.
- Write nothing under /home or /tmp. Scratch goes in /secondary/Programming/Github/kabl/.claude/tmp/kit-presets/, deleted at the end. Run tests that use temporary folders with TMPDIR set to that folder.
- No audio playback, offline renders only. Do not start the app on the default output.

## Edges
- The hat at wheel 0 plays closed for any key; at 0.5 and above it plays open.
- A slot tune of +12 on kick and tom doubles the frequency. Near the end of the range the route clamps: that is accepted.
- The level rule measures a hit alone, so its loudness may sit low. If a hit cannot reach the window with a peak at or under -1 dBFS, add it to `LOUD_EXCEPTIONS` with the measured numbers in the comment, as the four presets there have, and name it in the PR.

## Deliverables
One PR, no captures. The PR body lists peak and loudness of each hit, the measured null of each hit, and any `out` level that is not 0 dB.

## Done means
1. Each of the five folders links as a hit: `Linker::link` gives `supported` and `hit`, and `pins` equals the table. Test `every_factory_hit_is_a_hit` in crates/ui/tests/drum_presets.rs. Fails on master: the presets do not exist.
2. The committed checkpoint.json and log.jsonl of each hit are byte for byte what the generator writes. Test `the_committed_hits_are_what_the_generator_writes` in crates/ui/tests/drum_presets.rs. Fails when either is edited alone.
3. Each hit nulls against its bare voice at module defaults, driven by the same pad without the routes: residual peak at or below -120 dB relative to the voice's peak, for two strikes at velocity 127 and 60. The hat is checked closed and, with the wheel at 1, open. For a routed parameter the reference stores the value after the `to_norm`/`from_norm` round trip, and the test asserts that this is within 1 ppm of the module default. A hit's own `out` level is removed first. Test `every_hit_is_todays_voice` in crates/ui/tests/drum_presets.rs. Fails if a cable, a default or the hat's amount is wrong.
4. The pad's `tune` at +12 doubles the `tune_hz` that reaches kick and tom, seen as the same render as a voice stored at twice the frequency within -80 dB; the hat plays closed at wheel 0 and open at wheel 1. Test `tune_and_wheel_reach_the_voice` in crates/ui/tests/drum_presets.rs. Fails with an amount clamped to 1.
5. `factory_levels_hold_the_target` in crates/ui/tests/factory_bank.rs passes with the hits struck. Fails before the change with "silent" for all five.
6. `every_preset_keeps_to_the_brief` in crates/ui/tests/presets.rs passes with the separate rule for hits. Fails before the change on the missing macro.
7. `browser_corpus_renders_as_it_did` in crates/ui/tests/golden_corpus.rs passes with `COUNT` 134. `git diff origin/master -- crates/ui/tests/golden_corpus.txt` shows five added lines and none removed, and the five hashes differ from each other.
8. The library lists the five hits with their texts: the tests in crates/ui/tests/library.rs pass with five new `FACTORY` entries, `factory_references_match_their_sounds` included.
9. `git diff --stat origin/master -- patches` shows only the five new folders.
10. `cargo +1.100.0 test -p kabl-ui`, `-p kabl-engine --test active_envelopes --test fx_partition --test golden_renders --test kit`, `-p kabl-core --test kabl_format`, `cargo +1.100.0 build -p kabl-tools --example presets_drums`, `cargo fmt --all -- --check` and `.github/scripts/clippy.sh` pass.
