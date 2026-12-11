# Dual Osc (`kabl.dual-osc` v2)

Row 2 of `docs/composites/BREADTH.md` §2, one of the four composites §3 recommends for 1.0. The
two-oscillator source most voices start from: two `osc.va` into a mixer. 94 hand-built
instances in the factory patches, 26 of them outside the six earlier factory composites (a
plain pair 23, a pair plus noise or ringmod on the mixer's third input 3).

**Status: prototype.** Built so it can be judged on captures and renders. A definition is
immutable once it ships (D09), so names, defaults and the face may still change before this
version is released. No factory patch uses it yet: migrating the instances is a later slice.

v2 is v1 with a reset default on each mapped control, at the value the card is built at: a
double-click returns Unison to 1, Detune to 12 ct and Osc 2 tune to 0 st. v1 reset Detune to
the oscillator's own 15 ct. v1 stays in the bank, unchanged, for patches that embed it.

## Inside

- `osc.va` (osc 1): saw, `base_hz` 261.63 (C4, the module default, so a pitch of 0 semitones
  plays C4), unison 1, detune 12 ct, fine 0. Its `out` feeds `mixer.in1`.
- `osc.va` (osc 2): the same, fine +7 ct. Its `out` feeds `mixer.in2`.
- `mixer`: level 1 0.6, level 2 0.4, level 3 1 (the module default, kept: Extra In comes in
  at full level). Its `out` is Out.

Defaults are two saws 7 cents apart, osc 2 audible under osc 1, all within BREADTH's ranges
(waveform 0–3, unison 1–8 and 1–4, detune 0–37 and 1.4–20 ct, fine −30–10 ct, level 1
0.07–1, level 2 0–0.6, level 3 0–1). The levels sum to 1, so the pair peaks near full scale
without clipping. With nothing on Pitch, eight seconds at the defaults come out at −0.1 dBFS
peak and −7.7 dBFS RMS (`wav`, below).

## Interface

Ports (interface keys 1–5):

| port | kind | inside |
|---|---|---|
| Pitch | pitch in | `osc 1.pitch` and `osc 2.pitch` (fan-in: one source feeds both, as in 88 of 94 instances) |
| Fine mod 1 | modulation in | `osc 1.fine` (vibrato) |
| Fine mod 2 | modulation in | `osc 2.fine` (vibrato) |
| Extra In | audio in | `mixer.in3`, at level 3 = 1 (26 instances use it) |
| Out | audio out | `mixer.out` |

A cable into Fine mod 1 or 2 is a route with its own amount, on the outside: a macro moving
that amount keeps working as it does on any route.

Controls (interface keys 6–13):

| control | default | range shown | unit | inside |
|---|---|---|---|---|
| Wave 1 | saw | sine, triangle, saw, square | | `osc 1.waveform` |
| Wave 2 | saw | sine, triangle, saw, square | | `osc 2.waveform` |
| Unison | 1 | 1–8 | | `osc 1.unison` and `osc 2.unison`, both 1–8 |
| Detune | 12 | 0–40 | ct | `osc 1.detune` and `osc 2.detune`, both 0–40 |
| Osc 2 tune | 0 | −36–+12 | st | `osc 2.base_hz`, 32.70–523.26 Hz (exponential, so 0 st is osc 1's 261.63 Hz) |
| Osc 2 fine | +7 | −100–100 | ct | `osc 2.fine` |
| Level 1 | 0.6 | 0–1 | | `mixer.level1` |
| Level 2 | 0.4 | 0–1 | | `mixer.level2` |

Unison, Detune and Osc 2 tune carry a presentation mapping (CI5). Unison and Detune drive both
oscillators, so the pair stays matched as it thickens. Osc 2 tune shows semitones from osc 1
instead of osc 2's frequency, so −12 is an octave below. The others use their parameter's own
range. Detune only spreads unison voices: at Unison 1 it changes nothing, as on `osc.va` itself.
Osc 1's frequency, pulse width and the unison shaping are reachable through Inspect internals.

## Face

480 × 340 points:

- **Top row**: Wave 1 over Wave 2 as waveform glyphs at the left, then the knobs Detune, Osc 2
  tune, Osc 2 fine, Level 1, Level 2. Unison is off the face, under "More controls", as on
  Analog Voice: a stepped parameter needs a selector, and its sixteen steps need 288 points.
  Knobs, not sliders: a face slider follows the player's slider orientation setting.
- **Jacks** along the bottom edge: Pitch, Fine mod 1, Fine mod 2 and Extra In at the left, Out
  at the right. A keyboard, modulators and the output patch in from under the face, so their
  cables do not cross the knobs.

No artwork.

## Regenerating

`cargo run -p kabl-tools --example dual_osc_composite -- write composites` writes the newest,
`composites/dual-osc/v2.json`; two runs write the same bytes. The generator still builds v1,
so its test can check `v1.json` too. `wav DIR` renders eight seconds
of the card at its defaults, nothing on Pitch, into the output, as `DIR/dual-osc.wav`. The
captures are the `chrome_capture` scenes `dual-osc-rack`, `dual-osc-face` and
`dual-osc-design`: a MIDI input's pitch on Pitch, Out into the output.

## Tests

`crates/ui/tests/composites_dual_osc.rs`:

- `the_committed_dual_osc_is_what_the_generator_writes`: the generator's bytes equal each
  version's file.
- `v2_differs_from_v1_only_in_its_version_and_reset_defaults`: with the root's version and the
  mappings' defaults set aside, the two packages are the same.
- `a_fresh_card_sits_at_its_reset_defaults`: on a new v2 card each mapped control's default maps
  every target to its stored value.
- `a_double_click_resets_detune_to_twelve_cents`: Detune turned to 30 ct and double-clicked on
  the face is 12 ct on both oscillators.
- `v1_still_loads_without_reset_defaults_and_stays_v1`: v1 decodes and inserts with no reset
  defaults, its Detune resets to the oscillator's default, and a saved patch keeps v1.
- `dual_osc_has_the_breadth_interface`: inserted into an empty rack, the two oscillators and the
  mixer, the two cables into the mixer and nothing else, the ports and controls with their keys
  and inner ends (Pitch, Unison and Detune on both oscillators), the three mappings, the stored
  defaults listed above; every port and control but Unison on the face.
- `dual_osc_is_in_the_composite_library`: the library behind the Sounds browser's Composites
  section lists it as a factory definition.
- `each_control_reaches_its_inner_params`: each control writes its inner param, both
  oscillators' for Unison and Detune, and changes the output.
- `pitch_reaches_both_oscillators_and_each_fine_mod_its_own`: a pitch on Pitch moves each
  oscillator heard alone; an LFO on Fine mod 1 moves osc 1 and leaves osc 2 sample for sample,
  and Fine mod 2 the other way round.
- `it_is_the_flat_pair_unpatched_and_at_unison_one_with_detune_up`: with nothing on Pitch the
  output is finite and matches the flat oscillators and mixer within 1e-6; at Unison 1 with
  Detune 40 too, and it equals the Detune 12 output.
- `at_level_two_zero_it_is_osc_one_alone`: at Level 2 = 0 the output matches osc 1 alone
  through the mixer within 1e-6.
- `extra_in_sums_at_full_level`: a saw on Extra In adds itself at level 1, within 1e-5.
- `two_dual_oscs_in_one_rack_are_independent`: moving one card's Detune and Level 1 leaves the
  other's params and output alone.

`composites_factory.rs` `every_shipped_factory_definition_inserts` inserts both versions from
the bank. The other tests use v2.
