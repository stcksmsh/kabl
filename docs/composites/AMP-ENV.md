# Amp Env (`kabl.amp-env` v1)

Row 1 of `docs/composites/BREADTH.md` §2, one of the four composites §3 recommends for 1.0. The
envelope-shaped amplifier every voice needs: an ADSR envelope into a VCA's CV. 188 hand-built
instances in the factory patches, 59 of them outside the six earlier factory composites (keys
voices `osc → vca → ladder` 9, keys/pluck `mixer → vca → drive` 9, learning voices `svf → vca`
10, the rest one or two each).

**Status: prototype.** Built so it can be judged on captures and renders. A definition is
immutable once it ships (D09), so names, defaults and the face may still change before this
version is released. No factory patch uses it yet: migrating the instances is a later slice.

## Inside

- `env.adsr`: attack 5 ms, decay 400 ms, sustain 0.6, release 300 ms, timing continuous (the
  module's default). Its `out` feeds the VCA's `cv` and is Env Out.
- `vca`: gain 0, as in all 188 instances, linear response. With gain 0 the envelope alone opens
  it, so with nothing on Gate the card is silent.

Defaults are a keys-like envelope within BREADTH's ranges (attack 0.5–3200 ms, decay
20–2600 ms, sustain 0–1, release 6–5500 ms): a fast attack with no click, a decay that lets a
struck note fall to a sustain a little over half, and a short release so held chords do not
smear. A 110 Hz saw at full scale gated by a clock at 120 BPM (a 62.5 ms gate every 125 ms)
comes out at −0.0 dBFS peak and −5.4 dBFS RMS.

## Interface

Ports (interface keys 1–4):

| port | kind | inside |
|---|---|---|
| In | audio in | `vca.in` |
| Gate | gate in | `env.adsr.gate` |
| Out | audio out | `vca.out` |
| Env Out | envelope out | `env.adsr.out` (19 instances also drive something outside) |

Controls (interface keys 5–8):

| control | default | range | unit | inside |
|---|---|---|---|---|
| Attack | 5 | 0.1–10000 (exponential) | ms | `env.adsr.attack_ms` |
| Decay | 400 | 0.1–10000 (exponential) | ms | `env.adsr.decay_ms` |
| Sustain | 0.6 | 0–1 | | `env.adsr.sustain` |
| Release | 300 | 0.1–10000 (exponential) | ms | `env.adsr.release_ms` |

Every control uses its parameter's own range and curve, so none has a presentation mapping
(CI5). The VCA's gain and response and the envelope's timing mode are reachable through
Inspect internals.

## Face

510 × 340 points:

- **Top row**: the envelope's display at the left, then the knobs Attack, Decay, Sustain,
  Release. Nothing sits under the display, so the tag it draws below its handle covers no
  knob's name. Knobs, not sliders: a face slider follows the player's slider orientation
  setting.
- **Jacks** along the bottom edge: In and Gate at the left, Env Out and Out at the right. A
  source, a gate and the output patch in from under the face, so their cables do not cross the
  knobs.

No artwork.

## Regenerating

`cargo run -p kabl-tools --example amp_env_composite -- write composites` writes
`composites/amp-env/v1.json`; two runs write the same bytes. `wav DIR` renders eight seconds of
a 110 Hz saw through the card at its defaults, gated by a clock at 120 BPM, into the output, as
`DIR/amp-env.wav`. The captures are the `chrome_capture` scenes `amp-env-rack`, `amp-env-face`
and `amp-env-design`: a saw oscillator on In and a clock on Gate, Out into the output.

## Tests

`crates/ui/tests/composites_amp_env.rs`:

- `the_committed_amp_env_is_what_the_generator_writes`: the generator's bytes equal the file.
- `amp_env_has_the_breadth_interface`: inserted into an empty rack, the two modules, the one
  cable between them and nothing else, VCA gain 0, the ports with their keys and inner ends, the
  controls with their parameter, range and default, as listed above; every port and control on
  the face.
- `amp_env_is_in_the_composite_library`: the library behind the Sounds browser's Composites
  section lists it as a factory definition.
- `with_no_gate_the_amp_stays_closed`: a saw on In and nothing on Gate gives finite output with
  RMS below 1e-6; a gate opens it.
- `with_the_gate_held_it_settles_at_sustain`: with the gate held, after three seconds Out is
  the saw times 0.6 and Env Out is 0.6, within 1e-3.
- `each_control_reaches_its_inner_param`: each control writes its inner param and changes the
  output.
- `env_out_carries_the_envelope`: Env Out matches a flat `env.adsr` under the same gate within
  1e-6.
- `at_sustain_zero_and_shortest_release_it_is_the_flat_pair`: at sustain 0 and release 0.1 ms,
  Out is finite and matches the flat envelope and VCA within 1e-6, so the card adds no clicks
  of its own.
- `two_amp_envs_in_one_rack_are_independent`: moving one card's Attack leaves the other's param
  and output alone.

`composites_factory.rs` `every_shipped_factory_definition_inserts` inserts it from the bank.
