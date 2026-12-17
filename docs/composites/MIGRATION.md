# Migrating factory patches to composites (CM1)

ROADMAP CM1. A migrated factory patch is its generator's flat build with instances of factory
composites (`composites/<name>/v1.json`) appended to the log. Nothing the generator built
changes: the same modules, cables, labels, tables, ids and id order, so the compiled graph and
the sound are the same sample for sample. Only `composites` is new, and in the repacked patches
(step 4) the top level's stored positions. Lichen is the first
(validation case); laundromat, balcony, corner-store and willow follow, then CM2.

## Method

1. Build the flat patch as before (`(p.build)()`, `rack.trim`), and take its log.
2. Find each group in the built state by walking cables from a module kind, never by
   hard-coded ids (`migrate::next`, `migrate::fed`).
3. `migrate::wrap(log, "<name>", &[leaves])` makes the group an instance of `kabl.<name>` v1.
   `leaves[i]` stands for the definition's i-th module in id order. It checks that the kinds and
   the cables between the leaves are the definition's exactly and that every cable crossing the
   boundary lands on one of its ports, and panics with the difference otherwise. It appends
   `SetComposite` through `composites::encapsulate_with` (one target per control, interface-only
   face), then `composites::set` with the definition's full record (multi-target controls,
   mappings, the whole face) when that differs. Stored values are never touched, so a value
   outside a control's display range is not clamped.
4. Laundromat, Balcony and Corner Store: `migrate::repack(log, lift)` packs the top level
   left. A card takes its first member's slot and the rest of the group's slots stay empty, so
   the rack drew gaps there (issue #304: Laundromat's and Balcony's row 3 after Drum Kit,
   Balcony's row 1 after the divider). Each row's items (modules outside every composite and
   top-level cards, in the order the rack draws them) are put edge to edge from the rack's left
   edge at the widths the rack draws, as one `Group` of `MoveModule` and `SetComposite`
   entries. Members keep their stored positions. `lift` moves the items stored at a height onto
   the end of another rack row: Corner Store's keys' row stopped after Amp Env, and its keys'
   gain sat on the next generator row (y 620), which the rack draws merged with the bus row
   (y 920); that row (the keys' gain, the clock and both Sequenced Part + Sub cards) is lifted
   onto the keys' row, so Corner Store draws three rows. Positions do not reach the engine.
   Lichen and Willow are not repacked and stay byte-identical.
5. `write` saves the log and rewrites `log.jsonl` with every entry stamped at `t_ms` 0. The
   `PatchEditor` stamps the wall clock, which only undo coalescing reads; without this two runs
   would differ.

The code: `tools/examples/composite_gen/migrate.rs` (the generic wrap, `log_jsonl`, and
`piece_composites`, which finds the groups, and `repack`), `tools/examples/composite_gen/piece.rs` (the
pieces' `flat`, `migrated`, `clip`, and each piece's group list) and
`tools/examples/composite_gen/groove.rs` (the same for `presets_groove` and
`presets_keys_pluck`, whose presets have the grooves' shape). `presets_piece write`,
`presets_groove write` and `presets_keys_pluck write` write `migrated(slug)` for every preset;
`write <patches> <slug ...>` writes only the named ones.

A group that almost matches (an extra cable, a missing module, a route into a leaf the
definition has no port for, a different chain order) stays flat. Do not change a definition to
fit it: definitions are immutable once released (D09). List it below with the reason.

## Proofs

Each one is run on the patch at `origin/master` (before) and on the branch (after).

| proof | how | Lichen |
|---|---|---|
| Structural identity | `crates/ui/tests/migration_lichen.rs` `replays_the_flat_build_with_only_composites_added`: the committed patch replayed has the flat build's `modules`, `cables`, `labels`, `tables`, and equals it once `composites` is cleared; the instance list is pinned. In a repacked patch the top-level modules' stored positions are left out of the comparison | pass |
| The file is the generator's | same test file, `the_committed_log_is_what_the_generator_writes`: committed `log.jsonl` equals `log_jsonl(&migrated(..))` byte for byte | pass |
| Generator is stable | `presets_piece -- write A lichen`, then `write B lichen`; `diff -r A B` and `diff -r A patches/presets/lichen` | both empty |
| Golden hashes | `cargo test -p kabl-engine --test golden_renders` and `-p kabl-ui --test golden_corpus`, no hash file edited | pass |
| Transport render | `cargo run --release -p kabl-engine --example render_hash -- 20 <before> <after>` | `31e590a3145158ad` both |
| Cues, macros, recall | `the_cued_clip_after_a_recall_matches_the_flat_build`: the scripted clip launches the four cues on their bars (macro morphs and routes play), and differs from the same phrase without cues, so the cues fire; the committed state round-trips through JSON and renders the same PCM as the flat build | pass |
| Scripted clip | `presets_piece -- clips <before> <out1> lichen` and `clips <after> <out2> lichen`; `cmp` the WAVs | identical |

"Recall" here is the `PatchState` JSON round-trip that `SoundState.patch` performs
(`crates/clap/src/sound_state.rs`); the UI crate's tests do not depend on `kabl-clap`, so the
test does not build a whole `SoundState`.

Cue references, MIDI CC maps and host automation slots address leaf ids and parameter names,
which do not change, so the structural test covers them.

## Applying it to the next generator

1. Add the piece to `migrated` in `piece.rs` (or the generator's own child module) with a
   function that finds its groups and calls `wrap`. Run `write` and read each panic: it names
   the group and the difference; leave that group flat and note it here.
2. Copy `migration_lichen.rs` for the patch: the pinned instance list, the byte check and the
   cued clip.
3. Run the table's commands before and after and put the results in the PR.

## Lichen

76 modules, 8 instances; 53 objects at the top level instead of 76.

| instance | modules (id: kind) |
|---|---|
| Sequenced Part | bass: 4 seq, 5 osc.va, 6 env.adsr, 7 vca, 8 gain, 9 filter.svf |
| Sequenced Part | stab: 10 seq, 11 osc.va, 12 env.adsr, 13 vca, 14 gain, 15 filter.svf |
| Sequenced Part | pad: 16 seq, 19 osc.va, 20 env.adsr, 21 vca, 22 gain, 23 filter.svf (its clock dividers 17, 18 stay outside) |
| Amp Env | keys: 26 env.adsr, 27 vca |
| Amp Env | random line 1: 35 env.adsr, 37 vca |
| Amp Env | random line 2: 42 env.adsr, 44 vca |
| Space | drum send: 69 split, 70 delay, 71 reverb |
| Stereo Sum | drum return: 72 split, 73 mixer, 74 mixer, 75 join |

Left flat:

- **Drum Kit** (59-68: grid, five drums, mixers, ladder). The kinds and inner cables match,
  but the Focus macro routes into the hat's, snare's and tom's `level_db`, and the definition
  has no port for them.
- **Glue Bus / Tone Stage on the bus** (52-58). Unity mixers sit between the drive, the ladder
  and the gain (drive → mixer → ladder → mixer → gain), and there is one compressor where Glue
  Bus has two.
- **Tone Stage on the keys** (28 ladder, 29 gain). No drive: TONE-STAGE.md leaves drive-less
  stages flat. BREADTH.md §3 counts this one.
- **Space on the keys' echo** (46-50). Delay → reverb → split, where Space is split → delay →
  reverb.
- **Analog Voice / Dual Osc** (keys 24-25, random lines 30-34, 36, 39-41, 43). One oscillator
  per voice; both definitions have two.
- The macros, cues, clock, mixers 31 and 51, gains 38 and 45, and the output are not part of
  any definition.

## Laundromat

52 modules, 6 instances; 24 objects at the top level instead of 52. The proofs above, run the
same way (`crates/ui/tests/migration_laundromat.rs`): all pass; `write` twice and against the
committed dir, `diff -r` empty; `render_hash -- 20` `e189ad8056f23205` before and after;
`clips` WAVs identical.

| instance | modules (id: kind) |
|---|---|
| Sequenced Part | bass: 4 seq, 6 osc.va, 7 env.adsr, 8 vca, 9 gain, 10 filter.svf (its clock divider 5 stays outside) |
| Sequenced Part | stab 1: 11 seq, 12 osc.va, 13 env.adsr, 14 vca, 15 gain, 16 filter.svf |
| Sequenced Part | stab 2: 17 seq, 18 osc.va, 19 env.adsr, 20 vca, 21 gain, 22 filter.svf |
| Amp Env | keys: 25 env.adsr, 26 vca |
| Drum Kit | 38 grid, 39-43 drums, 44-45 mixers, 46 ladder, 47 mixer. The kick keys the duck's sidechain through the Kick port; Sweep moves the hats' ladder through Tone mod |
| Stereo Sum | bus return: 48 split, 49 mixer, 50 mixer, 51 join |

Unlike Lichen's, Laundromat's Drum Kit has no Focus macro, so it matches.

Repacked (Method, step 4): rows packed left, no lift. `each_rack_row_is_packed_left` in
`migration_laundromat.rs`, `migration_balcony.rs` and `migration_corner_store.rs` asserts that
`crates/ui/tests/support/rack_rows.rs` finds no gap: each row's items, as the rack draws them
at 1440x900 and 4000x2400, touch from the rack's left edge, and at 1440x900 every row between
the first and the last reaches the view's right edge.

Left flat:

- **Glue Bus / Tone Stage on the bus** (29-37). Mixer → drive → bitcrusher → mixer → ladder →
  mixer → gain → compressor → compressor (the duck). The bitcrusher and the unity mixers sit
  between the drive, the ladder and the gain, and there is no gain between the compressors
  where Glue Bus has one. BREADTH.md §3 counts Laundromat under Tone Stage.
- **Tone Stage on the keys** (27 ladder, 28 gain). No drive, as on Lichen's keys.
- **Analog Voice / Dual Osc** (keys 24, and each line's oscillator). One oscillator per voice.
- The macros, cues, clock, the clock divider, MIDI input, mixer 29 and the output are not part
  of any definition. There is no Space: Laundromat has no echo or room.

## Balcony

77 modules, 9 instances; 35 objects at the top level instead of 77. The proofs above, run the
same way (`crates/ui/tests/migration_balcony.rs`): all pass; `write` twice and against the
committed dir, `diff -r` empty; `render_hash -- 20` `e383204ad324a26f` before and after;
`clips` WAVs identical. Lichen and Laundromat written again are byte-identical to their
committed dirs.

| instance | modules (id: kind) |
|---|---|
| Sequenced Part + Sub | bass: 4 seq, 6 osc.va, 9 osc.va (sub), 7 env.adsr, 10 mixer, 8 vca, 11 gain, 12 filter.svf (its clock divider 5 stays outside) |
| Sequenced Part | chord 1: 13 seq, 16 osc.va, 17 env.adsr, 18 vca, 19 gain, 20 filter.svf (dividers 14, 15 outside) |
| Sequenced Part | chord 2: 21 seq, 24 osc.va, 25 env.adsr, 26 vca, 27 gain, 28 filter.svf (dividers 22, 23 outside) |
| Sequenced Part | chord 3: 29 seq, 32 osc.va, 33 env.adsr, 34 vca, 35 gain, 36 filter.svf (dividers 30, 31 outside) |
| Sequenced Part | sparkle: 37 seq, 39 osc.va, 40 env.adsr, 41 vca, 42 gain, 43 filter.svf (divider 38 outside) |
| Amp Env | keys: 46 env.adsr, 47 vca |
| Drum Kit | 59 grid, 60-64 drums, 65-66 mixers, 67 ladder, 68 mixer. The kick keys the duck's sidechain through the Kick port; Lift moves the hats' ladder through Tone mod |
| Space | tail: 72 split, 70 delay, 71 reverb |
| Stereo Sum | tail return: 73 split, 74 mixer, 75 mixer, 76 join |

The bass is the first piece line with a sub oscillator (its sequencer's pitch feeds two
oscillators), so `piece_composites` wraps such a line as Sequenced Part + Sub; lines with one
oscillator are wrapped as before.

Repacked as Laundromat (rows packed left, no lift).

Left flat:

- **Glue Bus / Tone Stage on the bus** (50-58). Mixer → mixer → drive → mixer → ladder → mixer
  → gain → compressor → compressor (the duck). Unity mixers sit between the drive, the ladder
  and the gain, and there is no gain between the compressors where Glue Bus has one.
  BREADTH.md §3 counts Balcony under Tone Stage; neither this chain nor the keys' match.
- **Tone Stage on the keys** (48 ladder, 49 gain). No drive, as on Lichen's and Laundromat's
  keys.
- **Analog Voice / Dual Osc** (keys 45). One oscillator.
- The chorus (69), macros, cues, clock, clock dividers, MIDI input and the output are not part
  of any definition.

## Corner Store

The first groove (`presets_groove.rs`, connected through `composite_gen/groove.rs`). 49
modules, 5 instances; 29 objects at the top level instead of 49. The proofs above, run the
same way (`crates/ui/tests/migration_corner_store.rs`): all pass; `presets_groove -- write A
corner-store` twice and against the committed dir, `diff -r` empty; `render_hash -- 20`
`66a18df86484c0f8` before and after. Lichen, Laundromat and Balcony written again are
byte-identical to their committed dirs.

Corner Store has no cues. The clip test plays the groove's phrase with the stored macros and
again with all four macros at 1 (Swing's tempo and swing, Wah's cutoff and resonance, Bite's
drive, Room's echo and reverb mix): the macro-moved clip differs from the stored one, and both
are PCM-equal between the flat build and the migrated patch after a JSON round-trip.

| instance | modules (id: kind) |
|---|---|
| Sequenced Part + Sub | bass: 12 seq, 13 osc.va, 14 osc.va (sub), 15 env.adsr, 16 mixer, 17 vca, 18 gain, 19 filter.svf |
| Sequenced Part + Sub | stab: 20 seq, 21 osc.va, 22 osc.va, 23 env.adsr, 24 mixer, 25 vca, 26 gain, 27 filter.svf |
| Amp Env | keys: 8 env.adsr, 9 vca |
| Space | send: 44 split, 42 delay, 43 reverb |
| Stereo Sum | return: 47 split, 45 mixer, 46 mixer, 48 join; the drums come in at Dry In |

`piece_composites` now skips an envelope that feeds no cable: the keys' filter envelope (7)
only routes into the ladder's cutoff, and there is no definition for a lone envelope. The
pieces have none, so Lichen, Laundromat and Balcony are unchanged.

Repacked with a lift (Method, step 4): rows 0 and 2 packed left; the keys' gain (10), the clock
(11) and both Sequenced Part + Sub cards follow Amp Env on row 1.

Left flat:

- **Glue Bus / Tone Stage on the bus** (29 drive, 30 ladder, 31 gain, 32-33 compressors). The
  chain is Tone Stage's, but Wah routes into the ladder's resonance and Bite into the drive's
  `drive_db` and `trim_db`, and Tone Stage has ports only for the cutoff and the trim (`wrap`:
  "No curated port covers cable 59 (#30.resonance ...); cable 60 (#29.drive_db ...); cable 61
  (#29.trim_db ...)"). Glue Bus also feeds the duck's `sc` through a gain; here the kick feeds it
  directly. BREADTH.md §3 does not count Corner Store under Tone Stage.
- **Drum Kit** (34 grid, 35-39 drums, 40-41 mixers). Kick, snare, clap and hats share one mixer
  and the tom joins in a second; the definition has a separate kick mixer and a ladder on the
  clap, hat and snare mix.
- **Analog Voice / Dual Osc** (keys 3 osc.va, 4 mixer, 5 drive, 6 ladder, 7 env.adsr, 10 gain).
  One oscillator.
- The macros, clock, MIDI input, mixer 28 and the output are not part of any definition.

## Willow

The first key or pluck (`presets_keys_pluck.rs`, connected through `composite_gen/groove.rs`,
the grooves' child: the two generators' `Preset`, `presets`, `level_trim` and `render` have the
same shapes). 11 modules, 2 instances; 7 objects at the top level instead of 11. The proofs
above, run the same way (`crates/ui/tests/migration_willow.rs`): all pass; `presets_keys_pluck
-- write A willow` twice and against the committed dir, `diff -r` empty (the test
`writing_twice_gives_the_committed_files` runs the same command twice); `render_hash -- 20`
`23c98cde50718475` before and after. Lichen, Laundromat, Balcony and Corner Store written again
are byte-identical to their committed dirs.

Willow has no cues. As for Corner Store, the clip test plays the phrase with the stored macros
and again with all four at 1 (Nail's FM index and partial levels, Ring's decays, release and
trim, Halo's detune, Hall's reverb decay and echo feedback): the macro-moved clip differs from
the stored one, and both are PCM-equal between the flat build and the migrated patch after a
JSON round-trip.

| instance | modules (id: kind) |
|---|---|
| Tone Stage | 4 drive, 5 filter.ladder, 6 gain. Ring moves the trim through Trim mod |
| Space | 10 split, 8 delay, 9 reverb. Hall moves the reverb's decay and the echo's feedback through Decay mod and Feedback mod; the reverb feeds the output directly |

`piece_composites` gains a "tone-stage" group (each drive into a ladder into a gain), and its
"space" group sums the return in a Stereo Sum only when the reverb feeds a split: Willow's
reverb goes straight to the output. The other migrated patches pass neither case, so they are
unchanged.

Willow's drive is light (1.62 dB, its trim 0 dB), but it is there, so this chain is not one of
the drive-less ones TONE-STAGE.md leaves open.

Left flat:

- **The FM voice** (3 osc.fm6). No definition wraps an `osc.fm6`.
- The chorus (7), macros, MIDI input and the output are not part of any definition.

## Gantry

87 modules, 7 song-local composites; 13 objects at the top level instead of 87. No group
matches a factory definition (the stab is a 29-module voice, the pads have no filter, the drum
mix has three level routes), so `composite_gen/gantry.rs` makes each part its own composite,
`gantry-<part>` version 0, as a group made in the app would be. A part is what its source (the
drum grid, each line's sequencer, the MIDI input's voice) alone reaches, plus the modules that
only feed it; where parts meet is the Mix; the noise riser, which only feeds the Mix, is its own
part. The macros, cues, clock, MIDI input and output stay at the top level and move into rows.
Rows (`rack::row_y`): the macros, cues, clock and MIDI input; Drums, Rumble, Stab; Keys, Pads;
Riser, Mix and the output. Each part carries its own help text and an authored face: its knobs
along the top, its ports as jacks along the bottom edge (two rows past four ports), the card as
wide as the wider of the two.
Every cable crossing a part's edge lands on a port; no route into a cable parameter crosses.

| part | modules |
|---|---|
| Drums | 47 grid, 48-52 drums, 53-56 mixers and hat filter |
| Rumble | 4 seq, 5 divider, 6-10 voice, 60 mixer |
| Stab | 11 seq, 67-94 (voice, LFOs, random, dividers, drive, limiter) |
| Keys | 32-36 |
| Pads | 17-30 (two lines with dividers) |
| Mix | 37, 38, 41-46, 57-59, 61, 63 |
| Riser | 39 noise, 40 vca |

Proofs: `crates/ui/tests/migration_gantry.rs` (structure, rows, help and faces, generator
bytes, the cued song after a JSON recall equals the flat build's, sample for sample); `write` twice, `diff -r` empty;
`render_hash -- 20` `6ade7cdf6a385fd1` before and after; Lichen, Laundromat and Balcony
written again are byte-identical.

Grouping Gantry needed one fix: `composites::validate` refused a cue picking a drum grid's
bank (`cue<n>.seq.<grid>`), so no group could be made in this song, in the app either.
