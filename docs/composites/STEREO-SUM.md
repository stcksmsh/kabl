# Stereo Sum (`kabl.stereo-sum` v1)

Row 4 of `docs/composites/BREADTH.md` §2, one of the four composites §3 recommends for 1.0. A
stereo return summed with a dry part: `split.left/right → mixer.in1 ×2 → join.left/right`. 26
hand-built instances in the factory patches, all outside the six earlier factory composites
(the split fed by a reverb 22, by a chorus 2, by a compressor 2). In 22 patches it sits right
after Space's reverb, so Space Return (the first pass's C6) is Space and Stereo Sum side by side.

**Status: prototype.** Built so it can be judged on captures and renders. A definition is
immutable once it ships (D09), so names, defaults and the face may still change before this
version is released. No factory patch uses it yet: migrating the instances is a later slice.

## Inside

- `split`: In's stereo signal; its `left` feeds the left mixer's `in1`, its `right` the right
  mixer's `in1`. A mono source on In comes out of both sides equally.
- `mixer` (left) and `mixer` (right): level 1 (the return) 1, level 2 (the dry part) 0.6,
  level 3 1 (the module default, unused). Their `in2` is Dry In.
- `join`: the left mixer's `out` on its `left`, the right mixer's on its `right`; its `out` is
  Out.

Defaults are within BREADTH's ranges (level 1 0.78–1, level 2 0.3–1, level 3 1, L = R in all
26): the return at full level, as it comes out of the reverb, and the dry part a little under
it, so the room stays audible around it. A 110 Hz saw at full scale on In, nothing on Dry In,
comes out unchanged on both sides: −0.0 dBFS peak and −4.8 dBFS RMS over eight seconds
(`wav`, below).

## Interface

Ports (interface keys 1–3):

| port | kind | inside |
|---|---|---|
| In | stereo audio in | `split.in` |
| Dry In | audio in | `mixer.in2` of both mixers (one source feeds both in 23 of 25 instances) |
| Out | stereo audio out | `join.out` |

Dry In is mono, as every dry source in the corpus is (a drum submix or a voice): it feeds both
mixers, so it sits in the middle of the stereo image. Nothing on In gives Dry In alone at Dry
level on both sides; nothing on Dry In gives the return alone.

Controls (interface keys 4–5):

| control | default | range | unit | inside |
|---|---|---|---|---|
| Return level | 1 | 0–1 | | `mixer.level1` of both mixers |
| Dry level | 0.6 | 0–1 | | `mixer.level2` of both mixers |

Each control drives both mixers through a presentation mapping (CI5) whose scales are the
mixer level's own 0–1, so L and R always move together. The unused level 3 and level 4 are
reachable through Inspect internals.

## Face

300 × 340 points:

- **Top row**: the knobs Return level and Dry level. Knobs, not sliders: a face slider follows
  the player's slider orientation setting.
- **Jacks** along the bottom edge: In and Dry In at the left, Out at the right. The return, the
  dry part and the output patch in from under the face, so their cables do not cross the knobs.

No artwork.

## Regenerating

`cargo run -p kabl-tools --example stereo_sum_composite -- write composites` writes
`composites/stereo-sum/v1.json`; two runs write the same bytes. `encapsulate_with` takes one
target per control, so the generator wraps with each control's first target and then sets the
mapped controls, as Dual Osc's does. `wav DIR` renders eight seconds of a 110 Hz saw on In
through the card at its defaults, nothing on Dry In, into the output, as `DIR/stereo-sum.wav`.
The captures are the `chrome_capture` scenes `stereo-sum-rack`, `stereo-sum-face` and
`stereo-sum-design`: a saw into a reverb on In and the same saw on Dry In, Out into the output.

## Tests

`crates/ui/tests/composites_stereo_sum.rs`:

- `the_committed_stereo_sum_is_what_the_generator_writes`: the generator's bytes equal the file.
- `stereo_sum_has_the_breadth_interface`: inserted into an empty rack, the split, two mixers and
  the join, the four cables between them and nothing else, the ports and controls with their
  keys and inner ends (Dry In, Return level and Dry level on both mixers), the mappings, the
  stored defaults listed above; every port and control on the face.
- `stereo_sum_is_in_the_composite_library`: the library behind the Sounds browser's Composites
  section lists it as a factory definition.
- `each_level_moves_both_sides_together`: with a stereo return whose sides differ and a saw on
  Dry In, each control writes the same value to both mixers and each output side is its return
  times Return level plus the dry saw times Dry level, within 1e-5, so neither side lags.
- `with_nothing_on_in_it_is_dry_in_alone_on_both_sides`: both sides are the dry saw times 0.6,
  finite, within 1e-5.
- `with_nothing_on_dry_in_it_is_the_return_alone`: each side is its side of the return, within
  1e-5.
- `a_mono_return_comes_out_on_both_sides`: a mono saw on In comes out on both sides, within
  1e-5.
- `two_stereo_sums_in_one_rack_are_independent`: moving one card's levels leaves the other's
  params and output alone.

`composites_factory.rs` `every_shipped_factory_definition_inserts` inserts it from the bank.
