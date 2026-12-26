# Decisions

## 2026-10-11 — Effects and filters for 1.0

Why: the rack had chorus, drive, delay, reverb and three filters. A modulation effect, dynamics, tone shaping, lo-fi and the tuned and vocal filters were missing before presets and lessons are built on the module set. Eight modules and one output; summary, numbers and clips in `docs/effects-filters/README.md`. No schema bump: new kinds are new registry entries, and saved patches and the factory bank load and render as before (REAPER check: old project bit-identical to the build before this batch).

**EQ shape: low shelf, two bells (frequency, gain, Q), high shelf.** Cut filters stay `filter.svf` and `filter.ladder`; an EQ with its own high-pass and low-pass would duplicate them. Four bands cover tone shaping and a surgical cut or boost; more bands would be a different (parametric, display-driven) module. The bands are TPT state-variable filters (Simper), not cookbook biquads: the biquad blew up under random per-sample modulation in the test suite, and the TPT form stays bounded when frequency, gain or Q is cabled at audio rate. Cost: about 41 ns per sample.

**Notch: a fourth output `notch` on `filter.svf`, not a module.** The state-variable filter already computes both halves (low-pass plus high-pass is the notch), so a module would repeat the filter to print one sum. The output exists only when the instance has more than three output buffers, because hand-wired tests (and nothing else) supply three; a patch that does not use it pays one add. Cost to users: none, and a sweepable notch already follows the SVF's cutoff and resonance.

**Limiter: no lookahead.** A lookahead limiter delays its signal. The plugin reports one fixed latency to the host (`set_latency_samples`, the timeline's constant); there is no per-patch latency reporting, so a delayed limiter inside a patch would shift the sound against the host timeline and any dry path. The brief allowed lookahead only if latency reporting works end to end, and it does not. Instead: instant attack, a one-pole release, and a final clamp to the ceiling so no sample exceeds it at any input level. The price is distortion on the peaks of a very hard-driven limiter; a compressor in front keeps it clean. Revisit when per-patch latency reporting exists.

**Compressor sidechain and meter.** `sc` is an audio input; when it is not patched it reads as a held scalar, so the module falls back to its internal detector rather than treating silence as the detector. `gr` is an output carrying the smoothed reduction in dB (0 or more), usable as a meter or as modulation. Detection is stereo-linked (the larger side), smoothing is in the dB domain after a quadratic soft knee.

**Comb and formant filters are modules of their own.** The comb needs a pitch input and a delay line of one period with Hermite reads, so the pitch stays exact (measured to 0.00 cents by the echo centroid; autocorrelation was biased); it shares nothing with the SVF. The formant filter is five parallel band-passes from a published tenor vowel table; it is not a mode of an SVF because it has no cutoff.

**Modulation without zipper noise.** Every cutoff-like or time-varying parameter is read per sample (cable at audio rate) and glides 20 ms when set by a knob. The new kinds are registered in `runtime::smoothed_by_module`, so the module smooths scalar edits itself and follows cables as buffers. A parameter whose steps are the effect (bit depth, downsample) is not smoothed.

**Faces.** Basic generic faces, local to the new modules: the EQ's band controls got explicit labels in `param_label` (frequency and gain would otherwise both read "Low", "Mid1", ...), and the formant filter's title is short enough to clear the hidden-parameter badge. The shared face code is otherwise untouched (faces are being reworked on PR #24).

**Not done.** Oversampling beyond what exists, live displays, presets, and any change to the sound of an existing module.

## 2026-10-10 — Rhythm: arpeggiator, swing and ratchets

Why: the only way to get moving notes was the eight-step `seq`, programmed by hand, and the two things that make a sequence feel alive (swing, repeated notes) did not exist. A preset bank and guided lessons will be built on this. Full description: `docs/sound-engines/rhythm.md`.

**Where the arpeggiator sits: a module, `arp`, not a mode of `midi.in`.** Read first: `midi.in` is one instance per voice, played by the engine keyboard (`keyboard.rs`), whose job is turning keys into per-voice play and release actions with allocation, priority and glide; it has no clock and its `gate` and `pitch` are per-voice. An arpeggiator wants the opposite shape: all the held keys at once, a clock, and one pitch/gate stream. Folding it into `midi.in` would hide the clock and the gate length inside a keyboard setting, make the voice allocator reason about notes that are not keys, and leave nothing to patch a `quantizer`, `logic` or `slew` into. As a module it is a global-rate source like `seq` (every voice of a voice-rate chain plays the same note, the compiler's voice average keeps the level), takes `clock` and `reset` as plain gates and gives `gate`, `pitch`, `velocity` as plain signals. The keys reach it from `PatchEngine::send_key`, which now also hands every key event to every `arp` in the running graphs (`arp_key`, `CompiledPatch::for_each_arp`); `Keyboard` and voice allocation are not touched, so a chord can sound through `midi.in` and be arpeggiated in the same patch. Not both: a mode on `midi.in` as well would be a second implementation of the same rules. The arpeggiator hears every source and channel (omni); a channel filter can come if a patch needs one.

**What it does with changing keys** is written in `rhythm.md` and tested one rule at a time. The choices that were not obvious: UP, DOWN and UP-DN continue from the pitch last played instead of an index, so adding or releasing a key never lands on a wrong place (a new note above is reached this pass, below it next pass); PLAYED keeps an index and key order; releasing the last key drops the gate at once and restarts the pattern; the first note after silence waits for the next clock edge (a note between edges would be off the grid it is supposed to sit on); latch replaces the chord when a key is pressed with nothing held and adds when others are held (what hardware arpeggiators do); the sustain pedal holds released keys. RANDOM draws once per clock edge whatever is held, so a held-note change does not shift the stream, and follows the project's seed rule (module id, reseed on `reset`, carried across a live edit by `carry_from`). Key events apply at the start of the block they arrive in (not at their sample offset) because the pattern only reads keys at clock edges anyway; at most one block of timing slack, which a clock edge hides. The held keys are not saved with the sound.

**Swing decision: on the clock.** The alternative was a swing knob on each consumer. On the clock, one knob moves everything stepping on that clock by the same amount: the `seq`, the `arp`, a `random`, a delay locked to it, a patterned cable, a hat triggered straight from `gate`. What the user hears is one groove across the patch, and the way to keep one part straight is to give it another clock or a `clock.div` (a divided clock skips the delayed pulses, so it is straight: swing is a property of 16ths). Per consumer, each module would need its own knob, two parts set to 58 % and 55 % would flam against each other with nothing on the rack to say why, and a patch would have to set swing on every consumer it adds; a cable pattern, which has no knob to spare, could not swing at all. The cost of the clock choice: the clock's own `gate` is high for the first half of each pulse, so the long pulse's gate is longer than the short one's; modules that time their own gate (`seq` LENGTH mode, `arp`) are not affected, and a patch that uses the raw clock gate as a trigger (an envelope) hears no difference. Implementation: the clock keeps the pulse phase and which half of the pair it is in, and advances phase by `inc / (1 ± s)` per sample; at 0 % the numbers are those of before, so existing renders are identical (golden renders pass). In a host the pair half and phase come from the beat position each block (`Clock::locate`), so a loop, a locate or a tempo change lands where running there would; free running is sample-exact in an `f64` phase. Measured in REAPER against the project's tempo map: within 0.82 ms (detector resolution 1 ms) across two tempo changes and a transport jump.

**Ratchets: params on `seq`, shared with `arp`.** `k1..k8` per bank, 1 to 4, default 1. The brief said "if seq's stored steps gain a ratchet field": `seq` has no stored steps, it has named params, and an absent param reads its default, so an old file reads as no ratchet with no schema bump. The new params are appended after every existing one (param slots 35 to 42 of a bank, physically after the last bank), so no stored or compiled index moves, and the engine's per-module param bound goes from 143 to 175 (`MAX_PARAMS`). Composition with probability: still one draw per advance; the whole step plays or none of it (the alternative, a draw per repeat, would need 32 more params, change what "step probability" means for a loop that is supposed to repeat, and make a render depend on the ratchet count); a rest stays a rest. The step length is predicted from the interval two edges back, which handles a swung clock, falls back to the last interval when the two disagree by more than four times (a Stop gap), plays plain until it knows one, and a clock edge always ends the step: a slowing clock can only cut the last repeat short. Cost of that choice: the first ratcheted step after a load or a tempo jump can be a repeat short or long; nothing allocates and nothing waits.

**Engine and interface changes.** `compile.rs`: `Arp` seed downcast, `for_each_arp`, `MAX_PARAMS`; `patch_engine.rs`: `arp_key`. `crates/ui/src`: `help.rs` (param, jack and module help), `routing.rs` (step labels, short names, the `x` unit as "2X"), `rack.rs` (the ratchet params as knobs in the sequencer's drawer, two rows of 13 at 57-point spacing: eight more selectors did not fit the 340-point panel, and a wider drawer shrinks the "more controls" dialog until `genuinely_tall_exact_content…` can no longer reach its header; the arpeggiator is 17 units wide because below 500 points the jacks go in two rows over the selector row). `Arp`'s face needs no code in `rack.rs`.

**Found by testing, fixed.** `Clock` indexed its second param unconditionally and panicked for the callers that wire only the first (`tests/seq.rs`, `lfo_sync.rs`, `patch_demo.rs`): it now checks `param_count`. Seq ratchet timing first computed the step length every sample (the plain `seq` cost 11 % more); now only for a ratcheted step (34.7 against 35.5 ns). The first drawer layout put "Gate length" and "Ratchet 1" labels on top of each other: "Gate len", "Ratch 1".

**Not done.** A per-repeat probability; an internal clock for the arpeggiator (it divides the clock patched into it, see below); swing on the `delay`'s own tempo sync (it follows the clock's gate edges it is given); a real REAPER transport loop (a render from mid-project stands in for the jump); listening.

**Channel and rate on the arpeggiator (owner's decision after review).** `channel` (ALL, or 1 to 16) is a knob on the face, as on `midi.in`, because 17 options do not fit a selector; the engine filters key events per arpeggiator (`arp_key`) and changing the channel forgets the held keys so nothing sticks. `rate` (1/16, 1/8, 1/8D, 1/4, 1/2, BAR) divides the clock patched in by 1, 2, 3, 4, 8 or 16 pulses. Both are appended params, so stored patches read ALL and 1/16 and play as before. Read "a patched clock takes priority" as: there is no internal clock, the patched clock is always the source and the rate only slows it, so a clock already divided by `clock.div` needs rate 1/16 (the help text says so). If an internal tempo was meant, it needs a project tempo the engine does not have; that is a separate change.

## 2026-10-10 — Utility modules: quantizer, sample.hold, slew, attenuverter, logic, comparator, crossfade, pan, random

Why: kabl calls itself modular but could not constrain a sequence to a scale, step a random value on a clock, smooth steps into glides or combine gates; the evolving-sequence style the instrument is aimed at depends on all four. A preset bank and guided lessons build on these. Reference, tests and measurements: docs/sound-engines/utilities.md, docs/benchmarks.md. Nothing here has been heard by a person.

**Checked first, so nothing is duplicated.** `lfo` has a sample-and-hold waveform but only free-running at its own rate: it cannot be clocked, reset, looped or fed a signal. `noise` is audio-rate. `seq` has probability and a random stream inside its pattern, not exposed as a signal. `mixer`, `gain` and `vca` sum, trim and multiply; none inverts, offsets, crossfades or pans. `clock.div` divides; nothing combined two gates. So all of the requested modules are new, and `random` is justified because the clocked, resettable, loopable, reproducible case does not exist (noise into sample.hold gives the free version, which is also the `stepped-sweep` demo).

**Grouping: one small module each, except where two outputs of one idea read better together.** The rule was what a newcomer reads on a rack face. `logic` is one module with `and`, `or`, `xor`, `not` outputs from two inputs (as hardware logic modules are): four modules would be four faces for one idea, and two clocks into one module with four jacks is the picture that teaches it. `comparator` is separate (a level in, a gate out, with a threshold knob: a different idea, and its own face for a "why does this gate stay low" question). `slew` carries `rise` and `fall` plus a SLEW/FOLLOW mode rather than a separate envelope-follower module: a follower is a rectifier into a slew, and the rectifier alone has no use; one mode switch avoids a module nobody would find. `crossfade` and `pan` are two modules, not one: a crossfade has two inputs and one output, a pan one input and two outputs, and a face that did both would carry controls that mean nothing half the time. `quantizer` keeps `trig` on the same module (a trigger on note change cannot be derived from outside, since only the quantizer knows the snapped note changed). `attenuverter` is one module for scale, invert and offset.

**Per voice or shared: all nine are voice-rate modules and follow their inputs.** The compiler runs a voice-rate module per voice only when a `midi.in` reaches it and as one shared instance otherwise. That is the behaviour a patch cable suggests, and it is the existing one for `gain`, `vca` and `noise`: a random clocked from a global `clock` is one shared melody (what a sequencer patch wants), clocked from a key's gate it is one stream per voice (each voice seeded by module id and lane, as `noise`). Making them global-only would break per-voice use (a glide per voice); making them voice-only would give a global clock a different random value per voice, which is rarely wanted and cannot be undone. The one case it cannot do (a global clock, per-voice random values) is documented; drive `random` from the key's gate for that. The engine change is one line: `compile.rs` seeds `random` as it seeds `noise`.

**Random follows the project's seed and reset rules.** Seeded from module id and lane (not the clock, not the wall time), so a render is reproducible; a live edit carries the stream, loop and position across when the seed is unchanged (`carry_from`, as `noise`), instead of reseeding; a rising `reset` reseeds and restarts the loop (as `lfo` and `seq` treat reset as "from the beginning"). A loop of up to 16 remembered values and a `change` chance per step lets a short pattern drift: the evolving-sequence idiom. The chance and the new values come from the same stream, so evolution is reproducible. Rejected: a separate `random.loop` module (one module with `length` 0 for free-running is simpler); a shift-register "turing machine" (its behaviour is `length` plus `change`, with controls that mean something).

**Port types.** Quantizer pitch ports are `Pitch`, logic and gate ports `Gate`, `sample.hold`, `slew`, `attenuverter`, `random` and `comparator` input are `Cv` (they pass pitch or audio too: the type is a hint, not engine behaviour), `crossfade` and `pan` signal ports are `Audio` so the interface's "why no sound" tracing, which follows audio-typed inputs, goes through them. A generic "any" port type would be more honest for the pass-through modules; it is a core change and was left alone.

**Ranges.** `attenuverter` `amount` ±24 and `offset` ±24: wide enough to scale an LFO to a pitch range or transpose two octaves, at the cost of coarse knob resolution around ±1 (fine control comes from typing a value or modulating it; revisit in the interface rebuild). `random` `range` 0.1 to 60. `slew` time 0.1 ms (off) to 10 s, to within 1 % of a step. `crossfade` `curve` is a knob from linear to equal power rather than a two-way switch, because a selector next to the jacks collided with them in the existing face layout test and a continuous curve is no worse to use. `quantizer` `transpose` is a knob rounded to whole semitones for the same reason (a 49-option selector cannot sit in the advanced area). Widths: 4 to 6 rack units, set so the existing face-layout test (every control inside its panel, none overlapping) passes with no change to `rack.rs`.

**Things found by testing, fixed.** A slew in f32 stalled 2.5e-4 short of its target (now an f64 state, exactly on target); `random` output 0 before its first clock, not the bipolar minimum; `crossfade` and `pan` returned NaN for an infinite input times a zero gain (all outputs are finite for non-finite input); the quantizer's note search was a loop of 13 per input change (now two bit scans, 19 ns worst case).

**Engine and interface changes** are minimal: one downcast in `compile.rs` (seed), help text for every parameter and port, step labels (scale names, note names, modes), and short names in `crates/ui/src`. Not changed: `rack.rs` (PR #19 changed the face selector width there; the branches will meet at merge), `core`. Formatting touched only files in this change. Strict clippy still fails on origin/master in `crates/ui/examples/app_target/*` (unused code from the design batch); nothing in this change adds a finding.

**Not designed against the arpeggiator.** The next batch, an arpeggiator with swing and ratchets, wants a clock to retime, a gate to ratchet and a pitch to hold: `sample.hold`, `logic`, `comparator` and `random` (clocked, reset, loop) are the building blocks it would use, and nothing here hides a clock or a gate inside a module.

## 2026-10-09 — Sound engines 2: six-operator FM, 4x, display data

Scope (from the overseer, relaying Kosta): make FM and wavetable complete enough for a bank of 100+ presets. Stacked on PR #17; PR #17's patches and state are unchanged, proved by `crates/engine/tests/golden_renders.rs` (hashes of the 26 committed patches rendered by PR #17's build). Measurements and usage: docs/sound-engines/README.md. Nothing here has been heard by a person.

**Multi-operator FM is a dedicated module, `osc.fm6`, not a composite of `osc.fm` modules.** A composite (a saved group of leaf operators) is only grouping in one flat graph, so every cable hop keeps its 10-sample latency from PR #17: chains of three or more have a pitch-dependent timbre (the limitation recorded above), and its cost is six modules' worth of interpolation and filtering. Inside one module all six operators run at the internal rate on one clock and are filtered once, so operators meet with no latency at any chain depth (the deeper-chain requirement is solved by structure, not by compensating each hop), and an operator costs one sine per internal sample. Rejected: a composite (above); more latency compensation in `osc.fm` (the module interface still cannot tell chain depth, and each hop would need its own estimate); an `osc.fm` with a fixed algorithm (a patch already is an algorithm for one or two operators, and that stays the way to wire unusual graphs). `osc.fm` is kept for custom wiring and keeps its documented limit.

**Eight algorithms, key sync, per-operator ADSR and velocity.** The eight (chain, three pairs, two chains, a pair and a chain, a fan-in, a fan-out, a tree, and additive) cover electric pianos, bells, brass, basses and organs, which is what a preset bank asks for. Fewer than a DX7's 32 on purpose: the others are permutations of these under renumbering of the operators, and a patch that needs an odd graph can use `osc.fm` modules. A rising `gate` restarts all phases at 0 (as a DX does) so a note always starts with the same spectrum; this is also what lets the test compare the output with an analytic evaluation. The envelope per operator is inside the module because six operators with six envelope modules and six VCAs is thirteen modules per voice; velocity has a per-operator amount (`velN`), because on an electric piano velocity brightens the tine and barely changes the body. `index` and `feedback` are global; operator 6 is the one that feeds back. Output is the sum of carriers over √(carriers), so changing the algorithm does not change the loudness much.

**4x is an opt-in param (`oversample`), 2x stays the default.** On `osc.fm` and `osc.fm6`. Measured (README, "Aliasing, measured" and the osc.fm6 table): 4x helps where the energy is generated inside the module, namely full feedback (osc.fm 1.76 kHz −50 → −58 dB; osc.fm6 operator 6 alone at 3.1 kHz −41 → −52 dB) and a depth-6 chain at 1 kHz (−55 → −63 dB). It does nothing for a pair of `osc.fm` modules, because the floor there is the interpolation of the `pm` input, which arrives at the plain rate. In some quiet rows it is 6 to 7 dB worse (−74 vs −81 dB, still far below audibility). It costs about twice the 2x path. Changing it is structural (the module is rebuilt with a clean filter) and live edits keep the choice (`carry_from` copies it, a defect found by the carry test). Not done: 4x with a better `pm` interpolator (its own measurement said the floor is not folding), and making 4x the default (cost for no gain on the ordinary rows).

**Display data goes through the existing signal-inspection path as a fixed-size `ModuleView`.** `Module::view` is a default no-op; `osc.wt`, `osc.fm`, `osc.fm6` copy a 4096-sample ring of their own output into 128 points of one cycle and (`osc.wt`) the current table position; the compiler fills `ProbeReport.view` from the loudest voice at the end of a probe window. No allocation, no lock (checked inside `assert_no_alloc`). Table frames for drawing come from the control thread: `wavetable::factory_frames(i)` and `decode_canonical` for user tables. Rejected: a new channel to the interface (the probe report is already the one place the audio thread talks to the UI at a fixed rate); the interface computing a cycle from the probe's min/max (it cannot show a shape).

**Small cross-cutting changes.** Engine: `probe.rs` and `compile.rs` carry the view (one field, one block); `runtime.rs` lists `oversample` and `algorithm` as structural and the `osc.fm6` level, index and feedback as module-smoothed (applied in place). Modules: `fmdsp.rs` holds the lowpass design shared by 2x and 4x (bit-identical for 2x: golden test). UI, registration only: help for every `osc.fm6` param, step labels (algorithm names, ratios, 2X/4X), a short name, a colour group. One layout fix outside registration, `rack.rs`: face selectors share their width in proportion to their option count, so a two-option selector next to the 33-option ratio selector got 15 px and overlapped it (`controls_stay_inside_their_panel_and_apart` caught it); the weight now has a floor of 8 options. The four new demos stay out of the factory bank, as before. Formatting touched only files in this change.

## 2026-10-09 — Sound engines: FM and wavetable

Scope: the palette was virtual-analogue only; FM and wavetable sources open electric pianos, bells, evolving digital pads and modern basses. Measurements and usage: docs/sound-engines/README.md. Listening is Kosta's call; nothing here has been heard by a person.

**FM is a dedicated sine operator module, `osc.fm`, not a pm input on `osc.va`.** A pm jack on `osc.va` only helps its sine waveform, drags the PolyBLEP saw/square/sync/unison machinery into every FM patch, and gives no ratio, feedback or per-operator envelope. A single-purpose operator is 300 lines, reuses `pitch` and the existing `Module` contract, and stacks into any algorithm by cable. Rejected: both (a pm jack on `osc.va` has no use that `osc.fm` does not cover); a six-operator module with a fixed algorithm list (a patch already is an algorithm). `ratio` is the DX coarse multiple (0 = 0.5, then 1 to 32, stepped) and `fine` is ±600 cents on top of it, because stepped integers are what musical FM wants and one knob reaches every inharmonic ratio from an integer. Feedback averages the last two outputs and is capped at 2 rad: at 3 rad a 440 Hz operator measured −37 dB of non-harmonic power.

**Oversampling is on, 2× inside the operator.** Measured before deciding (non-harmonic power below 20 kHz relative to harmonic power): index 8 at 2.1 kHz −48 dB and index 10 at 3.3 kHz −5 dB at the plain rate, −90 and −67 dB at 2×; the extremes (index 12 on a 2.6 kHz modulator, index 16) stay at −36 to −47 dB because their sidebands reach past 36 kHz. A single-stage FIR at 4× was tried and was worse than 2× on those rows, because the cubic `pm` interpolation error, not folding, dominated; a 6-point Lagrange midpoint at 2× fixed that. Not done: 4× with a better interpolator (another doubling of cost for rows that are already extreme), and index limiting (it changes the sound). Cost 43 ns per sample per operator (0.21 % of a core), twice the plain rate.

**Latency compensation is part of the design, not a polish item.** The 2× path delays a signal 10 samples per operator (2 interpolation, 8 filter). Uncompensated, the first tine-keys render had −0.07 DC and a 1:1 stack's spectrum depended on pitch, because a 1:1 pair's low harmonics depend on the modulator/carrier phase. A modulated operator now runs its own phase 10 samples behind (a smoothed 20 ms estimate of whether `pm` carries signal, so it never clicks); a 1:1 pair then matches the analytic zero-latency spectrum at five pitches. Exact for one modulator into one carrier; each further hop is off by 8 samples. Rejected: a DC blocker alone (it hides the DC and leaves the timbre pitch-dependent); topology-aware compensation (the module interface has no way to know chain depth).

**Wavetable is `osc.wt`: mipmapped, 2048-sample frames, up to 64.** Ten mipmaps per frame, `512 >> k` harmonics, 16 stored samples per top harmonic so that linear interpolation of the table puts its images below −47 dB per harmonic; the oscillator picks the richest level that fits under Nyquist at the block's highest pitch. Measured with a 512-harmonic saw across MIDI 24 to 108: worst −66.8 dB. At 8 samples per harmonic it was −54.9 dB, so the tables are twice as long. Cubic interpolation would add margin for more cost; not needed. Position interpolates linearly between frames; `position` ramps across each block (cables arrive at block rate, see compile.rs), and a `pos` input adds per sample (`pos_mod` scales it) for audio-rate morphing. Per-voice state is just a phase.

**Tables travel with the patch as a new op, which is a core change.** Reusing the panel-authoring mechanism meant embedding bytes in `PatchState`, which only an op can do (the file loads by replaying the log). `Op::SetTable { slot, value }` with exact inverse, `PatchState.tables` (base64 of a canonical 16-bit mono .wav, so a table is also a valid file for other tools), file schema 5, and `kabl_core::table::Table::validate` (the `Artwork` name rule: simple names, never paths; a size cap). A module refers to a table by number: `user` = 1 to 8 is a slot (0 = the factory `table`), because params are floats and labels are not read by the compiler; the compiler decodes the slot with `WaveTable::from_canonical_cached` and hands it over. Rejected: chunking tables into labels (4 KiB cap, ignored by the compiler by decision, and hacky); a module-owned blob (modules have float state only). The host state is version 4 when a table is present so older builds refuse it instead of silently dropping the table. Other agents work in `crates/core`; this adds one variant, one field and one schema bump, and a rebase may need the version number moved.

**Import is control-thread only and forgiving about files, strict about results.** One cycle of any length is resampled; a multiple of 2048 is that many frames; a `clm ` chunk overrides the frame length; stereo and 8 to 32-bit and float formats are accepted; the result is band-limited, DC-free and peak-normalised, so a user table cannot be louder or brighter than the mipmaps can hold. Errors are specific (`TableError`). The 2 MiB save limit is checked before a table is embedded. No interface button yet; the table editor and display belong to the redesign.

**Factory tables: five computed, three CC0.** AKWF's `LICENSE.md` is CC0 1.0, GitHub reports CC0, and the author's page states he waived all rights; only the original `AKWF/` folder is used (the mirror's Surge and Zebra collections are derivatives of other products and are not). Surge XT and Vital content is excluded. Sources per table in crates/modules/assets/wavetables/PROVENANCE.md; `build.py` regenerates them from a pinned commit. The cycles for the sampled tables were picked at even spacing, not by ear.

**The demo patches are not factory sounds.** The factory browser treats every patch directory up to two levels under `patches/` as curated, and a test pins that set; the demos live in `patches/sound-engines/demos/` so the bank is unchanged. Promoting them is the owner's curation call.

**Engine changes are four small ones**: `compile.rs` hands `osc.wt` its decoded table (3 lines); `runtime.rs` makes `osc.wt` `table`/`user` structural, lists the module-smoothed params, and sends a changed `tables` map to a recompile; `sound_state.rs` adds version 4. UI: editor seeding and compare carry tables, short names, colours and help for the two modules. `cargo fmt --check` on origin/master already differs in 17 files this change does not touch (examples/rev2_proto, panels.rs, several tests); they were left as they were to avoid conflicts with the parallel UI work.

## 2026-10-08 — Curated Factory Performance Bank

Reuse nine established entries and add only keyboard bass, keys and slow progression. Purpose filters derive from complete graph capabilities while preserving existing role metadata and IDs. Embedded guides use native Perform text; existing macros, pins, banks and cues remain authoritative. Load stops real clocks and replaces note ownership. Composition gates its formerly constant pad; old saved projects retain their embedded state. Complete-state portability and normal populated factory launch are distinct checks. New synthesis/assets are original; no new DSP runtime or dependency. Scripted audio/UI/host verification is not owner listening/controller/physical latency approval, and inherited render/warm-up/backend limits remain open.

Every non-trivial choice + the alternative rejected. Newest last.

## 2026-09-21 — Workspace layout

Set up per brief section 5: `crates/{core,engine,modules,cables,pedals,learn,ui,standalone,clap}`,
`benches/`, `tests/golden/`, `lessons/`, `docs/`. `core` has zero audio/UI deps — verified by
its `Cargo.toml` carrying no dependency outside `serde`/`serde_json`/`toml`.

`Cargo.toml` release profile: `panic = "abort"`. Alternative: default unwind. Chose abort because
the eventual CLAP wrapper (`crates/clap`, nih-plug) crosses an FFI boundary with the host;
unwinding across that boundary is UB regardless, so abort-on-panic is the safer default. Revisit
if a crate in the graph needs unwind (e.g. `catch_unwind` for host robustness) — that would need
`panic = "unwind"` and an explicit catch at the FFI boundary instead.

Session note: the harness that ran this session mandates a single working branch
(`claude/new-session-53hkvz`), which conflicts with the brief's "each spike in its own branch"
(section 11). Resolved by doing spike work as separate, clearly-labelled commits on the one
branch instead of separate git branches. Functionally equivalent for review purposes (each
commit is bisectable and has its own decisions.md entry); flagging as a deviation from the
brief's literal instruction.

## 2026-09-21 — Dependency versions (checked via `cargo info`, crates.io, this date)

| Crate | Version | Used by | Why |
|---|---|---|---|
| `serde` | 1.0.229 | core | op log / state (de)serialization |
| `serde_json` | 1.0.151 | core | `log.jsonl` |
| `toml` | 1.1.6+spec-1.1.0 | core | `meta.toml` |
| `rtrb` | 0.4.0 | engine | wait-free control→audio queues |
| `basedrop` | 0.1.3 | engine | deferred drop of old compiled graphs off the audio thread |
| `assert_no_alloc` | 1.1.2 | engine (tests) | proves `process()` allocates nothing |
| `proptest` | 1.11.0 | core (dev) | op-log replay/undo property tests |
| `hound` | 3.5.1 | engine (dev) | writing spike renders to WAV for inspection |
| `tempfile` | 3.27.0 | core (dev) | file-format round-trip test needs a scratch directory |
| `criterion` | 0.8.2 | engine (dev, added 2026-09-21 for spike S2) | ns/block measurement for the control-rate-tier comparison; brief section 13 names it for the real `tiny`/`classic`/`potato` benches anyway, so bringing it forward rather than hand-rolling timing for S2 and redoing it later |
| `wide` | 1.7.1 | engine (added 2026-09-21 for spike S3) | portable `f32x4` SIMD, per brief section 14's explicit suggestion; see "Spike S3" entry for why over `std::simd`/`pulp` |
| `cpal` | 0.18.2 | standalone (added 2026-09-21) | cross-platform audio output, brief section 14's named choice. Needed `libasound2-dev` installed in this container just to build (not run) on Linux — see "Standalone binary" entry |
| `midir` | 0.11.0 | standalone (added 2026-09-21) | cross-platform MIDI input, brief section 14's named choice |

Not yet added (deferred to the milestone that needs them, per brief section 14): `cpal`, `midir`
(standalone, v1 UI milestone), `egui` (ui crate), `nih-plug` (crates/clap, v5), `fundsp`
(optional, not needed yet).

Structural note: the brief's tree (section 5) shows a top-level `benches/` directory. Cargo only
auto-discovers bench harnesses inside each crate's own `benches/` folder, so the actual criterion
harness lives at `crates/engine/benches/s2_potato.rs`. Reading the top-level `benches/` as "where
benchmark *patches* (fixtures/data) might live later" rather than where harness code goes — not
a deviation requiring a decision, just how Cargo physically requires it.

## 2026-09-21 — Spike S1 (graph swap): scope and result

Question (brief section 11): can compiled graphs be swapped with state carry-over and no click?
Pass criterion: swap gate passes on a sustained saw→SVF chord while toggling a cable 100×.

**Implementation** (`crates/engine/src/dsp.rs`, `graph.rs`, `swap.rs`):
- 4-voice chord, each voice a PolyBLEP saw (Välimäki et al.), summed and scaled by a "cable"
  depth parameter, into one shared TPT state-variable lowpass filter (Zavalishin, *The Art of
  VA Filter Design*).
- `CompiledGraph` is the audio-thread-owned unit. `recompiled_with_depth` builds a new graph
  instance carrying over oscillator phase and filter state (`ic1eq`/`ic2eq`) from the old one —
  this is the "ringing filter survives a repatch" requirement (brief section 7.5), simplified:
  full `ModuleId`-keyed save/load state doesn't exist yet since there's no module registry yet
  (that's v1 milestone work); the spike only needs to prove *a* graph can carry state across
  a swap, not the general mechanism.
- `Engine::request_swap` builds the new graph and holds both old and new for a fixed crossfade
  window (constant `CROSSFADE_SAMPLES`, currently 15 ms at 48 kHz = 720 samples, per brief
  section 7 "10–20 ms equal-power crossfade"), running both in parallel and blending with an
  equal-power (sin/cos quarter-wave) curve, exactly as section 7 "Swap" specifies.
- Old graph is held in a `basedrop::Shared`; dropping the engine's reference to it on what the
  test treats as the audio thread does not deallocate — deallocation only happens when
  `Collector::collect()` runs (simulating the control thread reaping garbage). Verified with a
  drop-counting wrapper: 0 drops observed while `assert_no_alloc` scope is active and before
  `collect()`, exactly 1 drop after.
- Whole `Engine::process_block` (including the crossfade blend) runs inside
  `assert_no_alloc::assert_no_alloc!`, wired to `assert_no_alloc::AllocDisabler` as the test
  binary's global allocator. No allocation occurred across 100 swaps × ~50 blocks each.

**Result — spike passed.** See `docs/benchmarks.md` for numbers. Two things had to be measured,
not assumed:

- **No bleed outside the crossfade window.** Compared the crossfaded output against a
  hard-switch (instant, no crossfade) reference applying the identical 100 depth toggles at the
  identical samples. Outside each ~15 ms crossfade window the two renders are bit-for-bit
  identical (residual = 0.0, i.e. -infinity dBFS, against the -80 dBFS gate) — not approximately
  close, exactly equal. This isn't a coincidence: with this DSP shape (oscillator phase doesn't
  depend on `cable_depth`, only the mix→filter stage does), the crossfaded graph and the hard-
  switch reference are provably running the identical arithmetic from the identical starting
  state once a swap finishes, so bit-exactness is the expected result, not a lucky pass.
- **No click at the boundary.** First attempt compared raw sample-to-sample delta at the
  transition sample against the hard-switch reference's delta there, expecting the hard switch
  to show an obviously bigger jump. It didn't reliably — ratio ranged 0.1×-1.3× across the 100
  toggles, i.e. sometimes the "hard switch" delta was *smaller*. Root cause: at this filter's
  cutoff (2 kHz at 48 kHz SR), the TPT SVF's `a3` coefficient (the one that lets a sudden input
  change show up in the output) is ~0.014, so a 0.3 depth-jump's instantaneous contribution to
  the output is ~0.004 — the same order of magnitude as ordinary per-sample waveform movement in
  a moving chord. Comparing raw deltas against a synthetic reference wasn't a stable "click"
  signal for this cutoff; it wasn't a bug in the swap mechanism, it was a bad choice of metric.
  Replaced it with a self-contained curvature check: a click is an anomalous *kink* (a jump in
  slope beyond what the waveform produces on its own), so the test compares engine's own
  second-difference at each swap boundary against the worst curvature the sustained chord
  produces elsewhere on its own. Result: boundary curvature (0.032) came in *below* typical
  in-chord curvature (0.055) — 0.58×, well inside the 1.5× tolerance — meaning the crossfade
  introduces no detectable kink at all, not just one small enough to pass a loose bound.

**Known simplification, flagged for v1 proper:** state carry-over here is hand-written for this
specific 2-node graph shape. The general mechanism (`ModuleId`-keyed `save_state`/`load_state`
dispatched through a module registry, brief section 8) is v1 milestone scope, not spike scope.
The spike proves the *swap+crossfade+deferred-drop* mechanism works; it does not yet prove the
general per-module state carry-over will scale to an arbitrary graph — that's the compiler's job
in v1.

## 2026-09-21 — Spike S2 (control-rate tier): scope, method, and the hardware gap

Question (brief section 11): does block-held scalar classification meet the potato gate?
Pass criterion: 20-module, 4-voice patch < 50% of one Pi-4-class core.

**Hardware blocker, raised to the owner before building anything.** This container is a 4-core
x86_64 Xeon @ 2.1GHz cloud VM: no ARM, no `cpufreq` (no scaling driver exposed — checked
`/sys/devices/system/cpu/cpu0/cpufreq`, doesn't exist), no `cpupower`. The brief's own fallback
("`taskset` + `cpufreq`, document method") needs `cpufreq`, which isn't available here either.
Asked the owner how to handle it; chose "pin with `taskset`, report raw numbers, flag as
approximate" over deriving a synthetic Xeon:Cortex-A72 IPC conversion factor. **Result: this
spike does not produce a potato-gate pass/fail verdict.** It answers S2's actual engineering
question (does the optimization reduce CPU, and does it stay correct) and reports raw numbers;
turning that into a Pi-4 percentage needs real Pi-4 hardware, still open.

**Scope grew past S1's shape, confirmed with the owner first.** S1 reused a 2-node graph;
answering S2 for real needs signals that are actually classifiable as slow (an LFO, a
sustain-held envelope) sitting next to genuinely audio-rate ones. Built (`crates/engine/src/
potato.rs`) a stand-in for the brief's `potato` benchmark patch: 4 voices × (`osc.va`,
`filter.svf`, `env.adsr`, `vca`, `ringmod`) = 20 voice-rate modules, one global `lfo` (2 Hz, well
under the brief's named "~100 Hz" control-rate threshold) feeding both the filter's cutoff
modulation and the ring-mod depth, plus `mixer` and `out` = 3 global-rate modules. Still a
hand-rolled fixed topology, not the general flat-schedule compiler (that's v1 milestone scope) —
same simplification S1 made for state carry-over.

**Method:** two process paths share the same DSP building blocks (`Saw`, `Svf` from S1, new
`Lfo`/`Adsr` in `dsp.rs`). `process_naive` computes the LFO into a full 64-sample buffer every
block (64 `sin()` calls) and re-runs the ADSR's one-pole recurrence every sample even once it's
converged. `process_optimized` computes the LFO once per block (1 `sin()` call, shared by all 4
voices) and skips the ADSR recurrence entirely once `|level - target| < 1e-5`, holding the
converged scalar instead — exactly brief section 7's two named examples ("LFOs below ~100 Hz",
"envelopes in sustain").

**Correctness gate (checked before trusting any benchmark number):** with the patch's gate held
throughout (a sustained chord, matching the brief's own swap-gate scenario), naive and optimized
outputs converge to -41.4 dB relative error once the ADSR settles (`crates/engine/tests/
spike_s2_potato.rs`) — the optimization changes *how* the patch is computed, not what it sounds
like. This is the Live-tier approximation brief section 7 allows explicitly ("quality tiers ...
change fidelity, never character") one level down, at the compiler's signal-classification tier.

**Benchmark numbers — noisy, reported honestly rather than cherry-picked.** `taskset -c 0`
pins the process to one core but this is a shared cloud VM, not a dedicated machine — neighbor
contention shows up as 23-31% "outliers" in criterion's own report. Five runs:

| Run | naive (µs/block) | optimized (µs/block) |
|---|---|---|
| 1 | 4.01 | 3.13 |
| 2 | 3.80 | 3.30 |
| 3 | 3.51 | 3.48 |
| 4 | 4.08 | 3.46 |
| 5 | 3.93 | 3.48 |
| **mean** | **3.87** | **3.37** |

Optimized is consistently faster or at worst tied (run 3, ~1% apart — within this container's
noise floor); mean reduction ~13%, individual runs ranged 1-25%. At 48kHz/64-sample blocks
(1333µs/block budget), both paths are under 0.3% of one pinned Xeon core — nowhere close to
exercising this container's headroom, which is expected and uninformative: a modern server core
at 2.1GHz is a different machine class from a Cortex-A72 at 1.5GHz, not just a clock-speed
difference, and per the owner's answer this spike isn't extrapolating one number from the other.
**Open item, needs the owner or real Pi-4 hardware:** run `taskset -c 0 cargo bench -p
kabl-engine --bench s2_potato` (or the eventual real `potato` benchmark patch once the v1
compiler exists) on an actual Raspberry Pi 4 to get a number the gate can actually be checked
against.

## 2026-09-21 — Spike S3 (SIMD voice batching): missed its target, reporting honestly

Question (brief section 11): does f32x4 voice batching beat scalar by >=2.5x on osc+filter?

**Result: no. Measured ratio ~1.5-1.7x (range 1.3-1.8x across 11 runs), consistently below the
2.5x target.** Reporting this straight rather than picking a favorable run — brief section 17,
"measure, then claim."

**`wide` crate chosen** (brief section 14: "portable SIMD crate or std::arch behind a small
abstraction, document the choice") over `std::simd`: this workspace runs stable Rust (`rustc
1.94.1`, verified via `rustc --version`, no `-nightly` suffix) and `core::simd`/`std::simd`
(`#![feature(portable_simd)]`) is nightly-only. `wide` v1.7.1 (checked via `cargo info`, this
date), MSRV 1.89, picks SSE2/NEON/wasm128 per target behind a safe API — exactly what section 14
asks for. Over `pulp` (also considered, `cargo info` checked same date): `wide`'s `f32x4` lane
model maps directly onto "4 voices per lane" with less API surface to learn for this narrow use.

**Method** (`crates/engine/src/simd_voices.rs`): `SawX4`/`SvfX4` batch the same PolyBLEP-saw/TPT-
SVF math as `dsp.rs`'s scalar `Saw`/`Svf`, one `f32x4` lane per voice. Filter cutoff/resonance
are shared across all 4 voices (same as S1/S2's patches), so their coefficients — which need
`tan()` — stay plain scalars broadcast with `splat`; only oscillator phase and filter state
(genuinely per-voice) are SIMD lanes. PolyBLEP's branch (`t < dt` / `t > 1-dt` / neither) has no
scalar equivalent in SIMD — `poly_blep_x4` computes both regions unconditionally and selects
with a mask.

**Correctness gate (checked first, tighter bar than S2's):** unlike S2's control-rate tier —
which brief section 7 explicitly allows to trade fidelity — SIMD batching is a pure
implementation-strategy change; it should reproduce the scalar path, not approximate it.
`crates/engine/tests/spike_s3_simd_voices.rs` confirms **bit-exact** agreement (`max_diff =
0.0`) over 48,000 samples. This part fully succeeded: batching is safe to use.

**A confound found and fixed along the way, additive, zero risk to S1/S2:** the first pass
recomputed SVF coefficients (the `tan()` call) every sample in both the scalar and SIMD paths,
identically wastefully in both — this doesn't change the fair comparison (both sides paid the
same tax) but it's not how a real engine would do it, so it was cleaned up regardless: split
`dsp::Svf::process_lowpass` into `SvfCoeffs::compute` (once, when cutoff/resonance actually
change) + `process_with_coeffs` (every sample, reusing them) — `process_lowpass` itself is now a
thin wrapper calling both, bit-identical behavior, `cargo test --workspace` confirms S1/S2
unaffected. Re-measuring after this split changed nothing about the ratio (see below) — the
compiler had apparently already hoisted the invariant `tan()` call in the original benchmark, so
this was a real code-quality improvement, not the fix for the shortfall.

**Ruled out call-overhead as the explanation.** First measurements were per-sample
(`Engine::next`-style, one call per sample) — worried that criterion's own per-call overhead at
a ~5-10ns granularity was compressing the ratio toward 1x. Added `process_block` (64
samples/call, matching how the real engine actually calls into voice processing per brief
section 7's flat schedule) to both paths and re-measured: **same ratio.** Not a granularity
artifact.

**Investigated but inconclusive: PolyBLEP's branchless cost.** Leading hypothesis is that
`poly_blep_x4` computing both regions' divisions unconditionally trades away some of the 4-lane
win against scalar's branch predictor, which skips both regions almost for free (the correction
only applies within `dt` of a phase wrap — roughly 2 samples out of a ~400-sample period at
these frequencies, so the scalar branch is >99% predictable and "no correction" is nearly free
there). Tried to isolate this by benchmarking the SVF filter alone (no oscillator, fixed
constant input, both scalar and SIMD) to separate "pure branchless arithmetic SIMD win" from
"PolyBLEP's SIMD branch tax." That micro-benchmark measured **both** the scalar and SIMD
filter-only paths at ~15-20x slower than their share of the combined osc+filter number — which
isn't physically sensible (isolating a cheaper part of a pipeline shouldn't make it slower than
the whole pipeline) and reads as a benchmarking artifact, not a real signal. Didn't chase it
further: that's `perf stat`/`perf record` territory, not a criterion micro-benchmark, and
disproportionate time for a spike. **So the PolyBLEP-branch hypothesis is plausible and
unproven** — flagging honestly rather than reporting a root cause I don't actually have evidence
for.

**Numbers** (`taskset -c 0`, same noise caveat as S2 — shared cloud VM):

| Granularity | runs | scalar (ns, mean of medians) | SIMD (ns, mean of medians) | mean ratio | range |
|---|---|---|---|---|---|
| per-sample | 6 | 8.57 | 5.57 | 1.54x | 1.31x-1.78x |
| per-block (64 samples) | 5 | 579.4 | 349.0 | 1.66x | 1.53x-1.77x |

**What this means for v1:** brief section 11 only names a fallback for S2 failing ("tighten the
tier, cap default poly at 4"); it's silent on what to do if S3 falls short. My read: SIMD
batching is still a real, verified-correct, ~1.5-1.7x win — worth keeping in the real compiler's
voice-rate processing even though it misses the 2.5x bar, since "smaller win than hoped" isn't
the same as "not worth it." Flagging as a call for the owner rather than deciding silently: keep
SIMD voice batching in v1's design at this ratio, or is 2.5x load-bearing for the potato gate
budget in a way that changes the decision? Also open: S3's brief text asks for "x86 and aarch64
if available" — only x86_64 is available in this container (same hardware gap as S2); no aarch64
measurement exists yet.

## 2026-09-21 — Skipping S4 (wasmtime), starting real v1 work

Brief section 11 marks S4 ("is a WASM sine oscillator RT-safe in the callback?") explicitly
deferrable, and section 10 already sequences sandboxed WASM modules last ("later, gated") behind
composite pedals (v4) and Faust->Rust (v4) — S4 only matters once that milestone is actually
being built, which is v4, three milestones away. Flagged this call in STATUS.md after S3 landed;
proceeding on it now rather than blocking further progress on a check-in for a spike whose
result won't change any v1 decision. Reversible: nothing in v1's design depends on S4's answer,
and it can be run whenever v4 (pedals) actually starts.

Starting real v1 (Engine) milestone work now: the module registry + `Module`/`ModuleInfo`
(brief section 8) first, since the compiler, cables, and UI all need it to exist before they're
buildable — it's the one piece on the v1 checklist nothing else is downstream-independent of.

## 2026-09-21 — Module registry: `dsp` relocated from `engine` to `modules`

`Saw`/`Svf`/`Lfo`/`Adsr`/`SvfCoeffs`/`poly_blep` lived in `crates/engine/src/dsp.rs` because
S1-S3 needed *some* real DSP to spike against, and `engine` was the only crate with content at
the time. Per brief section 5, `modules` is where "built-in modules + metadata" belong — `engine`
is the compiler/scheduler/swap layer, not a DSP owner. Now that `modules` is about to hold the
real `Module` trait and built-in implementations, leaving the primitives in the wrong crate would
mean either duplicating them or having `modules` depend on `engine` (backwards — `engine` is
supposed to depend on `modules`, not the other way around).

Moved `dsp.rs` to `crates/modules/src/dsp.rs` unchanged (`git mv`, pure relocation, zero logic
changes), added `kabl-modules` as an `engine` dependency, updated `graph.rs`/`potato.rs`/
`simd_voices.rs` imports from `crate::dsp::` to `kabl_modules::dsp::`. `cargo test --workspace`
confirms bit-identical behavior — this is a move, not a rewrite.

## 2026-09-21 — `Module` trait + `ModuleInfo` + `ProcessIo`, and `osc.va` as first real module

Built brief section 8 close to verbatim in `crates/modules/src/{info,io,module}.rs`:

- `ModuleInfo` (`info.rs`): all fields from the brief's sketch — `kind`, `name`, `category`,
  `rate`, `explain`, `lesson`, `requires`, `ports`, `params`, `quality`. `Category`/`Rate`/
  `PortType`/`PortDirection`/`Taper` are the enums the brief's comments name inline.
- `ProcessIo`/`Signal` (`io.rs`): `Signal::at(i)` is exactly the helper brief section 8 asks for
  ("provide helpers so module authors handle both [scalar and buffer] without branching per
  sample") — same idea S2's spike hand-rolled per-signal in `potato.rs`, now a reusable type any
  module can use instead of every module reinventing it.
- `Module` trait (`module.rs`): `info`/`prepare`/`process`/`reset`/`save_state`/`load_state`
  match the brief's signatures. `QualityConfig`/`QualityTier` and `StateWriter`/`StateReader` are
  deliberately minimal — brief section 7's full per-lever quality table and section 7.5's
  `ModuleId`-keyed save/load both need a compiler that doesn't exist yet to actually drive them.
  Building those out now would be designing ahead of their only caller. `QualityTier` has the
  brief's three tiers (Live/Studio/Render); `StateWriter`/`StateReader` are minimal key/value
  float traits, enough for a module to say "here's my float state" — matches what S1's spike
  hand-rolled (`CompiledGraph::recompiled_with_depth` cloning phase/filter state directly)
  through a trait instead of bespoke per-graph-shape code.

**`osc.va`** (`crates/modules/src/builtins/osc_va.rs`) is the first real `Module` impl, wrapping
`dsp::Saw`. **Only the saw waveform, no hard sync** — brief section 8's table entry is
"saw/square/tri/sine, PolyBLEP, hard sync input"; this proves the trait/`ProcessIo` design works
end-to-end, it doesn't finish the table entry. Square/tri/sine and hard sync are real, tracked
gaps (see STATUS.md), not a silent partial implementation.

Design choice worth flagging: `osc.va` takes frequency via a `pitch` input port (semitones, 1V/
oct per brief section 8's `PortType::Pitch` semantics) combined with a `base_hz` param (the
frequency at 0 semitones), rather than a single `freq_hz` param. This is what lets `midi.in`'s
future `pitch` output (brief's built-in table: "per-voice gate, pitch, velocity") drive an
oscillator by cable, and what a `cable` (v2) would modulate for pitch-bend/vibrato — a `freq_hz`-
only param wouldn't support either. Reversible: nothing else depends on this shape yet.

Tests (`crates/modules/tests/osc_va.rs`, 5 passing): output matches calling `dsp::Saw` directly
byte-for-byte (the trait plumbing doesn't change the math), `Signal::Buffer` inputs are read
per-sample correctly (not just `Signal::Scalar`), `reset()` zeroes phase, and — the one that
actually matters for brief section 7.5 — saving a module's state and loading it into a *fresh*
instance continues identically to the original, proving the save/load-state mechanism generalizes
what S1 hand-rolled.

## 2026-09-21 — Remaining 8 built-in modules

All 9 of brief section 8's v1 built-ins now have a `Module` impl (`crates/modules/src/
builtins/`). Two design choices worth recording, plus what's still partial:

- **`filter.svf`** exposes all three simultaneous outputs (LP/BP/HP), not a mode switch — the
  TPT topology computes all three from the same recurrence, so there's no cost to giving all
  three. Cutoff/resonance are each a param (base value) + an optional CV input: `cutoff_cv` is
  1V/oct-style (exponential, matching `osc.va`'s pitch handling), `resonance_cv` is linear
  additive. Not brief-mandated (it just says "cutoff + resonance CV"), a design choice.
  **Applies spike S3's finding for real**, not just as a war story: if both CV inputs (and both
  params) are `Signal::Scalar` for the block, coefficients are computed once and cached via
  `process_with_coeffs_multi`; only a genuinely per-sample-varying CV falls back to recomputing
  `tan()` every sample via `process_multi`. Test (`per_sample_cv_path_matches_scalar_path_when_
  cv_is_actually_constant`) confirms the fast/slow paths agree — the optimization doesn't change
  behavior, matching how S2's control-rate tier was verified.
- **`env.adsr`** reads its attack/decay/sustain/release params once per block (`.at(0)`), not
  per sample — same reasoning as the filter's fast path: these are knob values, not audio-rate
  CV, in the overwhelming common case, and `FullAdsr::set_params` computes 3 `exp()` calls each
  time it's invoked. A new `dsp::FullAdsr` (4-stage, real attack/decay/sustain/release) was added
  rather than extending `dsp::Adsr` in place — the latter's exact attack-only-toward-sustain
  behavior is what S1's `CompiledGraph` and S2's `PotatoPatch` are tested against; changing it
  would risk their already-passed, already-reported numbers for no reason.
- **`lfo`** implements all 5 waveforms (sine/tri/saw/square/S&H) — cheap since none need
  anti-aliasing at LFO rates, so this one built-in table entry is actually complete except for
  "sync," which the brief itself defers (no clock exists until v3). Waveform selection is a
  stepped float param (0..=4, rounded) since `ParamInfo` has no enum variant — the standard
  modular-software convention for a discrete choice, documented in the module's own doc comment
  since it's not obvious from `ParamInfo`'s shape.
- **`vca`**'s "exponential response" is approximated as `gain * gain` — cheap, common, not a
  precise psychoacoustic curve. Flagged as an approximation in the module's doc comment.
- **`mixer`** sums 4 channels with per-channel level knobs (default unity) — the brief only says
  "4 inputs"; per-channel levels are the minimal, universally-expected reading of "mixer," not
  scope creep.
- **`out`** has no `Module` output ports (nothing in the graph consumes the final mix) — instead
  exposes `left()`/`right()` accessors for the eventual audio callback (`standalone`, not built)
  to read.
- **`midi.in`** has no `Module` input ports either — its `gate`/`pitch`/`velocity` state is set
  by `note_on`/`note_off`, called directly for now since there's no real MIDI plumbing
  (`standalone`'s `midir` integration) yet. Monophonic-per-instance; a voice allocator (not built)
  would eventually route real MIDI across instances for polyphony. This is a stand-in with the
  same relationship to the real thing that S1's hand-rolled graphs have to the real compiler.
- **Still partial, tracked, not hidden:** `osc.va` (saw only, no hard sync/square/tri/sine) and
  `lfo` (all waveforms, no sync) — see their own module doc comments.

`dsp.rs` gained `SvfOutputs`/`Svf::process_with_coeffs_multi`/`process_multi` (additive, `Svf`'s
existing lowpass-only API untouched), `FullAdsr`/`AdsrStage` (new type, `Adsr` untouched),
`FullLfo`/`LfoWaveform` (new type, `Lfo` untouched) — nothing S1/S2/S3 depend on changed.
`FullLfo`'s S&H uses an inline xorshift32 PRNG (~5 lines) rather than adding the `rand` crate as
a real dependency for one PRNG call.

6 new test files (`crates/modules/tests/{dsp_extensions,filter_svf,env_adsr,lfo,vca_ringmod,
mixer_out_midi_in}.rs`), 21 tests total for this batch. Two caught real bugs before they shipped
— see the "Add DSP primitives" commit message: the ADSR convergence test needed far more samples
than first guessed, and the LFO range test needed a higher rate for enough S&H draws to be
statistically meaningful. Both were test-parameter bugs, not DSP bugs, but worth recording as a
reminder that a new test failing isn't automatically the code's fault.

## 2026-09-21 — First patch built from real `Module` trait objects

The thing S1-S3, the DSP extensions, and all 9 built-in modules were building toward: a patch
assembled from actual `Module` trait objects wired through `ProcessIo`, not hand-rolled `dsp::`
calls. Topology (`crates/engine/src/patch_demo.rs`), 4 voices: `midi.in` -> `osc.va` (pitch-
driven) -> `filter.svf` (lowpass tap) -> `vca` (gain from `env.adsr`, gated by the same
`midi.in`) -> `mixer` (4 channels) -> `out`. Same chord shape S1/S2 used, but every node this
time is a real module, and the wiring (which buffer feeds which port) is hand-written Rust
standing in for what the compiler will eventually generate from ops — same relationship S1's
`CompiledGraph` has to the real compiler, made explicit in the file's own doc comment so nobody
mistakes it for the real thing.

**Result: it plays, first real run, no debugging needed.** `cargo test -p kabl-engine --test
patch_integration`: a held C-major chord (C4/E4/G4/C5) renders with real sustained energy (RMS
0.22), no NaN/Inf anywhere in a 2-second render (brief section 13's robustness-fuzz idea,
applied to the real module chain for the first time), and decays to nearly silent (RMS 0.008,
<5% of sustain) within 1s of release — the `FullAdsr`'s release stage actually working through
the real `vca` gain-staging, not just in `dsp_extensions.rs`'s isolated test. WAV sent to the
owner.

**A real bug this caught, worth recording:** the first version of `patch_demo.rs`'s `vca` wiring
set the gain *param* to `1.0` and fed the envelope in as `cv` — but `vca`'s effective gain is
`clamp(gain_param + cv, 0, 1)`, so `1.0 + envelope` clamps to `1.0` regardless of what the
envelope is doing, silently defeating the envelope entirely (constant full volume, gate or no
gate). Caught before running anything, by re-reading the gain formula while wiring the params —
fixed by setting `gain` to `0.0` so the envelope's `cv` is the *only* thing setting amplitude.
Exactly the kind of integration bug component-level tests (which all passed) can't catch — each
piece was individually correct, the combination wasn't. This is the concrete case for why this
spike existed at all: proving composition, not just units.

**Numbers** (`crates/engine/benches/patch_integration.rs`, `taskset -c 0`, 3 runs): 3.08-3.60µs/
block for the whole 22-module-instance patch (4 voices x 5 modules + mixer + out) — cheaper than
S2's 20-module hand-rolled `potato` patch (3.37-3.87µs), plausibly because this patch's `env.adsr`
and `filter.svf` both apply the coefficient-caching fast path from decisions.md's "Remaining 8
built-in modules" entry, while `potato.rs`'s naive/optimized comparison was deliberately testing
the *without*-caching case for half of it. Not a controlled comparison (different topologies,
different module counts per voice) — a data point, not a benchmark claim. Same hardware caveat
as S1-S3: no Pi-4, no percentage claim.

**Real open item this surfaces:** every module call here is statically dispatched — `Voice` holds
concrete typed fields (`MidiIn`, `OscVa`, ...), not `Box<dyn Module>`. The real compiler needs a
heterogeneous collection of module instances (a patch has an arbitrary mix of module kinds), which
means `dyn Module` trait objects and virtual dispatch — a real cost (vtable indirection, no
inlining across the call) this benchmark doesn't capture at all. Flagging for whoever builds the
compiler: measure `dyn Module` dispatch overhead before assuming this patch's ns/block number
predicts anything about the real compiler's.

## 2026-09-21 — `core`: op log inverse simplifications

`Entry.inverse` is a single `Op`, per the brief's exact struct (section 6) — no new `Op` variant
was added for this (scope discipline, section 2).

- `RemoveModule`'s inverse is `AddModule { id, kind, pos }` using the module's state at removal
  time. This restores the module and its position but **not** its accumulated `SetParam`
  history — a single `Op` can't carry an arbitrary param map back. Acceptable for v1: removing a
  module mid-session and undoing it will restore it with default params, not the params it had.
  Flagging as an open item — if this turns out to matter in practice (owner removes/undos
  modules with tweaked params often), the fix is a dedicated snapshot-carrying inverse, which
  needs either a new (internal-only, not user-authored) `Op` variant or a side-table keyed by
  seq. Parked, not decided.
- `Annotate` and `Snapshot` are no-ops against `PatchState` (the graph: modules/cables/params).
  They exist in the log for display/history purposes (construction replay can show "user typed
  a note here") but don't affect the replayable graph state, so their inverse is themselves and
  they're excluded from the `PatchState` equality the property tests check. This keeps the
  property test (`replay(log) == state`) meaningful without inventing removal semantics for
  free-text annotations that the brief doesn't specify.
- `SetParam`'s inverse for a param that never had a prior value (first `SetParam` on a fresh
  target) falls back to `0.0` — `Op::SetParam` has no variant for "unset", so there's no way to
  express "restore to nonexistent." Undoing a param's very first `SetParam` therefore leaves it
  present at `0.0` rather than removed from the map. Matches how most synth params treat 0 as a
  sane center/off default; flagging in case a param exists where 0.0 isn't a safe default (e.g.
  a param whose range doesn't include 0) — would need per-param default metadata from
  `ModuleInfo` (brief section 8) to fix properly, which doesn't exist yet in `core` since `core`
  has no module registry (by design, section 5: "no audio deps").
- File format (`crates/core/src/format.rs`): `checkpoint.json` is written on save but **not**
  consulted on load yet — load always full-replays `log.jsonl` from the start. Checkpoint-based
  partial replay (brief section 6, "replay starts from nearest checkpoint") is deferred until a
  real patch's log is long enough for full replay to be measurably slow. Correct-but-unoptimized
  now; measure before optimizing (brief section 17).

## 2026-09-21 — Spike: `dyn Module` dispatch cost, measured before the compiler

STATUS.md's handover left this open: does `dyn Module` dispatch need its own spike before the
real compiler is built around it, or is measuring-as-you-go for the compiler enough? Chose the
spike — cheap to answer, and the compiler's central data structure (a heterogeneous collection of
module instances, arbitrary kind mix per patch) has no static-dispatch alternative, so this isn't
a design choice to revisit, just a cost to know up front.

**Method** (`crates/engine/src/dyn_dispatch_spike.rs`): `DynPatch`/`DynVoice` are a byte-for-byte
copy of `patch_demo.rs`'s `Patch`/`Voice` topology and wiring (same 5-module voice chain, same
params, same `ProcessIo` calls) — the *only* change is `Voice`'s concrete typed fields (`MidiIn`,
`OscVa`, ...) become `[Box<dyn Module>; 5]`. Correctness gate first, same reasoning as S3 (a
dispatch-mechanism change should reproduce the original exactly, not approximate it):
`tests/dyn_dispatch_spike.rs` runs both patches for 200 blocks and asserts bit-exact equality —
passed first try, as expected (identical arithmetic, only the call mechanism differs).

**Numbers** (`benches/dyn_dispatch_spike.rs`, `taskset -c 0`, 3 runs each; also cross-checked
against a fresh `patch_integration` re-run for consistency):

| Run | static (µs/block) | dyn (µs/block) |
|---|---|---|
| 1 | 5.221 | 6.056 |
| 2 | 5.194 | 6.113 |
| 3 | 5.147 | 6.070 |

Ratio: dyn dispatch costs **~17-19% more** than static dispatch for this 22-module-instance patch
(mean ~1.176x). Tight across all 3 runs (range 1.16x-1.19x) — much less noisy than S2/S3's numbers,
plausibly because this measures a fixed, purely-CPU-bound code-shape difference rather than a
scheduler-classification win that depends on signal content.

**Cross-check note:** this run's static-dispatch number (~5.15-5.22µs) is noticeably higher than
the `patch_integration` entry logged earlier this session (3.1-3.6µs) for the *identical*
`Patch::process_block`. Re-ran `patch_integration`'s own bench just now to check: it now reports
~5.15-5.18µs too — i.e. the container's baseline shifted between sessions (shared cloud VM, same
noise caveat as S2/S3), not a regression in `patch_demo.rs`. The internal comparison (static vs.
dyn, same run, same container state) is what's trustworthy here, not either absolute number in
isolation.

**What this means for the compiler:** `Box<dyn Module>` is the only viable representation for a
patch with an arbitrary mix of module kinds — this was never going to change the plan. The number
says the real compiler's ns/block will run ~15-20% higher than `patch_demo.rs`'s static-dispatch
figure predicted, not a different order of magnitude. Not a blocker, not a reason to look for an
alternative (an enum-of-module-kinds dispatch table was considered and rejected: it would need a
match arm added by hand for every new module kind including pedals/composites in v4, defeating
brief section 4.1's "one module interface for built-in, composite, and code modules" — trading a
~17% ns/block cost for permanently coupling the compiler to a closed module-kind list is the wrong
trade). Proceeding with `Box<dyn Module>` in the compiler design.

## 2026-09-21 — Melody through `patch_demo.rs`, not just a held chord

Owner asked to hear the real-module patch play a melody rather than a static chord, before
continuing to the compiler. `crates/engine/tests/melody.rs`: same `Patch` as
`patch_integration.rs`, but `Patch::note_on`/`note_off` (new, additive — `note_on_chord`/
`note_off_chord` untouched) address a single voice instead of all four, called in sequence.
"Twinkle Twinkle Little Star"'s opening phrase (C C G G A A G, semitones `[0,0,7,7,9,9,7]` from
`BASE_HZ`), ~280ms hold + ~150ms gap per note on voice 0, voices 1-3 silent.

No real MIDI input exists (`standalone` is still a stub) — this is the same `note_on`/`note_off`
stand-in `midi_in.rs` already documents, just sequenced instead of held once. Confirms nothing
about `midi.in`'s design assumed "one chord, held once": per-voice control, re-triggering, and a
gap-then-new-note sequence all worked without changes to any of the 9 modules.

Test asserts each note's hold window has real energy and each gap dips measurably below it —
evidence of distinct notes, not one smeared tone (gaps don't fully silence: 150ms against a
300ms release time constant is expected legato, not a bug). WAV sent to the owner.

## 2026-09-21 — Module registry (`crates/modules/src/registry.rs`)

Needed before the compiler could turn a `ModuleState.kind: String` into a `Box<dyn Module>` —
nothing previously mapped kind strings to constructors; every test imported each type directly.
`KNOWN_KINDS: &[&str]`, `create(kind) -> Option<Box<dyn Module>>` (a `match` over the 9 kinds,
`None` for unknown — a normal, expected outcome for a not-yet-patched or future kind, not a bug
to panic on), `all_infos() -> &'static [&'static ModuleInfo]`, `info_for(kind)`. Plain `match`
over dynamic registration/`inventory`-style linkme tricks: 9 fixed kinds, no plugin loading in
v1, and v4's composite/code modules will need a different registration path anyway (they're
authored patches, not Rust types) — no reason to pay dynamic-dispatch-at-startup complexity now
for a problem v4 will have to solve differently regardless.

`all_infos()` initially tried to build `[&ModuleInfo; 9]` fresh inside the function body — failed
(E0515: can't return a reference to a temporary). Fixed by hoisting to a `static ALL_INFOS`.

## 2026-09-21 — `Module: Send + Any`, `as_any`/`as_any_mut`

The compiler needs to call module-specific methods (`MidiIn::note_on`, later `Out::left/right`)
through a type-erased `Box<dyn Module>` — the only way back from `&dyn Module` to a concrete type
is `std::any::Any` downcasting. Added `Module: Send + std::any::Any` and two required methods,
`as_any`/`as_any_mut`.

Tried a default body (`fn as_any(&self) -> &dyn Any { self }`) first — doesn't compile without
`where Self: Sized`, and `Sized` makes the method uncallable through `dyn Module` (defeats the
purpose; confirmed via the actual E0277, not assumed). So both methods are required, not
defaulted, and got the same 2-line body copy-pasted into all 9 `builtins/*.rs` impls. Mechanical
and repetitive, but there's no trait-level way around it in current Rust.

## 2026-09-21 — Flat-schedule compiler v1 (`crates/engine/src/compile.rs`)

The actual compiler: `compile(&PatchState, sample_rate, voice_count) -> Result<CompiledPatch,
CompileError>`, turning ops-authored patches into a running graph the way `patch_demo.rs` was
hand-wired. Proven end-to-end in `crates/engine/tests/compile.rs`: the same 5-stage voice chain
`patch_demo.rs` hard-coded (`midi.in -> osc.va -> filter.svf -> env.adsr/vca -> out`), built from
`PatchState` ops instead, compiled, driven via `as_any_mut` downcast MIDI triggering — output
matches `patch_demo.rs`'s numbers exactly (`sustain_rms=0.2243, tail_rms=0.007959` both ways).
WAV sent to owner (`compiler_chord.wav`).

Mechanism: resolve each module's `ModuleInfo` via the new registry (unknown kind ->
`CompileError::UnknownKind`); build cable adjacency from `PatchState.cables`; Kahn's-algorithm
topo sort over modules (leftover un-orderable nodes -> `CompileError::Cycle`, see below);
validate every cable's destination port resolves to a real input (`CompileError::UnknownPort`);
walk topo order, instancing each module once per voice if `Rate::Voice` or once total if
`Rate::Global`, wiring each input to its source's buffer (unconnected -> silence) or, for
voice-output-into-global-input, a `SumVoices` step. `out`'s inputs are special-cased into
`out_left`/`out_right` buffer indices directly (avoids needing to downcast `Out` just to read
two buffer handles the compiler already has).

Four design decisions made here, not specified by the brief, each documented at the top of
`compile.rs` itself as well as here:

1. **Voice-to-global signal combination is averaging, not summing.** Brief section 7 doesn't say
   which. Summing would make an N-voice patch N times louder than a 1-voice patch through any
   global-rate module downstream (e.g. a shared filter or output stage) — clearly wrong for a
   "just add more voices" workflow. Averaging keeps loudness stable as voice count changes.
   Tested two ways: `averaging_n_identical_voices_reproduces_a_single_voice_exactly` (4 identical
   voices average back to bit-exact the single-voice signal — exact under IEEE754 because 4 is a
   power of 2, no rounding) and `voice_count_does_not_change_loudness_for_identical_voices`
   (4-voice vs. 8-voice, same patch, asserted within `1e-4` rather than bit-exact — sequential
   summation of 8 equal values passes through non-power-of-2 partial sums (3v, 5v, 6v, 7v) that
   round slightly differently than summing to 4v; both are correct to float precision, only
   bit-exactness across different N would be the wrong thing to assert).

2. **A cycle is a compile error, not brief section 7.1's implicit 1-block delay.** Kahn's
   algorithm already detects cycles for free (nodes left over once the queue empties) — turning
   that into a hard `CompileError::Cycle(Vec<ModuleId>)` was the zero-extra-work option. Breaking
   cycles with an implicit delay is real work (need to choose *which* edge in the cycle gets
   delayed, thread an extra block of latency through state) that doesn't block anything in v1's
   accept test (brief section 12's test patch has no feedback loop). Deferred, not forgotten —
   flagged in STATUS.md's open items.

3. **No buffer-pool reuse yet.** Every output port on every module/voice instance gets its own
   fresh `[f32; BLOCK]` in `CompiledPatch.buffers`. Correct but wasteful (a real patch's buffer
   count grows with module-count × voice-count, all live for the process's lifetime, no reuse
   even for buffers whose consumers have already finished reading them within the same block).
   Kept simple to get a correct compiler first; buffer-pool reuse is a pure optimization on top
   of the same schedule shape, not a design change, so it's safe to defer.

4. **Params are compile-time constants**, resolved once from `ModuleState.params` (falling back
   to `ParamInfo.default`) when a `Step::Process` is built, not re-read from `PatchState` every
   block. Matches how `patch_demo.rs` and the 9 built-ins already treat most params (block-rate,
   not sample-rate, values — see `env_adsr.rs`'s doc comment for the same reasoning applied at
   the module level). A live-patching UI changing a knob mid-play will need a real
   recompile-or-patch path either way (see `recompile()` below); this isn't a regression from
   anything that worked before.

**Not yet RT-safe**: `process_block()` allocates scratch `Vec`s per call (building `Signal`
arrays for `ProcessIo::new`) — fine for the correctness tests here, but this cannot run on the
actual audio thread yet without that allocation removed. Flagged explicitly in `compile.rs`'s
module doc and in STATUS.md's open items; not silently swept under "it works."

**State carry-over**: `recompile(old: &mut CompiledPatch, patch, sample_rate, voice_count) ->
Result<CompiledPatch, ...>` compiles a fresh `CompiledPatch` against a (possibly changed) patch,
then for every `(ModuleId, voice)` origin present in both old and new, round-trips
`save_state`/`load_state` through a new reusable `HashMapState` (factors out the
`HashMap<String,f32>` `StateWriter`/`StateReader` pattern every module's own test file had been
hand-rolling locally). Tested (`recompile_carries_over_oscillator_phase_and_filter_state`):
render 50 blocks, recompile against the same patch, confirm the next block from the recompiled
graph matches what the original would have produced — phase/envelope state isn't reset. This is
the piece `swap.rs`'s crossfade mechanism (proven in spike S1) will need to call around; the two
aren't wired together yet (`recompile()` returns a plain new `CompiledPatch`, not yet routed
through `swap.rs`'s `Engine`).

## 2026-09-21 — `process_block` made allocation-free

First follow-up chosen off the compiler's own open-items list (RT-safety, swap.rs wiring, buffer
pool reuse, cycle handling — picked RT-safety first since it's the one thing standing between "the
compiler is correct" and "the compiler could run on a real audio thread"). Owner said "continue"
without picking a specific item; RT-safety was next in the priority order STATUS.md's last
handover already laid out, so proceeded on that basis rather than asking.

Replaced `process_block`'s four per-call `Vec` allocations (copied input buffers, `Signal` arrays
for inputs/params, the output-slice array) with fixed-size stack arrays: `[[f32; BLOCK];
MAX_INPUTS]` for input copies, `[Signal; MAX_INPUTS]` / `[Signal; MAX_PARAMS]` for the signal
views, and per-arity stack-literal output slices (`[&mut [f32]; N]`, N known at each match arm —
this was already implicit in the existing 0/1/2/3-output match, just routed through an
unnecessary intermediate `Vec` before).

`MAX_INPUTS = 4`, `MAX_OUTPUTS = 3`, `MAX_PARAMS = 4` — measured, not guessed: grepped every
built-in's `PORTS`/`PARAMS` table (`mixer`: 4 inputs; `filter.svf`: 3 outputs; `env.adsr`: 4
params; nothing else comes close). A module exceeding these bounds would either need truncated
scratch (silently wrong) or a runtime panic on the audio thread — neither acceptable — so
`compile()` (control thread, safe to fail loudly) now checks every module's port/param counts
against these constants and returns a new `CompileError::TooManyPorts` instead. The old
`process_block` match already had a `_ => panic!(...)` for >3 outputs as a latent audio-thread
risk; it's now `unreachable!()`, true by construction because `compile()` already rejected that
patch.

Proof, not assertion: `crates/engine/tests/compile_rt_safety.rs`, same pattern spike S1's
`tests/spike_s1_swap.rs` established (`assert_no_alloc::{assert_no_alloc, AllocDisabler}` as
`#[global_allocator]`, panics on any alloc/dealloc while active). Compiles the real 5-stage
`chord_patch` at voice_count=4 (exercises voice-rate instancing, `SumVoices` averaging, and
`filter.svf`'s 3-output arm — not a trivial single-module patch), triggers all 4 voices, then
runs 200 blocks of `process_block()` inside the guard. Passes; output still finite and non-silent
afterward (a no-alloc pass that also produced silence would be a hollow proof).

Not done by this pass, still open: wiring `CompiledPatch`/`recompile()` into `swap.rs`'s `Engine`
so a live repatch can actually reach the audio thread, and buffer-pool reuse (still one fresh
buffer per output port — a memory footprint problem, not an RT-safety one, so lower priority than
this was).

## 2026-09-21 — `PatchEngine`: wiring the compiler into S1's swap mechanism

Next item off the compiler's open-items list after RT-safety. New type,
`crates/engine/src/patch_engine.rs::PatchEngine`, rather than generalizing `swap::Engine` in
place — the two wrap genuinely different shapes (S1's `CompiledGraph` is mono, takes
`sample_rate` per `process_block` call, rebuilds via a single `cable_depth: f32` knob;
`CompiledPatch` is stereo, owns its `sample_rate`, rebuilds via `recompile()` against a whole
`PatchState`). Forcing both through one trait/generic for exactly two call sites would be
abstracting over the difference, not removing duplication — the "don't design for hypothetical
future requirements" case. The actual shared thing, the equal-power crossfade formula itself
(`swap::equal_power`, now `pub(crate)`), *is* reused verbatim rather than re-derived, since that
part genuinely is the same math, not just similar-looking code.

`PatchEngine::build_swap` (control thread) calls `compile::recompile()` against the current
`active` graph and wraps the result in `Owned` for handoff; `receive_swap`/`process_block`
(audio thread) mirror `swap::Engine`'s shape exactly — same `Owned<T>` single-slot-channel
pattern, same elapsed-sample crossfade math, generalized to stereo.

**Caught a real state-carry-over bug while proving this, not a hypothetical one.**
`crates/engine/tests/patch_engine_swap.rs` swaps the same patch onto itself 20 times (chosen
specifically because it gives an exact null test: since nothing about the patch changes and
`recompile()` was already proven to carry state exactly in `compile.rs`'s own single-recompile
test, a `hard` reference that never swaps at all should match `PatchEngine`'s output bit-exactly
outside every crossfade window — a repeated-swap stress test that a single recompile can't
exercise). First run failed: residual grew with each swap, engine consistently *louder* than the
never-swapped reference, worsening over the 20 swaps. Root cause: `dsp::FullAdsr`'s
`gate_was_high: bool` (the field `next()` uses to edge-trigger entering `Attack`/`Release`) was
never part of `env.adsr`'s `save_state`/`load_state` — only `level`/`stage` were. A freshly
`registry::create()`d `EnvAdsr` always starts with `gate_was_high: false` (via `FullAdsr::new`),
so on every recompile, a continuously-held gate looked like a brand-new note-on: the envelope
re-entered `Attack` from whatever `level` it had already reached, instead of continuing
`Sustain`. One recompile's worth of this is a small, easy-to-miss bump; 20 in a row compounded
into an obviously-wrong, steadily-diverging signal — exactly the kind of bug that only shows up
under repeated-recompile stress, not a single before/after check.

Fixed: made `FullAdsr::gate_was_high` `pub` (matching `stage`/`level`'s existing visibility) and
added it to `env_adsr.rs`'s `save_state`/`load_state` as a third `f32` (`0.0`/`1.0`). Test now
passes with `max_steady_residual == 0.0` (bit-exact, not just close) across all 20 swaps. Also
proves `PatchEngine::process_block` itself adds no allocation on top of `CompiledPatch::
process_block`'s existing allocation-freedom (same `assert_no_alloc` pattern as
`compile_rt_safety.rs` and spike S1).

Not done by this pass: overlapping swaps (a second `build_swap` while one is still crossfading)
aren't accounted for in either `Engine` — `PatchEngine` inherits the same documented gap
`swap::Engine` already had, not a new one. No hookup yet from a real control surface (no
UI/standalone binary exists to actually call `build_swap` from user input) — `PatchEngine` is
proven correct and ready, not yet reachable by a person.

## 2026-09-21 — Autonomous overnight work begins

Owner: "Continue working in perpetuity, make/test spikes you can do yourself when possible, I'll
check up on the work in the morning, you're fully autonomous here now, make sure to conserve
tokens and when you run out restart yourself when you get them again." No further user input
expected for hours. Working the compiler's/modules' open-items list in priority order for
self-contained, self-verifiable items only — nothing needing hardware (Pi-4, aarch64), a UI, or a
human ear to judge (those stay flagged, not attempted blind). Self-rescheduling via
`send_later` (short delay, message: continue the backlog) after each chunk, so the session keeps
picking up work across the night without needing a person to re-prompt it; each chunk still gets
the full existing rigor (plan, implement, test, clippy/fmt, decisions.md, STATUS.md, commit,
push) — autonomy is not a license to skip verification, if anything it raises the bar since
nobody's watching in real time to catch a mistake.

## 2026-09-21 — `osc.va`: square/triangle/sine waveforms + hard sync

First autonomous-session item, picked because it's the clearest remaining gap in brief section
8's v1 built-in table (`osc.va` was saw-only since the very first module pass) and is fully
self-testable — no external ground truth needed beyond DSP first-principles and internal
consistency.

Added `dsp::FullOsc` (parallel to `FullAdsr`/`FullLfo`): `OscWaveform::{Sine, Triangle, Saw,
Square}`, `next(freq, sample_rate, waveform)`, `hard_sync()`. Saw and square are PolyBLEP-
corrected (square applies the same `poly_blep` correction `Saw` already used, at both of its two
discontinuities — phase 0's rising edge, phase 0.5's falling edge — the standard two-correction
extension). **Triangle is naive, not band-limited** — a properly anti-aliased triangle needs
"polyBLAMP" (an integrated correction at its two corner discontinuities, not the single-edge
correction PolyBLEP handles), a distinct algorithm not implemented here. Chose to ship a correct-
shape, honestly-labeled-as-aliased triangle now over blocking on polyBLAMP, which needs its own
derivation/verification pass; `ModuleInfo.quality.anti_aliasing` stays `true` since it's a
per-module not per-waveform flag, with the nuance documented in `FullOsc`'s doc comment instead
(the coarsest-level-available limitation `lfo.rs`'s waveform-as-stepped-param comment already
flagged for the same `ParamInfo`-shape reason).

`osc_va.rs`: added a `waveform` stepped-float param (`0..=3`, same convention as `lfo.rs`,
same relative ordering `Sine/Triangle/Saw/Square` for cross-module consistency) and a `sync`
audio-rate input port, edge-detected per sample against the same `>0.5` "gate" threshold
`env.adsr`/`midi.in` use. Default waveform is `2.0` (Saw) specifically to preserve this module's
pre-existing sound, not because saw is otherwise privileged — every existing hand-wired caller
(`patch_demo.rs`, `dyn_dispatch_spike.rs`) was updated to pass `waveform=2.0` and an unconnected
`sync` input, keeping their numbers bit-exact (confirmed: their existing correctness tests still
pass unchanged).

**Applied the `gate_was_high` lesson proactively**: added `sync_was_high` to `osc_va.rs`'s
`save_state`/`load_state` from the start, rather than waiting to hit the identical bug class
`env.adsr`'s state carry-over just had (a continuously-held level looking like a fresh edge to a
freshly-constructed instance). A test (`save_and_load_state_round_trips_sync_edge_flag`) exercises
this directly: sync held high across a save/load boundary must not falsely re-trigger a hard sync.

12 tests total in `crates/modules/tests/osc_va.rs`: the four pre-existing correctness tests
(saw-vs-`dsp::Saw`, pitch shift, buffer input, reset, state round-trip) plus 8 new ones —
square/triangle/sine each checked against `FullOsc` called directly (exact, not approximate,
since the module wraps `FullOsc` with no extra transformation), a square-wave sanity check
(bounded amplitude allowing PolyBLEP's small correction overshoot, correct zero-crossing count
for a known frequency), a triangle sanity check (bounded exactly to [-1,1], no sample-to-sample
step exceeding its known maximum slope), hard sync (a sync buffer with a single rising-edge
sample snaps phase to 0 at that exact sample, verified against a fresh `FullOsc`), and the
sync-state-carry-over test above. All passing; workspace build/test/clippy/fmt clean.

Skipped for this pass, not silently: an audible WAV render (the owner won't hear it until
morning regardless, and the waveform-vs-reference tests already prove correctness more precisely
than an ear could at 1x speed) — can render one on request rather than spending effort on it now
given the "conserve tokens" instruction.

## 2026-09-21 — Voice allocator (`crates/engine/src/voice_allocator.rs`)

Second autonomous-session item. Brief section 7's "voice allocator" was the one remaining v1
milestone-checklist row nothing at all existed for — every test/demo that played more than one
note (`patch_demo.rs`'s chord, `compile.rs`'s `chord_patch` tests) hand-picked which voice index
each note went to, which only works because those are fixed test chords, not real playing.

`VoiceAllocator` is deliberately decoupled from `CompiledPatch`/`midi.in`/pitch representation:
`note_on(note_id: u32) -> usize` / `note_off(note_id: u32) -> Option<usize>`, where `note_id` is
whatever the caller wants it to mean (a MIDI note number, in practice). Kept pitch-agnostic and
graph-agnostic on purpose — it doesn't need to know semitones vs. MIDI note numbers vs. anything
else, and testing the allocation policy shouldn't require compiling a patch. A caller (a MIDI
router, not built yet) takes the returned voice index and calls the corresponding `MidiIn::
note_on` itself — same "manual glue" shape `patch_demo.rs` already established for driving
`midi.in`, just automated instead of hand-picked.

Policy: lowest-index free voice first; steal the *oldest* still-held voice when all are busy
(standard, simple voice-stealing — not velocity/envelope-stage-aware, which would need to inspect
each voice's envelope state for a "steal the quietest" refinement; flagged as a real, deferred
improvement, not attempted blind). A repeated `note_on` for an already-held note reuses its
existing voice and refreshes its age, rather than leaking a second voice for one logical note —
handles a real MIDI-source edge case (retriggered/stuck-key note-on) that a naive "always find a
free voice" implementation would get wrong.

9 tests in `crates/engine/tests/voice_allocator.rs`: 7 pure-logic (fill order, steal-oldest,
stealing continues in oldest-first order across repeated steals, a stolen note's own `note_off`
resolves to `None` and doesn't disturb the voice that stole it, unknown-note `note_off` is a
no-op, repeated `note_on` reuses rather than steals, and refreshes age so it isn't immediately
re-stolen) plus one integration test compiling a real minimal patch and confirming the allocator's
returned voice indices land pitch changes on the exact right `midi.in` instance, including a
free-before-steal check after an explicit release. All passing; workspace build/test/clippy/fmt
clean.

## 2026-09-21 — Standalone binary (`crates/standalone`): cpal + midir, "something to hear"

**Superseded 2026-11-20 (E3b, roadmap phase 7):** the `kabl` binary no longer plays. It
duplicated `kabl-ui`'s cpal/midir path; the app is now the one live audio path. `kabl` is a CLI:
`cat`/`pack`/`unpack`, `--save-default <file>`, and the self-test WAV render below for
`default_patch()` or `--patch <file>`. `--midi` is ignored with a warning. The crate stays as
the library `kabl-ui` and the tests use (`default_patch`, `RingBuffer`, `applog`, `input`,
`code_load`, stream-error helpers, the MIDI-to-voice helpers). The old player's own MIDI
connect (`connect_midi`) and the crate's `midir` dependency went with it.

Owner: "Do the UI yourself, do everything, we can easily fix it later" — explicit authorization
to build brief section 12's `standalone`/`ui` crates autonomously, superseding this session's
earlier self-imposed caution about needing a person for anything UI/hardware-shaped. Built the
standalone binary first (not the UI) since it's the actual "a person can hear it" milestone —
a patchbay UI without real audio/MIDI I/O underneath it still can't produce sound.

**Environment reality, checked not assumed**: this container has no `/dev/snd`, no ALSA cards,
and no display server. `cpal`'s Linux backend needed `libasound2-dev` even to *build* (not just
run) — installed via `apt-get` (a safe, reversible dev-header install, not a destructive system
change). The binary itself was run here and correctly detects "no usable audio device," proving
the fallback path (see below) rather than the real `cpal` playback path, which cannot be verified
in this environment. Real audio/MIDI I/O needs to be checked on the owner's own machine — flagged
in STATUS.md, not glossed over.

`kabl-standalone` splits into a testable `lib.rs` (default patch, MIDI-byte resolution, a non-
allocating ring buffer, RT-safe event application — all provable without hardware) and a thin
`main.rs` (the actual `cpal`/`midir` wiring, which by construction can't be unit-tested here).
Design:

- **`default_patch()`**: one voice-rate chain (`midi.in -> osc.va -> filter.svf -> env.adsr/vca
  -> out`), the same 5-stage shape already proven throughout this session. The compiler instances
  it once per voice (`Rate::Voice`) automatically — no per-voice wiring needed, it's already a
  full `DEFAULT_VOICE_COUNT`-voice (8) polysynth once paired with `VoiceAllocator`.
- **MIDI resolution split across two threads by design, not incidentally**: `resolve_midi_message`
  (MIDI thread) turns raw bytes into a `VoiceEvent` using `VoiceAllocator` — deliberately *not*
  called from the audio thread, since `VoiceAllocator`'s `HashMap` can allocate on insert/resize
  and would violate brief section 3's RT rule. Only the resolved, `Copy`-able `VoiceEvent` crosses
  an `rtrb` single-producer/single-consumer channel to the audio thread, where `apply_voice_event`
  (proven allocation-free via `assert_no_alloc`) applies it — the same "resolve off the audio
  thread, apply cheaply on it" split `PatchEngine::build_swap`/`receive_swap` already established
  for graph swaps, now applied to MIDI events too.
- **`RingBuffer`**: bridges `PatchEngine::process_block`'s fixed `BLOCK`=64-sample output against
  `cpal`'s callback, which can request any number of frames per call (host/device/buffer-size
  dependent, not a multiple of 64 in general). Fixed capacity (`BLOCK * 256` =~ 340ms headroom),
  allocated once at stream setup (control thread), never grown after — `push`/`pop` are proven
  allocation-free the same way. Overflowing it is an `assert!` panic, not a silent drop: it would
  mean a host buffer size far outside anything reasonable, a real bug to see loudly, not paper
  over.
- **Fallback self-test render**: no output device (this container) or no usable `f32` config ->
  instead of exiting with nothing to show, renders a short chord straight through `compile()`
  (bypassing `PatchEngine`/`cpal` entirely) to `target/spike-renders/standalone_selftest.wav`.
  Proves the synthesis path end-to-end even where real playback can't be verified. Sent to owner.

13 tests in `crates/standalone/tests/lib_logic.rs`: `RingBuffer` round-trip/wraparound/overflow-
panics/no-alloc, `resolve_midi_message` (correct voice+pitch+velocity, note-on-velocity-0-as-
note-off MIDI convention, explicit note-off, unheld-note note-off resolves to `None`, non-note
messages resolve to `None`), `apply_voice_event` (reaches the exact right compiled voice, other
voices untouched, no allocation), and `default_patch()` actually compiles and produces audible,
finite output when driven through a full note-on/render/verify cycle. All passing; workspace
build/test/clippy/fmt clean (clippy now also covers `cpal`/`midir`/`alsa`'s dependency tree,
clean).

Not done by this pass: a `--midi <port>`/`--list-midi` CLI for picking among multiple MIDI ports
(connects to the first available one only); no persistence (always plays `default_patch()`, no
loading a saved `.kabl` file yet — `core`'s file format already exists, just not wired here);
a mono output device gets the left channel only (not an L+R downmix) since channel 0 is always
written from `left_ring` and channels 1+ from `right_ring` — a real but minor gap for the
uncommon mono-output case, most devices are stereo. None of these block "can a person plug in a
MIDI keyboard and hear the synth," which was the actual goal.

## 2026-09-22 — `kabl-ui`: the patchbay

Owner: "Do the UI yourself, do everything, we can easily fix it later" — building brief section
12's `ui` crate. Split the same way `standalone` was: `editor.rs`'s `PatchEditor` (patch-editing
logic over `kabl_core::PatchLog` — every mutation is a real `Op`, so undo/redo comes from the
existing log machinery, not a UI-layer reimplementation) is fully hardware-independent and
tested headlessly; `lib.rs`'s `show()` is the actual `egui` widget tree; `main.rs` wires live
audio (same `cpal`/`midir`/`PatchEngine` shape as `standalone`) plus `eframe` windowing.

**egui/eframe version note**: latest (0.36.2) needs rustc 1.95; this toolchain has 1.94.1, so
pinned to 0.35.0 — checked by trying to build, not guessed. 0.35's `Panel` API is a bigger
change than a version bump suggests: `TopBottomPanel`/`SidePanel` were unified into one
`egui::Panel::{top,bottom,left,right}(id)`, and `eframe::App::update(&mut self, ctx: &Context,
...)` became `App::ui(&mut self, ui: &mut Ui, ...)` — panels now nest inside a `&mut Ui` the
integration hands you, not a `&Context` you thread through yourself. Found by reading the
installed crate source directly (`~/.cargo/registry/.../egui-0.35.0/src/containers/panel.rs`)
after the pattern from memory didn't compile, rather than guessing at API shapes.

**Also switched off the default `wgpu` renderer to `glow`** (`eframe = { default-features =
false, features = ["glow", ...] }`). Checked, not assumed: this container has no `/dev/snd`
*and* no display server, so before writing 500 lines of UI code the plan was verified against
reality first — installed `libxkbcommon-x11-0` (a missing shared library `winit` needed just to
open an X11 event loop), started a virtual X server (`Xvfb`) with `LIBGL_ALWAYS_SOFTWARE=1`
(Mesa's `llvmpipe` software rasterizer, already present), and tried running the built binary.
`wgpu`'s default backend selection failed outright (`CreateSurfaceError`) under Xvfb's software
GL; `glow` (classic OpenGL via `glutin`) worked. This is a real, load-bearing finding, not a
guess: it means this specific container can validate the UI actually renders, not just compiles.

**Ran it and looked at the result** — `xwd`+`imagemagick` for a screenshot, `xdotool` to simulate
a click, none of which existed in the container until installed (all safe, reversible dev-tool
installs, same category as `libasound2-dev` earlier). This caught a real bug the same session's
established "measure before claiming" rule exists for: `kabl_standalone::default_patch()` gave
every module the identical `pos: Vec2{0,0}` (nobody had ever needed positions to be distinct
before — `standalone`'s binary doesn't render anything). In the UI, all 6 modules rendered
stacked exactly on top of each other; only the topmost (`out`, drawn last) was visible. Fixed by
giving `default_patch()` real staggered positions (left-to-right in signal-flow order) — this is
shared with `kabl-standalone`, so both crates now start from a patch that actually looks like
what it is. A second, smaller issue found the same way: newly-added modules all spawned at the
same fixed `(40,40)`, so repeated "Add module" clicks stacked new boxes on each other too — fixed
with a cheap cascade offset (`40 + (count%10)*24`) rather than solving real auto-layout, which is
follow-up work if it matters once dragging is the normal way to place things.

Design choices in `editor.rs`/`lib.rs`:
- **Snapshot-then-mutate, every frame.** `show_canvas`/`show_param_panel` clone the module/cable
  data they need to draw *before* touching `editor` mutably (a click handled mid-draw calls
  `editor.add_module`/`connect`/etc. immediately — immediate-mode UI, no separate "apply queued
  actions" pass). Holding `editor.state()`'s borrow across a later `&mut editor` call doesn't
  borrow-check otherwise; cloning a small `Vec` of positions/kinds once per UI frame is cheap
  (this is the UI thread, not the audio thread — nothing here claims or needs RT-safety).
- **Drags commit once, on release, not every frame.** Dragging a module updates only `UiState`'s
  local `live_pos` each frame; a single `MoveModule` op is appended to the log on
  `drag_stopped()`. Committing every frame would flood the undo history with one entry per
  rendered frame for a single drag gesture — wrong grain for "undo" to operate at.
- **Port-click-to-connect, not drag-a-cable.** Click an output port (arms it, shown in the
  toolbar), then click an input port to complete the connection, or click the same output again
  to cancel. Simpler to implement and test correctly than cable-dragging with hit-testing against
  a moving cursor; a real "drag from port to port" interaction is nicer and can replace this
  later without changing `PatchEditor`'s API at all (the UI layer is the only thing that would
  change).
- **No canvas panning/scrolling yet** — `default_patch()`'s modules already run off the visible
  width at default window size (visible in the screenshot: `vca`/`out` are clipped by the side
  panel). A real gap, not hidden — flagged in STATUS.md.
- **`kind`/port validity isn't re-checked by the editor** (`add_module`/`connect` accept whatever
  string/`PortRef` they're given). `compile()` already rejects an unknown kind or port
  (`CompileError::UnknownKind`/`UnknownPort`) — the same error path a corrupted saved file would
  hit — so the editor doesn't need a second, UI-layer copy of that validation. In practice `show()`
  only ever offers valid kinds (from `registry::KNOWN_KINDS`) and valid ports (from the clicked
  module's own `ModuleInfo`) as choices anyway.

**Known, flagged compromise in `main.rs`, not textbook RT-safe**: the audio callback and the
UI/control thread share one `PatchEngine` behind a `Mutex`. The callback only ever `try_lock`s
(silence for that block on contention, never a blocking wait); the control thread takes a real
lock only when an edit landed (`PatchEditor::take_dirty()`), for the duration of `build_swap`
(which calls `compile()` — real, non-trivial work). Any audio block landing in that window gets
silence, not corruption or a panic — a real, audible glitch risk on every edit, not a crash risk.
The textbook fix is restructuring `PatchEngine` so the control thread reads a lock-free-published
state snapshot instead of sharing the live instance — real follow-up work, not attempted blind
tonight without a way to exercise actual concurrent audio+UI threads here to verify it.

**Testing**: 16 tests in `crates/ui/tests/editor_and_ui.rs` — `PatchEditor`'s full surface (add/
remove/connect/disconnect/move/set_param, undo/redo including no-op edge cases, `seed_from`
reproducing the source patch exactly and being undoable back to empty, fresh IDs never colliding
with seeded ones, the dirty flag's take-once semantics) plus two headless `show()` smoke tests
proving the actual widget tree runs across several frames and with a module selected, without
panicking — using `egui::Context::begin_pass`/`end_pass` directly (pure Rust, no window/GPU
needed for this, confirmed by reading `egui::Context::run_ui`'s own doc example). Beyond the
smoke test, the interactive/visual correctness (does a click really land, does it look right) was
checked by hand this session (screenshot + a real `xdotool` click, both included above) rather
than automated — a real gap between "proven" and "eyeballed once," flagged, not conflated.

Workspace build/test/clippy/fmt all clean, including the full `egui`/`eframe`/`winit`/`wgpu`-free-
`glow` dependency tree now pulled into the workspace.

## 2026-09-22 — Persistence: `--patch`/`--save-default` and `kabl-ui`'s Save/Load

Fourth autonomous-session item. `core::{load, save}` have existed and been tested since the very
first session (the op-log file format), but nothing ever called them — both `standalone` and
`kabl-ui` always started from `default_patch()` with no way to get a save file onto disk or back
off it. Picked as the natural next item per STATUS.md's own handover note ("probably the next
real feature: it's what turns 'always the same demo patch' into an actual instrument").

`PatchEditor` gained two additions for this: `from_log(PatchLog) -> Self` (wraps an already-built
log directly, preserving its *real* history — unlike `seed_from`, which replays a bare
`PatchState` as fresh ops and is right only for a hardcoded starting patch that never had real
history) and `log() -> &PatchLog` (what `core::save` actually needs — a bare `state()` snapshot
would lose everything but the current values, discarding undo history a saved file should keep).

**`kabl-standalone`**: `--patch <dir>` loads via `kabl_core::load` instead of playing
`default_patch()`; `--save-default <dir>` writes `default_patch()` out (replayed as real ops, not
a bare state dump — same reasoning as `PatchEditor::seed_from`, in miniature) and exits, as a
starting point to then edit in `kabl-ui`. A tiny hand-rolled two-flag parser
(`flag_value(&args, "--flag")`) rather than a CLI-parsing crate dependency — two optional flags
each taking one path argument doesn't clear the bar for a new dependency (this project's standing
rule: no new dependency without a decisions.md line justifying it).

**`kabl-ui`**: a "patch dir" text field plus Save/Load buttons in the toolbar, not a native file-
picker dialog (`rfd` or similar) — deliberately: a picker dialog is exactly the kind of thing this
container's Xvfb setup *can't* verify (no real file-manager chrome to click through), while a
plain text field's Save/Load logic is fully real and independently provable. Load replaces
`*editor` wholesale with `PatchEditor::from_log(...)`, which (correctly) starts with `dirty:
false` — right for the app's own startup seed, whose caller compiles the seeded patch directly,
but wrong here: a Load mid-session replaces a *live* patch, and the audio host only ever
recompiles by checking `take_dirty()`. Missing this would have meant Load silently doing nothing
audible. Fixed with a new, explicit `PatchEditor::mark_dirty()` — a deliberate escape hatch for
exactly this "I replaced state some other way, the host still needs to notice" case, not a
workaround bolted onto `from_log` itself (which should stay clean for its own real use, the
startup seed).

**Verified running, not just tested**: rebuilt the same Xvfb + software-GL setup from `kabl-ui`'s
own session, clicked the real "Save" button via `xdotool`, and confirmed the file landed on disk
with the expected `log.jsonl`/`checkpoint.json`/`meta.toml` shape and the toolbar's own "saved to
my-patch" confirmation message rendered. (A first attempt at also exercising the text field itself
via synthetic key events didn't land the edit — `xdotool`'s keyboard synthesis under `winit`'s
X11 focus handling is finicky; the earlier "Add module" click already proved click-driven
mutations reach the render loop correctly, so this is a text-input-simulation gap in the test
harness, not a signal about the Save/Load code path itself, which the direct file-on-disk check
confirms independently.)

24 new tests: 4 in `crates/standalone/tests/persistence.rs` (`default_patch()` round-trips
through save/load exactly; a loaded patch compiles and renders bit-identical output to the
original over 20 blocks; loading preserves real op-log entry count and `can_undo()`, not just a
snapshot; a guard that `default_patch()` still has params worth exercising `SetParam` ops) plus 4
new ones in `crates/ui/tests/editor_and_ui.rs` (`from_log` preserves state and starts clean,
`mark_dirty` sets the flag without an op, a full save-then-load round-trip through a real
temp-directory file, fresh IDs after `from_log` never collide with loaded ones). Workspace
build/test/clippy/fmt all clean.

## 2026-09-22 — Compiler: buffer-pool reuse

Fifth autonomous-session item, from STATUS.md's own handover list (buffer-pool reuse, cycle
handling, overlapping-swap handling, `kabl-ui` canvas pan/scroll were the remaining self-
contained candidates — picked this one first: real memory cost today, most self-contained of the
four, no design ambiguity to resolve).

`coalesce_buffers` (new function in `compile.rs`): standard greedy linear-scan register
allocation, run once at compile time after the schedule (`steps`) is fully built. For each buffer
index, computes `[first_def, last_use]` in schedule-step terms (the step that produces it, the
last step that reads it as an input or `SumVoices` source); sorts buffers by `first_def`; walks
that order handing out physical slots, reusing one whose previous occupant's `last_use` is
already behind the new buffer's `first_def`, allocating a fresh slot only when nothing's free.
Three buffers are pinned "live forever" and excluded from reuse entirely: `silence_buf` (a shared
sentinel every unconnected input reads, not a normal single-producer value), and `out_left`/
`out_right` (read by the *caller* of `process_block`, i.e. after every step has already run — a
range ending at "the last step" would let another buffer's write stomp on it before the caller
gets to `.left()`/`.right()`).

Deliberately did **not** attempt same-step reuse (a buffer whose last read and a new buffer's
first write happen at the identical step index), even though `process_block`'s existing
copy-inputs-before-writing-outputs ordering would make it safe: correctness here shouldn't depend
on a subtle invariant of a separate function that could change independently later. One extra
buffer's worth of slack across the whole schedule is a trivial cost against that fragility.

Measured, not assumed (a throwaway `cargo run --example`, deleted after — see the git history if
the exact script matters again): the 5-stage chord chain (`midi.in -> osc.va -> filter.svf ->
env.adsr/vca -> out`) at increasing voice counts:

| voice_count | buffers before (1 per output port + 1) | buffers after coalescing |
|---|---|---|
| 1 | 10 | 7 |
| 4 | 37 | 13 |
| 8 | 73 | 21 |
| 16 | 145 | 37 |

Roughly linear growth either way, but coalesced grows at ~2 buffers/voice instead of ~9/voice
(each voice's chain has 9 output ports total) — about a 4x reduction at 16 voices, growing with
scale since the *shape* of what's simultaneously live per voice stays constant while the naive
count scales with total port count.

Three new tests in `crates/engine/tests/compile.rs` (now 10, was 7): `buffer_count()` (new,
trivial accessor added to `CompiledPatch` so this is observable at all, not just trusted) is
below the naive upper bound for the chord patch; 8 voices don't need double the 4-voice pool
(a loose bound proving sub-linear-with-total-ports growth without pinning exact scheduler
output, which would make the test brittle against unrelated scheduling changes); two independent
`compile()` calls of the same patch, driven identically, produce bit-exact identical output over
50 blocks (a belt-and-suspenders check — if coalescing ever aliased two buffers still actually
live at the same time, this is the kind of corruption that would show up as nondeterminism or a
wrong render, not a clean crash). All of the compiler's existing tests (the averaging/cycle/
state-carryover/RT-safety/swap ones) also still pass unchanged, since they were already exercising
the one and only `compile()` path — there's no separate "coalescing on/off" mode to test against.

Workspace build/test/clippy/fmt all clean.

## 2026-09-22 — Cycle handling: implicit 1-block delay (`crates/engine/src/compile.rs`)

Sixth autonomous-session item off STATUS.md's own handover list (the Mutex-sharing compromise
needs real hardware to judge whether it matters in practice; overlapping swaps and canvas
pan/scroll are UI/engine polish with no correctness question attached — cycle handling was the
next item with a real, self-contained design decision still open). Was previously a hard
`CompileError::Cycle` (see "Flat-schedule compiler v1" above) — brief section 7.1 asks for an
implicit 1-block delay instead, which the original entry flagged as "real work, deferred not
forgotten."

**Mechanism**: a DFS over the cable graph (`patch.cables`, iterated in `CableId` order —
`BTreeMap`, deterministic) classifies every cable as tree/forward/cross or *back* (destination
already on the current recursion stack). A cycle must contain at least one back edge relative to
any single DFS of the graph — standard result, not something specific to this graph shape — so
excluding every back edge found this way from the topo-ordering graph always leaves a DAG. Kahn's
algorithm then always consumes every module; `CompileError::Cycle`'s "leftover nodes" branch is
now a defensive fallback that should be unreachable, not the normal outcome for a cyclic patch.
Each back-edge cable's reader gets wired to a *delay buffer* instead of the source's live output
buffer — a separate buffer refreshed by a new `Step::CopyToDelay` placed at the end of the
schedule, so this block's own reads (earlier in the step list) still see *last* block's value.
First block after compile reads silence on that input (no history yet, same convention as every
other buffer starting zeroed).

**Design calls made here, not spelled out by the brief**:

1. **Which edge gets delayed, for a multi-edge cycle**: whichever cable the DFS marks a back edge
   — not chosen for musical sensibility (there's no principled way to pick "the right" edge from
   inside the compiler; that's a patch-design decision, not a compiler one), just the standard,
   deterministic, always-correct choice. Cable-id-ordered DFS makes it reproducible: the same
   patch always gets the same cable delayed.
2. **Delay buffers are pinned live-forever in `coalesce_buffers`**, alongside `silence_buf`/
   `out_left`/`out_right` (that function's signature changed from three named exceptions to a
   `pinned: &[BufIdx]` slice to fit this in without special-casing a fourth category). A delay
   buffer's whole purpose is surviving from one `process_block()` call to the next — the existing
   `[first_def, last_use]` analysis only reasons about one block's schedule, so it has no way to
   know a "last use" inside this block isn't actually the last use overall. Reusing its slot for
   something else would silently corrupt the next block's feedback read.
3. **Delay buffers reset to silence on `recompile()`**, same as every other buffer — `recompile()`
   calls `compile()` fresh, and `compile()` always zero-initializes `buffers`. Only module state
   (via `save_state`/`load_state`) carries across a recompile; a feedback loop's one-block memory
   doesn't, so a live edit to a patch with a cycle momentarily "forgets" the loop's last value.
   Not attempted here — no accept-test patch recompiles a cyclic patch, and carrying it over would
   mean threading delay-buffer identity through `CompiledPatch`'s public surface the way
   `module_origin` does for modules, real extra design work for an unexercised case. Flagged in
   STATUS.md's open items if it turns out to matter once real feedback patches exist.
4. **Cross-rate delayed cables reuse the existing voice/global/sum machinery**, just against a
   parallel set of delay-buffer maps (`voice_delay_buf`/`global_delay_buf`/`summed_delay_buf`
   mirroring `voice_output_buf`/`global_output_buf`/`summed_buf`) rather than a special case: a
   delayed voice-rate source feeding a global-rate destination still averages across voices (via
   `SumVoices` reading the delay buffers instead of the live ones), a delayed global source
   broadcasts to every voice lane the same way a live one does. Not separately proven against a
   real patch (no v1 built-in module combination needs a cross-rate feedback loop), but it falls
   out of the same trichotomy the non-delayed path already used, not new logic.

**Tested**: `crates/engine/tests/compile.rs`'s `cycle_is_a_compile_error_not_silently_wrong`
replaced with `cycle_compiles_with_implicit_one_block_delay` — `osc.va` (external driver, outside
the cycle) feeds two `vca`s wired into a 2-cycle (`3.out -> 2.in` normal, `2.out -> 3.cv` delayed;
worked out by hand which edge the DFS picks — see the test's own doc comment for the full trace).
Both `vca`s keep default `gain=1.0`/`exponential=off`/unconnected `cv`, which makes `vca`'s output
exactly `in * clamp(1.0 + cv, 0, 1)` — the test computes each block's expected output directly
from an independent `Saw` reference generator (same pattern `single_osc_patch`'s tests already
use) and the *previous* block's own expected output (the value the delayed `cv` should read),
asserted bit-exact over 5 blocks. This exercises the real mechanism end-to-end (DFS edge choice,
delay-buffer pre-creation ahead of the topo loop, `CopyToDelay` timing, `coalesce_buffers` pinning
all live together), not just the DFS classification in isolation.

Workspace build/test/clippy/fmt all clean.

## 2026-09-22 — `PatchEngine`: overlapping swaps (`crates/engine/src/patch_engine.rs`)

Seventh autonomous-session item off STATUS.md's handover list. Picked over canvas pan/scroll
(`kabl-ui`, needs the Xvfb harness) and the delay-buffer-across-recompile gap (smaller, cosmetic
correctness note rather than a real risk) because this one is a genuine live-editing hazard: brief
section 7.6 describes a live-patchable synth, and a person dragging a knob twice within 15ms (the
crossfade window) is an entirely ordinary interaction, not an edge case.

**The bug**: `receive_swap` unconditionally did `self.incoming = Some((new_patch, 0))`. If a fade
was already in flight, this replaced `incoming` outright — the blended output would snap from
"blend of `active` and the first new patch" straight to "blend of `active` (still the *original*
pre-first-swap graph, since `finished` never got a chance to fire) and the second new patch,
restarted at `elapsed=0`" in one process_block call. Two problems at once: the first edit's
graph is thrown away before ever becoming steady-state (a queued knob-turn silently vanishes), and
the sudden change in what "new" means mid-blend is exactly the audible discontinuity the
equal-power crossfade exists to prevent — the brief's own words, "not just fewer clicks."

**Fix**: a `pending: Option<Owned<CompiledPatch>>` slot. `receive_swap` queues into `pending`
instead of overwriting `incoming` when a fade is already running; `process_block`'s existing
"fade finished, promote incoming to active" branch now also promotes `pending` into `incoming`
(fresh `elapsed=0`) in the same step, so a queued swap starts the instant the one ahead of it
finishes — no dropped edits, no restarted fades, at the cost of up to one crossfade's worth
(15ms) of extra latency before the second edit's audio actually starts moving. Only one slot, not
a queue: a *third* overlapping arrival replaces `pending` (last-request-wins) rather than growing
unboundedly — nothing in a live-patching UI needs every intermediate knob position to survive,
only the final one. `is_swapping()` now reports true while a swap is either blending or queued,
not just blending, since both are "a swap is happening" from the caller's point of view.

**Known remaining staleness, not fixed here**: `build_swap` always recompiles against `self.active`
(the confirmed graph), never against an in-flight `incoming` — so a second `build_swap` called
before the first fade finishes carries module state (oscillator phase, envelope stage, filter
memory) snapshotted from *before* the first edit, not from wherever the first edit's graph will be
once promoted. This is a staleness bound, not a correctness bug — `active`'s state was already
only ever a control-thread snapshot of "as of whenever `build_swap` ran," never synced to the
audio thread's exact position even in the non-overlapping case — but it does mean back-to-back
edits can carry state that's up to one extra crossfade behind. Not attempted: recompiling
against a hypothetical future-`active` (the not-yet-promoted `incoming`) would need a new API
shape (what does "current state" even mean while two graphs are blending?) for a staleness window
measured in tens of milliseconds, real over-engineering for what it buys. Flagged, not hidden.

**Scope**: only `PatchEngine` (the real engine `standalone`/`kabl-ui` embed) got this fix.
`swap.rs::Engine` — S1's spike, fixed 2-node mono graph — has the identical gap and was
deliberately left alone: the repo map already documents spike code as "expect it to be
replaced/absorbed into the real compiler, not extended indefinitely," and `patch_engine.rs`'s own
module doc already treats the two engines' state-machine logic as intentionally unshared (only the
crossfade *math*, `equal_power`, is factored out). Extending the soon-superseded spike engine to
match would be exactly the kind of code this project has already decided not to keep investing in.

**Tested**: new `crates/engine/tests/patch_engine_overlapping_swap.rs`. Three patches, identical
except `vca`'s `gain` (1.0/0.5/0.0 — a compile-time-constant param, `vca` has no state to carry, so
nothing about state-carryover ambiguity muddies the result), one shared `osc.va` at a fixed
`base_hz` so every instance's phase stays bit-identical to the others throughout (same reasoning
`compile.rs`'s own recompile test already establishes) — this lets two independently-`compile()`d
references stand in for "what the engine's internal patch_b/patch_c instances should read at any
given moment," the same pattern `patch_engine_swap.rs` already uses for the single-swap case,
without needing to hand-derive any waveform. Fades: patch_a (active) -> patch_b (fade 1) ->
[patch_c requested mid-fade-1, must queue] -> patch_c (fade 2, starts the instant fade 1
finishes). Asserts: `is_swapping()` true right after the overlapping request; the window between
the two fades matches patch_b's own reference bit-exact (proof the queued swap didn't skip or
corrupt the first one — a buggy "just overwrite `incoming`" alternative would also eventually
reach patch_c, so this window is what actually distinguishes correct sequencing from the old bug,
not just the final state); the window after fade 2 matches patch_c (silence) bit-exact (proof the
queued swap wasn't dropped); the handoff sample between the two fades matches patch_b's reference
exactly (equal-power's `t=0` is `cos(0)=1, sin(0)=0` exactly, so it's provably an exact
continuation, not a coincidence of rounding). Verified the test actually catches the bug it's
named for: reverted the fix, confirmed this exact test fails (steady window between fades read as
silence — patch_b never became real steady-state active, exactly the "queued edit gets dropped"
failure mode described above), then restored the fix and reconfirmed green.

Workspace build/test/clippy/fmt all clean.

## 2026-09-22 — `kabl-ui`: real panel aesthetic + module skins ("too simple and soulless")

Owner feedback, not a backlog item: "I do not like the patchbay UI too much, it's too simple and
soulless. I like how surge looks aesthetically... I had this idea of racks where you place what
you need, connect them up with cables, custom 'modules' can use their own images as their
'background' and specify where to put their jacks/ins/outs/switches/readouts etc" — plus "don't
wait so long for continuing, just do it if it makes sense to do something without my
intervention/taste test." Two pieces, both in `crates/ui`/`crates/modules`, no brief section
backing either (an owner design ask, tracked here like any other decision): (1) make every
existing module's *default* rendering look like an instrument, not a wireframe; (2) build the
"custom background image + explicit control placement" mechanism the owner described, proven with
one real (if placeholder) demo rather than just designed on paper.

### 1. Default panel aesthetic (`crates/ui/src/lib.rs`)

No new dependency, no new data model — purely a rendering rewrite of the auto-layout path every
module still uses unless it opts into a skin:
- **Category-colored accent strip** per panel (`category_color`) — the same idea real modular
  hardware uses panel color for (Make Noise/Mutable-style), so a patch reads at a glance instead
  of nine identical gray boxes. Selection now brightens/thickens the *category-colored* outline
  instead of switching to an unrelated blue.
- **Port-type-colored jack rings** (`port_type_color`) instead of one flat light-blue dot for
  every port — Audio/Cv/Gate/Pitch each get a distinct color (a common Eurorack convention), drawn
  as a ring (dark center, colored stroke) rather than a filled dot, closer to a real 1/4"/3.5mm
  jack. Port names are now drawn next to each jack (there was no on-canvas port label at all
  before — the only way to know a port's name used to be memorizing panel position).
- **Curved, colored cables** (`cable_curve_points`) — a quadratic bezier with a single control
  point pulled downward from the midpoint (gravity-droop stand-in), sampled to 24 points and drawn
  as a polyline, instead of a dead-straight `line_segment`. Each cable's color now cycles through
  an 8-color fixed palette by `CableId` (`cable_color`) instead of one flat yellow for every
  connection — a multi-cable patch now reads as actually patched, not one undifferentiated tangle.
  The disconnect hit-target moved from the straight line's midpoint to the curve's own sampled
  midpoint, so it still sits visually on the cable.
- **On-panel knobs** (`draw_knob`) — every param now gets a small draggable rotary dial drawn
  directly on the module's own panel (270° sweep, `-135°` at `frac=0` to `+135°` at `frac=1`,
  straight up at the midpoint — the standard synth-knob convention), in a row below the ports.
  This is in *addition* to the existing side-panel sliders (kept for precise numeric entry), not a
  replacement — a real instrument gives you both a knob to grab and a readout to check. Drag
  direction (up = increase) was verified empirically under Xvfb, not assumed (see "Verification"
  below) — got it backwards on the first pass (`-drag_delta().y`), a manual click-and-check caught
  it, not a code read.

Refactored the shared "click to select, drag to move" logic (previously inlined once) into
`interact_body`, since the skin path below needs the identical behavior against a
differently-shaped `rect` and duplicating it would have been the wrong kind of shortcut.

### 2. Module skins (`crates/modules/src/skin.rs`, new)

The owner's actual ask: "custom modules can use their own images as their background and specify
where to put their jacks/ins/outs/switches/readouts." Built as real, working infrastructure, not a
speculative stub:

- **`ModuleSkin`**: `panel_size: (f32, f32)` (UI points), `background_image: Option<&'static
  [u8]>` (raw embedded PNG bytes, not a filesystem path or an `egui`-specific type — `kabl_modules`
  stays UI-framework-agnostic, matching how it already has zero `egui`/GPU dependency; a path would
  also mean a runtime "can't find the asset" failure mode this design doesn't have), `controls:
  &'static [ControlSkin]` (every control this skin places, normalized `(0,0)`..`(1,1)` position
  within `panel_size`).
- **`ControlKind`**: `Jack`/`Knob` are wired up end-to-end in `kabl-ui`; `Switch`/`Readout` are
  *declared*, matching the owner's words, but nothing renders them — no built-in has a discrete
  toggle or a live numeric display yet, so there's nothing real to wire them against. Declaring
  the enum variants now costs nothing and means a future switch/readout module doesn't need a data
  model change, just a renderer match arm — the same "declared before consumed" precedent
  `ParamInfo.taper` already set in this crate.
- **`ModuleInfo.skin: Option<&'static ModuleSkin>`** — `None` for 8 of the 9 built-ins (mechanical
  one-line addition to each, `skin: None`), `Some(&OSC_VA_SKIN)` for `osc.va` — the one demo,
  chosen as the "flagship" oscillator.

**The demo asset is an honest placeholder, not real design work**: `crates/modules/assets/
osc_va_panel.png`, generated with ImageMagick (`convert`) — a dark panel, a title, and faint guide
rings + labels at each control's exact declared position (so the art visually "expects" a jack or
knob there, like a real silkscreened panel, rather than being an arbitrary unrelated background).
No image-generation tool was available to produce real designed artwork in this container, and
none was attempted to be faked as such — the panel literally says "PLACEHOLDER PANEL ART" on its
face. What's real is the *mechanism*: an owner (or, later, an actual designer) can drop in any PNG
and a coordinate list and get a genuinely custom-looking module, proven by this one working end to
end, not asserted.

`kabl-ui`'s renderer (`draw_skinned_module`, `skin_texture`): when `info.skin` is `Some`, draws
the panel at `skin.panel_size` instead of the fixed auto-layout width, decodes and caches the
background image as an `egui::TextureHandle` (keyed by module kind — decoded once, not once per
instance per frame; `image = { default-features = false, features = ["png"] }`, PNG-only, no
reason to pull the other decoders), and places each `Jack`/`Knob` at its exact normalized
position instead of the auto-layout row scheme — `Jack` reuses `draw_port` (so cabling to a
skinned module's ports works identically to any other module), `Knob` reuses `draw_knob`. Falls
back to the procedural panel from part 1 if `background_image` is `None` but `controls` is set
(a skin can place controls without supplying art) — not currently exercised by any built-in, but
free given how the branch is already structured (`match skin.background_image`).

**Tested**: `crates/modules/tests/skin.rs` (2 new tests) — every skinned module's `ControlSkin`s
must name a real port/param of that same module (catches a stale `id` after a rename) *and* must
cover every one of that module's actual ports/params (catches a newly-added port/param the skin
forgot, which would make it unreachable from a skin-aware renderer); every declared position is
inside the normalized `0..1` range; every embedded background image actually decodes as a valid
PNG (`image` as a dev-dependency only, kept out of the crate's real dependency graph). `kabl-ui`'s
existing headless smoke test (`show_runs_without_panicking_across_several_frames`, already seeding
from `default_patch()`, which includes an `osc.va` instance) now exercises the whole skinned-
rendering path — including the PNG decode and `egui::Context::load_texture` call — for free,
confirming texture loading doesn't need a real GPU backend to at least not panic.

**Verification, not just a code read**: ran `kabl-ui` under the existing Xvfb + `LIBGL_ALWAYS_
SOFTWARE=1` + `xdotool` setup (same as the original "kabl-ui: the patchbay" session), screenshotted
the result — the skinned `osc.va` panel renders its custom art with jacks/knobs landing exactly on
the guide rings, colored cables reach them correctly, the category-accent selection outline draws
over the image correctly. Then did a real interactive check, not just a static screenshot: dragged
the on-panel `waveform` knob with `xdotool` and confirmed the side panel's numeric readout actually
changed (2.00 -> 1.52) — this is also what caught the knob's initial backwards drag direction.
Separately confirmed whole-module dragging still repositions a *skinned* module correctly (an
accidental second data point from a mis-aimed manual test, not a dedicated one, but a real
regression check on the `interact_body` refactor nonetheless).

**Known gaps, not attempted**: only one module has a real skin (proving the mechanism, not meant
to be the finished aesthetic pass on every module — the other 8 still use part 1's improved but
plain procedural panel). No actual "rack" container/canvas-background concept was built (the
owner's other word, "racks where you place what you need") — `kabl-ui`'s canvas is still a free
2D plane, not a rack-slot layout; a real rack metaphor is a bigger, separate design question
(fixed HP-width slots? free placement with a rack backdrop image?) not resolved here, flagged for
the owner rather than guessed at. `Switch`/`Readout` control kinds are declared, not rendered
(see above). No canvas pan/scroll still (pre-existing gap, STATUS.md's open items already track
it) — a 200x220 skinned panel makes the "patch runs off the visible width" problem slightly worse,
not better.

Workspace build/test/clippy/fmt all clean.

## Cycle handling: carrying delay-buffer memory across recompile

Follow-up to "Cycle handling: implicit 1-block delay" above — that entry's own doc comment flagged
the gap: a feedback loop's delay buffer (holding its DFS-back-edge cable's previous-block value)
reset to silence on every `recompile()`, unlike module state, which already carries over via
`save_state`/`load_state`. Left as a documented gap rather than fixed at the time since no
accept-test patch exercised it. Picked up now as the next self-contained backlog item (STATUS.md
handover list item 5).

**Design**: `CompiledPatch` gained a `delay_slots: HashMap<DelaySlotKey, BufIdx>` field —
`DelaySlotKey { from_id, from_port_idx, lane }` identifies a delay buffer by *what it holds*
(a delayed cable's source port, plus a voice lane or `None` for global/summed) rather than by its
physical index, since `coalesce_buffers`' remap (and even the choice of which cable is a DFS back
edge at all) can differ freely between two compiles of a similar-but-not-identical patch.
`recompile()` builds the new `CompiledPatch` as before, then for every key present in *both* the
old and new `delay_slots` maps, copies the old compile's buffer content into the new compile's
buffer at that key's (possibly different) physical index. A key only in `old` (its cable stopped
being delayed, or was removed) is simply dropped; a key only in `new` (a newly-cyclic edge) starts
silent — identical behavior to a fresh `compile()`, which is the correct fallback since there's no
prior value to carry.

**Deliberately not carried**: `summed_delay_buf` (a voice-rate delayed source feeding a
global-rate sink) isn't in `delay_slots` at all — it's a derived value, recomputed every block by
its own `Step::SumVoices` from the per-lane voice delay buffers, which are themselves already
carried. Carrying the sum too would be redundant (and subtly wrong the moment voice count changes
across the recompile, since the old sum was over a different lane count).

**Tested**: `crates/engine/tests/compile.rs::recompile_carries_over_a_cycles_delay_buffer_memory`,
same two-track pattern as `recompile_carries_over_oscillator_phase_and_filter_state`: run the
existing cyclic 2-`vca` test patch (from `cycle_compiles_with_implicit_one_block_delay`) for 10
blocks, split into "keep processing the original `CompiledPatch`" vs. "`recompile()` against the
same unchanged `PatchState`, then process one block" — bit-exact agreement between the two proves
the recompiled side saw the real carried-over delay value, not silence (a reset would have
desynced them on that very next block, since the cycle's feedback gain is not near-zero at block
10 — asserted directly, not just assumed, so the test can't accidentally pass on a silent no-op).

Workspace build/test/clippy/fmt all clean.

## 2026-09-22 — Two sessions diverged on the same backlog; reconciled onto origin

A second, separate Claude Code session worked this repo's STATUS.md backlog in parallel with this
one, without either side pushing/pulling first. Both independently built buffer-pool reuse, cycle
handling (brief 7.1), and overlapping-swap handling (brief 7.6); the other session also built a
PNG-image module-skin system for `kabl-ui` and, in its last commit before stopping, taught
`recompile()` to carry a cycle's delay-buffer memory forward instead of resetting it to silence.
This session had additionally built (not duplicated by the other side): a Mutex-window shrink in
`PatchEngine`, canvas pan/scroll, a native file picker, a comment-trim pass, AIW adoption, and a
first real-hardware audio run.

Compared both sides' implementations of the three duplicated backend topics before deciding (see
the fork investigation this session ran): the other session's cycle-handling uses a textbook DFS
back-edge feedback-arc-set detection (vs. this session's ad-hoc Kahn's-stall cut) and also handles
a delayed voice-rate-into-global-rate combination this session's version explicitly punted on with
`CompileError::DelayedVoiceToGlobalNotSupported`. Its UI pass was drag-interaction-tested via
`xdotool` (caught and fixed a real backwards-drag bug), not just screenshot-verified. Buffer-pool
reuse and overlapping-swaps converged on near-identical designs on both sides. Decision: take
origin/master (the other session's work) as the new base for all three backend topics and the UI,
rather than merge two independent implementations of the same features into one file.

`git reset --hard origin/master`, then cherry-picked this session's one piece of net-new,
non-duplicated work — MIDI port selection (`--midi <substring>`, skip ALSA's virtual "Midi
Through" loopback by default) — onto the new base; one small doc-comment merge conflict, no code
conflicts. This session's superseded local commits remain reachable on branch
`backup-local-before-reconcile` if anything needs recovering later — nothing was deleted, only
re-based off of. The Mutex-window shrink, canvas pan/scroll, file picker, and comment-trim pass
were not reapplied this pass (they'd need re-implementing against the other session's
substantially different `compile.rs` and `ui/lib.rs`, not a clean cherry-pick) — real, still-
valuable follow-up work, not done here.

Also: **MIDI hardware verified live for the first time** — a real controller (`KL Essential 61
mk3`) connected and played through `kabl-standalone`, confirmed by the owner. The `--midi` fix
above was written specifically because the first attempt silently connected to ALSA's own virtual
loopback port instead.

Workspace build/test/clippy/fmt all clean after reconciliation.

## 2026-09-22 — Eurorack view v1: a second, grid-snapped layout mode for `kabl-ui`

Owner's stated priority right after MIDI hardware confirmed working live: a Eurorack-style
"tiled" view — rack-mounted modules, real per-module widths, a visible grid — alongside the
existing free-form patchbay, not replacing it ("patchbay helps with certain views/some editing
... Eurorack view is MUCH better when playing/not making something from scratch"). Reference:
Surge/Vital's polish, but "friendlier and more modular." Confirmed before building: full editing
(add/remove/connect) stays available in both views, not a stripped-down play-only mode; module
width in grid "units," a plain square-grid background rather than photorealistic rack texture
(owner's own framing, not guessed at).

**Not a second renderer** — one `ViewMode` enum (`Patchbay` | `Eurorack`) on `UiState`, toggled by
two buttons in the toolbar, both driving the exact same `show_canvas` and the same `PatchEditor`.
Reusing the existing patchbay rendering (already had category-colored headers, port-type-colored
jacks, sagging bezier cables, on-panel knobs, the image-skin mechanism — a stronger base than
expected) meant the actual diff is small: a `width_units: u32` field on `ModuleInfo` (declared per
built-in, 5-8 units each depending on port/param count), an `eurorack_snap(Vec2) -> Vec2` rounding
a position to the nearest grid cell, and a `draw_rack_grid` background — applied only when
`view_mode == Eurorack`; Patchbay's rendering path is untouched.

Snapping applies to both the live-drag visual (every frame while dragging) and the committed
position (`editor.move_module`, on release) — real grid placement saved into the patch, not a
cosmetic overlay on top of wherever the raw drag ended. Deliberately *not* stored separately from
Patchbay's free-form position: both views read the same `ModuleState.pos`; switching to Eurorack
just displays/snaps it, switching back to Patchbay shows the unsnapped value again undisturbed.

Also reintroduced canvas pan/scroll (`egui::ScrollArea`, sized to a bounding box over every
module's position) — cut from this reconciliation's carry-over list earlier today as "needs
reapplying against the new lib.rs, not done here," turned out directly load-bearing for the grid
view (a rack row is wide) so folded into this pass instead of deferring it again.

**Verified via the same audio-free `eframe` harness used earlier this session** (a throwaway
example running `show()` with no `AudioHost`/`cpal` at all, screenshotted under an isolated Xvfb —
this container has real audio hardware now, so live playback still isn't triggered casually).
Actually drag-tested, not just screenshotted static: dragged `midi.in` from an off-grid position
and confirmed both the live visual and the final committed position snapped to the grid, cables
following correctly. Two new unit tests, `eurorack_grid_tests` in `lib.rs`, cover `eurorack_snap`
directly (rounds correctly including negative coordinates, idempotent on an already-snapped
value).

**Known rough edges, not polished yet**: `width_units` values are first-pass estimates, not tuned
against how the modules actually look at real size. The one skinned module (`osc.va`) keeps its
own fixed `skin.panel_size` regardless of view mode — its position snaps to the grid in Eurorack
view, but its width doesn't quantize to whole units the way auto-layout modules' do (a skin's
background image has a fixed pixel size; making it also respect `width_units` is real, separate
follow-up work). Grid line color/spacing is a first guess, not tuned. No zoom.

Workspace build/test/clippy/fmt all clean.

## 2026-09-22 — Physical rack direction; design review before implementation

Owner clarified desired product: modules may use images as panel skins; appearance should feel
like physical Eurorack; cables should sag, look physical, and use some color coding. Hiding
cables should expose a useful modulation view inspired by Surge XT. Visibility, usability and
beauty are central requirements.

Owner explicitly requested high-level design/planning, no implementation, then asked for an
agent plan that runs up to the point requiring visual review or input. `docs/PLAN.md` defines
that proposed execution sequence: brief, interaction/layout design, three comparable visual
directions, visual QA, then owner review. This session writes the plan only; no design execution
or product implementation has occurred.

Reason: broad instructions such as "make it look more like a synth" leave too many visual and
interaction choices implicit. Concrete, comparable artifacts let owner choose character and
workflow before investment in implementation. Continuing ad hoc UI polish or treating a code
audit as the design deliverable would not answer this request.

Agent recommendation is warm studio hardware, one stable layout across all/focus/hidden cable
presentations, shared live controls over custom artwork, and one connection model represented
as both cables and routing rows. Exact palette, density, hidden-mode layout and prototype
go-ahead remain owner decisions at the visual review gate; these recommendations are not
recorded as approved final designs. Existing Patchbay view is not removed by this decision.

## 2026-09-22 — Musical destination: Encore / Ricochet / Force Majeure

Owner wants kabl eventually capable of Tangerine Dream-level music "at least in spirit",
specifically the Encore / Ricochet / Force Majeure era. This establishes musical direction;
owner did not request implementation, exact album recreation, or a specific vintage model.

Planning interpretation: evolving interlocking sequences, atmospheric layers, performed leads,
spatial effects, and hands-on development across long pieces. `docs/PLAN.md` now carries that
destination, proposed future capabilities, and a 10–15 minute original-performance acceptance
scenario. Those capabilities and exact scope are recommendations, not additional owner-approved
implementation commitments.

Recommended sequencing consequence: basic clock/sync and pitch/gate sequencing should arrive
together, before elaborate probability/morph work. Effects, layer control and practical MIDI
mapping matter to this use case. Old milestone numbering should not force their order.

Current design review keeps its small comparison patch and adds one future-performance
storyboard. It should show room for sequencers, transport, layers and effects while clearly
labeling unbuilt behavior. Stop point remains owner visual review; no product code is authorized.

## 2026-09-22 — G1 visual review: owner feedback (partial answers)

Owner answers to the G1 review (`docs/design/REVIEW.md`), recorded verbatim in substance:

- **Direction:** likes A "a lot". C does not need further review as a main direction.
- **Theming:** wants a dark mode with some of B's character (texture and material, not a flat
  matte colour). C-style art should be an option for user-made or non-core modules. Colour/image
  coding per module, with light/dark variants, is a nice-to-have. Using warm A as the look of the
  core "starter pack" modules is suggested as a possibly good idea.
- **Usability questions raised:** (1) how to modulate ADSR attack from the LFO; (2) the concept
  lacks features that competitors have: LFO fine tuning, modulation of the LFO itself,
  offset/amplitude/unipolar, and similar.
- **Scope reminder:** kabl is not a toy. It should eventually make anything Surge/Vital-class
  synths can, while being simpler and easier to learn and create with, rather than a player of
  presets.

Still unanswered: hidden-mode layout (G1 question 2), and display size / go-ahead for the
interactive prototype (G1 question 3). No implementation is authorized by this entry.

Agent interpretation, pending owner confirmation:

- Every module param becomes a modulation destination: a cable can end on a knob. This follows
  the Surge/Vital model rather than needing one CV jack per param.
- Modules declare primary params (always on the panel) and advanced params (shown by expanding
  the module in place).
- Visual system: A light and A-dark material themes for core modules; skins supply per-mode
  art/palette for other modules. The UI still draws every control.

Relevant code fact: `ProcessIo::param` already returns `Signal` (Scalar or Buffer). Param
modulation therefore mostly needs compiler work: params are compile-time `Scalar` today
(compile.rs module doc).

## 2026-09-22 — G1 follow-up: modulation model, primary params, skins, viewport

Owner answers to the agent's follow-up proposals:

- **Modulation model:** chose "any knob accepts a modulation cable" (the Surge/Vital-style param
  destination) over one CV jack per param. Example: LFO → ADSR attack is a cable dropped on the
  Attack knob, with an amount on the route.
- **Primary / advanced params:** the module declares a default split, and the **user can choose
  which params are primary**. The word is "primary", not "basic", for that reason. Advanced
  params are shown by expanding the module in place.
- **Skins:** C-style illustrated skins are wanted as eye-candy for user-made and non-core
  modules. Theme-dependent skins (light/dark variants) are "really cool". Core modules use A,
  plus an A-dark variant with B's material character.
- **G1 Q2 (hidden-mode layout):** owner is unsure. Agent recommendation: settle it in the
  interactive prototype by trying both.
- **G1 Q3 (viewport):** 1280×800 is "workable but could be a tad better resolution". Agent
  reading: keep 1280×800 as the supported minimum, and design the default layout for a larger
  baseline (to be chosen, e.g. 1440×900 or 1920×1080).

Prototype go-ahead has not been explicitly given. The next design work (the revision round
listed in STATUS.md) and any implementation still need the owner's or the arbiter's instruction.

## 2026-09-22 — Design revision round 2 (agent proposals, pending owner review)

Executed the revision round listed in STATUS (arbiter instruction). The package is
`docs/design/revision-2/` (REVIEW.md, INTERACTIONS.md, render2.py, img/). Docs and mockups only.
**None of the following is owner-approved.** The G1 entries above remain the only owner
decisions.

Recommendations (each tagged [rec] in revision-2/INTERACTIONS.md):

- **Knob routes:** the plug docks at the knob's 6 o'clock gap. Pointer = base, value pill =
  base value, outer ring = summed and clamped result, dot = where the + peak lands (polarity),
  per-source lanes appear only when the knob is inspected. Knob routes draw as thinner,
  72%-opacity "mod leads". The value pill draws above cables.
- **Amount unit:** % of knob travel in the param's taper (−100…+100), also shown in destination
  units at the current base. Sum routes, then clamp once. Default drop amount +25 %; existing
  jack cables keep 1.0. Discrete controls move by whole options, with hysteresis.
- **Jacks:** only for function signals (audio, pitch, gate, VCA CV). The filter's Cutoff CV and
  Res CV leave the panel; the engine inputs back the knob destinations instead.
- **Primary/advanced:** face = primary controls in declared order. Face width grows with the
  number of primary knobs. Expansion appends an advanced area to the right without moving face
  controls. Jacks always stay on the face. A modulated hidden param docks on the `+N` button.
  Pins pick primary controls, stored per instance and undoable.
- **Rich LFO:** Fine, Phase, Fade-in, Amplitude, Offset, Sync, Polarity, Trigger
  (FREE/NOTE/ONCE), Scope (VOICE/GLOBAL) and a Trig input. All conceptual; the engine has only
  Rate and Waveform.
- **A-dark:** A's layout on a graphite brushed panel, knurled light-metal caps, restrained glow.
  Output plates are darker than the panel, not inverted as in B.
- **Skins:** art only (light/dark PNG + accent). Controls sit on theme plates. Without a dark
  PNG, the light art is dimmed 35 %.
- **Viewport:** 1440×900 default, with a 50 px cable channel between the rows. 1280×800 minimum.

Found during QA: expansion makes long cables that pass the module cross its advanced area.
Focus mitigates this. Knob mod leads add 3 label/knob crossings to the reference patch in All
mode (5 in total, against 2 in revision 1).

Constraint: no image generator was available, so the skin art is a procedural placeholder and is
labelled as such. `docs/design/render.py` gained two backward-compatible hooks (per-instance
width, header width). Revision-1 PNGs re-render byte-identical.

Stopped for owner review; no prototype or implementation started.

## 2026-09-22 — Revision 2 review: owner feedback

Owner reviewed the revision-2 images. Recorded in substance:

- Likes the revision. "All the other things feel right." That covers expanded modules with
  user-chosen primary controls, and knob modulation with cables visible and hidden. The
  revision-2 recommendations are therefore the accepted design direction. The items that
  revision 2 itself marked [open] stay open for the prototype: hidden-mode layout, expansion
  pushing vs floating over neighbours, ring-vs-body drag at small radius, and continuous vs
  stage-start envelope-time modulation.
- **Skins: change.** "Labels straight on art" is not rejected. It becomes a skin-maker flag,
  `labels_on_art`, **default false** (theme plates). A maker may set it to true because it is
  much more beautiful, and beauty is the point of skin art. Agent addition, not decided by the
  owner: when the flag is set, the loader warns (without blocking) if label contrast is
  below 4.5:1.
- Owner asked to hand off to the supervisor agent. Prototype go-ahead was **not** stated
  explicitly; the supervisor should confirm it before starting the prototype.

## 2026-09-23 — Revision-2 interactive prototype

Built on the supervisor's explicit authorization for prototype scope only. That authorization
supersedes the "awaiting go-ahead" notes above for this scope and no further.

- **Form:** an example target of `kabl-ui` (`crates/ui/examples/rev2_proto/`, plus
  `rev2_env_ab.rs`). It uses only the existing egui/eframe/image dependencies and has its own
  small prototype state (snapshot undo, travel-space knob values). It does not touch the
  `kabl-ui` binary, the engine or the patch format. It opens no audio or MIDI device on
  startup, or at all.
- **Comparison switches, not choices.** Hidden layout (stable rack / compact synth), expansion
  (push / float, optional auto-Focus), small-knob depth gesture (ring band / peak handle /
  inspector only) and the envelope-timing A/B are explicit switches. Patch values and selection
  are preserved across them. The agent picked none of them: each needs Kosta's taste or ear.
- **The ring/body split does not misfire in geometry.** At r 17, with both neighbours
  modulated, 100 % of the sampled cap points hit the body and 100 % of the drawn range-arc
  points hit the ring. The handle and inspector-only alternatives exist anyway, as the brief
  asked, because feel is still unmeasured.
- **Envelope timing is left unresolved.** An offline harness renders matched A/B WAVs with the
  unmodified production `FullAdsr`/`FullLfo`/`FullOsc`/`Svf`. Only the policy differs:
  per-block continuous vs latched at note-on. The two differ clearly (slow pad: envelope RMS
  diff 0.38; under stage-start, some notes never open). Pictures do not settle this, and nobody
  has listened yet.
- **Verification method:** a script driver injects pointer/key events into egui's raw input,
  checks state and saves framebuffer screenshots (Xvfb + llvmpipe). One `xdotool` pass confirmed
  the same path through real X events. The screenshots are runtime captures, not mockups. They
  are not from the owner's display.
- **Defects found and fixed during verification:** a double-click within 0.6 s of a previous
  click registered as a triple-click (numeric entry silently failed); neighbour pills drew over
  the floating advanced area; badges collided with labels in the compact layout; the
  labels_on_art contrast check ignored parts of the art; Ctrl+Shift+Z undid instead of redoing;
  a 1 px dead band separated the knob body from the ring band. The full list is in PROTOTYPE.md.

Stopped for Kosta's hands-on review. No production integration.

## 2026-09-23 — Prototype review: owner answers (partial)

- **Hidden layout:** stable rack, "a lot better". Compact synth may be useful in some situations,
  perhaps as a view switch; it is not the default.
- **Expansion push vs float:** unanswered. The owner did not understand what to test; the
  question needs a clearer framing.
- **Small-knob depth:** ring band, but it must work with several modulations on one knob. A
  multi-source ring (active-source plug marker, grabbable per-source lanes when inspected) was
  started and reverted uncommitted, to end the session. Not built.
- **Envelope time:** the owner sees it as continuous vs key-trigger (sampled at note-on) and
  suggests making it selectable. Agent reading, not confirmed: default continuous, with a
  per-route "latch at note-on" option.
- **Expansion (follow-up):** push by default; a setting switches to float.

## 2026-09-23 — Envelope timing modes (owner-approved)

Confirmed by Kosta; supersedes the "agent reading" in the entry above (per-route latching is
out of scope).

- Timing mode is **per envelope**, saved with the patch: `env.adsr` param `timing`
  (`Taper::Stepped`, 0 = CONTINUOUS, 1 = KEY-TRIGGER). Absent = CONTINUOUS, so every existing
  patch keeps its behaviour.
- **CONTINUOUS** (default): each block uses the current, modulated Attack/Decay/Release. Level
  and stage in progress are kept; only the running segment's rate changes.
- **KEY-TRIGGER**: Attack, Decay and Release are captured at the gate's rising edge (the actual
  note-on sample, with that block's modulated values) and used for the whole note. Release
  uses the captured Release. A retrigger captures fresh values. Not sampled per stage.
- **Sustain** is a level, not a time: always live in both modes.
- Captured values are module state (`save_state`/`load_state`), so they survive recompiles
  and live edits; they are taken at the trigger, never at compile or swap time.
- Mode change during a held note (agent-defined): CONT → KEY captures the current times at the
  switch, and the next note-on captures again; KEY → CONT follows the live times from the next
  block.
- Resolution: block rate (64 samples = 1.33 ms at 48 kHz) for every time; "continuous" is a
  policy, not a promise of per-sample evaluation.

## 2026-09-23 — Knob modulation routes: representation and math

- **Route = cable into `PortRef::Param { id, param }`** (new `PortRef` variant; not a fake port
  name). Route id = cable id, stable through edits, undo and save/load. Settings are cable
  params: `amount` (signed fraction of knob travel, −1…1; absent = +0.25, the UI's drop default)
  and `bypass` (≥ 0.5 = bypassed). Polarity is the sign of the amount; Invert flips it.
- **Math (per block, per voice):** `n = to_norm(base)` in the param's taper (log for
  `Exponential`), `n += source[0] × amount / full_scale` for every non-bypassed route, clamp once
  to 0…1, `from_norm(n)` back to units (`Stepped` rounds). `full_scale = max(|lo|, |hi|)` of the
  source port's `PortType::nominal_range()`: Audio/Cv ±1, new `UnipolarCv` and Gate 0…1, Pitch
  ±60 st. Envelope out and velocity are now `UnipolarCv`, so a unipolar source adds 0…amount,
  never ±amount.
- Bypassed routes are left out of the compiled graph entirely; their settings stay in the patch.
- Routes join scheduling and the existing DFS cycle handling like any cable: a feedback route
  (LFO → its own Rate) reads one block late. Voice → voice per lane, global → voice shared,
  voice → global averaged (existing rule).
- New `Taper::Stepped` marks discrete params (LFO/OSC waveform, VCA response, envelope timing).
- File format: **schema v2** (adds `PortRef::Param`, `Op::UnsetParam`, `Op::Group`). v1 files
  are a subset and load unchanged; real v1 fixtures written by the baseline build render
  bit-exact to their baseline renders (`engine/tests/legacy_sound.rs`).

## 2026-09-23 — Exact undo and grouped user actions

Supersedes "core: op log inverse simplifications" (2026-09-21).

- `Op::UnsetParam`: inverse of the first `SetParam` on a param, so undo restores "absent"
  (module default) instead of a made-up 0.0.
- `RemoveModule` now also removes every cable touching the module (dangling cables used to make
  `compile` panic). Its inverse is a `Group` that restores the module, its params and those
  cables with their params/patterns.
- `Op::Group { ops }` applies several ops as one undo step: repatching an occupied jack
  (Disconnect + Connect), and anything else that is one user action.
- Loading recomputes every inverse from the replayed state instead of trusting the file, so v1
  histories get exact undo too.
- Drag gestures: the first frame starts a new entry (`append_new`), later frames merge into it
  regardless of timing (`append_continuing`). One drag = one undo step.
- Moves (and undo/redo of moves) no longer trigger an audio rebuild (`editor::affects_audio`).

## 2026-09-23 — Live-edit handoff: no mutex, carry at fade start

- `kabl-ui`'s audio callback owns the `PatchEngine`; there is no shared lock any more. The UI
  compiles, wraps in `basedrop::Owned` and sends through a bounded `rtrb` queue (4 slots,
  `SwapSender`). On overflow the sender holds only the newest graph and retries next frame;
  superseded graphs are dropped on the UI thread. `Collector::collect()` runs every UI frame
  (it never ran before, so every edit leaked a graph).
- State carry moved to the moment a graph's fade starts, on the audio thread, from the graph
  actually playing. `carry_state` is now allocation-free (`StateBuf`, fixed 12 entries × 16-byte
  keys; every built-in fits, tested). The old path copied state from `active` at build time, so
  a queued graph could revive a released note or rewind an envelope. The allocating carry was
  not moved into the callback; a non-allocating one replaced it.
- MIDI goes to the active and the incoming graph; a pending graph gets MIDI state through the
  carry. Every `midi.in` receives every note, voice for voice (was: only module id 1). A patch
  without `midi.in` ignores notes.
- Measured: carry for the 8-voice reference patch 2.8 µs median, 7.3 µs max per swap.

## 2026-09-23 — Live-edit crossfade is linear

The `PatchEngine` crossfade changed from equal-power to linear (gains sum to 1). Old and new
graphs start from the same carried state, so they are strongly correlated; equal-power swelled
an unchanged held note by up to +41 % mid-fade on every edit (found by
`env_timing.rs::many_live_edits_during_a_held_note_never_retrigger`). Spike S1's `swap::Engine`
keeps equal-power.

## 2026-09-23 — Knob modulation UI rules (production)

Owner rules implemented as stated in the task: knob body = base, ring = selected source's
amount only; cable, ring, plug and drawer row are one route; active source name + amount shown
in a pill while dragging. Agent decisions inside those rules:

- Auto-select happens only when a knob **becomes** inspected with exactly one route (or when a
  drag creates a route). Re-pressing the inspected knob never re-points the selection, so after
  removing the selected route the ring edits nothing until a source is picked.
- Clicking a route cable selects it; it never deletes it (delete is the drawer's Remove).
- The drawer's status line is always one line (selected span, or "No source selected"), so
  selecting a source does not move rows under the pointer (found in the real-X run).
- The knob row reserves a fixed badge line, so All/Focus/Hidden never move a control.
- Badges are ASCII (`< LFO`, `< 2 mods`, `> 2`): the bundled fonts lack arrow glyphs.
- Stepped params render as segmented selectors (CONT/KEY, SIN…S&H, LIN/EXP) and accept routes
  as drop targets; their routes are edited in the drawer.
- Knob drags map the total pointer offset from the press point (not per-frame deltas), so the
  pixels egui needs to recognise a drag are not lost.

## 2026-09-23 — Envelope timing default: CONTINUOUS (confirmed, follows common practice)

Kosta heard the CONT/KEY renders ("the difference is clear") and asked to follow what other
synths do. Surge XT (`ADSRModulationSource::process_block` reads the attack/decay/release
params every block) and Vital (`envelope.cpp` reads the time inputs every control/audio-rate
call) both evaluate envelope times continuously, so a running stage follows modulation. CONT
stays the default; KEY-TRIGGER stays available per envelope.

## 2026-09-23 — Remote review answers; per-source lanes on the knob

Kosta reviewed clips and renders remotely (phone):
- Removing the selected source leaves nothing selected: **keep**.
- New route default **+25 %**: keep.
- Live-edit render (held chord, knob and ring dragged, keys released mid-drag): **clean**.
- Four sources: the plug row + "+2" + drawer list is not enough; wants **per-source lanes**, and
  in general a way to change each source's amount on the knob without the drawer ("concentric
  rings").

Built: inspecting a knob with two or more routes shows concentric lanes around it (7 px apart,
dark backing, foreground layer). Each lane draws its route's span; a handle at the route's
positive peak selects that route and drags its amount (same absolute-offset mapping and one
undo step per drag as the ring). Handles are separate foreground areas, so neighbouring knobs
never steal them and the knob body underneath keeps working. Clicking empty canvas ends
inspection and hides the lanes. Single-route knobs keep only the ring (the route is
auto-selected). Grab feel with a real hand is still untested.

## 2026-09-23 — Collapsed per-source rings; drag direction

- Owner: per-source rings must be visible without the expanded view, display only; trying to
  edit them opens the expanded view. Built: a knob with 2+ routes that isn't inspected draws up
  to 4 thin rings (2.5 px apart, inside the ring band), one per route's span in its cable
  colour. Pressing the band opens the lanes and edits nothing. More than 4 sources: the first 4
  rings plus the existing `+N` plug label. Single-source knobs are unchanged.
- Owner asked whether depth should be set by dragging up/down or by moving the dot around the
  circle, and what others do. Common default is vertical (up/down) drag: Serum's blue ring and
  Vital's modulation ring are grabbed on the ring/dot but move with a linear drag; circular
  knob modes exist only as host/plugin settings (VST's circular / relative circular / linear
  knob modes). Kept vertical drag for ring, lanes and knob body; a circular mode stays a
  possible later setting, not built.

## 2026-09-23 — Modulation slice closeout: single-source dot, Shift, Escape

Owner-specified for closeout:
- **Single-source dot:** an inspected knob with one route shows the same draggable lane dot
  as multi-source knobs, same vertical gesture. Removing the selected source clears the
  selection even when one source remains; no silent reassignment (grabbing the remaining dot
  selects it explicitly).
- **Shift fine drag** (×0.1) and **Escape cancel** for knob body, ring and lane dots. Escape
  restores the pre-drag value, triggers an audio rebuild and leaves no undo (or redo) entry; a
  completed drag stays one undo step.

Implementation choices: drags now accumulate each frame's vertical pointer motion from the
press point (instead of total offset), so Shift can change mid-drag without a jump; the
cancelled drag stays captured and inert until release; cancellation uses
`PatchLog::discard_last`, which only acts on the newest entry. Drawer sliders and DragValues
keep egui's own behaviour (not covered by this rule).

## 2026-09-23 — Defects found recording the hands-on checklist (fixed)

Kosta can't test by hand, so the checklist was recorded from the real app (real audio to a
null sink, MIDI chords via aplaymidi, xdotool). The recording exposed three bugs, all fixed in
`c02fc89` with regression tests:
- `ParamInfo::from_norm` returned 20000.002 Hz at full travel (exp/ln round-off); it now
  clamps to the param range.
- The module panel slider wrote back its own clamped value whenever it differed from the
  stored one, every frame, without user input: undo flooded, and Escape/undo hit those
  entries instead of the drag. It now writes only on a real user change.
- Body vs ring was decided at the drag-start position (past egui's threshold) instead of the
  press point, so a quick flick from the knob centre grabbed the ring.

## 2026-09-23 — Rack UI migration into production `kabl-ui`

Authorized by Kosta's migration brief (supersedes "wait before broader UI migration"). Built on
real `PatchEditor` / op log / engine state; the prototype's state, snapshot undo and mock DSP
were not transplanted, only its look (palettes, geometry, drawing).

- **One canvas.** The Eurorack/Patchbay views are replaced by the rack. Keeping the old
  free-form view would mean a second renderer to theme, zoom and expand; say if it is wanted
  back.
- **Rows from stored positions.** `ModuleState.pos` = row (nearest of `10 + 370·n`) and a
  wished x; each row packs left to right, a module starting at max(its x, previous right edge).
  Old positions keep their order. Drag-to-move snaps to row and 30 px unit on release. Push
  expansion only widens the module in the layout, so collapse restores the stored arrangement
  exactly (no position writes, no drift); expansion state is view-only and unsaved.
- **Face choice stored as params, not a new op or schema.** `face.<param>` = 1/0 on the module
  (absent = module default from the new `ModuleInfo.advanced`). A choice is one `Op::Group` of
  `SetParam`/`UnsetParam`, so undo, save/load and module-delete restore already work; v1/v2
  files and schema stay as they are, and an older build loading a newer patch ignores the keys.
  `editor::affects_audio` treats `face.*` edits as presentation (no rebuild); the compiler reads
  only declared param names (rendering verified bit-identical). Pins in choose mode are pending
  until `Done`, so the whole choice is one step; Esc discards.
- **Defaults:** every param primary except `env.adsr` Timing and `vca` Response (real params
  that exercise expansion). Filter CV jacks stay: the engine still has them.
- **Off-face modulated controls:** the lead docks on `+N` (ring, tooltip, Hidden badge).
  Anything that inspects that param (route cable click, drop) expands the module and flashes
  the control. Never silently hidden.
- **Float** is its own egui layer (`Order::Middle`) sized to its visible part, so it owns
  presses there; drop targets under it resolve to its controls only.
- **Zoom** is a manual world→screen transform (like the prototype), not `egui::Scene`, so
  tooltips, lanes (foreground layer) and pills stay consistent and toolbar/drawer never scale.
  Drag sensitivity stays in screen pixels (150 px = full sweep) at every zoom. Range 50–200 %;
  start-up fits the patch at ≤ 100 %; hit rects keep a 20 px minimum.
- **Values above cables:** values, pills and badges are deferred and painted after the cables.
- **Skins:** art only (light/dark PNG), controls are the normal widgets. `labels_on_art` false
  = theme plates; true = the skin's `art_ink`. Missing dark art = light art dimmed. Skins are
  off by default because core modules stay A / A-dark (owner); the View menu turns the demo on
  and previews `labels_on_art`. The osc.va art is a procedural placeholder
  (`modules/assets/placeholder_art.py`); the old panel art with baked labels was removed. No
  contrast warning for `labels_on_art` (agent [rec], not built).
- **Mixer metadata fix (needed for faithful knobs):** its four params were all named `level`,
  so four knobs would edit one value and a route reached only channel 1. Renamed
  `level1..level4`; `registry::legacy_param` keeps old patches' meaning (stored `level` sets
  all four, a route to `level` reaches channel 1).
- **Drawer** width 360 with wrapping rows (336 and non-wrapping rows let it overflow over the
  rack).
- **Verification tooling:** `KABL_HITS_FILE` makes the binary write its drawn target rects;
  `docs/rack-migration/drive.py` aims xdotool at them (display-scale aware). The modulation
  closeout replay now uses target keys and matches the headless result at both sizes.

## 2026-09-23 — Rack migration: owner answers (first pass)

- Patchbay view stays removed.
- ADSR Timing is on the default face (`env.adsr` no longer lists it as advanced). With four
  knobs and a selector there is no room for the envelope picture as well, so the CONT/KEY
  selector takes the picture's place and the knobs stay where they were.
- Jack cable removal, following common practice (VCV Rack manual: "Move or delete an existing
  cable by dragging one of its plugs"; Voltage Modular: drag an end to a non-jack area, or
  right-click → Disconnect): pull the plug out of the input and drop it on bare rack (removes),
  another input (moves, replacing that input's cable) or a knob (becomes a route). One undo
  step (`PatchEditor::replug`); pushing it back into its own jack changes nothing. A plain click
  on a cable no longer deletes it; right-click → Remove cable does.
- Skins on by default, and the osc.va demo skin is dropped (owner), so core modules show
  A / A-dark and no placeholder art ships. The renderer (light/dark art, plates, labels on art)
  stays; `rack.rs` checks skin placement with a test skin; the skin tests no longer require a
  skinned built-in. Assets and the placeholder-art script are removed (in git history).

## 2026-09-23 — Rack migration closed (owner approved hands-on review)

- Kosta reviewed the migrated rack hands-on and approved it; the rack migration is closed.
  Review prep before it: `1e402cf` (an inspected knob's lanes pan fully into view; selected
  drawer row text white), `fcfa326` (screenshots from the final build, `walkthrough.mp4`,
  which Kosta watched and approved).
- Limitations accepted as they stand (not fixed, not blocking): block-rate modulation; no
  hysteresis on stepped destinations; pitch full scale ±60 st; state carry O(modules²) per
  swap; one cable per jack input; quiet engine output; drawer sliders lack Shift/Escape;
  selector routes show no reachable-options bracket; lanes pan into view only on inspection
  (a later pan/zoom can clip them); no `labels_on_art` contrast warning; no built-in skin;
  Pi 4 / low-end GPU cost unmeasured; compact layout and x-ray cable fading not built.
- Next planned scope (owner): a shared clock plus basic pitch/gate sequencing together, so
  repeating patterns are playable. Planned only; implementation needs its own go-ahead.

## 2026-09-23 — Shared clock + basic pitch/gate sequencing (owner go-ahead)

- Kosta authorized the next scope. Two new built-ins, both `Rate::Global`:
  - `clock`: `bpm` (20–300, default 120) and one `gate` output, a 50 % duty pulse per 16th
    note (four per beat). One clock can drive any number of sequencers, so they stay in step.
  - `seq`: 8 steps. `clock` input; `gate` and `pitch` outputs. Per step, a pitch knob
    (`p1..p8`, −24..+24 st, rounded to whole semitones in the module and shown as `+7 st`) and
    an OFF/ON gate (`g1..g8`). Each rising clock edge advances one step. `gate` follows the
    clock pulse on ON steps, so two ON steps in a row retrigger an envelope. The default pattern
    is 0, 3, 7, 10, 12, 10, 7, 3, so a freshly added sequencer plays something right away.
- Why global rate: the voice-rate chain the sequencer feeds gets the same notes in every voice.
  The compiler averages voices into `out`, so the result is as loud as one voice. The cost is
  that the chain is computed once per voice for one line of notes (a `ponytail:` note in
  `seq.rs`). Revisit this if the Pi measurement shows it matters.
- `MAX_PARAMS` in `compile.rs` rises from 5 to 16 (the sequencer's 16 params).
- Not built (YAGNI until asked): pattern length or direction, reset/run inputs, swing, clock
  divisions, a playing-step indicator, per-step velocity, and MIDI clock sync.
- Demo patch: `patches/sequence` (clock → seq → osc.va → filter.svf → vca → mixer → out,
  with env.adsr on the VCA). Every voice plays the sequence, so the voice average does not lower
  the level the way it does for one MIDI note (about 18 dB louder at 8 voices). The first
  version peaked at +2 dBFS. A mixer at `level1` 0.35 brings the peak to about −7 dBFS, and
  the engine test now asserts the output peak stays below 1.0. Checks: `crates/modules/tests/seq.rs` (step order, rests, wrap) and
  `sequence_patch_plays_every_step` in `crates/engine/tests/compile.rs`. 195 tests pass, and
  clippy is clean.
- Kosta watched `target/seq-walkthrough/sequence.mp4` (not committed): "It sounds and looks
  good." He has not tried it hands-on yet.

## 2026-09-23 — Sequencer: step light, pattern length, reset (owner asked for all three)

- **Pattern length:** `length` (1–8, default 8) loops the first N steps. It is an advanced
  control: the face already carries 8 knobs and 8 gate switches, so there is no room for an
  8-option selector. It appears when the module expands, and the existing face choice can pin
  it to the face. Selectors with no named options now label each segment with its value (1..8)
  instead of its 0-based index.
- **Reset input:** a rising edge on `reset` while the clock is high jumps straight to step 1.
  Between clock pulses, it arms step 1 for the next tick: the sequencer parks on the loop's
  last step, and the pitch output and step light stay there until that tick.
  - The first version always parked. Two clocks rarely tick on the same sample, so a reset a
    few samples after a tick moved the playing note onto the last step. Kosta heard it as
    "1-2-8" in the video: the reset clock ran at 40 BPM, which is a reset every 3 steps,
    because the clock sends 4 ticks per beat. Test: `reset_just_after_a_tick_plays_step_one`.
- **Input threshold:** the `clock` and `reset` inputs count as high above 0, not at 0.5. A
  `midi.in` gate that reaches this global module is averaged over the voices, so one held key
  arrives as 1/8 at 8 voices. Taking the maximum for gate-typed voice → global cables would be
  the general fix. It was not done because nothing else needs it yet.
- **Step light:** the first audio-thread → UI channel. After each callback the audio thread
  calls `PatchEngine::seq_steps` (the graph fading in, else the active one; downcasts, no
  allocation) and pushes `(module id, step)` into an `rtrb` queue of 256 entries. If the queue
  is full, pushes are dropped. The UI drains the queue every frame and draws a dot in the
  gate-cable colour beside the playing step's pitch label. While any sequencer reports a step,
  the UI requests a repaint every 30 ms, because egui otherwise repaints only on input.
- `MAX_PARAMS` is now 17. Tests: `crates/modules/tests/seq.rs` (length, reset, rests) and a
  `seq_steps` assertion in `sequence_patch_plays_every_step`; 197 pass, and clippy is clean.
  Walkthrough: `target/seq-walkthrough/sequence-3.mp4` (not committed). It was recorded from
  a scratch copy of `patches/sequence` with an LFO square wave (0.667 Hz) patched into
  `reset`, which restarts the pattern every 12 steps.
- Kosta approved the fixed walkthrough ("Seems all ok now"). The sequencing slice is closed
  at `af0585b`. The next scope goes through the supervisor.

## 2026-09-23 — Interlocking sequences: transport, clock divider, transpose (supervisor scope)

- Scope (supervisor, for Kosta): two interlocking sequences from one shared clock. Record and
  evidence: `docs/interlocking-sequences/README.md`.
- **Transport is a runtime command, not a param.** `clock` takes `Transport::{Run, Stop,
  Restart}` from the UI through an `rtrb` queue (`PatchEngine::transport`, applied to the
  active and the fading-in graph; a queued graph gets it through state carry). Nothing enters
  the op log, so undo, redo, reload and graph swaps cannot replay a Restart. The running state
  is carried like any module state, and a freshly loaded patch starts running, as before.
  - Stop holds `gate` low at once (envelopes release). Run starts a new pulse on the next
    sample: that pulse is the next step. The pulse cut by Stop was already counted, so nothing
    is played twice or skipped.
  - Restart arms the new `reset` output. It rises with the next pulse that a (re)start begins
    and stays high for that pulse. Running, that pulse starts at once; if `gate` was high, one
    low sample comes first, so the edge is clean. Stopped, it waits for Run.
  - Rejected: a param (it would be undoable and replay on reload), and hidden resets (the clock
    resetting sequencers it drives). The reset line is a cable.
- **`clock.div`** (Divider, global): `clock` and `reset` in, `gate` out, `div` 1–8 (default 2).
  It passes every Nth pulse at its own width. The first pulse after a reset or a start passes.
  A reset on the same sample as a clock edge counts first, so that is how Restart lines up
  direct and divided patterns. A new `div` commits on the next rising edge, which passes and
  restarts the count. It is never read mid-pulse, so a change cannot cut or add a pulse.
- **Clock phase is f64** with a 1e-9 slack on its thresholds. In f32, a 120 bpm pulse at
  48 kHz came out 6001 samples, about 1 sample late per pulse. Now it is exactly 6000. The
  phase is carried across swaps as two f32 halves.
- **`seq.transpose`**: −24..+24 st, rounded like the steps, default 0, an advanced control
  next to `length`. It is added to every step, so editing it never restarts the pattern.
  `MAX_PARAMS` is now 18.
- **Pitch text:** the module panel's sliders (the drawer's module section) printed raw floats
  ("16.0", and "6.6" for a value that plays +7). They now use the knob's formatter and parser.
  `fmt_value` no longer prints "-0 st". Stored values are not rewritten. The first version also
  used egui's `step_by(1.0)`: that rewrote a stored 12.8 as 13 every frame, so undo could not
  get past it (seen in the walkthrough recording, fixed in `12c3bfe`).
- **UI:** Stop/Run and Restart buttons on the clock face, under the BPM knob. The label
  follows the audio thread's reported state (a second `rtrb` queue), not the click. There is
  no toolbar copy: the toolbar is full at 1280 px, and every other control lives on its module.
- **Demo `patches/interlocking`:** 116 bpm. A 7-step saw bass on every 16th (E2 around E minor
  pentatonic, transpose −24, env → cutoff and a slow LFO on the cutoff) against a 5-step square
  line on every 8th through the divider (E4–D5, one rest, the LFO inverted on its cutoff). The
  two meet again every 70 sixteenths (about 9 s). `clock.reset` is patched to the divider and
  both sequencers. Mixer `level1` 0.22 and `level2` 0.12. Measured over 20 s: peak −7.3 dBFS,
  RMS −18.7 dBFS; bass alone −21.4 and lead alone −22.2 dBFS RMS.
- Not built (out of scope): swing, probability, song arrangement, MIDI clock, effects, a
  toolbar transport, per-clock shuffle, gate-length control.

## 2026-09-23 — Interlocking sequences closed (owner approved hands-on)

- Kosta tried `patches/interlocking` hands-on and approved it ("it works great"). The slice
  is closed at `b7a645b`. Record: `docs/interlocking-sequences/README.md`.
- Deferred, not approval blockers: a toolbar copy of the transport (the toolbar is full at
  1280 px) and the density of the four-row demo at Fit zoom (56 % at 1440×900, 50 % at
  1280×800). The other limits in the README stand as accepted.
- Next scope goes through the supervisor.

## 2026-09-23 — Delay: first echo module (supervisor scope)

- Scope (supervisor, for Kosta): a production delay in the approved rack, with live editing.
  Record and evidence: `docs/echo/README.md`.
- **`delay`, global rate.** Mono in, stereo out, a `clock` gate input. Time 20 ms–4 s (free),
  sync FREE/1/16/1/8/1/8D/1/4 (one clock pulse = one 16th), feedback 0–95 %, equal-power mix,
  tone low-pass in the feedback loop, MONO/PING. Tone and mode are advanced controls.
- **One ping-pong network, mode = output matrix.** The input feeds the left line, and each
  line feeds the other. Mono sums both lines at 1/√2 to both sides. So echo timing and decay
  are the same in both modes, loudness matches (equal power), and a mode switch never drops the
  tail. Rejected: separate mono and stereo line paths (a switch would drop or strand history).
- **Glide:** a one-pole (100 ms) on the delay in samples, in f64 (in f32 the last steps round
  away and the time settles several samples short), with the read speed held to 0.5–1.5×.
  4-point Hermite reads. Pitch moves during a change; the waveform never jumps.
- **Sync acquisition by interval agreement.** An interval between rising edges is accepted only
  within 10 % of the one before it. The first interval after Stop/Run or Restart includes the
  gap, so it is never taken as tempo. Relock takes three pulses. The last accepted time is
  held while the clock is stopped. No reset input was needed. Rejected: reading the gate's
  duty cycle (breaks on `clock.div`, whose pulses keep the source width) and a stall timeout
  that drops the lock (the time would jump back to the free time on every Stop).
- **Live-edit state: `Module::carry_from(&dyn Module)`.** It is called after `load_state` in
  `carry_state`, same module id and kind, on the audio thread at fade start. `StateBuf` stays
  at 12 scalars. The delay copies its whole lines. Lines are allocated and page-touched in
  `prepare` (UI thread) and freed by `basedrop` on the UI thread. Rejected: swapping buffers
  between graphs (the old graph plays for another 15 ms of crossfade and would lose its echo
  mid-fade); sharing one line between both graphs (both would write it).
- **Load is fresh.** `CompiledPatch::fresh` (set by `kabl-ui` for Load) makes `carry_state`
  copy nothing, so a loaded patch starts with empty delay lines and default module state even
  where ids match. This changes the earlier behaviour, where Load carried every module's state
  by id. A live edit that replaces a queued fresh graph inherits the flag.
- **Status readout:** a third audio → UI queue, `(id, DelayLock, target ms)`, drawn left of
  the output plate: `sync`, `held`, `unlocked`, `free`.
- Measured (i7-13700H, 48 kHz, full lines): one delay adds ~11 µs per 256 frames. A swap that
  carries one delay costs ~80 µs more. The worst callback with swaps and two delays was 955 µs
  of a 5333 µs budget at 256 frames, 546 of 1333 µs at 64 frames. Pi 4 unmeasured. A
  `ponytail:` note in `delay.rs` marks the whole-line copy.
- Demo `patches/echo`: the interlocking demo with the lead through the delay (1/8D, 55 %,
  3.2 kHz, 32 %, PING) into one mixer per side, the bass dry on both. Peak −6.4 dBFS; dry
  (mix 0) and echo within 0.3 dB RMS.
- Not built: reverb, tape model, saturation, self-oscillation, reset input, MIDI sync, a Time
  knob that shows the synced time.

## 2026-09-24 — Echo closed (owner approved hands-on)

- Kosta watched the walkthrough, listened to the A/B clips and tested `patches/echo`
  hands-on: "Everything is good, sounds good, no tears/blips/issues and seems to work as
  intended." The slice is closed. Record: `docs/echo/README.md`.
- The limits listed there stand as accepted: Pi 4 unmeasured (the whole-line swap copy is
  the first thing to measure), the Time knob shows the free time while synced, and Load
  starts fresh.
- Next scope goes through the supervisor.

## 2026-09-24 — Performance batch: reverb, sequence expression, Perform panel, MIDI learn, recorder (supervisor scope)

- Scope (supervisor, owner-authorized as one batch): Kosta can build, play and record an
  evolving piece in kabl. Record, evidence and the hands-on checklist:
  `docs/performance-batch/README.md`.
- **`reverb`, global, stereo in/out: Dattorro's plate** (JAES 1997, figure 1 and table 2),
  written from the paper, no code copied. Change from the paper: each input side has its own
  diffuser chain and feeds the tank half whose nodes that side's output taps first, so a
  panned source stays on its side early (left-only input: +15.8 dB left in the first 80 ms);
  the halves still cross-feed. Decay 0.3–30 s (RT60; the paper's `decay` gain is applied twice
  per half-loop, so the gain is `0.001^(half-loop / 2T)`; measured within 10 % at 44.1/48/96
  kHz), damping (one-pole in the loop), mix (equal power, exact endpoints, 100 % = send/return),
  pre-delay 0–250 ms (glides ≤ ±0.5 samples per sample), width (mid/side). Controls smoothed
  over 20 ms. History (~0.9 s of lines) carried by `carry_from`. Rejected: Freeverb (mono-summed
  input, a metallic long tail), a room-model selector (out of scope).
- **`seq` expression.** `v1..v8` (0–100 %) and a `velocity` output that holds the step's value
  whether the step plays or rests (the gate alone says rest). `gate_mode` CLOCK (default, the
  old behaviour: the gate is the clock pulse) or LENGTH: the gate rises on the step edge and
  lasts `gate_len` % of the step period. The period is the interval between rising edges,
  accepted when it agrees within 10 % with the interval before it (the delay's rule), so a
  Stop/Run gap or a Restart's cut interval never sets the length, a divided clock works, a
  tempo jump is taken after two agreeing intervals. The first step after load follows the clock
  pulse. A gate still high at the next edge drops for one sample (no merged notes). Stop lets
  the playing gate finish. `MAX_PARAMS` 18 → 28. Old patches: CLOCK and velocity 100 % by
  default, their sound unchanged (legacy tests pass).
- **Velocity to amplitude in the demo** is patched, not built in: envelope × velocity through
  `ringmod` into the VCA's CV (and a small velocity route to the filter cutoff).
- **Perform panel: pins are presentation params on the module they show.** `pin.<param>` =
  order, `pin.transport` on a clock. Like `face.*`: saved in the patch, undoable, never rebuild
  audio (`rack::is_presentation`), gone with their module, so no stale binding can exist. The
  panel edits the real stored base value through the same gesture path as a knob (one undo
  step per drag; routes untouched). Transport buttons send the same runtime commands as the
  clock's face. Bottom panel, fixed 206 px, egui widgets (keyboard focus, both themes),
  independent of rack zoom. Mixer levels name the sequencer/MIDI/oscillator upstream ("from
  Sequencer #3"). Rejected: a separate performance state (duplicate values), named pins (no
  string params; the upstream name identifies them).
- **MIDI CC learn.** Mapping `cc.<param>` = channel × 128 + CC, same presentation rules.
  Absolute 7-bit CC only; continuous params only. One CC drives one param (learning takes it
  from another). Soft takeover: a mapping moves its param only once the hardware is within 1.5
  steps of 127 or crosses the value; any other change to the value (mouse, undo, load) drops
  the pickup. Pending pickup shows the direction and target. CC messages on one mapping less
  than 1 s apart are one undo step. The MIDI input is chosen at runtime in the panel (or
  `--midi`); a switch releases every voice. Notes still go straight to the audio thread; CC
  goes to the UI thread only.
- **Recorder.** The callback pushes the exact frames it gives the device into a bounded
  `rtrb` ring (4 s) only while recording; a writer thread writes 32-bit float WAV at the device
  rate and checkpoints the header every 0.5 s (a killed process leaves a readable file). A
  callback that finds no room drops that callback's frames and counts them; such a take is
  renamed `*-INCOMPLETE.wav` and reported. Stop and app exit (drop) finalize. Write errors stop
  the take and show. Runtime only, never in the op log. Takes go to `recordings/` (ignored).
- **Engine: voice-rate chains no `midi.in` reaches run once.** They played identical samples in
  all 8 voices. Now they compile to one global instance; the voice average of identical lanes
  is exactly that lane, so renders are unchanged (every existing test passes). A module that
  switches (a MIDI cable added) carries state from voice 0 / into every voice. Median callback
  of the demo at 64 frames: 84 → 35 µs.
- **Callback timing in the app.** `--rate`/`--frames` ask the device for a rate and a fixed
  buffer; the status bar (and `KABL_STATS_FILE`) shows worst, over-half and late callbacks.
- Measured (i7-13700H, release): offline whole-callback worst ≤ 22 % of budget at 48 kHz,
  61 % at 96 kHz / 64 frames. Real device: 48 kHz 64 and 256 frames 0 late; 96 kHz / 256
  frames 2 late of 9104 (scheduling stalls of a normal-priority thread, the same callbacks take
  35–150 µs offline); 96 kHz / 64 didn't run on this PipeWire setup. Real-time priority for the
  audio thread is the fix, not done here. Pi 4 unmeasured.
- Demo `patches/performance` (112 bpm, E minor): bass and arp sequences (8 against 7 steps)
  with velocity and LENGTH gates, a drone pad, a MIDI lead (a 4-input mixer as ×4 gain: one
  note is 1/8 of the voice average), delay and reverb on a stereo bus, the bass dry. 12 pins,
  CC 20–29 on channel 1. A 6:07 automated performance was recorded by kabl's own recorder in
  the real app (virtual MIDI controller + real clicks), peak −4.1 dBFS, no lost frames.
- Not built: relative encoders, NRPN, MPE, MIDI clock/transport mapping, 14-bit CC, named pins,
  a device-specific mapping, multitrack or normalized takes, real-time thread priority.

## 2026-09-24 — Performance batch follow-up (owner-authorized, before the hands-on review)

- Record: `docs/performance-batch/README.md` ("Follow-up"); first-play guide:
  `docs/performance-batch/TOMORROW.md`. The batch stays **built, not approved**.
- **Pin labels are text metadata, not params.** `Op::SetLabel { id, key, text }` and
  `PatchState.labels` (serde default, skipped when empty), schema v3; v1/v2 files load
  unchanged. Removing a module removes its labels, its inverse restores them. Rejected:
  encoding text in f32 params; a per-pin struct outside the op log (no undo, no save).
- **Perform panel layout:** compact 138 px cards wrap in rows (the demo's 12 fit at
  1280×800), fixed height with a Taller toggle (egui's resizable bottom panel sized itself to
  its first frame's content, so a user-resizable one wasn't dependable), transport cards in a
  fixed column, move/rename/unpin in a ⋯ menu, long names truncated with hover text.
- **CC undo groups across mappings:** `PatchLog::append_to_group` merges `SetParam`s into the
  newest group entry from the same source (`Source::Midi`); CC messages under 1 s apart on any
  mappings are one step. A pickup exactly at the value writes nothing.
- **`gain` module** (voice rate, −60…+24 dB, 20 ms glide) replaces the demo's ×4 mixer.
- **Output meter:** `PeakTap` (two atomics, `fetch_max` on non-negative float bits, a NaN
  flag) fed per frame by the callback, taken by the UI. Display only; no limiter.
- **MIDI:** an input missing from the 2 s port scan is disconnected with its notes released and
  reconnected when a port with the same base name returns; reconnects and switches reset
  pickup. All notes off in the panel.
- **Recorder:** `create_new` + numbered names, never overwrite; a writer error ends the take
  by itself; failed and lossy takes both become `-INCOMPLETE.wav`; Open folder, Copy path;
  test hooks `KABL_RECORD_FAIL_AFTER`, `KABL_RECORD_RING_FRAMES`; Ctrl+Q quits normally.
- **Single-instance audit:** `compile_per_voice` reference; identical output on the covered
  shapes; defined transition: per voice → one instance continues voice 0. Delay-slot carry got
  the same voice-0 fallback as module state.
- **Callback misses:** execution, arrival, xruns and actual sizes are measured separately. The
  scheduling hypothesis was confirmed: without real-time priority, arrival was late up to 3691
  times per ~70 s and 48 kHz / 64 frames underran 1899 times; with it (requested once from the
  first callback via `audio_thread_priority`/rtkit; cpal's own promotion skips PipeWire's ALSA
  plugin), 0 late and 0 xruns at 48/256, 48/64 and 96/256. 96/64 doesn't run here and is
  reported as stalled. New dependency: `audio_thread_priority` 0.38 (MPL-2.0, D-Bus).
- **Soak:** 32 min at 48/256 with recording, CC, notes, swaps, transport, save/load, unplug:
  0 late, 0 xruns, flat memory, 1–2 live graph allocations, ten complete takes, 0 notes held.
- Review setting: 48 kHz / 256 frames, RT on.

## 2026-09-24 — Performance batch closed (owner approved hands-on)

- Kosta tested the performance batch and its follow-up hands-on (controller, sound, recording):
  "everything works amazingly, its perfect." The batch is closed. Record:
  `docs/performance-batch/README.md`; guide: `docs/performance-batch/TOMORROW.md`.
- The limits listed there stand as accepted: one MIDI input at a time, absolute 7-bit CC
  only, stepped controls not learnable, 2 s unplug detection, peak-only meter, real-time
  priority depends on rtkit, 96 kHz / 64 frames unsupported on this PipeWire setup, Pi 4
  unmeasured.
- Next scope goes through the supervisor.

## 2026-09-24 — Composition + Motion batch: banks, launches, cues, synced LFO, macros, MIDI buttons (supervisor scope)

- Scope (supervisor, owner-authorized as one batch): Kosta can develop a piece through
  sections while playback continues. Record, evidence and the hands-on checklist:
  `docs/composition-batch/README.md`; the launch rules were written first, in
  `docs/composition-batch/design.md`.
- **Banks are params, bank A keeps the old names.** `seq` has banks A–D: bank A is `p1`…,
  `g1`…, `v1`…, `length`, `gate_len`, `gate_mode` (plus new `r1..r8`, probability); B–D are
  the same names prefixed `b.`/`c.`/`d.`. An old patch is bank A with no migration and no
  schema bump; its routes, pins and CC maps keep naming what they named. Every bank param is
  a real target, and its name carries its bank (the UI labels it `C · P3` outside the face).
  Rejected: a separate bank table (second storage model, new op + migration, routes could not
  target it); one param set copied in and out on switch (inactive banks not editable, targets
  silently change meaning). `MAX_PARAMS` 28 → 143; per-step params now live in a vector
  built at compile time (no per-block 143-entry initialisation).
- **Edit bank is a view choice** (per sequencer, not saved, not undone; default: the playing
  bank). The face, advanced area, drawer and module menus show the edit bank only. Inspecting
  a control in another bank (route, pin, mapping) switches the edit bank to show it, never
  launches. A route into a bank that is not on the face plugs into that bank's EDIT tab.
  Face choices are shared by the four banks (stored under bank A's names).
- **Playing bank is runtime state** carried in the sequencer; a fresh graph (startup, Load)
  starts on the saved startup bank (`bank`, an ordinary undoable param). Bank copy/clear are
  one Group each; names are labels (`bank.a`…).
- **Direction** (module-wide, like transpose): FWD, REV, PEND (endpoints once per turn).
  **Probability**: one xorshift draw per advance, seeded by module id at compile, reseeded on
  a reset edge, carried through swaps; a rejected step is a rest.
- **Launch engine.** Clocks count pulses per epoch (a Restart pulse starts a new epoch at
  tick 0). `PatchEngine` keeps at most one pending launch per sequencer (a new one replaces
  it) outside the graphs, so swaps neither lose nor replay it. When a clock starts the
  boundary pulse, the engine arms the sequencer with the pulse's sample offset before the
  sequencer runs (clocks are scheduled first); the sequencer switches on its first own clock
  edge at or after that sample, so divider phase is kept and no edge is invented. Stop turns
  a pending launch into a selection (armed, played on Run); launches while stopped are
  selections; a Restart pulse lands pending launches; Load drops them. Commands go through an
  `rtrb` queue as fixed-size `Command`s (unboxed: the audio thread must not free).
- **Cues** are a `cues` module (no audio) holding up to 8 cues as presentation params
  (`cue<N>.*`) and labels. A cue: explicit reference clock (the first clock at creation,
  changeable), timing (default next bar), a bank or Keep per sequencer. Deleting a module
  removes the cue entries and launch settings that name it in the same undo step. Rejected:
  cue data on the clock (deleting the clock would take the cues).
- **Synced LFO**: `lfo` gets `clock`/`reset` inputs, `sync` (FREE, 1/16 … 8 bars) and
  `phase`. Tempo by the delay's interval-agreement rule; each edge gives the target phase and
  the error is spread over the next pulse at most ±50 % of the synced rate (glides, never
  jumps); f64 phase while synced; the last tempo is held when the clock stops. FREE is
  sample-identical to the old LFO.
- **Macros**: a `macro` module, four 0–1 knobs → four CV outputs, 20 ms glide, names as
  labels. They reach destinations only through ordinary routes (no second assignment engine).
  `MAX_OUTPUTS` 3 → 4.
- **MIDI buttons**: `btn.<action>` = channel × 128 + CC on the module the action belongs to.
  Fire on low → high (≥ 64) only; releases and repeated highs do nothing; no pickup; a
  0.5 s guard after every (re)connect only records button states. A CC has one use: learning
  a button clears continuous mappings on that CC and the reverse.
- Not built (out of scope): song timeline, cue chaining, parameter snapshots, swing, MIDI
  clock, relative encoders, drawn waveforms.

## 2026-09-24 — Sound palette batch: palette modules, keyboard expression, patch library (supervisor scope)

- Scope (supervisor, owner-authorized as one batch): distinct playable voices. Record,
  evidence, limits and the hands-on checklist: `docs/sound-palette-batch/README.md`
  (+ `CHECKLIST.md`, `PATCHES.md`); the keyboard rules were written first, in
  `docs/sound-palette-batch/keyboard.md`. **Built, not approved**; Composition + Motion is
  still separately waiting for its review.
- **Modules:** `osc.va` gains PW, fine, unison 1–4 and band-limited sync (defaults are the
  old oscillator sample for sample); new `noise`, `filter.ladder`, `chorus`, `drive`. Drive
  is ADAA-only (no oversampling): measured 6–10 dB less on the worst alias; reported as a
  limit rather than hidden. Rejected: a 3-tap chorus (notched the wet 10 dB at 100–200 Hz).
- **Keyboard on the audio thread, settings on the `midi.in`.** One `Keyboard` per
  `midi.in` inside `PatchEngine`, outside the graphs, so swaps neither lose nor replay a
  key; mode/priority/glide/glide time are ordinary params of that module (saved, undoable).
  The face names all four settings in one line under the keys, so it is explicit whose
  settings they are and what is off the face. Rejected: global keyboard settings (a patch
  with two keyboard chains needs two behaviours); the UI thread's `VoiceAllocator` (a swap
  could split a key from its voice).
- **MIDI:** notes, CC 64, 120, 123 → `KeyEvent` → `rtrb` → `engine.key()`; those CCs never
  reach MIDI learn. All notes off, disconnect and port switches send `AllOff`.
- **Per-voice noise.** A noise chain whose every consumer is a MIDI voice chain now runs per
  voice (chords add in power); one that also feeds an unvoiced path stays one lane-0
  instance so that path keeps its level. Before, noise feeding a per-voice VCA was one
  shared stream (+6 dB per doubling). Rejected: voicing every chain upstream of a voice
  (deterministic chains would only cost CPU), and voicing a noise with mixed consumers
  (its unvoiced path would become a −9 dB voice average of independent streams).
- **midi.in face:** 6 units wide (was 5; the three-option selectors with LEGATO/ALWAYS need
  the width), outputs in a row on a plate like other modules, overflow to the advanced area.
  Wider panel shifts the packing of patches that had a module flush right of a `midi.in`
  by one unit; nothing else moves.
- **Patches as data built by code** (`crates/ui/tests/sound_palette.rs`), like the earlier
  demos. Gains set from a measured headroom table (6-note chords near −4 dBFS peak). The
  lead's gain into its drive lowered 20 → 11 dB after the matched-level drive comparison
  showed the drive clipping a +3 dBFS input. The piece patch uses layer faders because every
  `midi.in` hears every key (zones are out of scope), a −4 dB master trim, and cues for the
  sequences.
- **Evidence from a cloud container**, not the laptop (no sound card, no ALSA sequencer, no
  rtkit, ~2.1× slower VM with host stalls). Added test hooks: `KABL_MIDI_PIPE` (a fifo
  stand-in MIDI port through the same handler), drive.py `wait`/`goto`/`KABL_APP_LOG`. The
  dense piece at 48 kHz / 256 frames had late callbacks and xruns there, and twice the
  PipeWire-ALSA stream stopped calling back after an xrun burst; the take was recorded at
  512 frames (the recorded audio doesn't depend on the callback size). Whether the stall can
  happen on the laptop is unknown and is on the checklist. The Composition 3–5 ms watch
  item stays open, unexplained.
- Follow-up candidates (not done): compile a chain driven only by a mono `midi.in` once
  instead of per voice (the piece's largest single cost); recover a stalled audio stream.

## 2026-09-25 — Product direction clarified; continuation roadmap proposed

- Kosta requested the supervisor audit current code/state, research existing synths and
  libraries, and prepare sequential deliverables for fresh agents he starts in separate
  containers. The supervisor checks returned evidence; only Kosta approves hands-on.
- Confirmed priority: **shape sounds quickly**, for **musicians new to modular**, while
  retaining evolving Tangerine Dream-style performance and conventional MIDI production.
  Linux and REAPER come first. Ease of learning/use is the intended differentiation.
- Performance baseline is Kosta's laptop (ThinkBook, i7-13700H). Pi was an example, never a
  requirement. Broader hardware efficiency is desirable when feasible, not a Pi release gate.
- Creator goal includes reusable composites **and** new code/DSP/behaviour, with custom
  light/dark images and chosen control/jack placement and size. Composite-only support
  must not be presented as fulfilling the complete creator goal.
- Research and proposed order: `docs/PRODUCT-PLAN.md` and
  `docs/product-research/RESEARCH.md`; execution/report contract:
  `docs/product-research/AGENT-WORKFLOW.md`; first proposed brief:
  `docs/product-research/briefs/D01.md`.
- The order, automation-slot design, composite persistence/compilation and code-runtime
  candidate are supervisor recommendations, **not owner decisions or implementation
  authorization**. Technical selection belongs to runnable proofs in the relevant batch.
- No product code changed or new hands-on/build evidence collected. Composition + Motion
  and Sound Palette remain built/merged and separately awaiting Kosta's review. Existing
  unexplained callback spike and cloud stream-stall observations remain open.

## 2026-09-25 — D01 Find, play and save a sound (owner-authorized batch)

- Scope: Kosta authorized D01 as a whole on 2026-09-25 and explicitly deferred the pending
  Composition + Motion and Sound Palette hands-on reviews (his laptop is away for a few days);
  neither review is approved by this. Record: `docs/find-play-save/README.md`. **Built,
  awaiting Kosta's review.**
- **A sound is a patch directory; browser metadata is an optional `sound.toml` beside the
  log.** Name, category, tags, description and how it plays (keys/sequence). The op log stays
  the only musical state, and every old patch directory still loads (a missing `sound.toml`
  falls back to the directory name and reads keys/sequence from the patch). Rejected: a
  library database or index file (a second source of truth that can drift from the
  directories), tags inside the op log (not musical state, would enter undo).
- **Identity is the directory** (`factory:<relative path>`, `user:<dir name>`), never the
  display name. Rename rewrites `sound.toml` only, so favorites and recents survive a rename;
  a new save's directory is a slug of its name with `-2`, `-3`… when taken. User names are
  unique case-insensitively (Save As offers "Replace it", Rename refuses); factory names never
  block a user name. Rejected: name-as-identity (a rename breaks favorites; two similar
  names collide on disk).
- **Categories are a fixed small vocabulary** (Basic, Bass, Lead, Pad, Strings, Wind,
  Percussion, Piece, Study); tags are free words. **Keys/Sequence** come from the patch
  (`midi.in` present / `clock` present), so a user save is classified correctly without
  asking; a piece with a keyboard shows both.
- **Locations.** Factory: `KABL_FACTORY_DIR`, else `<exe>/../share/kabl/patches` (the
  package layout), else `$XDG_DATA_DIRS/kabl/patches`, else the source checkout (development
  builds). User: `KABL_USER_DIR`, else `$XDG_DATA_HOME/kabl`, else `~/.local/share/kabl`
  (`sounds/<dir>/` and `library.json` for favorites/recents). `packaging/linux/package.sh`
  makes a relocatable `bin/` + `share/kabl/patches` tree and tarball. Rejected: `~/.config`
  (sounds are data, not configuration), embedding factory patches in the binary (hides them
  from users who want to read or copy them; the files are the documentation).
- **User saves are staged and swapped.** Write a complete `.name.new/` beside the target,
  read it back and require the same state, then rename target → `.name.old`, `.new` →
  target, remove `.old`; any failure before the second rename leaves the old sound intact,
  and the next scan finishes or undoes an interrupted swap. Metadata-only changes go through a
  temp file and a rename. **No fsync**: survives process crashes and failed writes, not
  necessarily power loss (documented). Factory directories are never written (Save becomes
  Save As; the advanced folder save refuses a factory path).
- **Load = parse + compile first.** `library::read_patch` loads the log and compiles it
  before anything is replaced, so a malformed or uncompilable patch leaves the working sound
  and its unsaved edits alone. A browser load is a fresh graph (existing `fresh` semantics).
- **Unsaved = `PatchState` differs from the state last opened or saved.** Undoing back to
  it is clean again; the audio-rebuild flag and runtime state (transport, edit banks,
  previews) never count. Open, New and quit (window close, Ctrl+Q) ask Save / Don't save /
  Cancel; Save on a factory or new sound goes through Save As and then continues; a failed
  save keeps the question open with the reason. Rejected: a counter of log entries since the
  save (coalescing edits the last entry in place, so the count can lie in both directions).
- **Audition goes through the engine's keyboards, bounded on the audio thread.**
  `Command::Preview { notes ≤ 4, velocity, blocks }` / `PreviewStop` on the existing UI →
  audio command queue; the engine presses the notes and releases them itself after the block
  count (capped at 10 s), on Stop, on a new preview, on All Notes Off / MIDI disconnect /
  port switch, on Load (fresh graph) and when the window loses focus (the UI sends Stop).
  **Per-source key ownership**: two 128-bit masks (controller, preview); a key-up from one
  source is held back while the other still holds that key, so a preview never cuts a key
  the player holds and the reverse. Sustain applies to preview keys like any released key
  (the pedal holds them; pedal up releases). Rejected: sending the preview through the MIDI
  note queue from a UI timer (the UI thread would own the note lifetime; a stalled UI leaves
  a note stuck), and a separate preview voice path (would not be the sound the user plays).
- **Pieces open stopped.** A browser load of a patch with a clock stops its clocks before the
  graph is sent (UI thread, before the audio thread sees it); **Start/Stop** send the existing
  transport Run/Stop to every clock. `--patch` launches and the advanced folder Load keep the
  old behaviour (clocks run).
- The old toolbar path field moved into the browser's collapsed "Patch folder (advanced)"
  section (Load folder / Save to folder). The toolbar shows the document name with a ● when
  unsaved, Save and Save As. At 1280 wide the document name is 100 px (truncated, full name
  on hover) so the toolbar keeps its existing tools.
- Not built (out of scope): delete for user sounds, import/export, D02 explanations.

## 2026-09-25 — D01-R1: saving safety repairs (owner-authorized repair task)

- Scope: `docs/product-research/briefs/D01-R1.md`, run in parallel with D02 on its own
  branch/PR. Record: `docs/find-play-save/repair-1/{REPORT,REVIEW}.md` (fresh reviewer
  subagent, final recheck at b579fb3). D01's owner checklist,
  Composition + Motion and Sound Palette reviews stay pending.
- **R1 — a replacement belongs to a name.** Both supervisor concerns reproduced at 58e6622
  (`repair-1/evidence/repro-before.txt`). The Save As collision offer stores (sound id, the
  name that collided) and is dropped, with its message, as soon as the name field says
  something else; `Library::save` also refuses a replacement whose target is not called the
  saved name (`ReplaceMismatch`), and Save in place keeps the library's own name. Rejected:
  re-resolving the typed name at click time only (the button would still be on screen next
  to a name it doesn't apply to).
- **R2 — folder saves are staged.** `library::save_folder` writes and reads back the patch in
  `<dir>/.kabl-save/`, then replaces `meta.toml`, `checkpoint.json` and `log.jsonl` (the
  authoritative file last), moving each old file into the staging directory; a failure puts
  them back and removes files the save added. A `kabl-staging` marker (writing → replacing →
  done/undone) lets `repair_folder` (run on every folder open/save) act only on kabl's own
  staging: a save whose new log is in place (the log moves last) stands, any other
  `replacing` save is rolled back, other phases only clean up. The reviewer found that
  judging "complete" by the presence of `log.jsonl.old` deleted a completed save killed
  during cleanup; fixed by the `done` phase and the staged-log rule. Only those three files are touched, so a user's folder
  keeps its other contents. Rejected: reusing the library's whole-directory swap (it would
  move the user's other files), and writing in place with a backup of the log only (meta and
  checkpoint would be left changed after a failure while the message says nothing changed).
  No fsync, no multi-writer protection (unchanged, documented).
- A user-library save first settles an interrupted swap, so a retry can never clear the
  only saved copy (reviewer finding).
- Failure messages say "Nothing was overwritten" only when every step was undone; a failed
  restore (`LibError::Interrupted`) says where the old files are instead.
- Fault injection for tests and real-app evidence: `library::fail_saves_at` (thread-local)
  and `KABL_SAVE_FAIL=<stage>` (`staged`, `replace:dir`, `replace:<file>`).
- A window-manager close while a dialog is open keeps the dialog and says so (before, the
  close was silently ignored). Verified in the real app with openbox + `wmctrl -c`.

## 2026-09-25 — D02: musical controls that explain themselves (owner-authorized batch)

- **Scope.** `docs/product-research/briefs/D02.md`. It ran in parallel with D01-R1 on its own
  branch and PR, and was integrated after D01-R1 merged.
- **Record.** `docs/musical-controls/{README,CHECKLIST,REPORT,REVIEW}.md`. REVIEW covers the
  fresh reviewer subagent, a recheck at e60300c, and a recheck of the combined result.
- **Owner review.** Pending.
- **Explanations read the current graph every frame.** Macro destinations are the actual
  cables leaving that macro output. The only authored text is per module kind and parameter
  (`help.rs`), and it is never keyed by a card label. Signal jacks are followed one hop, at
  most 24 rows. The signal-path search is bounded at 512 modules, and past that limit it
  says "not worked out" instead of claiming there is no path.
  - Rejected: authored per-patch explanation lists, which drift from the patch.
  - Rejected: a full graph walk.
- **Show reuses the rack's reveal.** It sets the inspected knob and uses the transient
  expansion, flash and pan. An off-face control is shown without writing `face.*`.
  - Rejected: temporarily changing the saved face.
- **Back restores a view snapshot**: pan, zoom, inspection, selection, expansion, edit bank
  and the Perform panel. It is not an undo step, because navigation is not a musical edit
  (U18).
- **An explanation is tied to its editor.** Each editor gets an id from
  `PatchEditor::instance()`, and opening another sound closes the explanation.
  - Rejected: adding a reset to `browser.rs::replace_patch`, a file D01-R1 owned during the
    overlap.
- **Base and modulation are kept apart.**
  - The explanation describes the stored base, the routes that add on top in knob travel,
    and the one clamp.
  - Reach is labelled "configured, not measured".
  - A macro route's value is given only at the macro's stored position, and is labelled
    "this route alone" when other routes also move that control.
  - It says a MIDI CC writes the base value and is not a modulation source.
  - No instantaneous values (no telemetry yet) and no host automation (D08).
- **Escape order.** An active drag goes first, then choose mode, MIDI learn, a text field, a
  dialog, a popup or menu, and only then the explanation. egui clears a field's focus on
  Escape before the frame runs, so the end-of-frame state decides.
  - Fixed on the way: an ended Perform card rename kept keyboard focus, which blocked undo
    and Escape. A rename now commits when you click elsewhere.
- **Old patches.** A mixer route stored under the pre-rename `level` resolves to Level 1, as
  the compiler does (`routing::reaches`). This applies to both the explanation and the
  drawer.
- **`ModuleInfo.explain`** was checked against every module's code and left unchanged. The
  ring modulator's use as a depth control, and ladder self-oscillation, are documented in
  `help.rs`.


## 2026-09-25 — D03 cloud engineering authorized; owner reviews deferred

- After D02 merged, Kosta asked: "Shall we go to D03 (we don't have laptop for ~2 days, so untill then let's make as much as we can)".
- Proceed with one D03 implementing agent. Brief: `product-research/briefs/D03.md`;
  launch: `product-research/briefs/D03-LAUNCH.md`. Internal increments are not approval
  gates. This authorizes D03, not automatic implementation of the remaining roadmap.
- D01/D01-R1, D02, Composition + Motion and Sound Palette hands-on reviews remain pending.
  D00 is not complete. Laptop absence does not prevent bounded cloud engineering.
- Verified starting master is 4eb410465a34fc47fadd35a807fb649ecfa2bad2 (D02 merge, PR #3).
  It contains D01-R1 and the tested/reviewed product code at 4b478fd. Checked test logs
  total 479 passed, 0 failed, 15 ignored; clippy clean. Supervisor did not rerun tests or
  duplicate the full review.
- Supervisor-scoped D03: one bounded selected signal, cautious observation-led diagnosis,
  one reversible comparison reference and exactly three optional listening recipes.
  Comparison restores must preserve working edits/history; recipes do not silently replace
  the current document. Inspection must respect buffer reuse and graph/selection identity.
  These are the issued implementation constraints, not claims of implemented capabilities.
- The D01-R1/D02 parallel exception ends. Continue sequentially and finalize the next brief
  against D03's actual results. No automatic D04 start.
- Existing cloud dropouts/xruns, Composition spike and Sound Palette stall are not resolved
  by this authorization. D02's reported VM-artifact disposition defers laptop checking; it
  does not establish a root cause.

- Follow-up owner request: "We should also have logging, with production only having above D, right? This would make stuff easier to diagnose". D03 includes operational logging, separate from PatchLog: release defaults to INFO/WARN/ERROR, DEBUG/TRACE available by explicit runtime override, bounded rotating local files and bounded event buffering. Formatting/writing stays off the audio thread. Exact backend and retention values are routine implementation choices; no analytics service or automatic uploads.

## 2026-09-25 — D03: signal inspection, silence aid, comparison, recipes, logging (implementation rationale)

Implementation choices inside the authorized D03 brief. Not owner approvals. Record:
`signal-inspection/README.md`, design note `signal-inspection/design.md`.

- **Tap inside the schedule.** The selected output is read right after its module's
  `Step::Process`, from that instance's own buffer, before `coalesce_buffers` can hand the
  slot to anything else. Rejected: reading a physical buffer after the block (its content is
  whatever reused the slot), and pinning the tapped buffer (changes buffer lifetimes and
  forces a recompile per selection). The tap only reads; renders are bit-identical with it
  on or off (`tests/probe.rs`).
- **Selection is a runtime command, not a recompile.** `Command::Inspect(ProbeTarget)` on the
  existing bounded queue; `PatchEngine` resolves it in the graph it measures (a linear pass
  over instances, done when the target or the measured graph changes — the same moment
  `carry_state` already walks the graph). The graph fading in is measured; the old one stops
  collecting.
- **Voices kept apart.** One lane per voice instance (up to 16), aggregated in the UI by max
  level, summed edges and per-lane last values; never averaged. The voice → global average is
  not the tapped signal and is not presented as one.
- **Staleness by token and graph generation.** The UI counts rebuild attempts; a report names
  the generation it measured. A failed compile or a topology change raises a floor; parameter
  edits keep it, so a meter keeps moving during a knob turn (labelled "previous version while
  the edit compiles"). Rejected: invalidating on every rebuild (the inspector would blank
  during every knob gesture, i.e. during the recipes' main actions).
- **"Why no sound?" is a pure function** of the patch, the compiled output module (the last
  `out` in schedule order, now exposed as `CompiledPatch::output_module`), reported transport
  state, the output meter and accepted tap reports. It runs only while open. A held gate is
  not reported as a missing trigger; a CV at 0 is not called "signal present".
- **Comparison = capture + restore as one undo step.** The brief allowed this form. Restore
  appends one `Op::Group` computed as a difference and verified to reproduce the reference
  exactly; Undo/Redo are the A/B. Rejected: an audition toggle over a hidden second document
  (needs edit blocking on every rack, Perform and MIDI path, and a second save target), and
  rebuilding from bare state (would lose real history). Like any edit, a restore replaces the
  redo tail; the confirmation says so when there is one.
- **Recipes on factory patches.** Two new teaching patches (`patches/recipes/*`, generated by
  `write_factory_library` from `recipes.rs`) plus the existing Interlocking Sequences.
  Targets are ids with kinds (routes by endpoints); a mismatch is shown, never guessed. A
  recipe is bound to the editor instance it opened; another open detaches it. The recipe
  captures a comparison reference of its starting patch (stated in the panel). Recipe text
  is compiled in: no recipe file format or framework, and nothing in the learn crate.
- **Logging backend.** `log` 0.4 facade (MIT/Apache-2.0, already a transitive dependency)
  plus a ~300-line backend in `kabl-standalone::applog`: bounded `sync_channel(1024)`
  (drop and count), one writer thread, `kabl.log` rotated at 1 MiB, 3 kept (4 MiB cap),
  failures counted and shown in the status bar ("Log ⚠"), 500 ms shutdown wait. Rejected:
  `env_logger` (synchronous stderr), `tracing-appender` (time rotation only),
  `flexi_logger` async (neither bounds nor counts drops). Other crates' records are capped
  at WARN unless TRACE is asked for, so windowing chatter does not fill the file.
- **Audio side never logs.** The stream error callback counts and moves non-xrun errors
  into an 8-slot queue unformatted; the UI thread logs counts per 10 s (INFO only when
  xruns or late executions happened; arrival lateness alone at DEBUG). The existing
  `eprintln!` in that callback is gone. `KABL_STATS_FILE`'s first line is unchanged; a second
  line adds a 50 µs-bin execution histogram (one relaxed atomic add per callback).

## 2026-09-26 — D03 closeout and D04 authorized, one sequential agent

- Kosta accepted the supervisor's D03-R1 recommendation with "Let's do it" and asked for
  the remaining D03 work and D04 in the same agent. He clarified: "No need for
  parallelization actually, just D03 finish and D04".
- Accepted contract exception: when the bounded stream-error hand-off queue is full,
  its callback may drop the backend-owned message, whose free may take the allocator's
  internal lock. This applies to BackendError on the pinned cpal 0.18.2 ALSA build.
  No broader relaxation of normal audio/control callback safety is authorized.
- Keep the 16-slot bound and error counts. The original D03-R1 proposal remains in
  signal-inspection/design.md as historical rationale; this entry supplies its disposition.
- One assignment: D03-R2 broken-audio-input diagnosis and error-message age clarification,
  then D04 runtime controls without recompilation. Brief:
  product-research/briefs/D04.md; launch: product-research/briefs/D04-LAUNCH.md.
  Internal increments are not approval gates. No parallel work and no D05 authorization.
- Verified master 6404b219837d87da59029390052e62ac6290da1f is Kosta's PR #5 merge and
  retains d21f42b's product code. Later differences are documentation/evidence.
  The supervisor checked merge identity, report, reviewer findings and the remaining
  diagnosis source; did not rerun the workspace tests or duplicate a full code review.
- D03/D02/D01/D01-R1/Composition + Motion/Sound Palette hands-on reviews remain pending.
  D00 is incomplete. The cloud stalls and Composition spike remain unresolved.

## 2026-09-26 — D03-R2 and D04 runtime controls (implementation rationale)

Implementation choices of the authorized assignment; not owner approvals. Record:
`docs/runtime-controls/` (design.md has the full rules), D03-R2 in
`docs/signal-inspection/REPORT.md`.

- **D03-R2 diagnosis from module semantics.** `inspect::needed_inputs` lists, per built-in,
  the input groups that must carry a cable for the stage to pass audio (read from each
  `process`: an unplugged input is silence). A mixer needs any one channel; reverb and chorus
  either side; a ring modulator both. Cv, clock, sync, pitch and reset inputs are never
  needed. A quiet audio tap only suggests an audio-typed upstream input; when none is plugged
  the aid lists audio outputs that feed nothing as a possibility. Rejected: guessing the
  removed cable from the undo log (intent), a generic "inputs with no cable" list (optional
  inputs would read as faults).
- **Error-message age.** The stream-error WARN line prints the last delivered message with
  its age ("taken N s ago, possibly before this interval") instead of pairing it with the
  interval's counts. Rejected: clearing it per interval (then "none" is just as misleading
  when the queue overflowed).
- **One document, a diff to the audio side.** `control::Delivery` diffs the document against
  the state the audio side converges to (`runtime::runtime_changes`, the compiler's own view:
  effective values, aliases, defaults, bypass). Runtime values when only runtime params or
  route amounts changed, else a compile. Rejected: per-call-site runtime commands (every edit
  path — mouse, CC, undo, restore, recipes — would need its own and could disagree with the
  saved patch); a second audio-side patch model.
- **Identity and order.** Module id + kind + param index (or cable id), plus a revision
  counter shared by values and graphs; a graph applies only newer values; one FIFO carries
  both. Rejected: separate queues (a graph could overtake values); an audio-side replay table.
- **Classification.** Every built-in reads its params per block, so everything is runtime
  except `midi.in` mode/priority/glide (the keyboard outside the graph reads them on install).
  Route bypass and all wiring are structural. Generated table: classification.md.
- **Smoothing.** Continuous params the module does not smooth ramp over 15 ms (the old
  crossfade length) in knob travel and end on the compiler's exact value; stepped choices,
  sequencer step data and self-smoothed params are set. A graph that has not played is set,
  never ramped. Rejected: no ramp (a mixer or VCA level jump clicks), ramping everything
  (double smoothing, notes between two pitches).
- **Bounds.** 256-message queue; at most 2 graphs in it; one held graph and one held value per
  target on the control side, retried every UI frame, every CC batch and every 5 ms; past 1024
  held targets a compile; at most 256 messages drained per callback; 32 ramps per graph.
  Refused commands are reported, not retried (late launches land on another beat).
- **MIDI off the editor frame.** Editor, UI state and delivery share one mutex; a control
  thread applies CCs (unchanged `perform::apply_cc`) and retries. The MIDI callback only
  queues and wakes it (no lock nesting). Run/Stop buttons send `Transport::Toggle`, resolved
  from the playing clock on the audio thread; the button guard starts at connect time.
  Rejected: processing in the MIDI callback (lock-order inversion with the sink lock), moving
  CC state out of `UiState` (churn with no behaviour gained).

## 2026-09-26 — D04 review fixes (implementation rationale)

Responses to the independent review (`docs/runtime-controls/REVIEW.md`, R-01..R-06); not
owner approvals. They amend the "Bounds" and "Identity and order" points of the previous
entry.

- **Ramps have no ceiling (R-01).** Each compiled graph allocates its ramp table at compile
  with room for every distinct rampable target, so a restore or undo of many knobs ramps all
  of them as the old crossfade did. Rejected: compiling instead past 32 ramped values (a
  second code path, and concurrent ramps from separate edits could still hit a cap); asking
  Kosta to accept the steps (a fix without tradeoff existed).
- **Commands share the FIFO (R-02).** Launch, cancel, preview, inspect and transport travel in
  `ToAudio`, held behind earlier values and graphs and merged with them by revision, so a
  launch never plays pre-edit bank data and a Restart never uses the old tempo. At most 64
  wait; past that one is refused and reported. Waiting commands are delivered late rather
  than dropped when the audio thread resumes; a "Now" launch then lands later. Rejected:
  sending commands only when nothing waits (a race remains between drain and the command
  queue within one callback).
- **Diagnosis wording (R-03).** A missing audio input is a graph fact; that the stage is
  therefore silent is a possibility (resonant filters and tails keep sounding).
- **Load fences old graphs (R-05).** After a fresh graph arrives, runtime values skip graphs of
  the replaced document.
- **Lock scope (R-04).** Documented as one editor frame's whole logic, file operations and
  port connect included; not moved out of the lock, not measured.

## 2026-09-26 — D04 merged; D05 authorized

- Kosta: "Finished with agent and merged, now we go to D05?" Proceed with one D05
  implementing agent, followed by independent reviewer subagent, fixes and final recheck.
  Internal increments are not approval gates. No D06 authorization.
- Verified master 5e64101486e942649e1bab6fb9f4f79d7fecbb75 is PR #6's merge of
  e866a0e3464d61365efb37208a4ca658759c03f3. Product code matches final reviewed/tested
  58a59340eb9b5278e2bd56ede03107385ce6b5bf. Checked test log totals: 545/0/16;
  clippy clean reported. Supervisor did not rerun tests or duplicate independent review.
- D04 final reviewer reports no remaining blocker, major or acceptance failure. Ramp
  capacity and command ordering concerns were reproduced and fixed. Preserve all review
  history. R-04 latency remains unmeasured; pending-Load stopped-state issue remains.
- D05 brief: product-research/briefs/D05.md; launch: D05-LAUNCH.md in that directory.
  Recovery/device selection and interrupted-recording integrity first; fault testing,
  relevant load/command/lock fixes, then measured mono-chain optimization only if justified.
  A documented optimization deferral is valid. The brief scopes recovery reset behavior:
  preserve documents/accepted values; clear transient notes/actions and resume clocks stopped,
  with an explicit Start. This is the issued recovery contract, not implemented capability
  or a change to ordinary preview behavior.
- D04 media/performance/package evidence from e7dca9a remains historical. D05 must
  establish the merged baseline and final-head recovery evidence. Cloud stalls and the
  Composition spike retain their unknown causes.

## 2026-09-27 — D05 implementation rationale (engineering, not owner approval)

- **Explicit single-flight Retry.** Close old stream and collect its graph ownership on
  one worker, open the selected output muted, and install the current editor document as
  a fresh stopped graph. Wait for callback progress and graph/fade acknowledgment before
  reporting Running. Rejected: automatic loops or a successful stream constructor as
  proof of recovery; reusing a stale graph captured before edits during retry.
- **Session boundary.** Old queues, probe reports, notes and CC pickup are replaced; a
  recording is finalized as interrupted with its prefix and dropped frames, and a new
  take requires Record. Rejected: carrying DSP tails, transport or a continuous WAV
  across a possibly different sample rate.
- **Pending Load.** Preserve the new document's stopped policy and redirect pending
  commands to it across a fade and edit replacement. Rejected: restarting an outgoing
  clock because the pending graph was not yet installed.
- **Efficiency.** Profile current mono/dense/mixed material, then defer reduced lanes:
  no safe eligibility plus repeatable gain was established, and averaging/gain and state
  compatibility would be at risk. A shared VM run is not laptop proof.
- **Known lock/evidence gap.** Backend open/close and recording finalization are outside
  Core; the older browser Save/Open and retry compile still hold it. The current container
  has no physical device or graphical session. These are open acceptance items, not
  owner-approved deferrals; see `audio-recovery/REPORT.md` and `CHECKLIST.md`.
- D04 and earlier hands-on reviews remain pending. Merge and engineering review do not
  provide owner acceptance; D00 remains incomplete. Laptop evidence is still pending.

## 2026-09-27 — parallel REAPER/CLAP proof authorized

- Kosta requested a task for a separate cloud agent while D05 runs in the first agent,
  then requested the launch prompt for the proposed REAPER/CLAP integration prototype.
- D07-P1 is an isolated feasibility proof, not full D07 implementation. Prompt:
  product-research/briefs/D07-P1-LAUNCH.md. Separate branch and draft PR; no production
  pushes to master by the prototype agent.
- Writable paths are only prototypes/reaper-clap/ and docs/reaper-clap-prototype/.
  Existing crates/shared manifests and D05 are read-only. The overseer maintains shared
  status/decisions. D05's current engineering scope remains unchanged.
- Outcome: real engine and actual egui editor hosted in REAPER, note/stereo processing,
  one persistent control, embedded patch state, editor-independent processing and instance
  isolation, with runnable evidence and independent review/recheck.
- Production changes required to make the proof work are reported as precise interface
  requirements; they are not permission to modify D05-owned code or fork the engine.
  Reconcile after D05/D06 before integrating into production D07.
- Framework choice is a tested recommendation, not final owner architecture approval.
  Cloud proof is not laptop/listening acceptance. No D06 or full D07 authorization.

## 2026-09-28 — D06 expressive MIDI and event timing (implementation rationale)

Kosta authorized D06 on 2026-09-28 (launch prompt in this session; supersedes older "do not
start D06" instructions). Engineering rationale only; owner review pending. Design:
`midi-timing/design.md`.

- **Timing adapter: fixed 64-frame latency on an absolute grid.** `engine::timeline::Timeline`
  renders engine block *k* only once host sample `64k+64` is reached, so every event of the
  block is known and the engine sees identical calls for any host partition; output is
  bit-identical and exactly `LATENCY` = 64 frames late. Rejected: splitting blocks at host
  boundaries or events (changes feedback delay, block-rate modulation sampling, ramps and
  random advancement); rounding events to block starts (not sample accurate); 63 frames (the
  theoretical minimum) for one frame less at the cost of unaligned output blocks.
- **Sample-offset events inside `midi.in`.** The keyboard's actions carry the event's offset;
  `midi.in` applies them at that sample (gate, pitch, velocity, bend, wheel) from a bounded
  64-entry list. Params stay block rate: a mid-block velocity/wheel change reaches modulated
  knobs at the next block boundary (the existing grid). Offset-0 events reproduce the old
  outputs bit for bit; 17 factory patches render bit-identical to `bd64165`.
- **Live arrival mapping: one callback period, jitter removed.** Each MIDI message keeps its
  place inside the previous callback period (arrival instant), one period later. Constant
  delay (period + 64 frames, 6.7 ms at 48 kHz/256) instead of 0–5.3 ms quantized jitter.
  Rejected: applying all messages at the callback start (lower mean latency, callback-phase
  jitter). Owner check: whether the feel is acceptable.
- **Identity = (source, channel, key).** A POLY voice is keyed by (channel, key) with a holder
  bit per source, preserving the D01 rule that the controller and the preview share a key's
  voice and release only when both let go. Different channels never share. Sustain is per
  (source, channel); a note is held while any source's pedal on its channel is down (keeps
  D01's "the pedal holds a preview"). Rejected: separate voices per source (would break the
  D01 sharing contract and double level).
- **Routing: a `channel` param per `midi.in` (ALL default).** Starts filter by channel;
  releases, pedal-up, notes off, reset and source loss go to every keyboard, which ends only
  what it holds, so a reroute never strands a note. Default ALL keeps existing layering.
  Rejected for D06: composite routing UI, splits, MPE, per-device sources.
- **Bend and wheel in `midi.in`.** Bend range is a `bend` param (0–24 st, default 2, knob,
  rounded); the wheel is a new `wheel` output, identical on every lane so voice averaging into
  global modules does not dilute it. Both reset on CC 121 (same source/channel), source loss,
  channel change and fresh keyboards; not on notes off/panic. CC 1 still reaches learn and
  mappings, so an existing CC 1 soft-takeover mapping keeps working alongside the wheel.
  Rejected: RPN bend range (not supported), smoothing bend (kept a 14-bit step for exact
  timing), 14-bit wheel.
- **Cleanup scopes.** CC 120/123 end that source and channel (previously everything); the
  panel button and Load remain a panic; a controller disconnect ends only the controller
  (a running preview continues). A full adapter queue drops starting events but turns an
  overflowing release into its source's notes off at the release's time.
- **UI.** Bend and Channel are advanced knobs on MIDI In; the face shows a second summary
  line (`bend ±2 st · ALL ch`); the Velocity jack label is `Vel` so four jacks fit.
- **Verification toolchain.** The laptop has Rust 1.93, whose Clippy flags a pre-existing
  collapsible `else if` in `browser.rs` at the baseline too; strict Clippy was run with the
  1.98.1 toolchain D05 used (installed per user with rustup, default unchanged).

## 2026-10-04 — D07 draft closeout and render-policy limit

The final instrument remains on the dedicated D07 branch. Final source ff11434 has a
separate editor document/action row because actual 1180-pixel embedding overlapped Save,
Save As, Perform and Routing. Existing browser interactions pass; sound/state handlers
are unchanged. Full automation slots and Host/Free synchronization stay in D08.

Explicit CLAP reset clears transient DSP, but tested REAPER offline/online and fresh-process
render policies do not yield identical PCM. Free oscillators advance through silent processing;
host pre-roll/reset timing is plausible but unproven. We preserve failed comparisons and submit
a draft with this engineering gap rather than claim deterministic host render acceptance.
Final package recall and validator evidence identify the final binary; old sound/state evidence
is reused only where the toolbar change cannot affect it. Owner sound/controller acceptance is
still pending. No global installation, merge or D08 work was performed.

## 2026-10-04 — D07 reset telemetry and unchanged product

Fresh-process and serial-offline completed renders still differ. Bounded telemetry establishes
differing start/reset/pre-roll sequences; suppressing framework render-mode forwarding retains
second starts, so restart causality remains unproven. Do not bypass framework render behavior
or add transport/phase synchronization on this evidence. Keep ff11434 product and draft PR.
Final GUI/performance evidence is refreshed; callback lifetime, playback duration, backend
counters and physical latency remain distinct. Owner acceptance and render engineering remain open.


## D08 context checkpoint — 2026-10-04

User authorized D08 and requested durable handover before clearing context. Stable automation/state and initial Host scheduling implemented; acceptance remains incomplete. Retain ordinary render failures and explicitly label provisional serial warm-up policy. Resume details and unresolved risks: `host-production/HANDOVER.md`. No final reviewer, PR, merge or owner approval yet.

## 2026-10-04 — D08 stable automation, host epochs and render policy

Sixteen fixed native lanes persist module ID/kind/parameter identity; pins/macros lead candidates, deletion retires instead of hijacking automation, explicit remapping restores latest document bases. Host playback overlays DSP without patch undo edits. Bank restore payloads carry current accepted bases across coalescing/backpressure; complete browser sessions replace old queues. Rejected graph-index/layout identities and silent reuse.

Host owns clock phase and MIDI/devices; Free/standalone/old D07 remain unchanged. Supported initial bars are4/4, events use existing64frame Timeline. Play/seek/loop establish Host reset epochs; stop releases notes and retains tails, explicit reset clears transients. A processing thread restart alone is not a new Host epoch. Rejected per-note oscillator resets and Free sound changes.

Actual initialized device-closed/no-anticipation rendering matches after one explicitly retained full warm-up per fresh process; ordinary repeats still differ. Earlier constant120/position0 driver failures came from starting Lua before REAPER applied project/audio setup. Rejected reporting a provisional wrong-init comparison as final acceptance. Final source-free bundle maps production binary outside checkout and recalls complete embedded states without factory files. Scripted/virtual input stays labeled; owner checks stay pending.

Independent review found scene/bank ordering, GUI native atomic delay, flush delivery/precedence, duplicate ends, pending retry and native modulation recall bugs; focused fixes and realistic queued/saturation/exported regressions added. Pinned nice-plug still takes a callback Mutex. Allocation guards plus no added locks do not satisfy whole-plugin lock freedom; unsafe bypass/broad framework rewrite rejected, acceptance remains incomplete. Dense two-instance open-editor backend errors are retained separately from callback timing and physical xruns/latency.


## D08 R6 framework boundary investigation — 2026-10-05

The authorized R6 repair investigation found that removing P's mutex alone would leave callback AtomicCell fallback spin locks, an unconditional mutex-backed zero-capacity state poll, retrying native parameter/task queues and an output drain without a fixed budget. Main-thread track-info notifications also compete for P. No unsafe bypass, cache patch or incomplete mutex substitution was shipped. Product remains133fdb89; R6 and engineering acceptance remain incomplete. Preferred alternative is a reproducibly pinned, ISC-licensed strict CLAP profile replacing ownership and handoffs together; a dedicated wrapper is larger and assumes editor/ABI/platform maintenance. Exact source coverage, impact and verification obligations are in host-production/RT-OWNERSHIP.md. Existing owner and render/timing limits remain unchanged.

## 2026-10-05 — D08 strict CLAP profile and callback-owned native cache

Use a retained ISC nice-plug snapshot at exact upstream263b16877d0b0ad30921868338a6df46eadc9a46,
with an opt-in Kabl strict CLAP profile. Checked exclusive plugin/lifecycle ownership,
activation snapshots, scalar tail publication and fixed-budget SPSC output remove the
whole-callback mutex/fallback-lock/state-rendezvous/retrying-queue paths. Generic unsupported
state/task routes reject explicitly; the existing transactional state bridge remains.
A dedicated wrapper would inherit substantially more GUI/ABI maintenance. A mutex-only
change leaves other callback failures, and callback spin/retry replacements are rejected.

Native parameter caches are written only by serialized callbacks. State load publishes
complete recalled controls, with canonical pending getters/editor/state snapshots and
cache epochs guarding DSP gain/mode. Epoch checks alone before native setters were unsafe:
load could commit between check and write. A main-thread native lease would require audio
input deferral or rejection; separate recall publication avoids callback waits and normal
load failures. CC values have separate exact payloads and epochs. GUI producer overflow
is retained off audio to preserve accepted gestures, trading potentially growing producer
memory for bounded callback work. Carry the reproducible vendor patch/manifests and repeat
the documented audit and host evidence on upstream changes. No owner approval is inferred.

## 2026-10-05 — D09 identity-preserving composite projection (implementation)

Composites own private sets of existing leaf module IDs and a bounded parent tree. Public controls/ports are stable numbered aliases of real leaf targets; editable labels and instance identity are separate. The compiler validates ownership/interfaces and compiles the same flat graph in the same ID order. This preserves deterministic feedback back edges, voice reachability, runtime targets, cues, pins and native lanes without a recursive engine or duplicated mutable graph.

`Op::SetComposite` replaces exact typed instance metadata with an exact inverse. Core schema 4 carries it through log replay, seeding and comparison. Host state version 3 permits composites; versions 1/2 remain supported for legacy flat sounds and reject active composite metadata. Grouping and interface edits do not rebuild audio. Projects embed complete leaves and metadata, never a live library path. Immutable package versions create independent instances; publishing never updates other songs automatically.

Duplicates allocate fresh IDs above live and historical reservations, copy pins with fresh order positions, omit CC/button mappings and native assignments, and leave boundary cables unpatched. Same-document external cue/clock references remain unchanged; portable export refuses unresolved dependencies and asks users to include the referenced modules. Packages validate complete candidates before one undoable transaction; failed candidates do not change history or ID counters. Nesting stops at eight levels; signal feedback remains legal, definition ancestry recursion does not.

Kosta selected chronological project Undo on 5 October 2026: independent instance state is required; separate per-instance histories are not required. Undo reverses the latest project transaction regardless of which instance is open. The interleaved A/B/A regression validates independent values and exact chronological Undo/Redo after save/reload. This scope choice is not hands-on owner acceptance.

## 2026-10-06 — D10 stable-ID portable instrument faces

Optional boxed panel metadata extends exact D09 composite snapshots without changing leaf or interface identity. Embedded light/dark PNGs and native editable controls avoid library-path dependencies and labels baked into raster images. Numeric footprint coordinates and 30-point rack width increments provide precise authoring within the existing 340-point height; a new drag canvas or multi-row layout is not required. Apply uses the existing one-step composite transaction and chronological project Undo. Every public parameter and port retains a native fallback.

Validation covers semantic binding kind, selector capacity, finite bounds, footprint overlap, image headers/full decoding and aggregate current-document pixels. Asset names are simple local metadata, never extraction paths; export refuses overwriting existing files. Removing an internal leaf prunes corresponding placements together with exposures, preserving the existing exact inverse. Image preparation and texture retirement remain on UI/control threads, preserving D08 strict callback ownership. No vendor upgrade or dependency was needed.

Kosta's selected V3 sectional color and satin-material direction guides shared built-in rendering and original examples. Fine edges, subtle texture, recessed controls and bundled IBM Plex typography carry the finish while native text keeps labels sharp. The material render is not a reusable asset. MIT OR Apache-2.0 original artwork, OFL-1.1 fonts and ISC framework notices travel with the owner bundle. Physical musical feel, ordinary-render nondeterminism and dense-editor backend/performance limits remain separate pending dispositions.

## 2026-10-09 — Functional cables: step pattern and probability on a cable

Kosta put "cables are instruments" back in scope for 1.0. This entry records what was built, why, and what was rejected. It is implementation rationale; Kosta has not reviewed the sound or the semantics.

**What a functional cable is.** A cable (a signal cable between two jacks, or a modulation route into a knob) may carry a pattern and a pass probability. Both are read against the patch clock: every clock pulse (a 16th note) is one tick. At tick `t` the cable picks step `t % length`, draws once, and either opens at that step's level (0..1) or closes (level 0). The output is the carried signal times the level. A cable with no pattern and no probability is a plain connection, exactly as before.

**Representation.** Ordinary cable params, beside `amount` and `bypass`: `length` (0 = no pattern, 1..16), `s1..s16` step level (absent = 1), `prob` whole-cable pass chance in percent (absent = 100), `r1..r16` per-step chance in percent (absent = 100). The pass chance of a step is `prob × r_k`. A cable is functional when `length >= 1` or `prob < 100`. Rejected: the existing but never written `CableState.steps` / `Op::SetCablePattern`. Files written by earlier builds may hold values there that no build ever read; giving them a meaning would change how an existing patch sounds. Params also give undo, coalescing, save and the runtime-control path with no new op (the op vocabulary is closed). `steps` and `SetCablePattern` stay inert and are left alone.

**Schema v5.** `CURRENT_SCHEMA_VERSION` is 5. No migration: a v1–v4 file has no functional params and loads and sounds the same (`crates/engine/tests/legacy_patches.rs` renders the 22 shipped patches and the two v1 fixtures and compares bit for bit with hashes taken at 2195de0). The bump exists so an older build refuses a v5 file instead of silently playing its functional cables as plain ones. Every save writes 5, as every earlier bump did.

**Clock lock and transport.** The reference is the clock module with the lowest id; with no clock the cable is plain (the editor says so). The node reads the clock's own pulse list (`Clock::block_ticks`, the list launches already use), so a pulse changes the level at its exact sample, and Stop, Run, Restart and host sync follow the clock with no second implementation: Restart starts a new epoch at tick 0, Stop freezes the cable on its current step, a host loop or locate does not reset ticks (the same as `seq`). The test renders the pattern against the clock's visible pulses sample for sample, including restarts, stop/run and host-synced pulses with a loop jump and a stopped stretch.

**Probability.** One draw per tick from a splitmix64 hash of (cable id, tick), uniform in [0, 1); pass when `draw < prob × r_k`. No stream state: nothing to carry across a recompile, editing a probability or a level never shifts any other draw (the same promise as `seq`'s one-draw-per-advance), and a Restart replays the same draws because the tick starts again at 0 (`seq` reseeds on reset for the same effect). Rejected: a per-cable xorshift stream like `seq`'s. It needs carry-over on recompile and a reseed rule, and gains nothing here. Voice lanes of one cable share the cable id, so they draw alike and a chord stays together.

**What closing means by signal type.** Audio: the level is slewed over 1 ms (a hard edge on audio clicks). Pitch: scaling a pitch would transpose it, so a step at 0.5 or more passes it and a closed step holds the last passed pitch (a probability on a pitch cable gives repeated notes, not rests). Everything else (gates, CV): hard edges at the pulse sample. A level between 0 and 1 on a gate scales it.

**Both signal cables and routes.** No restriction was found sound, so both are supported. A route is read once per 64-sample block by the compiler's own rule, so a pulse moves a route's pattern at the next block start (up to 1.3 ms late at 48 kHz); the drawer says so. Sample-exact route changes would need a sample-rate modulation path that does not exist.

**Compile and runtime.** A functional cable adds one `Step::Cable` before its reader and nothing else; a plain cable adds nothing (`plain_cables_add_no_work`). Whether a cable has a node is structural: gaining or losing the first pattern or probability compiles a graph, which the existing crossfade swap makes click-free. Every edit of a cable that stays functional is a runtime value (`RuntimeTarget::Cable { cable, slot }`), set without ramping like sequencer step data; audio cables slew, so a changed level cannot click. Tests prove it on the production path (editor, `control::deliver`, the queue, `PatchEngine`) under `assert_no_alloc`. The node's state (slewed gain, held pitch, last level) is not carried across a recompile: the level is re-derived from the clock's tick, so only a Restart in the very block of a swap can differ.

**Rejected.** A per-cable edge counter on a gate signal (a second implementation of transport and reset, and a reset needs a second wire); a choice of reference clock per cable (nothing asks for it); a divider on the pattern (use a divided clock into `seq`; add when a use needs steps slower than 16ths); stepping with `seq`'s `r` params (cables have their own).

**Morph: undefined in the records, prototyped, not decided.** The records name it ("cables as nodes (depth, step patterns, probability, morph)" in `docs/planning-prompt.md`; "cable node impl, step patterns, probability, morph" in the README; "Historical 'cables as instruments' pattern/morph system" in the product plan) and never define it; the original brief is held by Kosta. Three candidates were put to him (glide between steps, A/B pattern blend, timed transition). On his request all three were prototyped so they can be heard: params `b.length`, `b.s1..`, `b.r1..`, `morph` and `glide_ms` on the cable (runtime values like the rest, no new op, no further schema bump since v5 is unreleased). Morph 0 is bit-identical to the cable without it. The blend takes one draw per pulse against the mixed chance and applies the mixed level, so a half morph is a true in-between and the patterns may differ in length. Timed transition is not a feature: morph is a runtime value, so a ramp, macro or CC drives it. Kosta's choice of what morph means is still open; this prototype is a way to decide, not the decision.

**Morph, 2026-10-10: kept as built, pending his confirmation.** Kosta worked with the A/B blend and glide on Morph Arc ("really nice") and on the promo piece (`docs/promo-demo/`, morphs moved by hand in the real editor) and said it works. He has not named a definition, so this is an assumption: the blend (pattern B, `morph`) and `glide_ms` are the kept behaviour, brought to the same standard as pattern and probability (exact at both ends: morph 0 is the cable without it and morph 1 is pattern B alone, bit for bit; replay after Restart and host transport; runtime edits without a rebuild; undo, save and reload; no allocation; cost in `docs/benchmarks.md`). Timed transition stays a runtime value anyone can drive. Nothing was removed: if he picks differently, the params are unreleased (schema v5) and can change. Open and worth his decision: whether morph should stay a property of each cable or become a separate source that several cables follow, and whether cable params should be mappable to a macro or CC (the promo had to move seven morphs one at a time because only one cable editor is open at once).

**Verification and limits.** See the pull request for totals. Not verified: how the demo patches sound to a person (the clips were checked by analysis, not by ear); a real CLAP host reopen (covered by the save/load round trip, not run in a host); behaviour on the Pi-class reference machine.

## 2026-10-10 — Routes into a cable's own parameters (schema v6)

Kosta's decision, relayed by the overseer: morph stays a value stored on each cable (an A/B pattern blend plus glide, as built), and a shared source moves it the way a macro moves a filter cutoff. There is no "morph source" module. Morph was only playable live if a knob could move it; macros are already CC-learnable host parameters, so a route from a macro into a cable's morph also makes morph automatable from the host.

**What is a destination.** `PortRef::CableParam { cable, param }`, beside `Module` (a jack) and `Param` (a module knob). `param` is `morph`, `prob` (the whole-cable chance) or `glide_ms`. Rejected: encoding it as a `Param` with a cable id in the module field (a module id and a cable id are different spaces; a reused number would silently modulate the wrong thing), and a separate route table beside `cables` (a second place for undo, save, bypass and amount to be implemented; a route into a cable is a cable like any other, so it keeps `amount` and `bypass` and is recorded, undone and listed by the existing machinery).

**Amount.** A fraction of the destination's travel, as for a module knob: a full-scale source at amount 1.0 adds the whole range (1.0 of morph, 100 % of chance, 2000 ms of glide). It is signed; a macro at 0.5 with amount -1 and a stored morph of 0.75 gives 0.25. The sum is clamped to the parameter's range. The default when no amount is stored is the engine's 0.25, as for any route.

**The nesting rule.** A route into a cable parameter is itself a cable, so it can carry a pattern, a chance and a morph of its own, and it can be the target of a route in turn: one macro can gate another macro's reach (a pattern on the route), and a second source can move that route's chance. The compiler enforces two limits and explains each with the fix (`CompileError::CableRoute`):

- A route must not target its own parameters ("cable 10 targets its own morph; a route cannot modulate itself. Point it at another cable or remove it.").
- Routes into cable parameters must not form a loop: following "this route moves that cable" from any route must reach a plain cable ("cable 10 -> cable 11 -> cable 12 modulate each other in a loop. Remove or redirect one of these routes.").

Also rejected, with a named fix: an unknown target cable, and a parameter a route cannot move (the pattern's own steps and lengths are not destinations: a step edit is a gesture, not a signal).

Why a pattern on such a route is allowed: it costs nothing (the route is already a cable and already compiled through the same node), it is musically useful (a rhythmic reach: the macro only moves the morph on some pulses), and forbidding it would need a second kind of cable that the editor, the file and the undo would all have to know. Why chains are allowed but loops are not: a chain has a well-defined order (the deepest route is wired first, so every route's own routes are read before it is), a loop has none; there is no sensible "previous value" to fall back on, unlike an audio feedback loop that the compiler already breaks with one block of delay. The audio-graph cycle rule is unchanged and independent: a route is scheduled as an edge from its source module to the module the target cable ends on, so a source that depends on the cable's own output gets the existing one-block delay for that edge.

A route into a bypassed route is not compiled (nothing reads it), and a bypassed route cannot close a loop. A cable that is only the target of a route (no pattern, chance 100, morph 0) is compiled with a node at its stored values so the route has something to move; with no clock in the patch it stays a plain cable, as every functional cable does.

**What the user hears.** Parameters are read where the cable reads them. Chance, morph and glide are all read once per pulse, so a modulated value is sample-exact at the pulse: the pulse at sample 1037 of a block reads the source at sample 1037 (`Node::process_mod`, `a_moving_source_is_read_at_each_pulse_sample`) and keeps that value until the next pulse. Between pulses nothing changes, even if the source moves, because the pulse is the unit the cable decides on (the same unit as the step it picks). A pulse already running when a block starts keeps what its own pulse read; a node that has just been compiled reads sample 0. This is finer than the per-block rule that a route into a module knob still follows (64 samples, up to 1.3 ms late at 48 kHz). A macro's own output glides over 20 ms, so a macro-driven morph moves smoothly between pulses' readings; a gate or an LFO as the source is read as it is.

**No allocation, no lock; amounts are runtime values.** The cable step holds a short vector of `(slot, source buffer, scale)` built at compile time; the audio path reads it, copies one 64-sample block and allocates nothing (`audio_path_does_not_allocate_with_routes_running_and_edited`). Changing an amount (`RuntimeTarget::Route`) writes the scale in place and ramps it over the usual 15 ms in a playing graph (`the_amount_is_a_runtime_value_not_a_rebuild`); so does an edit of the stored morph, chance or glide of a cable that has routes into it (its node exists either way). Adding, removing or bypassing a route is structural and compiles, as for any route.

**Schema v6.** `CURRENT_SCHEMA_VERSION` is 6. No migration: the log format and every v1-v5 op are unchanged, a v5 file loads and renders as before (`files_saved_before_cable_routes_load_and_render_unchanged`; the engine's golden hashes in `legacy_patches.rs` and the Morph Suite render are bit-identical to the previous head). The bump exists so a v5 build refuses a file with a route into a cable instead of playing its cables without the route. Removing a cable removes the routes into it (and routes into those), and undo restores them all in one step, so a patch never holds a dangling route.

**Composites.** A route into a cable parameter that crosses a group boundary is refused when the group is made (the boundary can expose a port or a knob, not a cable's parameter). Out of scope and unchanged: cues setting macro targets for timed morphs, and any redesign of the cable editor (the sources are added, set and removed from the pattern editor with stock widgets, and the routing drawer lists them with the other routes).

## 2026-10-10 — Schema numbers after the merge with the wavetable work

Master took schema 5 for embedded wavetables (`Op::SetTable`) and host state 4 while this branch had used 5 for cable patterns and 6 for routes into cable parameters. The two meanings of 5 must not coexist, so this branch follows master: **5 = tables (master), 6 = functional cable patterns, 7 = routes into cable parameters (`PortRef::CableParam`)**. `CURRENT_SCHEMA_VERSION` is 7. A file master wrote at 5 loads unchanged (`a_file_master_wrote_at_schema_5_with_a_table_loads_and_renders_unchanged`); a wavetable voice and a patterned cable in one patch survive save and reload (`crates/engine/tests/tables_and_cables.rs`).

Earlier entries in this file say "schema v5" for patterns and "v6" for routes; they describe the branch as first built and are kept as history. Read them as 6 and 7.

**Files from an earlier build of this branch.** Nothing reads the schema number to decide how to play a pattern or a route; the log content is self-describing, so a file an earlier build of this branch wrote at its 5 (patterns) or its 6 (routes) loads and plays correctly in this build. The number only matters to an older reader, and the old numbers cannot be told apart from master's on their own, so there is no migration to write. What is not right is the stamp: such a file still says 5 or 6. A master build (schema 5 = tables) would read a patterns file stamped 5 and play its functional cables as plain cables without refusing it. Re-saving in this build stamps 7. The files in this repository were re-stamped (patterns to 6, `macro-morph` to 7); their logs are untouched and their renders are bit-identical to before the merge. Files saved outside the repository by an earlier build of this branch (Kosta's machine) are not re-stamped; open and save them once in this build if they will be opened elsewhere.

**Host state.** This branch never changed the plugin state version. Master's 4 (tables) stands; patterns and routes travel in the same patch JSON and an older build reads them as plain cable params, as it did before. Not bumped to avoid a second version that no shipped build needs; revisit if a host build older than this one must refuse such a project.

## 2026-10-11 — Wavetable import and table editor

Scope (from the overseer, relaying Kosta): `osc.wt` played only the tables that ship; import and an editor make it a wavetable oscillator a sound designer can use. Usage, formats, limits and measurements: `docs/wavetable-editor/README.md`. Nothing here has been heard by a person.

**Embed, not reference.** User tables stay inside the patch (`Op::SetTable`, schema 5) and the plugin state. A file reference makes the same patch sound different on another machine and in a host project that outlives the folder. Cost: up to 256 KiB per table inside the patch JSON, and one table per edit gesture in the undo log. Bounded by 8 slots, 64 frames and the 2 MiB patch limit. **The schema stays 7**: no new field or op is added, so there is nothing to migrate; the 26 golden renders and the factory bank tests are the proof that existing patches are unchanged.

**Frame size is detected, shown and correctable.** `clm ` chunk, then a multiple of 2048, then one whole-file cycle; the window prints what it chose and a frame-size choice (Auto, 256 to 16384, Whole file) re-reads the file. A multiple of 2048 without a `clm ` chunk is flagged as ambiguous. A chosen length also slices a longer audio file into whole frames (the extra that was allowed); more is not built.

**The editor writes through the ordinary patch path.** Each edit is a `put_table` on the control thread; the engine's existing compile and linear crossfade carry it to the audio thread, and the mipmaps are built off the audio thread. Rejected: a dedicated table channel to the audio thread (a second swap mechanism to keep click-free and allocation-free, for no gain at an edit rate of a few per second). Test: `crates/engine/tests/table_swap.rs`.

**One undo step per gesture, one log entry per gesture.** `PatchLog` merges continuing `SetTable` writes the way it merges knob drags, so a pen stroke that writes a table every 0.12 s leaves one entry. The first edit of a factory table writes a copy to the first free slot and sets the module's `user` in the same `Group`.

**An in-window file browser, not a native dialog (revised 2026-10-11 after review).** A typed path alone was not acceptable for 1.0. The application has no file picker anywhere to reuse. A native dialog (a dependency such as `rfd`) cannot be parented to a plugin host's window reliably (it can hide behind it or block its UI), differs between X11 and Wayland portals, and adds a licence and packaging surface. A browser built from the chrome kit is not modal, behaves the same standalone and in a plugin, and needs no dependency: it lists a folder on a thread of its own, shows folders and `.wav` files only, and keeps the path field as a fallback. The last folder is remembered while the application runs. Dropping a `.wav` on the editor or on an `osc.wt` display previews it as an import, where the host window passes file drops on (standalone). Verified with real input in the standalone window and in REAPER.

**Editing keeps tables inside full scale.** `tableedit::fit` scales the whole table down when an edit passes 1.0, so the 16-bit canonical form never clips. Harmonic bars use a square-root scale so quiet upper harmonics can be set with the mouse.

## 2026-12-20 — Sound references (schema v12)

A patch can hold a reference to a Sound (a factory preset or a user Sound) instead of a copy of its modules. The reference is a `sound` module plus an entry in `PatchState.sounds` (`SoundRef { preset, hash, name }`), set by `Op::SetSound`; a log that holds one is stamped schema 12. The values a player changes on the reference (pinned knobs `k.<inner id>.<param>`, named macros `m1..m8`, `transpose`, `level_db`, `pan`) are ordinary params on that module, so undo, automation and routes treat them like any other knob.

**Why not a composite or a copy.** The op log is the source of truth and a composite is a grouping over flat modules: either would put the Sound's modules into the log, so an edit to the Sound would never reach the patches that use it. The reference keeps only the id and the stored values in the log.

**Expansion is a compile-time pass.** `kabl_engine::sound_ref::expand(doc, &linker)` returns the patch the compiler sees, with each linked Sound's modules and cables under ids `(1 << 62) | (R << 24) | inner`, deterministic so a recompile keeps voices and state. The Sound's `out` becomes a `gain` (exact at 0 dB) and, only when `pan` is set or modulated, a `pan` (its centre is cos(π/4) per side, not unity). When the reference's gate, pitch or velocity jack is cabled, the Sound's `midi.in` is dropped and its gate and velocity consumers read the cabled sources through attenuverters (an unpatched velocity is a constant 1); otherwise the `midi.in` stays and the keyboard plays it. Either way the pitch goes through `sound.pitch`, an internal pitch-typed stage that adds `transpose` (±24 semitones): pitch-typed, so a stepped cable it feeds holds its steps and a route from it keeps its depth, as with `midi.in`. Routes act in normalised knob travel, so a route that lands on a param with another range (the Sound's out level, or the reference's `level_db`, onto the wider `gain`) has its amount rescaled by the ratio of the spans; the result matches the Sound to float rounding, except that the gain lets a level above +12 dB through where `out` would clamp it. The reference module stays, unconnected, so composites that hold it still validate. File reads happen in `kabl_core::sound_ref::Linker` on the control thread and are cached.

**Hash.** `SoundRef.hash` is the SHA-256 of `serde_json::to_string_pretty(state)`, the bytes of `checkpoint.json`, which a `.kabl` file can produce as well.

**What is refused.** A Sound with embedded code or tables, a nested `sound` module, more than one `out` or `midi.in`, or ids at or above `MAX_INNER_ID` is unsupported; a missing or unsupported Sound leaves the silent stub and drops routes into its values, so the rest of the patch still compiles. Preset ids with `..` or absolute paths are refused. The `sound` kind is resolved through the registry fallback, not `KNOWN_KINDS`, so the module list and the UI sweep are unchanged.

## 2026-12-21 — Changed mark and Make local

ORGANISATION.md 5.1: a part follows its Sound, so it must say when the Sound has changed under it, and it must be possible to stop following the library copy.

**One predicate.** `part_card::changed(state, id)` is the only test: a `sound` module whose Sound is found and can be played as a part, and whose current content hash differs from the hash stamped in the part's `SoundRef`. A missing or unsupported Sound is never marked and never re-stamped, so nothing claims a version it cannot read. The card paints a "Changed" chip in its caption row, left of the Keys tag; it means "changed since the piece was saved".

**Three ways to clear the mark.** Re-stamping sets the part's `SoundRef` to the same preset with the Sound's current hash and name; the part's stored values are never touched.
- Saving the piece re-stamps every changed part in one undo step on the main editor, right before the write starts, so the saved state and the file hold the new hashes and the piece is not "modified" after the save. Undo brings the mark back and marks the piece modified.
- "Use this version" (the chip's menu and the module menu) re-stamps one part in one undo step. This is the only way in the plugin, which has no Save; a host saving its project does not re-stamp.
- Make local.

**Make local is a copy plus a re-point, not inlining.** The Sound's file is read and saved as a new user Sound; the part is then pointed at the copy with one `SetSound`, one undo step. Undo points the part back at the library Sound and keeps the copy's file: undo never deletes files. The copy is named "<Sound> (<Piece>)" (owner decision 2026-12-20), e.g. "Afterglow (Balcony)". A clash takes " 2", " 3" (case-insensitive, as user names are compared); a copy of a copy drops the old " (<Piece>)" or " (<Piece>) N" first; the piece is shortened with "…" to stay within 60 characters, keeping the parentheses. With no open document (a new piece, the plugin, a blank name) the piece is "Untitled", for the owner to confirm. It is refused only while a file is read or saved: unlike Insert it needs no open document, so it works in the plugin. If the copy is saved but the part cannot find it, the part is not re-pointed and the message says so.

**The linker forgets on rescan.** The process-wide linker cached every Sound it read for the life of the process, so a user Sound saved again kept linking with its old content and hash. `Library::rescan` (open, save, metadata changes) now clears that cache, without creating the linker if nothing has linked yet. A Sound edited outside the app while it runs is still picked up only by a rescan or a restart.

## 2026-12-21 — FX partition and dry mode

ORGANISATION.md 5.1.1: a Sound's effects form a marked FX partition, and a part can play its Sound without it ("dry"), so a Piece with its own post FX does not stack them.

**Marker.** Each partition module carries the label `fx` (`Op::SetLabel`, text "FX"; `kabl_core::sound_ref::FX_LABEL`). Labels have been saved and hashed since schema v3, never reach the compiler and are not knobs, routes or automation targets, and no factory patch used `fx` before. `fx_modules(state)` lists the marked modules and `Linked.fx` holds them for a linked Sound; `Linked::marks_fx` says whether any is marked.

**FX mode is a param, not a `SoundRef` field.** The mode is the param `dry` on the `sound` module (`DRY`; 1.0 dry, absent or 0.0 full), set with `SetParam` and back with `UnsetParam`, one undo step each. Re-stamping and Make local rebuild the `SoundRef` from preset, hash and name and would reset a field there. `SOUND_INFO` lists no params and the expansion drops parent routes into keys the Sound does not expose, so `dry` is never routable or automatable.

**The check lives in the engine** (`kabl_engine::sound_ref::partition`), because core has no port types. An audio cable into the partition is a cable from a module outside it into an input jack of a partition module typed audio (an input the module does not list counts as audio); routes and non-audio jacks into the partition are modulation and allowed. The dry point is the one output jack every such cable comes from, so parallel sends from one jack are valid. Nothing marked is `Ok(None)`. It is refused when `out`, `midi.in`, `sound` or an unknown kind is marked (`Marked`), when no audio enters (`NoDryPoint`), when audio enters from more than one jack (`DryPoints`), when any cable, audio or not, goes from a partition module to a module outside it other than the out (`Leaves`), and when an audio jack cable reaches the out from outside the partition (`Bypasses`). `has_partition(linked)` is a passing check. A test checks every factory patch that marks a partition; marking the factory Sounds is 5.4 step 9.

**Dry expansion.** With `dry >= 0.5` and a passing partition, the expansion leaves out the partition's modules and every Sound cable from or to them (routes into those cables go with them), and cables the dry point straight to the inserted gain at unity (inner id `PAN - 4`, above `MAX_INNER_ID`). The entry cable's own settings are not carried. A mono dry point reaches both sides through the compiler's mono fallback; a stereo one stays stereo. The Sound's out level and the part's `level_db`, `pan` and `transpose` still apply; a parent route into a partition knob is dropped and stored `k.<partition id>.*` values are kept but ignored. Switching mode changes the module set, so it recompiles and partition tails stop. Full mode, an unmarked Sound and a partition that fails the check expand exactly as before.

**Schema unchanged.** No new op, field or format: the schema stays 12 and nothing migrates.

**Card toggle.** Every playable part's card has a Full / Dry chip at the left of its caption row, 50 px wide so the narrowest card still fits it beside the Changed chip and the Keys tag; the `+N` count moves right of it. A click sets `dry` to 1 or unsets it, one undo step per click, never merged. The chip is greyed, inert and shows Full when the linked Sound has no partition that passes the check, recomputed each frame; a stored `dry` is kept then and applies again once the Sound has one. Missing and unsupported parts show no chip. Use this version and Make local leave the part's params alone, so they keep the mode.

## 2026-12-21 — "Used by" and the factory reference check

ORGANISATION.md 5.1 and 5.3: before a Sound changes, it must be visible what follows it, and the factory presets must not drift from the Sounds they refer to.

**Collected by the scan.** `Library::rescan` already replays every patch's log, so it keeps the part references (`Entry.refs`) at no extra file read. `Library::used_by(id)` filters `entries` for a reference to `id`: direct dependants only, in list order. There is no stored reverse map, cache or file, so the answer cannot disagree with the sound list the user is looking at.

**When it is stale.** Only when the list is: the library rescans on open, save and metadata changes, and has no file watcher. A file added, edited or removed outside the app, or written with "Save to folder" into the user's `sounds/`, shows at the next rescan. The open piece counts once it is saved. An unreadable patch has unknown references and is not listed; its note is shown as before.

**Kind word.** Until presets carry a kind, a patch that runs a sequence is a Piece when its category is "Piece" and a Loop otherwise; anything else is listed by name alone.

**Factory check.** A test compares, for every reference in a factory preset, the stored hash with the current content hash of the factory Sound it names, and fails when the hash differs or the Sound is missing, naming each dependant and the hash to store. A `user:` reference in a factory preset counts as missing. A dependant is updated through its log (`log.jsonl`), which is what the app loads; editing `checkpoint.json` changes nothing. The re-check renders of 5.3 step 3 are not part of it.

## 2026-12-22 — Deleting a user Sound

Owner decision of 2026-12-21, which settles Still open item 2 of ORGANISATION.md: one prompt lists every dependant of the Sound, direct and indirect, with Cancel, Delete all and an Edit button per dependant. "Delete all" replaces the "Delete both" of D3. A Sound nobody uses gets a plain Delete or Cancel. Factory Sounds have no Delete button.

**Files are removed for good.** There is no trash, no copy and no undo, and the prompt says so. What survives is the patch in the rack: when the open patch is itself deleted it stays there as a new, unsaved-anywhere document, and Save asks for a name. Its origin is cleared because a stale one would write the deleted file back, or overwrite a new Sound that took the same id. Undo in the rack can bring back a part whose Sound was deleted; it shows as a missing part.

**Order.** Each dependant is deleted before everything it uses, the Sound itself last (`Library::delete_order`). A failure stops the delete, so what remains still has every Sound it refers to; the prompt then stays open with what was deleted, what failed, whether the open patch was among the deleted, and the remaining list. The exception is two presets that refer to each other: no order is safe for a cycle, and a failure in the middle of one can leave a broken reference.

**Only what was shown is deleted.** The library is read again when the prompt opens and when the delete is confirmed. If the list has changed in between, nothing is deleted and the prompt shows the new list.

**Two files, one id.** On a case-sensitive disk `rope.kabl` and `rope.KABL` get the same id, so a reference to it does not say which file is meant. While any listed Sound has such a twin the whole delete is refused before the first removal, and the prompt names both files.

**The open patch is never changed.** While the patch in the rack, saved or not, has a part on a listed preset, the prompt offers no delete and asks to make the part local, remove it or open another patch. One rule covers an unsaved part, an open dependant, a patch opened by path and the plugin, where the rack is the DAW project's patch.

**What the prompt cannot see.** Patches saved outside Your Sounds and DAW projects are not checked, and a caption always says so. A user file or composite that can't be read has unknown references: it is named as possibly using the Sound and does not block the delete. A saved user composite with a part on a listed Sound is named and kept: its files are not touched, and that part is missing when the composite is inserted. Another window or plugin instance keeps its old list until its next rescan.

## 2026-12-22 — Drum kits in the engine

**Drum kits.** A kit is a `kit` module and one `kit.slot` per drum. Neither is in the catalog; both are silent stubs that the engine expands before compiling, as it does a `sound`. A slot belongs to a kit by a cable from its `out` to the kit's `slots`. The cable carries no audio; any other cable from a slot's `out` is a tap after level, choke and mute, and before pan, and the slot stays in the kit's sum. A slot cabled to two kits is in the one with the lower id. Slots go by module id, at most 24.

**What a slot plays.** A hit: a Sound that can be expanded, with exactly one `drum.pad` and no `midi.in`. Any other slot is silent. The slot writes its notes and velocity switch into the copied pad and adds its tune to the pad's own.

**The sum is not in the strips.** Each slot goes through a `kit.strip` (choke, mute, solo, pan), and the strips' panned outs go two by two, in slot order, into a chain of `kit.sum` modules, two stereo inputs plus the sum so far, which is the compiler's limit of six inputs. No strip reads another strip, so a cable from one slot's `out` to another slot's `level_db` or `pan`, say a kick that ducks the hat through a follower, closes no loop and every slot stays in time. Rejected: passing the sum from strip to strip, which made such a cable a loop, so that the compiler's 64-sample feedback delay could put an earlier slot late in the kit's sum. A slot that ducks itself, or two that duck each other, is a real loop and keeps the delay.

**Choke.** The pads' `mask` jacks form a chain with one bit per slot, exact in an `f32` for 24 slots. Every strip reads the end of the chain, so a choke acts on the sample of the hit. It fades linearly to silence over 5 ms and lasts until the slot's next hit. The chain is always wired, so no edit of a slot's values recompiles.

**A slot that plays another slot can choke late.** Because every strip reads the pads' chain, a cable from one slot's `out` into another slot's pad (its `gate`, `open`, `velocity` or `accent` jack, or its `transpose`) still closes a loop, and the compiler puts its 64-sample delay in it. Where it falls depends on the cabling. The choke of any slot can come 64 samples late, also of slots after both ends of the cable; a choked slot then also loses the first 64 samples of its next hit. When the cable goes to an earlier slot and something else modulates the drum it leaves, that drum itself can come 64 samples late. Accepted, not solved.

**Pan.** Constant power times sqrt(2): exactly 1 on both sides at the centre and 3 dB up at the sides, so a centred slot is its hit bit for bit. The `pan` module stays 3 dB down at the centre.

## 2026-12-22 — Drum kits inside a piece

**A part can play a kit preset.** A `sound` may refer to a preset with exactly one `kit`, any number of `kit.slot`, and no `midi.in` or `sound`; the other rules for a Sound stay. The engine expands in two stages: the part becomes a copy of the preset with its kit and slots, then every kit, inline or copied, becomes the hits of its slots. A kit in a part renders bit for bit as the same kit inline, unless the preset or a hit holds a `noise`, `random`, `arp`, `seq` or `drum.grid`, which the compiler seeds by module id, or a cable with a pass probability, seeded by cable id: the copies have ids of their own. The part's gate, pitch and velocity are the kit's, and the keyboard reaches the kit when the part has the keys.

**Slot jacks and values.** `<slot>` is the slot's module id in the preset, in decimal. The part has the jacks `gate.<slot>`, `open.<slot>`, `velocity.<slot>`, `accent.<slot>` and `out.<slot>`, which act as the slot's own jacks do inline: a cable at `gate.<slot>` takes the kit off the keyboard, and `out.<slot>` cabled to an inline kit's `slots` moves the slot into that kit. It stores `k.<slot>.level_db`, `.pan`, `.transpose`, `.mute` and `.solo` without a pin, in place of the preset's values, and the first three take routes. Changing any of them never recompiles. The note, choke group and velocity switch of a slot belong to the kit: a part sets them only when the preset pins them. The part's own level and pan act on the whole kit; its transpose does nothing, as for any Sound without a `midi.in`. A cable at the jack of a slot the preset does not have is left out of the compiled patch, so a missing preset or slot is silent and the rest plays.

**Ids.** A copied module or cable keeps the id `(1 << 62) | (part << 24) | inner`. What a copied kit or slot brings in gets `(1 << 63) | (part << 40) | (slot << 24) | inner`. So the kit and slots of a preset need ids below 65536, and a part on a kit preset an id below 4194304; past that it is silent. Ordinary parts and inline kits keep their limit of `1 << 38`. No older file changes, since no preset with a kit played as a part before.

**Depth two.** A hit holds no kit, slot or `sound`, and a kit preset no `sound`, so the chain ends at piece, kit, hit, and no preset can contain itself. A slot that names a kit preset is silent.

**The keyboard.** A part and an inline `kit` can hold the keyboard, one at a time: the selected one, else the one that had it, else the first in rack order that plays something. One never does when a cable of the piece ends at its own `gate`, `pitch` or `velocity`, at a part's own `gate.<slot>` or `open.<slot>`, or at the `gate` or `open` of an inline kit's own slot. A kit whose hits are all missing gets it only while selected. Selecting a `kit.slot` does not move it.

**Checks on open.** Opening a patch, editing a composite and the start of the audio compile the document as it plays with every preset missing. A raw document can hold cables at slot jacks and routes into a part's values, which the compiler would refuse; the document's other bad cables are still refused. A preset that does not compile never keeps a piece from opening: see "A broken preset" (2026-12-25). The inspector's played output compiles the expansion that plays, without the broken presets, and a failure there is only a line in its report.

**The kit card.** On the rack an inline `kit` and its slots are one card. Its slots are rows inside the kit's own geometry (`Placed::slots`), so packing, dragging, bounds and hit tests see one card, and the cable that puts a slot into the kit is not drawn or counted. A face has a fixed height, so rows go down in blocks of five and blocks go side by side; all slots get a row, in id order. Every row has its `gate` and `out` jack. `open` shows in the rows with an open note or a cable at `open`; `velocity` and `accent` show in all rows while one of them has a cable or the card's "Vel / Accent" chip is on, which is view state and never in the patch. A jack with a cable always shows. A clock's or macro's stub hangs beside its row's jack, not below it, where the next row's jack is. A slot whose kit is not in the same view is loose: a small card with all five jacks that says "Not in a kit", or that its kit is in another composite; a kit without its drums says the same of them. Rejected: slots as cards of their own beside the kit, which needs a cable per drum and hides which drums belong together. The lists treat a kit as one thing, and a composite takes a kit with its slots.

**The factory kits.** Every factory kit has the same module ids: 1 `kit`, 2 `out`, 3 `macro`, 4 `filter.ladder`, 10 Kick, 11 Snare, 12 Clap, 13 Hat, 14 Tom, and leaves out what it does not have. A slot's id is in the name of its jacks, so a piece can swap one kit for another and keep its cables. Every factory hit is 1 `drum.pad`, 2 the voice, 3 `out`, so a slot stores a voice value as `k.2.<param>`. Clap and Hat set their level there (`k.2.level_db`) and leave the slot at 0 dB, because those voices apply it inside a `tanh`: a gain after the voice would give another drive, not only another level. Kick, Snare and Tom apply it as a plain gain at the end, so for them the slot's level is the same thing. A factory kit has no master stage: no limiter, no compressor, only the kit's own level, in whole dB. It is set by measurement at 48 kHz: with all drums struck together, 200 times one second apart (four for Impact Kit) at velocity 127 in one engine, once with the closed and once with the open hat, no peak is above -0.3 dBFS, nor is that of one strike at any lower velocity. The noise and the hat's oscillators run on between strikes, so each strike peaks elsewhere, and a longer run can still find a higher peak than these. Macros moved from their stored place, and drums struck again before they have died away, are not in that measurement. The piece that plays it decides what its drums go through.

## 2026-12-25 — A broken preset

**A broken preset silences only its own part, and the rack shows it.** The owner's decision: when a preset that a piece refers to does not compile, everything else plays, in the app and the plugin, and the part or drum on it is as silent as with a missing preset. A broken hit inside a drum kit preset silences only that drum of the part, too; the card of the part keeps its look, for the rest of the kit plays, and gets a small amber tag "Broken drum" ("Broken drums" for more than one) that names them on hover. The card or row of a broken part or drum is greyed out in an amber outline and reads "Broken preset". Below 55 % zoom the rack draws no such text: the grey and the outline show there, and the card of a part with a broken drum gets the outline in place of its tag. A popup names every broken preset once when the piece opens. This replaces a muted piece in the app and a plugin that did not start. The presets are compiled one by one only after the whole piece has failed, so a piece without a broken preset pays nothing. An error of the piece itself, or of presets that compile alone but not together, still keeps the piece from playing.
