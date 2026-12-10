# Master-chain audit

What each factory preset's master chain does to its mix, measured by `tools/examples/master_audit.rs`:

```sh
cargo run -p kabl-tools --example master_audit             # every preset, rewrites the table below
cargo run -p kabl-tools --example master_audit -- gantry   # named presets, prints only
```

The rule it checks is "Master chain" in [BRIEF.md](BRIEF.md). Background: Gantry's glue, drive and limiter (PR #323) rode the stab down on every bass note, made sum and difference tones in the undertone range and took 6 dB off the mix's crest.

## What is measured

**The master** is everything between the final mix point and `out`, read from the patch graph: from `out` upstream along audio inputs (a compressor's sidechain does not count) to the first module where two signals meet. For the songs and grooves that is the `join` of the left and right mixers. A preset with one part has no mixer there, so its mix point is the voice sum: the walk stops at the first module the compiler instances per voice (the rule of `voiced_modules` in `crates/engine/src/compile.rs`).

**Voice, mixing, master** (the owner's rule, 2026-12-10, in [BRIEF.md](BRIEF.md) "Master chain"): processing that changes the voice or nature of a sound is part of that sound; processing that makes parts fit together is mixing, per part; processing on the summed mix is master. So in a one-part preset every stage after the voice sum up to and including the last `compressor`, `drive` or `bitcrusher` is the voice's own (the "voice stages" column) and the master starts after it. A `limiter` is a master-type catch, not a voice shaper: the voice stages stop at the first limiter, which stays master with everything after it and is held to the master thresholds (no factory preset has one there today). A voice compressor is not passed silently: its gain reduction is measured at the voice's end and, over 6 dB max, flagged "check by ear". Songs and grooves are measured as before: their master is still everything after the summed mix.

A mix point the walk cannot name (a vocoder, which takes a carrier and a modulator) is reported as ambiguous and fails; the master is still measured up to it, but nobody should trust that row until the patch says where its mix is.

**The input** is each preset's clip input: the phrase and, for the songs, the cue run that its generator's `phrases` command writes, with `PP_RUN=1` so every piece plays its whole run. Clocks stop at the start and run from 0.5 s, as the clip renders do. The sequenced parts and the MIDI phrase play together in one render, so a song's sequencer and its played part are measured as one mix. The piece clips add a 3 s tail after the run that the audit does not render; nothing in that tail reaches the master harder than the run itself.

The audit renders each preset four ways with `PatchEngine` at 48 kHz: as stored (out); with the master's gain-riding and drive stages (`compressor`, `limiter`, `drive`, `bitcrusher`) bypassed and its linear stages (delay, reverb, chorus, phaser, eq) kept (in); with the whole master bypassed (pre-master); and with each part alone at the mix point through the whole master. A one-part preset with a voice compressor gets one more: the master and the voice compressors bypassed (voice in), measured against pre-master. Bypassed modules are rewired around, not removed, so module ids and the noise seeded from them stay the same.

| column | how |
|---|---|
| voice stages | a one-part preset's stages after the voice sum that shape the voice (see above); "none" for songs, grooves and one-part presets without them |
| voice GR max | the GR max measure below, of pre-master (the voice's end) against voice in: what the voice compressors take off |
| pre-master peak | sample peak of the pre-master render. For a one-part preset this is the voice after its own voice stages |
| GR max, GR mean | per 50 ms, the least-squares gain of out against in. The reduction of a frame is the loosest 5 % of those gains (95th percentile) minus its gain; max and mean over frames above -60 dBFS |
| crest in, out, drop | sample peak over RMS of in and of out, both over the frames above -60 dBFS (until 2026-12-10 the peak was taken over every frame; see "Results" for what that moved) |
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

**Check by ear** is a third verdict, neither ok nor FAIL: a one-part preset whose voice compressors take more than 6 dB (GR max; exactly 6 dB is ok). Heavy voice compression is a legitimate sound choice under the rule above, but one big enough to be audible as pumping or flattening deserves a listen in a full-mix A/B rather than a silent pass. A preset can be both FAIL (its master) and check by ear (its voice). Every one-part row is tagged "(one part)" in its mix point and its verdict, so a reader can see when the cause sits in a one-part preset.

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
100 presets (every folder under `patches/presets/`): 74 ok, 5 FAIL, 21 check by ear (0 of them also FAIL), 0 error.

Check by ear (voice GR max dB): cinder-block 8.4, concrete-cloud 13.1, dry-cleaner 11.1, estuary 8.8, fire-escape 7.8, glass-needle 6.2, horn-section 7.5, linoleum 6.9, loud-mouth 16.2, oak-stave 6.7, oracle 9.1, rail-yard 7.2, scaffold 8.6, short-circuit 7.8, steel-toe 6.9, tar-pit 9.2, temple-bowl 8.8, tin-voice 18.2, undertow 7.5, vox-chop 7.3, whiteout 6.3.

| preset | family | mix point | voice stages | voice GR max dB | master | pre-master peak dBFS | GR max dB | GR mean dB | crest in dB | crest out dB | crest drop dB | drive residual dB | drive/saturation | IM residual dB | verdict |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| acid-line | groove | mixer#41 + mixer#42 | none | n/a | none | -2.9 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| acid-rain | bass_lead | voice sum after gain#11 (one part) | compressor | 1.1 | delay > reverb | -13.4 | 0.0 | 0.0 | 7.4 | 7.4 | 0.0 | -141.5 | no | n/a | ok (one part) |
| afterglow | bass_lead | voice sum after gain#12 (one part) | chorus > compressor | 5.6 | delay > reverb | -8.9 | 0.0 | 0.0 | 13.2 | 13.2 | 0.0 | -140.4 | no | n/a | ok (one part) |
| automaton | voice | ambiguous: vocoder#19 takes 2 signals and is not a mixer | none | n/a | compressor | 0.2 | 14.3 | 7.4 | 12.8 | 9.3 | 3.5 | -30.0 | no | n/a | FAIL: peak, GR mean, GR max, crest, mix point ambiguous |
| balcony | piece | mixer#74 + mixer#75 | none | n/a | none | -2.7 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| boxwood | pilot | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -3.8 | 0.0 | 0.0 | 17.6 | 17.6 | 0.0 | -141.5 | no | n/a | ok (one part) |
| brass-filament | keys_pluck | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -7.1 | 0.0 | 0.0 | 16.0 | 16.0 | 0.0 | -140.9 | no | n/a | ok (one part) |
| brick-dust | groove | mixer#38 + mixer#39 | none | n/a | none | -3.8 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| cellar-door | keys_pluck | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -5.3 | 0.0 | 0.0 | 17.0 | 17.0 | 0.0 | -141.0 | no | n/a | ok (one part) |
| chandelier | voice | voice sum after gain#19 (one part) | none | n/a | chorus > delay > reverb | -9.6 | 0.0 | 0.0 | 13.1 | 13.1 | 0.0 | -141.1 | no | n/a | ok (one part) |
| checkerboard | keys_pluck | voice sum after gain#11 (one part) | compressor | 5.2 | delay > reverb | -5.3 | 0.0 | 0.0 | 14.5 | 14.5 | 0.0 | -142.9 | no | n/a | ok (one part) |
| cinder-block | pilot | voice sum after gain#11 (one part) | bitcrusher > compressor | 8.4 | delay > reverb | -10.0 | 0.0 | 0.0 | 9.5 | 9.5 | 0.0 | -138.7 | no | n/a | check by ear: voice GR 8.4 dB (one part) |
| cold-cut | keys_pluck | voice sum after gain#6 (one part) | compressor | 1.7 | delay > reverb | -17.4 | 0.0 | 0.0 | 9.9 | 9.9 | 0.0 | -142.1 | no | n/a | ok (one part) |
| concrete-cloud | pad | voice sum after gain#12 (one part) | bitcrusher > compressor | 13.1 | delay > reverb | -7.5 | 0.0 | 0.0 | 11.7 | 11.7 | 0.0 | -145.0 | no | n/a | check by ear: voice GR 13.1 dB (one part) |
| copper-mile | groove | mixer#44 + mixer#45 | none | n/a | none | -6.2 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| copper-wire | bass_lead | voice sum after gain#11 (one part) | compressor | 4.2 | delay > reverb | -13.4 | 0.0 | 0.0 | 8.0 | 8.0 | 0.0 | -140.7 | no | n/a | ok (one part) |
| corduroy | keys_pluck | voice sum after gain#11 (one part) | none | n/a | phaser > delay > reverb | -4.6 | 0.0 | 0.0 | 14.2 | 14.2 | 0.0 | -140.6 | no | n/a | ok (one part) |
| corner-store | groove | mixer#45 + mixer#46 | none | n/a | none | -3.3 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| cotton-mill | pad | voice sum after gain#12 (one part) | none | n/a | chorus > delay > reverb | -4.4 | 0.0 | 0.0 | 13.1 | 13.1 | 0.0 | -140.8 | no | n/a | ok (one part) |
| dead-calm | piece | mixer#73 + mixer#74 | none | n/a | none | -2.1 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| deep-field | pad | voice sum after gain#13 (one part) | none | n/a | chorus > delay > reverb | -7.1 | 0.0 | 0.0 | 13.5 | 13.5 | 0.0 | -141.2 | no | n/a | ok (one part) |
| depth-charge | voice | voice sum after gain#19 (one part) | compressor | 1.0 | delay > reverb | -14.0 | 0.0 | 0.0 | 12.2 | 12.2 | 0.0 | -140.4 | no | n/a | ok (one part) |
| dry-cleaner | pad | voice sum after gain#12 (one part) | phaser > compressor | 11.1 | delay > reverb | -3.7 | 0.0 | 0.0 | 15.8 | 15.8 | 0.0 | -140.9 | no | n/a | check by ear: voice GR 11.1 dB (one part) |
| dry-creek | keys_pluck | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -14.5 | 0.0 | 0.0 | 11.4 | 11.4 | 0.0 | -139.9 | no | n/a | ok (one part) |
| dune-buggy | groove | mixer#44 + mixer#45 | none | n/a | none | -2.9 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| estuary | piece | voice sum after gain#93 (one part) | compressor | 8.8 | chorus > delay > reverb | -9.9 | 0.0 | 0.0 | 14.6 | 14.6 | 0.0 | -140.8 | no | n/a | check by ear: voice GR 8.8 dB (one part) |
| fault-line | groove | mixer#37 + mixer#38 | none | n/a | none | -2.1 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| fire-escape | bass_lead | voice sum after gain#11 (one part) | chorus > compressor | 7.8 | delay > reverb | -9.9 | 0.0 | 0.0 | 12.5 | 12.5 | 0.0 | -140.3 | no | n/a | check by ear: voice GR 7.8 dB (one part) |
| fog-bank | pad | voice sum after gain#12 (one part) | none | n/a | chorus > delay > reverb | -4.6 | 0.0 | 0.0 | 14.0 | 14.0 | 0.0 | -140.7 | no | n/a | ok (one part) |
| gantry | piece | mixer#58 + mixer#59 | none | n/a | limiter | -4.7 | 0.0 | 0.0 | 16.4 | 16.4 | 0.0 | -140.6 | no | < -120 | ok |
| glacier | pad | voice sum after gain#12 (one part) | none | n/a | chorus > delay > reverb | -5.5 | 0.0 | 0.0 | 13.7 | 13.7 | 0.0 | -140.1 | no | n/a | ok (one part) |
| glass-coast | groove | mixer#45 + mixer#46 | none | n/a | none | -3.6 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| glass-elevator | pilot | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -1.8 | 0.0 | 0.0 | 20.3 | 20.3 | 0.0 | -140.7 | no | n/a | FAIL (one part): peak |
| glass-needle | bass_lead | voice sum after gain#11 (one part) | compressor | 6.2 | delay > reverb | -9.6 | 0.0 | 0.0 | 10.7 | 10.7 | 0.0 | -141.1 | no | n/a | check by ear: voice GR 6.2 dB (one part) |
| gossamer | keys_pluck | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -14.4 | 0.0 | 0.0 | 15.2 | 15.2 | 0.0 | -140.4 | no | n/a | ok (one part) |
| gumdrop | keys_pluck | voice sum after gain#11 (one part) | none | n/a | chorus > delay > reverb | -10.3 | 0.0 | 0.0 | 13.7 | 13.7 | 0.0 | -139.9 | no | n/a | ok (one part) |
| gutter | bass_lead | voice sum after gain#12 (one part) | bitcrusher > compressor | 4.7 | delay > reverb | -7.5 | 0.0 | 0.0 | 9.7 | 9.7 | 0.0 | -139.3 | no | n/a | ok (one part) |
| hand-bell | keys_pluck | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -13.9 | 0.0 | 0.0 | 14.9 | 14.9 | 0.0 | -140.3 | no | n/a | ok (one part) |
| horn-section | bass_lead | voice sum after gain#11 (one part) | compressor | 7.5 | delay > reverb | -11.8 | 0.0 | 0.0 | 9.7 | 9.7 | 0.0 | -140.8 | no | n/a | check by ear: voice GR 7.5 dB (one part) |
| hot-wire | bass_lead | voice sum after gain#11 (one part) | compressor | 4.7 | delay > reverb | -9.7 | 0.0 | 0.0 | 11.0 | 11.0 | 0.0 | -140.4 | no | n/a | ok (one part) |
| lamp-oil | groove | mixer#46 + mixer#47 | none | n/a | none | -3.3 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| lantern | bass_lead | voice sum after gain#11 (one part) | chorus > compressor | 5.8 | delay > reverb | -10.7 | 0.0 | 0.0 | 13.3 | 13.3 | 0.0 | -140.4 | no | n/a | ok (one part) |
| laundromat | piece | mixer#49 + mixer#50 | none | n/a | none | -3.1 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| lichen | piece | mixer#73 + mixer#74 | none | n/a | none | -2.5 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| linoleum | keys_pluck | voice sum after gain#6 (one part) | phaser > compressor | 6.9 | delay > reverb | -5.8 | 0.0 | 0.0 | 17.6 | 17.6 | 0.0 | -140.3 | no | n/a | check by ear: voice GR 6.9 dB (one part) |
| loading-dock | pilot | mixer#31 + mixer#32 | none | n/a | none | -7.0 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| loud-mouth | bass_lead | voice sum after filter.formant#12 (one part) | compressor | 16.2 | delay > reverb | -11.0 | 0.0 | 0.0 | 12.1 | 12.1 | 0.0 | -139.7 | no | n/a | check by ear: voice GR 16.2 dB (one part) |
| low-tide | bass_lead | voice sum after gain#11 (one part) | chorus > compressor | 3.0 | delay > reverb | -12.8 | 0.0 | 0.0 | 15.6 | 15.6 | 0.0 | -142.5 | no | n/a | ok (one part) |
| matinee | keys_pluck | voice sum after gain#11 (one part) | none | n/a | chorus > delay > reverb | -5.4 | 0.0 | 0.0 | 14.9 | 14.9 | 0.0 | -141.1 | no | n/a | ok (one part) |
| maw | voice | voice sum after gain#16 (one part) | bitcrusher > compressor | 3.4 | none | -6.1 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (one part, no master) |
| neon-highway | pilot | voice sum after gain#10 (one part) | none | n/a | delay > chorus > reverb | -13.4 | 0.0 | 0.0 | 10.3 | 10.3 | 0.0 | -141.1 | no | n/a | ok (one part) |
| oak-stave | bass_lead | voice sum after gain#11 (one part) | compressor | 6.7 | delay > reverb | -7.2 | 0.0 | 0.0 | 12.2 | 12.2 | 0.0 | -141.4 | no | n/a | check by ear: voice GR 6.7 dB (one part) |
| oatmeal | bass_lead | voice sum after gain#11 (one part) | compressor | 2.9 | delay > reverb | -12.0 | 0.0 | 0.0 | 8.1 | 8.1 | 0.0 | -142.4 | no | n/a | ok (one part) |
| oracle | voice | voice sum after gain#17 (one part) | chorus > compressor | 9.1 | delay > reverb | -10.1 | 0.0 | 0.0 | 14.0 | 14.0 | 0.0 | -140.3 | no | n/a | check by ear: voice GR 9.1 dB (one part) |
| ore-cart | groove | mixer#43 + mixer#44 | none | n/a | none | -5.3 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| parquet-loop | pilot | voice sum after gain#13 (one part) | phaser > compressor | 5.6 | delay > reverb | -4.8 | 0.0 | 0.0 | 16.0 | 16.0 | 0.0 | -140.9 | no | n/a | ok (one part) |
| pawn-shop | piece | mixer#57 + mixer#58 | none | n/a | none | -1.7 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| picture-window | pad | voice sum after gain#11 (one part) | none | n/a | chorus > eq > delay > reverb | -5.3 | 0.0 | 0.0 | 13.9 | 13.9 | 0.0 | -141.6 | no | n/a | ok (one part) |
| pig-iron | bass_lead | voice sum after gain#11 (one part) | bitcrusher > compressor | 5.2 | delay > reverb | -12.1 | 0.0 | 0.0 | 9.2 | 9.2 | 0.0 | -141.2 | no | n/a | ok (one part) |
| pulpit | keys_pluck | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -9.6 | 0.0 | 0.0 | 11.1 | 11.1 | 0.0 | -141.2 | no | n/a | ok (one part) |
| pump-house | pad | voice sum after gain#11 (one part) | none | n/a | chorus > delay > reverb | -5.9 | 0.0 | 0.0 | 14.1 | 14.1 | 0.0 | -140.9 | no | n/a | ok (one part) |
| rail-yard | bass_lead | voice sum after gain#11 (one part) | compressor | 7.2 | delay > reverb | -8.2 | 0.0 | 0.0 | 12.3 | 12.3 | 0.0 | -139.6 | no | n/a | check by ear: voice GR 7.2 dB (one part) |
| rain-gutter | keys_pluck | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -11.9 | 0.0 | 0.0 | 13.6 | 13.6 | 0.0 | -140.8 | no | n/a | ok (one part) |
| rivet-gun | keys_pluck | voice sum after gain#11 (one part) | phaser > compressor | 3.4 | delay > reverb | -7.4 | 0.0 | 0.0 | 13.8 | 13.8 | 0.0 | -140.6 | no | n/a | ok (one part) |
| roller-rink | piece | mixer#71 + mixer#72 | none | n/a | none | -2.8 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| rooftop | pad | voice sum after gain#12 (one part) | none | n/a | chorus > delay > reverb | -4.3 | 0.0 | 0.0 | 14.8 | 14.8 | 0.0 | -140.2 | no | n/a | ok (one part) |
| rope-walk | groove | mixer#46 + mixer#47 | none | n/a | none | -6.3 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| rosewood | keys_pluck | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -7.4 | 0.0 | 0.0 | 14.2 | 14.2 | 0.0 | -139.8 | no | n/a | ok (one part) |
| rubber-band | bass_lead | voice sum after gain#11 (one part) | compressor | 4.0 | delay > reverb | -10.6 | 0.0 | 0.0 | 9.6 | 9.6 | 0.0 | -140.6 | no | n/a | ok (one part) |
| salt-flat | pilot | voice sum after gain#11 (one part) | none | n/a | chorus > delay > reverb | -7.9 | 0.0 | 0.0 | 13.9 | 13.9 | 0.0 | -140.2 | no | n/a | ok (one part) |
| scaffold | keys_pluck | voice sum after gain#11 (one part) | phaser > compressor | 8.6 | delay > reverb | -4.6 | 0.0 | 0.0 | 16.3 | 16.3 | 0.0 | -141.4 | no | n/a | check by ear: voice GR 8.6 dB (one part) |
| scrap-metal | groove | mixer#46 + mixer#47 | none | n/a | none | -5.2 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| short-circuit | bass_lead | voice sum after gain#12 (one part) | bitcrusher > compressor | 7.8 | delay > reverb | -10.3 | 0.0 | 0.0 | 11.8 | 11.8 | 0.0 | -139.6 | no | n/a | check by ear: voice GR 7.8 dB (one part) |
| slab-city | groove | mixer#38 + mixer#39 | none | n/a | none | -3.6 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| slate-roof | bass_lead | voice sum after gain#12 (one part) | bitcrusher > compressor | 4.3 | delay > reverb | -12.1 | 0.0 | 0.0 | 7.4 | 7.4 | 0.0 | -141.8 | no | n/a | ok (one part) |
| snowmelt | keys_pluck | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -2.4 | 0.0 | 0.0 | 17.6 | 17.6 | 0.0 | -140.7 | no | n/a | FAIL (one part): peak |
| sock-puppet | voice | ambiguous: vocoder#19 takes 2 signals and is not a mixer | none | n/a | bitcrusher > compressor | 0.1 | 13.7 | 4.3 | 17.8 | 11.6 | 6.2 | -29.4 | bitcrusher | n/a | FAIL: peak, GR mean, GR max, crest, drive, mix point ambiguous |
| soft-sine | bass_lead | voice sum after gain#11 (one part) | compressor | 2.7 | delay > reverb | -11.2 | 0.0 | 0.0 | 8.2 | 8.2 | 0.0 | -141.7 | no | n/a | ok (one part) |
| spark-plug | keys_pluck | voice sum after gain#11 (one part) | compressor | 1.6 | delay > reverb | -11.7 | 0.0 | 0.0 | 10.4 | 10.4 | 0.0 | -141.0 | no | n/a | ok (one part) |
| spillway | piece | mixer#59 + mixer#60 | none | n/a | none | -3.9 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| spinet | keys_pluck | voice sum after gain#11 (one part) | none | n/a | chorus > delay > reverb | -11.2 | 0.0 | 0.0 | 11.9 | 11.9 | 0.0 | -139.6 | no | n/a | ok (one part) |
| spun-sugar | bass_lead | voice sum after gain#11 (one part) | chorus > compressor | 5.9 | delay > reverb | -11.8 | 0.0 | 0.0 | 11.7 | 11.7 | 0.0 | -140.3 | no | n/a | ok (one part) |
| static-garden | pad | voice sum after gain#11 (one part) | none | n/a | chorus > delay > reverb | -4.9 | 0.0 | 0.0 | 13.3 | 13.3 | 0.0 | -141.2 | no | n/a | ok (one part) |
| steel-toe | bass_lead | voice sum after gain#11 (one part) | compressor | 6.9 | delay > reverb | -6.4 | 0.0 | 0.0 | 9.2 | 9.2 | 0.0 | -140.2 | no | n/a | check by ear: voice GR 6.9 dB (one part) |
| still-water | groove | mixer#43 + mixer#44 | none | n/a | none | -10.2 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| stoop-sale | groove | mixer#45 + mixer#46 | none | n/a | none | -2.7 | n/a | n/a | n/a | n/a | n/a | n/a | no | n/a | ok (no master) |
| tail-light | bass_lead | voice sum after gain#12 (one part) | chorus > compressor | 3.4 | delay > reverb | -11.1 | 0.0 | 0.0 | 11.2 | 11.2 | 0.0 | -139.5 | no | n/a | ok (one part) |
| tar-pit | bass_lead | voice sum after gain#11 (one part) | compressor | 9.2 | delay > reverb | -12.1 | 0.0 | 0.0 | 7.0 | 7.0 | 0.0 | -139.5 | no | n/a | check by ear: voice GR 9.2 dB (one part) |
| temple-bowl | voice | voice sum after gain#19 (one part) | chorus > compressor | 8.8 | delay > reverb | -8.6 | 0.0 | 0.0 | 14.2 | 14.2 | 0.0 | -139.7 | no | n/a | check by ear: voice GR 8.8 dB (one part) |
| tidepool | pad | voice sum after gain#11 (one part) | none | n/a | chorus > delay > reverb | -5.0 | 0.0 | 0.0 | 13.5 | 13.5 | 0.0 | -140.5 | no | n/a | ok (one part) |
| tin-roof | keys_pluck | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -4.4 | 0.0 | 0.0 | 14.2 | 14.2 | 0.0 | -140.6 | no | n/a | ok (one part) |
| tin-voice | pad | voice sum after filter.formant#12 (one part) | bitcrusher > compressor | 18.2 | delay > reverb | -7.7 | 0.0 | 0.0 | 12.5 | 12.5 | 0.0 | -140.4 | no | n/a | check by ear: voice GR 18.2 dB (one part) |
| turnstile | keys_pluck | voice sum after gain#14 (one part) | phaser > compressor | 0.0 | delay > reverb | -6.6 | 0.0 | 0.0 | 13.4 | 13.4 | 0.0 | -140.8 | no | n/a | ok (one part) |
| undertow | pilot | voice sum after gain#12 (one part) | compressor | 7.5 | reverb | -11.3 | 0.0 | 0.0 | 7.2 | 7.2 | 0.0 | -140.3 | no | n/a | check by ear: voice GR 7.5 dB (one part) |
| updraft | voice | voice sum after gain#13 (one part) | compressor | 3.7 | delay > reverb | -12.5 | 0.0 | 0.0 | 11.0 | 11.0 | 0.0 | -140.4 | no | n/a | ok (one part) |
| velvet-tine | keys_pluck | voice sum after gain#6 (one part) | none | n/a | phaser > delay > reverb | -1.5 | 0.0 | 0.0 | 19.4 | 19.4 | 0.0 | -140.3 | no | n/a | FAIL (one part): peak |
| vox-chop | voice | voice sum after gain#19 (one part) | compressor | 7.3 | delay > reverb | -6.3 | 0.0 | 0.0 | 12.9 | 12.9 | 0.0 | -139.6 | no | n/a | check by ear: voice GR 7.3 dB (one part) |
| waiting-room | pad | voice sum after gain#12 (one part) | none | n/a | chorus > delay > reverb | -5.0 | 0.0 | 0.0 | 13.9 | 13.9 | 0.0 | -139.8 | no | n/a | ok (one part) |
| whiteout | voice | voice sum after gain#16 (one part) | compressor > bitcrusher | 6.3 | delay > reverb | -7.7 | 0.0 | 0.0 | 14.7 | 14.7 | 0.0 | -140.9 | no | n/a | check by ear: voice GR 6.3 dB (one part) |
| willow | keys_pluck | voice sum after gain#6 (one part) | none | n/a | chorus > delay > reverb | -6.9 | 0.0 | 0.0 | 15.8 | 15.8 | 0.0 | -140.6 | no | n/a | ok (one part) |
<!-- master_audit: generated, end -->

## Results under the voice rule

5 of 100 fail, 21 are check by ear, 74 are ok. Against the table before the voice rule (a126742b, 44 FAIL): every one of the 39 one-part failures whose cause was a compressor, drive or bitcrusher after the voice sum no longer fails; 21 of them have a voice compressor over 6 dB and are now check by ear, the other 18 are ok. No song or groove verdict changed, and no song or groove row changed a value: Gantry is still ok (limiter master, -4.7 dBFS, 0.0 dB GR, < -120 dB IM), the other 21 songs and grooves are still "ok (no master)". The crest fix (peak over the gated frames only) moved no value in any row whose master is the same as before; the one-part rows whose master shrank changed every master measure, because their in and out renders are now different signals.

### Check by ear

Voice GR max, by generator. The fix for these, if the owner hears one as over-squashed in a full-mix A/B, is a softer voice compressor in that preset's function; nothing in the master needs to change.

| generator (file, function) | presets, voice GR max dB |
|---|---|
| `tools/examples/presets_bass_lead.rs`, each preset's `Voice::stage("compressor", ...)` with the `compressor()` helper | loud-mouth 16.2, tar-pit 9.2, fire-escape 7.8, short-circuit 7.8, horn-section 7.5, rail-yard 7.2, steel-toe 6.9, oak-stave 6.7, glass-needle 6.2 |
| `tools/examples/presets_pad.rs`, `concrete_cloud`, `dry_cleaner`, `tin_voice` | tin-voice 18.2, concrete-cloud 13.1, dry-cleaner 11.1 |
| `tools/examples/presets_voice.rs`, `oracle`, `temple_bowl`, `vox_chop`, `whiteout` | oracle 9.1, temple-bowl 8.8, vox-chop 7.3, whiteout 6.3 |
| `tools/examples/presets_keys_pluck.rs`, `post()` (the `p.comp` stage) as called by `scaffold` (group2.rs) and `linoleum` (bank.rs) | scaffold 8.6, linoleum 6.9 |
| `tools/examples/presets_pilot.rs`, `cinder_block`, `undertow` | cinder-block 8.4, undertow 7.5 |
| `tools/examples/presets_piece.rs`, `assemble()`'s `comp` stage with Estuary's `Spec.comp` | estuary 8.8 |

## Failures by shared cause

1. **Ambiguous mix point: `tools/examples/presets_voice.rs`, `sock_puppet` and `automaton`.** Both send the voice sum into a `vocoder`, which also takes a second signal, so the walk cannot name a mix point and the master is measured up to the vocoder: sock-puppet `bitcrusher > compressor`, automaton `compressor`, both peaking at about 0 dBFS before them. Kept as FAIL: the audit still cannot tell from the graph alone. **Under the voice rule they would not be master failures:** a vocoder changes the nature of the sound, so it is a voice stage, the mix point is the voice sum feeding it, and vocoder > (bitcrusher >) compressor is all voice. Neither would have a master ("ok (one part, no master)", peak governed by "Levels"), and both compressors take about 14 dB (13.7 and 14.3 dB GR max in the table above, which for these two chains measures the compressor alone or with the bitcrusher), so both would be **check by ear**.
2. **Peak only: `tools/examples/preset_trims.inc`, `level_trim()`, trims set for "every peak at or under -1 dBFS".** glass-elevator (`presets_pilot.rs`, trim -2.0, voice-sum peak -1.8 dBFS), snowmelt (`presets_keys_pluck/group2.rs`, trim -0.6, -2.4 dBFS) and velvet-tine (`presets_keys_pluck/bank.rs`, trim -3.9, -1.5 dBFS). Their masters are linear (chorus or phaser, delay, reverb), so nothing catches these peaks, but they sit 0.6 to 1.5 dB over the -3 dBFS headroom line.

## Fix plan

In order:

1. **Audit: the vocoder as a voice stage** (`tools/examples/master_audit.rs`, `find_master`). When the walk meets a `vocoder` fed by a voice sum, take the voice sum as the mix point and the vocoder as a voice stage. Sock-puppet and automaton then report check by ear instead of an ambiguous FAIL, with no preset change.
2. **Level trims** (`preset_trims.inc`): lower glass-elevator by 1.2 dB (to -3.2), snowmelt by 0.6 dB (to -1.2) and velvet-tine by 1.5 dB (to -5.4), and regenerate those three with `presets_pilot` and `presets_keys_pluck`. Leaves dry-cleaner (-3.7) and scaffold (-4.6) as the closest to the line.
3. **Check-by-ear round**: the 21 presets above, as full-mix clips, worst voice GR first (tin-voice, loud-mouth, concrete-cloud, dry-cleaner). The owner decides per preset; only those he hears as over-squashed get a generator slice for their family, softening the voice compressor in the function named in the table.
