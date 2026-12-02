# Tone Stage (`kabl.tone-stage` v1)

Row 3 of `docs/composites/BREADTH.md` §2, one of the four composites §3 recommends for 1.0. A
colour insert for any source: drive into a ladder tone filter into a trim. 48 hand-built
instances in the factory patches, 36 of them outside the six earlier factory composites (after
`osc.fm6` 15, after a VCA 16, on a Groove bus 5).

**Status: prototype.** Built so it can be judged on captures and renders. A definition is
immutable once it ships (D09), so names, defaults and the face may still change before this
version is released. No factory patch uses it yet: migrating the 48 instances is a later slice.

## The drive decision

The drive is in 39 of the 48 instances. This is one definition, with the drive; the 9
drive-less instances (all after a VCA) stay flat and are not migrated to this card. At 0 dB
drive and 0 dB drive trim the `drive` module passes its input sample for sample, so the card is
then the filter and trim alone (test `at_no_drive_it_is_the_filter_and_trim_alone`): a player
who wants no saturation turns Drive down, and a later slice can still decide whether the 9 may
use the card that way.

## Inside

- `drive`: 6 dB, its own trim −2 dB, mix 100 %. 6 dB raises quiet parts by about 2.4 dB; the
  trim takes most of it back.
- `filter.ladder`: cutoff 3200 Hz, resonance 0.2, its own drive 0 dB. Its `out` (low-pass)
  feeds the trim.
- `gain` (Trim): 0 dB. Its `out` is Out.

Defaults are a moderate drive and an open-ish tone, within BREADTH's ranges (drive 0–29.7 dB,
drive trim −10–5 dB, cutoff 180–20000 Hz, resonance 0–0.6, trim −12–14.5 dB). A 110 Hz saw at
full scale comes out at −3.8 dBFS peak and −8.7 dBFS RMS, 3.9 dB quieter than the dry saw's
−4.8 dBFS RMS. Trim is there to bring it back up.

## Interface

Ports (interface keys 1–4):

| port | kind | inside |
|---|---|---|
| In | audio in | `drive.in` |
| Cutoff mod | modulation in | `filter.ladder.cutoff_hz` (17 instances patch a cable here) |
| Trim mod | modulation in | `gain.gain_db` (3 instances) |
| Out | audio out | `gain.out` |

Controls (interface keys 5–9):

| control | default | range | unit | inside |
|---|---|---|---|---|
| Drive | 6 | 0–36 | dB | `drive.drive_db` |
| Drive trim | −2 | −24–12 | dB | `drive.trim_db` |
| Tone | 3200 | 20–20000 (exponential) | Hz | `filter.ladder.cutoff_hz` |
| Resonance | 0.2 | 0–1 | | `filter.ladder.resonance` |
| Trim | 0 | −60–24 | dB | `gain.gain_db` |

Every control uses its parameter's own range and curve, so none has a presentation mapping
(CI5): Tone already turns through Hz on the ladder's exponential curve, and narrowing a range to
BREADTH's would hide values the patches may want. The ladder's own drive stays at 0 dB and is
reachable through Inspect internals.

## Face

570 × 340 points:

- **Top row**: In at the left, where a source beside the card patches in; the ladder's response
  display; Cutoff mod and Trim mod (110 points wide, so their labels show whole); Out at the
  right.
- **Knobs**, one row under it: Drive, Drive trim, Tone, Resonance, and Trim under Trim mod.
  Knobs, not sliders: a face slider follows the player's slider orientation setting.

The display shares the top row because it tags its cutoff and resonance handle below the
handle, which at a low resonance is the display's bottom edge. A knob needs 110 of the face's
height, so a display in a middle band would put that tag over a knob's name. No artwork.

## Regenerating

`cargo run -p kabl-tools --example tone_stage_composite -- write composites` writes
`composites/tone-stage/v1.json`; two runs write the same bytes. `wav DIR` renders eight seconds
of a 110 Hz saw through the card at its defaults into the output, as `DIR/tone-stage.wav`. The
captures are the `chrome_capture` scenes `tone-stage-rack`, `tone-stage-face` and
`tone-stage-design`: a saw oscillator into Tone Stage into the output.

## Tests

`crates/ui/tests/composites_tone_stage.rs`:

- `the_committed_tone_stage_is_what_the_generator_writes`: the generator's bytes equal the file.
- `tone_stage_has_the_breadth_interface`: inserted into an empty rack, the three modules, their
  two cables and nothing else, the ports with their keys and inner ends, the controls with their
  parameter, range and default, as listed above; every port and control on the face.
- `tone_stage_is_in_the_composite_library`: the library behind the Sounds browser's Composites
  section lists it as a factory definition.
- `tone_stage_passes_a_signal_and_keeps_silence_silent`: a saw into In comes out; with nothing
  on In, the output RMS is below 1e-6.
- `each_control_and_mod_port_reaches_its_inner_param`: each control writes its inner param and
  changes the output; a signal on each mod port changes it too.
- `at_no_drive_it_is_the_filter_and_trim_alone`: at 0 dB drive and drive trim, Out matches the
  ladder and the trim built flat with the same settings within 1e-6.
- `two_tone_stages_in_one_rack_are_independent`: moving one card's Tone leaves the other's
  param and output alone.

`composites_factory.rs` `every_shipped_factory_definition_inserts` inserts it from the bank.
