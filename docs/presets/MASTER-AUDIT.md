# Master-chain audit

What each factory preset's master chain does to its mix, measured by `tools/examples/master_audit.rs`:

```sh
cargo run -p kabl-tools --example master_audit             # every preset, rewrites the table below
cargo run -p kabl-tools --example master_audit -- gantry   # named presets, prints only
```

The rule it checks is "Master chain" in [BRIEF.md](BRIEF.md). Background: Gantry's glue, drive and limiter (PR #323) rode the stab down on every bass note, made sum and difference tones in the undertone range and took 6 dB off the mix's crest.

## What is measured

**The master** is everything between the final mix point and `out`, read from the patch graph: from `out` upstream along audio inputs (a compressor's sidechain does not count) to the first module where two signals meet. For the songs and grooves that is the `join` of the left and right mixers. A preset with one part has no mixer there, so its mix point is the voice sum: the walk stops at the first module the compiler instances per voice (the rule of `voiced_modules` in `crates/engine/src/compile.rs`). A mix point the walk cannot name (a vocoder, which takes a carrier and a modulator) is reported as ambiguous and fails; the master is still measured up to it, but nobody should trust that row until the patch says where its mix is.

**The input** is each preset's clip input: the phrase and, for the songs, the cue run that its generator's `phrases` command writes, with `PP_RUN=1` so every piece plays its whole run. Clocks stop at the start and run from 0.5 s, as the clip renders do. The sequenced parts and the MIDI phrase play together in one render, so a song's sequencer and its played part are measured as one mix. The piece clips add a 3 s tail after the run that the audit does not render; nothing in that tail reaches the master harder than the run itself.

The audit renders each preset four ways with `PatchEngine` at 48 kHz: as stored (out); with the master's gain-riding and drive stages (`compressor`, `limiter`, `drive`, `bitcrusher`) bypassed and its linear stages (delay, reverb, chorus, phaser, eq) kept (in); with the whole master bypassed (pre-master); and with each part alone at the mix point through the whole master. Bypassed modules are rewired around, not removed, so module ids and the noise seeded from them stay the same.

| column | how |
|---|---|
| pre-master peak | sample peak of the pre-master render |
| GR max, GR mean | per 50 ms, the least-squares gain of out against in. The reduction of a frame is the loosest 5 % of those gains (95th percentile) minus its gain; max and mean over frames above -60 dBFS |
| crest in, out, drop | sample peak over RMS of in and of out, over the frames above -60 dBFS |
| drive residual | the part of out that no single gain per 50 ms explains, relative to out, median over frames. About -140 dB when the master is linear |
| drive/saturation | a `drive`, `bitcrusher` or `filter.ladder` (its input stage is a tanh) in the master |
| IM residual | out minus the sum of the parts played alone through the master, relative to out. n/a with one part or no master |

`kabl-render` (#344) is not used: it renders a patch and a cue score but has no MIDI note input, and the clip phrases are MIDI.

## Thresholds

A preset passes when every one holds:

| check | pass | why |
|---|---|---|
| pre-master peak | ≤ -3 dBFS | The master should have nothing to catch on an ordinary phrase. 3 dB leaves room for a player's harder velocity and for macros moved off their stored value before anything touches the ceiling. `preset_trims.inc` levelled to -1 dBFS for a chain with no limiter; with any gain stage in the master, -1 dBFS means it is working on every phrase |
| GR mean | ≤ 1 dB | "Gentle glue". Gantry's glue at 1.8 dB median was already audible as the stab ducking on every bass note |
| GR max | ≤ 3 dB | Occasional peaks only. More than 3 dB is a compressor shaping the sound, which belongs on the part |
| crest drop | ≤ 2 dB | A master that only catches peaks barely moves the crest. Gantry lost 6.3 dB |
| drive/saturation | none | Distortion of a sum makes sum and difference tones between the parts, which no part alone has |
| IM residual | ≤ -30 dB | Gantry's master at -13 dB made the undertone audible; a master that is linear for the mix measures about -140 dB. -30 dB keeps intermodulation under the level the parts' own reverb and noise already sit at |
| mix point | found | An ambiguous mix point means the audit cannot tell master from part |

A preset with no master (`out` straight from the mix point, or only `split`, `join` and one-input mixers) reports "none" and passes as "ok (no master)": there is no master to protect, and the mix peak in its pre-master column is the level the brief's "Levels" rule already governs.

## Check against PR #323

origin/master's Gantry has no master: #323 was never merged, and `out` takes the join of mixers 58 and 59 directly. The audit therefore reports it "ok (no master)" with a -5.6 dBFS mix peak. To check the measurement, the audit ran on the #323 branch's patch (`origin/claude/gantry-song`, 2679ff98) with that branch's `presets_piece phrases` input and #323's window, 15 s from bar 88 (160.5 s):

```sh
cargo run -p kabl-tools --example master_audit -- --patches <gantry-song>/patches \
    --phrases <gantry-song phrases.json> --window 160.5+15 gantry
```

| | #323 notes | master_audit | difference |
|---|---|---|---|
| GR (median / mean) | 1.8 dB median | 1.9 dB mean | 0.1 dB |
| GR max | 3.2 dB | 3.6 dB | 0.4 dB |
| crest in / out | 14.5 / 8.2 dB | 13.9 / 8.1 dB | 0.6 / 0.1 dB |
| crest drop | 6.3 dB | 5.7 dB | 0.6 dB |
| drive residual | -19.0 dB median | -19.8 dB median | 0.8 dB |
| IM residual | -13.0 dB | -13.2 dB | 0.2 dB |

All within 1 dB. The remaining differences: the branch stores the `ref` stab (#323 measured `dub` through a render-time variable); #323's IM rendered stab and bass alone with the other parts muted, the audit renders every part alone and sums them; #323 reported the median reduction, the audit the mean.

#323 then rebuilt Gantry's master to the rule: every part comes into the final mixers 4.6 dB down and the master is a limiter with no push and a -1.6 dBFS ceiling, a safety catch only; the glue compressor and the drive are gone. Over the whole run (`master_audit -- gantry`):

| Gantry master | master | pre-master peak dBFS | GR max dB | GR mean dB | crest in / out dB | crest drop dB | drive residual dB | drive/saturation | IM residual dB | verdict |
|---|---|---|---|---|---|---|---|---|---|---|
| before (2679ff98) | compressor > drive > limiter | 1.3 | 4.6 | 1.2 | 18.2 / 9.9 | 8.3 | -22.1 | drive | -15.6 | FAIL: peak, GR mean, GR max, crest, drive, IM |
| after | limiter | -3.3 | 0.0 | 0.0 | 18.1 / 18.1 | 0.0 | -140.6 | no | < -120 | ok |

<!-- master_audit: generated, begin -->
100 presets (every folder under `patches/presets/`), 44 fail.

| preset | family | mix point | master | pre-master peak dBFS | GR max dB | GR mean dB | crest in dB | crest out dB | crest drop dB | drive residual dB | drive/saturation | IM residual dB | verdict |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| acid-line | groove | mixer#41 + mixer#42 | none | -2.9 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| acid-rain | bass_lead | voice sum after gain#11 (one part) | compressor > delay > reverb | -12.8 | 1.1 | 0.6 | 7.6 | 7.4 | 0.1 | -33.6 | no | n/a | ok |
| afterglow | bass_lead | voice sum after gain#12 (one part) | chorus > compressor > delay > reverb | -6.8 | 2.7 | 1.2 | 13.7 | 13.2 | 0.5 | -24.1 | no | n/a | FAIL: GR mean |
| automaton | voice | ambiguous: vocoder#19 takes 2 signals and is not a mixer | compressor | 0.2 | 14.3 | 7.4 | 12.8 | 9.3 | 3.5 | -30.0 | no | n/a | FAIL: peak, GR mean, GR max, crest, mix point ambiguous |
| balcony | piece | mixer#74 + mixer#75 | none | -2.7 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| boxwood | pilot | voice sum after gain#6 (one part) | chorus > delay > reverb | -3.8 | 0.0 | 0.0 | 17.6 | 17.6 | 0.0 | -141.5 | no | n/a | ok |
| brass-filament | keys_pluck | voice sum after gain#6 (one part) | chorus > delay > reverb | -7.1 | 0.0 | 0.0 | 16.0 | 16.0 | 0.0 | -140.9 | no | n/a | ok |
| brick-dust | groove | mixer#38 + mixer#39 | none | -3.8 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| cellar-door | keys_pluck | voice sum after gain#6 (one part) | chorus > delay > reverb | -5.3 | 0.0 | 0.0 | 17.0 | 17.0 | 0.0 | -141.0 | no | n/a | ok |
| chandelier | voice | voice sum after gain#19 (one part) | chorus > delay > reverb | -9.6 | 0.0 | 0.0 | 13.1 | 13.1 | 0.0 | -141.1 | no | n/a | ok |
| checkerboard | keys_pluck | voice sum after gain#11 (one part) | compressor > delay > reverb | -6.3 | 5.2 | 3.4 | 12.3 | 14.5 | -2.2 | -30.5 | no | n/a | FAIL: GR mean, GR max |
| cinder-block | pilot | voice sum after gain#11 (one part) | bitcrusher > compressor > delay > reverb | -11.7 | 6.4 | 3.2 | 8.3 | 9.5 | -1.2 | -19.7 | bitcrusher | n/a | FAIL: GR mean, GR max, drive |
| cold-cut | keys_pluck | voice sum after gain#6 (one part) | compressor > delay > reverb | -20.2 | 1.7 | 0.1 | 10.6 | 9.9 | 0.7 | -69.1 | no | n/a | ok |
| concrete-cloud | pad | voice sum after gain#12 (one part) | bitcrusher > compressor > delay > reverb | -2.5 | 12.7 | 10.0 | 11.5 | 11.7 | -0.2 | -28.4 | bitcrusher | n/a | FAIL: peak, GR mean, GR max, drive |
| copper-mile | groove | mixer#44 + mixer#45 | none | -6.2 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| copper-wire | bass_lead | voice sum after gain#11 (one part) | compressor > delay > reverb | -15.6 | 4.6 | 2.3 | 6.8 | 8.0 | -1.2 | -33.0 | no | n/a | FAIL: GR mean, GR max |
| corduroy | keys_pluck | voice sum after gain#11 (one part) | phaser > delay > reverb | -4.6 | 0.0 | 0.0 | 14.2 | 14.2 | 0.0 | -140.6 | no | n/a | ok |
| corner-store | groove | mixer#45 + mixer#46 | none | -3.3 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| cotton-mill | pad | voice sum after gain#12 (one part) | chorus > delay > reverb | -4.4 | 0.0 | 0.0 | 13.1 | 13.1 | 0.0 | -140.8 | no | n/a | ok |
| dead-calm | piece | mixer#73 + mixer#74 | none | -2.1 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| deep-field | pad | voice sum after gain#13 (one part) | chorus > delay > reverb | -7.1 | 0.0 | 0.0 | 13.5 | 13.5 | 0.0 | -141.2 | no | n/a | ok |
| depth-charge | voice | voice sum after gain#19 (one part) | compressor > delay > reverb | -15.6 | 0.9 | 0.3 | 12.2 | 12.2 | 0.0 | -30.3 | no | n/a | ok |
| dry-cleaner | pad | voice sum after gain#12 (one part) | phaser > compressor > delay > reverb | 0.9 | 9.4 | 5.1 | 15.0 | 15.8 | -0.8 | -26.7 | no | n/a | FAIL: peak, GR mean, GR max |
| dry-creek | keys_pluck | voice sum after gain#6 (one part) | chorus > delay > reverb | -14.5 | 0.0 | 0.0 | 11.4 | 11.4 | 0.0 | -139.9 | no | n/a | ok |
| dune-buggy | groove | mixer#44 + mixer#45 | none | -2.9 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| estuary | piece | voice sum after gain#93 (one part) | compressor > chorus > delay > reverb | 0.6 | 8.5 | 6.1 | 15.4 | 14.6 | 0.8 | -23.3 | no | n/a | FAIL: peak, GR mean, GR max |
| fault-line | groove | mixer#37 + mixer#38 | none | -2.1 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| fire-escape | bass_lead | voice sum after gain#11 (one part) | chorus > compressor > delay > reverb | -8.1 | 6.6 | 3.2 | 11.1 | 12.5 | -1.4 | -21.3 | no | n/a | FAIL: GR mean, GR max |
| fog-bank | pad | voice sum after gain#12 (one part) | chorus > delay > reverb | -4.6 | 0.0 | 0.0 | 14.0 | 14.0 | 0.0 | -140.7 | no | n/a | ok |
| gantry | piece | mixer#58 + mixer#59 | limiter | -4.7 | 0.0 | 0.0 | 16.4 | 16.4 | 0.0 | -140.6 | no | < -120 | ok |
| glacier | pad | voice sum after gain#12 (one part) | chorus > delay > reverb | -5.5 | 0.0 | 0.0 | 13.7 | 13.7 | 0.0 | -140.1 | no | n/a | ok |
| glass-coast | groove | mixer#45 + mixer#46 | none | -3.6 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| glass-elevator | pilot | voice sum after gain#6 (one part) | chorus > delay > reverb | -1.8 | 0.0 | 0.0 | 20.3 | 20.3 | 0.0 | -140.7 | no | n/a | FAIL: peak |
| glass-needle | bass_lead | voice sum after gain#11 (one part) | compressor > delay > reverb | -9.3 | 3.2 | 2.1 | 10.9 | 10.7 | 0.2 | -31.6 | no | n/a | FAIL: GR mean, GR max |
| gossamer | keys_pluck | voice sum after gain#6 (one part) | chorus > delay > reverb | -14.4 | 0.0 | 0.0 | 15.2 | 15.2 | 0.0 | -140.4 | no | n/a | ok |
| gumdrop | keys_pluck | voice sum after gain#11 (one part) | chorus > delay > reverb | -10.3 | 0.0 | 0.0 | 13.7 | 13.7 | 0.0 | -139.9 | no | n/a | ok |
| gutter | bass_lead | voice sum after gain#12 (one part) | bitcrusher > compressor > delay > reverb | -16.3 | 3.5 | 2.1 | 8.0 | 9.6 | -1.6 | -26.6 | bitcrusher | n/a | FAIL: GR mean, GR max, drive |
| hand-bell | keys_pluck | voice sum after gain#6 (one part) | chorus > delay > reverb | -13.9 | 0.0 | 0.0 | 14.9 | 14.9 | 0.0 | -140.3 | no | n/a | ok |
| horn-section | bass_lead | voice sum after gain#11 (one part) | compressor > delay > reverb | -8.4 | 6.6 | 2.8 | 10.6 | 9.7 | 0.9 | -25.4 | no | n/a | FAIL: GR mean, GR max |
| hot-wire | bass_lead | voice sum after gain#11 (one part) | compressor > delay > reverb | -10.5 | 3.0 | 1.7 | 10.9 | 11.0 | -0.2 | -28.9 | no | n/a | FAIL: GR mean |
| lamp-oil | groove | mixer#46 + mixer#47 | none | -3.3 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| lantern | bass_lead | voice sum after gain#11 (one part) | chorus > compressor > delay > reverb | -9.2 | 6.3 | 3.8 | 14.3 | 13.3 | 1.0 | -19.9 | no | n/a | FAIL: GR mean, GR max |
| laundromat | piece | mixer#49 + mixer#50 | none | -3.1 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| lichen | piece | mixer#73 + mixer#74 | none | -2.5 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| linoleum | keys_pluck | voice sum after gain#6 (one part) | phaser > compressor > delay > reverb | -7.9 | 6.7 | 3.3 | 14.8 | 17.5 | -2.7 | -25.6 | no | n/a | FAIL: GR mean, GR max |
| loading-dock | pilot | mixer#31 + mixer#32 | none | -7.0 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| loud-mouth | bass_lead | voice sum after filter.formant#12 (one part) | compressor > delay > reverb | -4.5 | 18.3 | 5.2 | 13.9 | 12.1 | 1.8 | -21.2 | no | n/a | FAIL: GR mean, GR max |
| low-tide | bass_lead | voice sum after gain#11 (one part) | chorus > compressor > delay > reverb | -8.0 | 3.9 | 1.7 | 15.5 | 15.6 | -0.0 | -28.7 | no | n/a | FAIL: GR mean, GR max |
| matinee | keys_pluck | voice sum after gain#11 (one part) | chorus > delay > reverb | -5.4 | 0.0 | 0.0 | 14.9 | 14.9 | 0.0 | -141.1 | no | n/a | ok |
| maw | voice | voice sum after gain#16 (one part) | bitcrusher > compressor | -11.3 | 3.4 | 1.1 | 14.5 | 13.0 | 1.5 | -31.2 | bitcrusher | n/a | FAIL: GR mean, GR max, drive |
| neon-highway | pilot | voice sum after gain#10 (one part) | delay > chorus > reverb | -13.4 | 0.0 | 0.0 | 10.3 | 10.3 | 0.0 | -141.1 | no | n/a | ok |
| oak-stave | bass_lead | voice sum after gain#11 (one part) | compressor > delay > reverb | -6.2 | 6.7 | 3.9 | 10.5 | 12.2 | -1.6 | -32.6 | no | n/a | FAIL: GR mean, GR max |
| oatmeal | bass_lead | voice sum after gain#11 (one part) | compressor > delay > reverb | -12.5 | 3.0 | 2.0 | 7.0 | 8.0 | -1.1 | -29.3 | no | n/a | FAIL: GR mean |
| oracle | voice | voice sum after gain#17 (one part) | chorus > compressor > delay > reverb | -5.5 | 8.4 | 2.0 | 15.7 | 14.0 | 1.7 | -17.4 | no | n/a | FAIL: GR mean, GR max |
| ore-cart | groove | mixer#43 + mixer#44 | none | -5.3 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| parquet-loop | pilot | voice sum after gain#13 (one part) | phaser > compressor > delay > reverb | -6.5 | 5.4 | 1.7 | 15.2 | 16.0 | -0.7 | -33.5 | no | n/a | FAIL: GR mean, GR max |
| pawn-shop | piece | mixer#57 + mixer#58 | none | -1.7 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| picture-window | pad | voice sum after gain#11 (one part) | chorus > eq > delay > reverb | -5.3 | 0.0 | 0.0 | 13.9 | 13.9 | 0.0 | -141.6 | no | n/a | ok |
| pig-iron | bass_lead | voice sum after gain#11 (one part) | bitcrusher > compressor > delay > reverb | -14.2 | 4.0 | 2.4 | 7.8 | 9.2 | -1.4 | -18.0 | bitcrusher | n/a | FAIL: GR mean, GR max, drive |
| pulpit | keys_pluck | voice sum after gain#6 (one part) | chorus > delay > reverb | -9.6 | 0.0 | 0.0 | 11.1 | 11.1 | 0.0 | -141.2 | no | n/a | ok |
| pump-house | pad | voice sum after gain#11 (one part) | chorus > delay > reverb | -5.9 | 0.0 | 0.0 | 14.1 | 14.1 | 0.0 | -140.9 | no | n/a | ok |
| rail-yard | bass_lead | voice sum after gain#11 (one part) | compressor > delay > reverb | -11.1 | 5.3 | 2.9 | 8.5 | 12.3 | -3.9 | -20.9 | no | n/a | FAIL: GR mean, GR max |
| rain-gutter | keys_pluck | voice sum after gain#6 (one part) | chorus > delay > reverb | -11.9 | 0.0 | 0.0 | 13.6 | 13.6 | 0.0 | -140.8 | no | n/a | ok |
| rivet-gun | keys_pluck | voice sum after gain#11 (one part) | phaser > compressor > delay > reverb | -15.2 | 3.4 | 0.8 | 13.3 | 13.6 | -0.3 | -36.6 | no | n/a | FAIL: GR max |
| roller-rink | piece | mixer#71 + mixer#72 | none | -2.8 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| rooftop | pad | voice sum after gain#12 (one part) | chorus > delay > reverb | -4.3 | 0.0 | 0.0 | 14.8 | 14.8 | 0.0 | -140.2 | no | n/a | ok |
| rope-walk | groove | mixer#46 + mixer#47 | none | -6.3 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| rosewood | keys_pluck | voice sum after gain#6 (one part) | chorus > delay > reverb | -7.4 | 0.0 | 0.0 | 14.2 | 14.2 | 0.0 | -139.8 | no | n/a | ok |
| rubber-band | bass_lead | voice sum after gain#11 (one part) | compressor > delay > reverb | -13.9 | 3.8 | 2.2 | 7.9 | 9.6 | -1.6 | -25.7 | no | n/a | FAIL: GR mean, GR max |
| salt-flat | pilot | voice sum after gain#11 (one part) | chorus > delay > reverb | -7.9 | 0.0 | 0.0 | 13.9 | 13.9 | 0.0 | -140.2 | no | n/a | ok |
| scaffold | keys_pluck | voice sum after gain#11 (one part) | phaser > compressor > delay > reverb | -2.6 | 7.3 | 3.5 | 15.1 | 16.3 | -1.3 | -26.7 | no | n/a | FAIL: peak, GR mean, GR max |
| scrap-metal | groove | mixer#46 + mixer#47 | none | -5.2 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| short-circuit | bass_lead | voice sum after gain#12 (one part) | bitcrusher > compressor > delay > reverb | -11.0 | 5.8 | 3.6 | 8.6 | 11.8 | -3.3 | -17.4 | bitcrusher | n/a | FAIL: GR mean, GR max, drive |
| slab-city | groove | mixer#38 + mixer#39 | none | -3.6 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| slate-roof | bass_lead | voice sum after gain#12 (one part) | bitcrusher > compressor > delay > reverb | -14.3 | 3.5 | 2.2 | 6.3 | 7.4 | -1.0 | -32.7 | bitcrusher | n/a | FAIL: GR mean, GR max, drive |
| snowmelt | keys_pluck | voice sum after gain#6 (one part) | chorus > delay > reverb | -2.4 | 0.0 | 0.0 | 17.6 | 17.6 | 0.0 | -140.7 | no | n/a | FAIL: peak |
| sock-puppet | voice | ambiguous: vocoder#19 takes 2 signals and is not a mixer | bitcrusher > compressor | 0.1 | 13.7 | 4.3 | 17.8 | 11.6 | 6.2 | -29.4 | bitcrusher | n/a | FAIL: peak, GR mean, GR max, crest, drive, mix point ambiguous |
| soft-sine | bass_lead | voice sum after gain#11 (one part) | compressor > delay > reverb | -10.5 | 3.3 | 1.7 | 7.5 | 8.2 | -0.7 | -35.4 | no | n/a | FAIL: GR mean, GR max |
| spark-plug | keys_pluck | voice sum after gain#11 (one part) | compressor > delay > reverb | -17.7 | 1.4 | 0.5 | 9.6 | 10.3 | -0.7 | -37.3 | no | n/a | ok |
| spillway | piece | mixer#59 + mixer#60 | none | -3.9 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| spinet | keys_pluck | voice sum after gain#11 (one part) | chorus > delay > reverb | -11.2 | 0.0 | 0.0 | 11.9 | 11.9 | 0.0 | -139.6 | no | n/a | ok |
| spun-sugar | bass_lead | voice sum after gain#11 (one part) | chorus > compressor > delay > reverb | -11.5 | 4.5 | 2.4 | 11.7 | 11.7 | -0.1 | -25.4 | no | n/a | FAIL: GR mean, GR max |
| static-garden | pad | voice sum after gain#11 (one part) | chorus > delay > reverb | -4.9 | 0.0 | 0.0 | 13.3 | 13.3 | 0.0 | -141.2 | no | n/a | ok |
| steel-toe | bass_lead | voice sum after gain#11 (one part) | compressor > delay > reverb | -12.4 | 5.1 | 3.1 | 9.2 | 9.2 | 0.1 | -23.1 | no | n/a | FAIL: GR mean, GR max |
| still-water | groove | mixer#43 + mixer#44 | none | -10.2 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| stoop-sale | groove | mixer#45 + mixer#46 | none | -2.7 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| tail-light | bass_lead | voice sum after gain#12 (one part) | chorus > compressor > delay > reverb | -12.6 | 3.0 | 1.1 | 10.2 | 11.2 | -1.0 | -30.3 | no | n/a | FAIL: GR mean, GR max |
| tar-pit | bass_lead | voice sum after gain#11 (one part) | compressor > delay > reverb | -9.9 | 9.2 | 6.4 | 4.3 | 6.9 | -2.7 | -38.1 | no | n/a | FAIL: GR mean, GR max |
| temple-bowl | voice | voice sum after gain#19 (one part) | chorus > compressor > delay > reverb | -7.2 | 8.0 | 4.0 | 15.4 | 14.2 | 1.2 | -20.6 | no | n/a | FAIL: GR mean, GR max |
| tidepool | pad | voice sum after gain#11 (one part) | chorus > delay > reverb | -5.0 | 0.0 | 0.0 | 13.5 | 13.5 | 0.0 | -140.5 | no | n/a | ok |
| tin-roof | keys_pluck | voice sum after gain#6 (one part) | chorus > delay > reverb | -4.4 | 0.0 | 0.0 | 14.2 | 14.2 | 0.0 | -140.6 | no | n/a | ok |
| tin-voice | pad | voice sum after filter.formant#12 (one part) | bitcrusher > compressor > delay > reverb | 2.4 | 17.9 | 10.4 | 13.3 | 12.4 | 0.9 | -24.7 | bitcrusher | n/a | FAIL: peak, GR mean, GR max, drive |
| turnstile | keys_pluck | voice sum after gain#14 (one part) | phaser > compressor > delay > reverb | -9.0 | 0.0 | 0.0 | 13.3 | 13.3 | -0.0 | -137.9 | no | n/a | ok |
| undertow | pilot | voice sum after gain#12 (one part) | compressor > reverb | -8.5 | 7.0 | 5.5 | 6.0 | 7.2 | -1.2 | -34.3 | no | n/a | FAIL: GR mean, GR max |
| updraft | voice | voice sum after gain#13 (one part) | compressor > delay > reverb | -12.2 | 3.4 | 1.3 | 12.0 | 11.0 | 1.0 | -28.3 | no | n/a | FAIL: GR mean, GR max |
| velvet-tine | keys_pluck | voice sum after gain#6 (one part) | phaser > delay > reverb | -1.5 | 0.0 | 0.0 | 19.4 | 19.4 | 0.0 | -140.3 | no | n/a | FAIL: peak |
| vox-chop | voice | voice sum after gain#19 (one part) | compressor > delay > reverb | -7.8 | 7.4 | 2.1 | 15.4 | 12.9 | 2.5 | -23.0 | no | n/a | FAIL: GR mean, GR max, crest |
| waiting-room | pad | voice sum after gain#12 (one part) | chorus > delay > reverb | -5.0 | 0.0 | 0.0 | 13.9 | 13.9 | 0.0 | -139.8 | no | n/a | ok |
| whiteout | voice | voice sum after gain#16 (one part) | compressor > bitcrusher > delay > reverb | -1.5 | 5.8 | 2.7 | 16.5 | 14.7 | 1.9 | -23.5 | bitcrusher | n/a | FAIL: peak, GR mean, GR max, drive |
| willow | keys_pluck | voice sum after gain#6 (one part) | chorus > delay > reverb | -6.9 | 0.0 | 0.0 | 15.8 | 15.8 | 0.0 | -140.6 | no | n/a | ok |
<!-- master_audit: generated, end -->

## Failures by shared cause

44 of 100 fail. No song or groove fails: none of the 14 grooves and 8 of 9 pieces has a master at all (their compressors are stab ducks or part compressors upstream of the mix). Every failure is a one-part preset whose own post-voice stages sit after the voice sum, where this audit counts them as master, plus the songs' one-part piece, Estuary. **That reading is the audit's, not settled:** for a one-part preset the voice sum is the whole mix, so a compressor after it squashes every note of a chord together, which is what the rule is about; but these compressors are also how those instruments were voiced. The fix plan below treats them as master. If the owner decides a one-part preset's post-voice compressor is part sound, the GR rows of groups 1 to 5 become a re-voicing question, not a master fix, and only the peak, drive and ambiguity failures remain.

1. **`tools/examples/presets_bass_lead.rs`, `Voice::stage` called by each preset function with `"compressor"` (and `"bitcrusher"`), the `compressor()` parameter helper.** 22 presets: afterglow, copper-wire, fire-escape, glass-needle, gutter, horn-section, hot-wire, lantern, loud-mouth, low-tide, oak-stave, oatmeal, pig-iron, rail-yard, rubber-band, short-circuit, slate-roof, soft-sine, spun-sugar, steel-toe, tail-light, tar-pit. The compressors run at 3:1 to 6:1 from -24 to -26 dB thresholds with 3 to 13 dB makeup: 1.1 to 6.4 dB mean reduction, up to 18.3 dB (loud-mouth). Gutter, pig-iron, short-circuit and slate-roof also crush the voice sum with a `bitcrusher`.
2. **`tools/examples/presets_voice.rs`, `Voice::stage` called by the preset functions `maw`, `sock_puppet`, `automaton`, `oracle`, `temple_bowl`, `updraft`, `vox_chop`, `whiteout`.** 8 presets, 1.1 to 7.4 dB mean reduction; maw, sock-puppet and whiteout add a `bitcrusher`. Sock-puppet and automaton put their compressor after a `vocoder`, so their mix point is ambiguous and both peak over 0 dBFS before it.
3. **`tools/examples/presets_pad.rs`, `Voice::stage` in `concrete_cloud`, `dry_cleaner`, `tin_voice`.** 3 presets, 5.1 to 10.4 dB mean reduction, pre-master peaks -2.5 to +2.4 dBFS; concrete-cloud and tin-voice crush with a `bitcrusher`.
4. **`tools/examples/presets_keys_pluck.rs`, `post()` (the `p.comp` stage), used by `checkerboard`, `linoleum` (presets_keys_pluck/bank.rs) and `scaffold`, `rivet_gun` (presets_keys_pluck/group2.rs).** 4 presets, 0.8 to 3.5 dB mean reduction; scaffold also peaks at -2.6 dBFS.
5. **`tools/examples/presets_pilot.rs`, the preset functions `cinder_block`, `parquet_loop`, `undertow`.** 3 presets, 1.7 to 5.5 dB mean reduction; cinder-block adds a `bitcrusher`.
6. **`tools/examples/presets_piece.rs`, `assemble()`: the `comp` stage after the `trim` gain.** Estuary, the one one-part piece: 6.1 dB mean reduction, +0.6 dBFS before it. Every other piece puts parts through mixers after `assemble`'s compressor, so it is a part compressor there.
7. **`tools/examples/preset_trims.inc`, `level_trim()`: trims set for "every peak at or under -1 dBFS".** Peak-only failures: glass-elevator (pilot, -1.8), snowmelt (-2.4) and velvet-tine (-1.5) (keys_pluck), and the peak part of the failures above. With no gain stage in the master these presets are only 0.6 to 1.5 dB over the -3 dBFS line.

## Fix plan

One slice per generator family, each regenerating only its own presets and passing `master_audit` for them. In order: the worst reduction and the drive first, the peak-only trims last.

1. **pad** (`presets_pad.rs`: concrete_cloud, dry_cleaner, tin_voice): move the bitcrusher before the voice sum or drop it, cut the compressor to a peak catcher (ratio ≤ 2, threshold near the peak, makeup 0) and take the lost loudness from the voice gain; bring the voice-sum peak to -3 dBFS.
2. **voice** (`presets_voice.rs`: the 8 presets in group 2): same, and give sock-puppet and automaton a named mix point (a gain after the vocoder) so the audit can measure them.
3. **bass_lead** (`presets_bass_lead.rs`: the 22 presets in group 1): same; the compressor settings come from the `compressor()` calls in each preset function, so this is one pass through the file. Bitcrushers in gutter, pig-iron, short-circuit and slate-roof move before the voice sum.
4. **pilot** (`presets_pilot.rs`: cinder_block, parquet_loop, undertow): same.
5. **keys_pluck** (`presets_keys_pluck.rs` `post()` and its 4 callers): lower the `p.comp` settings in the callers' `Post` values, not `post()` itself.
6. **piece** (`presets_piece.rs` `assemble()`, Estuary's `Spec.comp`): Estuary's comp to a peak catcher, its `trim_db` down to -3 dBFS before it.
7. **level trims** (`preset_trims.inc`): move the target from -1 to -3 dBFS before the master for every family that includes it, and re-run `master_audit` over all 100.

Each slice re-renders its family's clips for a full-mix A/B listening round only after its rows pass.
