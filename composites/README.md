# Factory composites

Read-only factory composite definitions, one file per version: `<name>/v<N>.json` is
`kabl.<name>` version N. See `docs/composites/FACTORY-BANK.md`.

| definition | what it is | doc |
|---|---|---|
| `kabl.space` v1 | an echo into a room | `docs/composites/SPACE.md` |
| `kabl.drum-kit` v1 | a drum grid playing five voices into a submix | `docs/composites/DRUM-KIT.md` |
| `kabl.sequenced-part` v1 | a step sequencer playing a voice, level and tone filter | `docs/composites/SEQUENCED-PART.md` |
| `kabl.sequenced-part-sub` v1 | the same with a sub-oscillator under the voice | `docs/composites/SEQUENCED-PART.md` |
| `kabl.glue-bus` v1 | drive, tone filter and trim into a compressor, then a second compressor the kick ducks | `docs/composites/GLUE-BUS.md` |
| `kabl.analog-voice` v1 | two oscillators, drive, a ladder filter its envelope sweeps, an enveloped VCA and a level trim | `docs/composites/ANALOG-VOICE.md` |
| `kabl.tone-stage` v1 | drive into a ladder tone filter into a trim, a colour insert for any source | `docs/composites/TONE-STAGE.md` |
| `kabl.amp-env` v1 | an ADSR envelope into a VCA's CV, the envelope-shaped amplifier every voice needs | `docs/composites/AMP-ENV.md` |
| `kabl.dual-osc` v1, v2 | two oscillators into a mixer, the two-oscillator source most voices start from; v2 adds reset defaults | `docs/composites/DUAL-OSC.md` |
| `kabl.stereo-sum` v1, v2 | a stereo return and a dry part into a mixer per side, the sum after a reverb; v2 adds reset defaults | `docs/composites/STEREO-SUM.md` |

All are prototypes until approved.
