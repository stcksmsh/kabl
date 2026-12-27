//! Contextual help: short authored text per module, parameter and jack, keyed by kind and name
//! (never by patch instance or by a pin's label), plus range/unit/choice text built from
//! `ParamInfo` and the rack's own formatters. A module's description is its
//! `ModuleInfo.explain`; `module_note` adds what that one line leaves out.
//!
//! Nothing here reads the patch: `explain.rs` combines this with the current graph.

use kabl_modules::builtins::seq;
use kabl_modules::{ParamInfo, Taper};

use crate::drum_displays::is_voice;
use crate::routing;

/// What a parameter does, in one or two sentences. `None` only for a kind/param this table
/// does not know (a future module): callers then show the range text alone.
pub fn param_help(kind: &str, param: &str) -> Option<&'static str> {
    let param = if kind == "seq" {
        seq::slot_name(param)
    } else {
        param
    };
    Some(match (kind, param) {
        ("osc.va", "base_hz") => {
            "Tuning: the frequency played at pitch 0 (C4 = 261.63 Hz). With a keyboard or \
             sequencer on the pitch jack, every note is shifted by the same ratio."
        }
        ("osc.va", "waveform") => {
            "Wave shape: sine is pure, triangle soft, saw bright and buzzy, square hollow."
        }
        ("osc.va", "pw") => {
            "Pulse width of the square wave: 50 % is hollow, narrower is thinner and nasal. \
             Only the square uses it."
        }
        ("osc.va", "fine") => "Fine tuning in cents (100 cents = one semitone).",
        ("osc.va", "unison") => {
            "How many oscillators play each note (1–16). More sounds thicker; the level is \
             kept the same."
        }
        ("osc.va", "detune") => {
            "Spread of the unison oscillators, lowest to highest, in cents. Needs Unison 2 or \
             more."
        }
        ("osc.va", "curve") => {
            "How the detune is shared out: 0 in even steps, 100 with the outer oscillators far \
             more detuned than the inner ones, as in a classic supersaw."
        }
        ("osc.va", "width") => {
            "Spreads the unison oscillators across the stereo field. Wire Out and Out R to hear \
             it; 0 is mono."
        }
        ("osc.va", "blend") => {
            "Centre against side oscillators: 0 only the centre one, 50 all equal, 100 only the \
             sides. Needs Unison 3 or more."
        }
        ("osc.va", "restart") => {
            "What a Sync edge does to a unison stack: ALIGNED restarts every oscillator at the \
             same point (hard sync), SPREAD restarts each at its own phase so the stack never \
             lines up."
        }
        ("osc.fm", "base_hz") => {
            "Tuning: the frequency played at pitch 0 (C4 = 261.63 Hz), before Ratio and Fine."
        }
        ("osc.fm", "ratio") => {
            "Frequency multiple of this operator: x1 plays the note itself, x2 an octave up. \
             Whole ratios sound pitched; Fine moves off them for bells and metal."
        }
        ("osc.fm", "fine") => {
            "Detunes Ratio in cents (up to half an octave either way): x3 minus 231 cents is \
             a ratio of 2.62, a bell."
        }
        ("osc.fm", "level") => {
            "Output level. On an operator that feeds another, this sets how bright the other \
             sounds; patch an envelope here to make the brightness fade."
        }
        ("osc.fm", "index") => {
            "How far the signal on the pm jack bends this operator's phase: more is brighter and \
             more complex. Needs a cable on pm."
        }
        ("osc.fm", "feedback") => {
            "Feeds the operator back into itself: from a pure sine toward a bright saw-like buzz."
        }
        ("osc.fm" | "osc.fm6", "oversample") => {
            "Internal rate: 2X is the default; 4X costs about twice as much and keeps very bright \
             sounds cleaner."
        }
        ("osc.fm6", "base_hz") => {
            "Tuning: the frequency played at pitch 0 (C4 = 261.63 Hz), before each Ratio and Fine."
        }
        ("osc.fm6", "algorithm") => {
            "Who modulates whom: 6>5>4>3>2>1 is one long chain, ADD plays all six side by side. \
             Operators with a higher number modulate lower ones; operator 1 is always heard."
        }
        ("osc.fm6", "feedback") => {
            "Feeds operator 6 back into itself: from a pure sine toward a bright saw-like buzz."
        }
        ("osc.fm6", "index") => {
            "How strongly modulators bend the operators they feed: more is brighter and more \
             complex."
        }
        ("osc.fm6", "fine") => "Detunes the whole voice in cents (100 cents = one semitone).",
        ("osc.fm6", p) if p.starts_with("ratio") => {
            "Frequency multiple of this operator: x1 plays the note itself, x2 an octave up."
        }
        ("osc.fm6", p) if p.starts_with("fine") => {
            "Detunes this operator's Ratio in cents (up to half an octave either way)."
        }
        ("osc.fm6", p) if p.starts_with("level") => {
            "Output level. On an operator that feeds another, this sets how bright the other \
             sounds."
        }
        ("osc.fm6", p) if p.starts_with("attack") => {
            "Time this operator takes to reach full level."
        }
        ("osc.fm6", p) if p.starts_with("decay") => "Time this operator takes to fall to Sustain.",
        ("osc.fm6", p) if p.starts_with("sustain") => {
            "Level this operator holds while the key is down."
        }
        ("osc.fm6", p) if p.starts_with("release") => {
            "Time this operator takes to fade after the key is released."
        }
        ("osc.fm6", p) if p.starts_with("vel") => {
            "How much key velocity scales this operator: 0 ignores it, 1 follows it fully."
        }
        ("osc.wt" | "shape", "base_hz") => {
            "Tuning: the frequency played at pitch 0 (C4 = 261.63 Hz). With a keyboard or \
             sequencer on the pitch jack, every note is shifted by the same ratio."
        }
        ("osc.wt", "table") => "Which built-in wavetable to play. Ignored while User is on.",
        ("osc.wt", "position") => {
            "Where in the table to read: the table is a row of waveforms, and this slides \
             smoothly from the first to the last. Modulate it to make the sound move."
        }
        ("osc.wt", "pos_mod") => {
            "How far a cable on the pos jack moves Position (1 = whole table)."
        }
        ("osc.wt", "fine") => "Fine tuning in cents (100 cents = one semitone).",
        ("osc.wt", "user") => {
            "OFF plays the built-in Table. 1–8 plays the wavetable saved in that slot of this \
             sound; it travels with the sound."
        }
        ("filter.svf", "cutoff_hz") | ("filter.ladder", "cutoff_hz") => {
            "Cutoff: where the filter starts removing frequencies. Lower is darker and softer, \
             higher is brighter."
        }
        ("filter.svf", "resonance") => {
            "Resonance: boosts frequencies right at the cutoff, from smooth to a whistling peak."
        }
        ("filter.ladder", "resonance") => {
            "Resonance: boosts frequencies at the cutoff. High settings sing; above about 91 % \
             the filter whistles on its own (self-oscillates)."
        }
        ("filter.ladder", "drive_db") => {
            "Input drive: pushes the filter harder, rounding and thickening the sound."
        }
        ("env.adsr", "attack_ms") => {
            "Attack: how long the envelope takes to rise when a note starts. Short plucks, \
             long swells."
        }
        ("env.adsr", "decay_ms") => "Decay: how long it takes to fall from the peak to sustain.",
        ("env.adsr", "sustain") => {
            "Sustain: the level held while the key (gate) stays down, 0–1 of the peak."
        }
        ("env.adsr", "release_ms") => {
            "Release: how long the envelope takes to fade after the key is let go."
        }
        ("env.adsr", "timing") => {
            "CONT: time changes apply at once, even to held notes. KEY: each note keeps the \
             times it started with."
        }
        ("lfo", "rate_hz") => "Speed of the wave, in cycles per second (when not synced).",
        ("lfo", "waveform") => {
            "Wave shape: smooth sine/triangle sweeps, saw ramps, square jumps, S&H random steps, \
             or PUMP: an envelope that restarts every cycle, set by the pump controls, for a \
             sidechain duck or chop on the beat."
        }
        ("lfo", "attack_ms") => "PUMP only: how fast the pump rises at the start of each cycle.",
        ("lfo", "decay_ms") => {
            "PUMP only: how long the pump takes to fall to Sustain while its gate is open."
        }
        ("lfo", "sustain") => "PUMP only: the level the pump holds while its gate is open.",
        ("lfo", "release_ms") => {
            "PUMP only: how long the pump takes to fade to nothing once its gate closes."
        }
        ("lfo", "pump_gate") => {
            "PUMP only: how many 16ths of each cycle the gate stays open. 0.5 matches a clock \
             pulse (longer on a swung clock's first pulse)."
        }
        ("lfo", "sync") => {
            "FREE uses Rate. A note length makes one cycle last that long, following the clock \
             patched to the clock jack."
        }
        ("lfo", "phase") => "Where in its cycle the wave starts after a reset or sync.",
        ("vca", "gain") => {
            "Level with nothing on the CV jack. A CV (an envelope) adds to it; the total is \
             held between 0 and 1."
        }
        ("vca", "exponential") => {
            "LIN follows the CV directly; EXP squares it, so fades sound more natural."
        }
        ("mixer", p) if p.starts_with("level") => "Level of this channel into the mix, 0–1.",
        ("clock", "swing") => {
            "Delays every second tick, so the second 16th of each pair lands late: 0 is \
             straight, about 67 % a triplet shuffle, 100 % as late as it goes. Everything on \
             this clock swings together."
        }
        ("arp", "mode") => {
            "Order the held keys are played: up, down, up and down, the order you pressed \
             them, or at random."
        }
        ("arp", "octaves") => "How many octaves the held keys are repeated over, 1 to 4.",
        ("arp", "gate_len") => {
            "How long each note is held, as % of a step. 100 % still lets go for an instant so \
             the next note restarts."
        }
        ("arp", "latch") => {
            "ON keeps the notes playing after you let go. Pressing a key with nothing held \
             starts a new chord; pressing while others are held adds to it."
        }
        ("arp", "ratchet") => "Plays each note this many times, evenly spaced, inside its step.",
        ("arp", "channel") => {
            "Which MIDI channel's keys it plays: ALL, or one channel, 1 to 16. Keys on other \
             channels are ignored here (midi.in has its own channel setting)."
        }
        ("arp", "rate") => {
            "How often a note plays, counted in pulses of the clock patched into it (a clock \
             module pulses in 16ths): 1/16 plays on every pulse, 1/8 on every second, and so on \
             up to one bar. Leave it at 1/16 when the clock you patch in is already slowed \
             by clock.div; the two multiply."
        }
        ("clock", "bpm") => "Tempo in beats per minute. The clock ticks four times per beat.",
        ("quantizer", "scale") => {
            "The notes that are allowed. Major and Minor are the everyday scales; Pentatonic and \
             Blues have fewer notes and are hard to play wrong; Chromatic allows every note."
        }
        ("quantizer", "root") => {
            "The scale's home note, in semitones above C: 0 is C, 2 is D, 9 is A."
        }
        ("quantizer", "transpose") => {
            "Moves the result up or down in whole semitones, after the pitch has been snapped."
        }
        ("sample.hold", "mode") => {
            "Sample keeps the value from the moment of each tick. Track follows the signal while \
             the clock is high and holds the last value when it goes low."
        }
        ("slew", "rise_ms") => {
            "How long the output takes to climb to a higher value. 0.1 ms passes the signal \
             as it is."
        }
        ("slew", "fall_ms") => {
            "How long the output takes to drop to a lower value. 0.1 ms passes the signal as it is."
        }
        ("slew", "mode") => {
            "Slew smooths the signal. Follow first turns it into its size (ignoring up and \
             down), so Rise and Fall become the attack and release of a loudness follower."
        }
        ("attenuverter", "amount") => {
            "Multiplies the signal: 1 leaves it, under 1 makes it smaller, negative flips it \
             upside down, up to 24 times bigger."
        }
        ("attenuverter", "offset") => "Added after scaling: moves the whole signal up or down.",
        ("comparator", "threshold") => "The level the signal has to pass for the gate to go high.",
        ("comparator", "hysteresis") => {
            "A dead band around the threshold. Wider stops a slow or noisy signal from \
             flickering the gate on and off."
        }
        ("crossfade", "mix") => {
            "The blend: 0 is all of A, 1 is all of B. The fade input adds to it."
        }
        ("crossfade", "curve") => {
            "0 is exact for control signals. 1 keeps two different sounds at an even loudness \
             through the middle."
        }
        ("pan", "pan") => {
            "Left to right: -1 is all left, 0 centre, 1 all right. The pan input adds to it."
        }
        ("random", "length") => {
            "0 gives a new value every tick, never repeating. 1 to 16 makes a loop of that many \
             values that comes round again."
        }
        ("random", "change") => {
            "In a loop, the chance that each value is replaced by a new one as it comes round: \
             0 keeps the loop exactly, higher lets it drift."
        }
        ("random", "bipolar") => "Uni gives values from 0 up; Bi gives values on both sides of 0.",
        ("random", "range") => {
            "How big the values are: 1 gives up to 1; for pitch use 12 or more, so the values \
             span octaves."
        }
        ("clock.div", "div") => "Passes every Nth tick: 2 halves the speed, 4 quarters it.",
        ("drum.grid", "pattern") => "The pattern that plays, A to D (the face tabs set it).",
        ("drum.grid", s) if s.starts_with("len") => {
            "How many steps this row plays before it loops (1 to 16): rows of different lengths drift against each other."
        }
        ("drum.grid", _) => {
            "Four steps of one row of a pattern, packed into one number: edit them on the face grid."
        }
        ("seq", s) if seq::step_of(s).is_some_and(|(k, _)| k == 'p') => {
            "Pitch of this step in semitones from the reference note."
        }
        ("seq", s) if seq::step_of(s).is_some_and(|(k, _)| k == 'g') => {
            "Step on or off. An off step is a rest."
        }
        ("seq", s) if seq::step_of(s).is_some_and(|(k, _)| k == 'v') => {
            "Velocity (strength) of this step; patch the velocity jack to use it."
        }
        ("seq", s) if seq::step_of(s).is_some_and(|(k, _)| k == 'r') => {
            "Chance that this step plays each time round; the rest of the time it is a rest."
        }
        ("seq", s) if seq::step_of(s).is_some_and(|(k, _)| k == 'k') => {
            "Ratchet: plays this step 1 to 4 times, evenly spaced inside the step. A rest stays \
             a rest; Prob decides all the repeats together."
        }
        ("seq", "length") => "How many steps the pattern plays before it loops (1–32).",
        ("seq", "transpose") => "Shifts every step by whole semitones.",
        ("seq", "gate_len") => "In LENGTH gate mode, how long each note is held, as % of a step.",
        ("seq", "gate_mode") => {
            "CLOCK: notes follow the clock pulse. LENGTH: notes are held for Gate length."
        }
        ("seq", "direction") => "Play order: forward, reverse, or back and forth.",
        ("seq", "bank") => "The bank (A–D) the sequencer plays when the patch opens.",
        ("delay", "time_ms") => "Time between echoes when Sync is FREE.",
        ("delay", "sync") => {
            "FREE uses Time. A note length follows the clock patched to the clock jack."
        }
        ("delay", "feedback") => "How much of each echo repeats again: more repeats, longer tail.",
        ("delay", "mix") => "Echo level against the dry sound: 0 % dry only, 100 % echoes only.",
        ("delay", "tone_hz") => "Darkens each repeat: lower is darker. The first echo stays full.",
        ("delay", "mode") => "MONO: echoes in the middle. PING: echoes bounce left and right.",
        ("reverb", "decay_s") => "How long the reverb tail lasts.",
        ("reverb", "damp_hz") => "Darkens the tail: lower sounds like a softer, bigger room.",
        ("reverb", "mix") => "Reverb level against the dry sound: 100 % is reverb only.",
        ("reverb", "predelay_ms") => "Gap before the reverb starts; keeps attacks clear.",
        ("reverb", "width") => "Stereo width of the tail: 0 % is mono.",
        ("out", "level_db") => {
            "Trims the whole patch's output in dB: 0 dB leaves it as it is, −6 dB is about half."
        }
        ("gain", "gain_db") => "Level change in dB: 0 dB leaves it unchanged, −6 dB is about half.",
        ("macro", _) => {
            "A performance knob: it does nothing by itself. Each route from its output moves \
             one destination by that route's depth and direction, or the depth of another \
             route (open a route in the drawer and add a source to its depth)."
        }
        ("noise", "color") => "WHITE is bright hiss; PINK is softer, like wind or surf.",
        ("noise", "level_db") => "Output level of the noise.",
        ("chorus", "rate_hz") => "Speed of the moving copies: slow shimmer to fast warble.",
        ("chorus", "depth") => "How far the copies move: more sounds wider and more detuned.",
        ("chorus", "mix") => "Chorus level against the dry sound.",
        ("chorus", "width") => "Stereo spread: 0 % keeps it centred.",
        ("drive", "drive_db") => "How hard the signal is pushed: more is rounder, then grittier.",
        ("drive", "trim_db") => "Level after the drive, to match the clean sound.",
        ("drive", "mix") => "Driven level against the clean sound.",
        ("midi.in", "mode") => {
            "POLY plays chords. MONO plays one note, retriggering each key. LEGATO plays one \
             note and only retriggers after a gap."
        }
        ("midi.in", "priority") => {
            "Which held key a MONO/LEGATO voice plays: the last pressed, lowest or highest."
        }
        ("midi.in", "glide") => {
            "Slides pitch between notes in MONO and LEGATO modes: OFF, ALWAYS, or LEGATO (only \
             between overlapping notes)."
        }
        ("midi.in", "glide_ms") => "How long a glide takes.",
        ("midi.in", "bend") => {
            "How far the pitch bend wheel moves this keyboard's notes, in semitones either \
             way. Center is no bend."
        }
        ("midi.in", "channel") => {
            "Which MIDI channel plays this keyboard. ALL takes every channel, so every \
             keyboard in the patch plays together; 1–16 lets two keyboards be played apart."
        }
        ("phaser", "stages") => {
            "How many all-pass stages: two per notch, so more stages give a richer, deeper sweep."
        }
        ("phaser", "rate_hz") => "Speed of the sweep: slow and lazy to fast and wobbly.",
        ("phaser", "depth") => "How far the notches travel up and down.",
        ("phaser", "feedback") => {
            "Sends the result back in: more makes the notches sharp and whistling. Negative \
             values give a hollower tone."
        }
        ("phaser", "mix") => "Phased level against the dry sound. 50 % is the deepest.",
        ("flanger", "rate_hz") => "Speed of the sweep.",
        ("flanger", "depth") => "How far the delay moves: more is a wider whoosh.",
        ("flanger", "feedback") => {
            "Sends the delayed sound back in. Positive rings brightly; negative is hollow and thinner in the bass."
        }
        ("flanger", "mix") => "Flanged level against the dry sound. 50 % is the deepest.",
        ("compressor", "threshold_db") => {
            "The level where it starts turning the sound down: lower catches more."
        }
        ("compressor", "ratio") => {
            "How hard it turns down what is over the threshold: 2 is gentle, 20 is almost a limiter."
        }
        ("compressor", "attack_ms") => {
            "How fast it clamps down on a loud start: slow lets the first hit through."
        }
        ("compressor", "release_ms") => "How fast it lets go once the sound is quieter again.",
        ("compressor", "knee_db") => {
            "How gradually it starts: 0 is an abrupt corner, higher eases in around the threshold."
        }
        ("compressor", "makeup_db") => "Level added after it, to win back what it turned down.",
        ("eq", "low_hz") => "Where the low shelf starts: everything below is boosted or cut.",
        ("eq", "low_db") => "Boost or cut of the lows: weight and warmth.",
        ("eq", "mid1_hz") => "Centre of the lower bell.",
        ("eq", "mid1_db") => "Boost or cut at the lower bell's centre.",
        ("eq", "mid1_q") => "Width of the lower bell: low is broad, high is narrow.",
        ("eq", "mid2_hz") => "Centre of the upper bell.",
        ("eq", "mid2_db") => "Boost or cut at the upper bell's centre.",
        ("eq", "mid2_q") => "Width of the upper bell: low is broad, high is narrow.",
        ("eq", "high_hz") => "Where the high shelf starts: everything above is boosted or cut.",
        ("eq", "high_db") => "Boost or cut of the highs: air and brightness.",
        ("limiter", "gain_db") => "Pushes the sound up into the ceiling: louder, more limited.",
        ("limiter", "ceiling_db") => "The level nothing gets past.",
        ("limiter", "release_ms") => "How fast the volume comes back after a peak.",
        ("bitcrusher", "bits") => "Loudness steps kept: fewer is rougher and noisier.",
        ("bitcrusher", "downsample") => {
            "Keeps one sample in this many: higher is grittier, with ringing high tones."
        }
        ("bitcrusher", "mix") => "Crushed level against the clean sound.",
        ("filter.comb", "freq_hz") => {
            "The note it rings at when pitch is 0 (C4 = 261.63 Hz). With a keyboard on the \
             pitch jack, every note shifts it by the same ratio."
        }
        ("filter.comb", "feedback") => {
            "How long it rings. Negative gives only the odd harmonics: hollow, an octave lower."
        }
        ("filter.comb", "damp") => "Darkens the ringing as it dies away, like a string.",
        ("filter.formant", "vowel") => "Morphs through the vowels a, e, i, o, u.",
        ("filter.formant", "shift_st") => {
            "Moves every formant up or down in semitones: a smaller or larger mouth."
        }
        ("filter.formant", "q") => "Sharpness of the vowel peaks: higher is more pronounced.",
        ("filter.formant", "hold") => {
            "Holds each vowel clear: 0 is the smooth morph, 1 steps between pure vowels."
        }
        ("vocoder", "bands") => "How many slices the voice is split into: more is clearer speech, fewer is more robotic.",
        ("vocoder", "spacing") => "Left: more bands where speech lives. Right: bands spread evenly, more at the top.",
        ("vocoder", "low_hz") => "The lowest band.",
        ("vocoder", "high_hz") => "The highest band.",
        ("vocoder", "shift_st") => "Moves the synth's side of the bands against the voice's: up is a smaller mouth, down a larger one.",
        ("vocoder", "attack_ms") => "How fast a band opens when the voice gets louder there.",
        ("vocoder", "release_ms") => "How slowly a band closes. Short is crisp, long is smeared.",
        ("vocoder", "hf") => "Adds hiss on the s, t and f sounds of the voice so consonants survive. Zero is clean: no hiss at all. Higher is crisper, then hissy.",
        ("vocoder", "drive_db") => "Gain of the voice into the bands. A quiet voice needs more; too much makes the result loud.",
        ("vocoder", "mix") => "The synth alone (0) to the vocoded sound alone (1).",
        ("vocoder", "thru") => "Lets the voice's own top end (above 5 kHz) through, mostly on the s, t and f sounds, so words stay clear. Zero is the pure robot.",
        ("audio.in", "gain_db") => "Gain of the incoming sound.",
        ("drum.kick" | "drum.tom", "tune_hz") => {
            "The pitch the drum settles on, in Hz. Lower is deeper and longer to hear."
        }
        ("drum.kick" | "drum.tom", "sweep_st") => {
            "How far above Tune the pitch starts, in semitones. More sweep is a harder, clickier punch."
        }
        ("drum.kick" | "drum.tom", "sweep_ms") => "Fall: how fast the pitch drops from the start to Tune.",
        ("drum.kick" | "drum.tom", "decay_ms") => "How long the body rings out (time to fall 60 dB).",
        ("drum.kick" | "drum.tom", "click") => "A short burst of noise at the start, like a beater.",
        ("drum.kick" | "drum.tom", "tone") => "Closes or opens the top: low is round and dull, high is bright.",
        ("drum.kick" | "drum.tom" | "drum.snare", "drive_db") => {
            "Pushes the drum into soft clipping: more weight and harmonics, same peak level."
        }
        ("drum.shaker", "attack_ms") => "How long the swell takes to reach full level: short is a tick, long is a lazy scoop.",
        ("drum.shaker", "decay_ms") => "How long the beads keep rattling after the swell (time to fall 60 dB).",
        ("drum.shaker", "grain") => "How uneven the rattle is: 0 is smooth hiss, 1 is loose, separate beads.",
        ("drum.shaker", "tone") => "The size of the beads: low is thick and sandy, high is thin and bright.",
        ("drum.cowbell", "tune_hz") => "The pitch of the lower of the two tones, in Hz. Lower is a bigger bell.",
        ("drum.cowbell", "decay_ms") => "How long the bell rings after the knock (time to fall 60 dB).",
        ("drum.cowbell", "tone") => "Low is hollow and woody, high is a clanking, metallic ring.",
        ("drum.cowbell", "drive_db") => "Pushes the two tones into each other: more is rougher and denser. The peak stays close, but the loudness rises by up to about 5.5 dB.",
        (k, "level_db") if is_voice(k) => {
            "Output level of the drum."
        }
        (k, "vel_sens") if is_voice(k) => {
            "How much the velocity input changes the hit: 0 ignores it, 1 follows it fully."
        }
        (k, "accent_db") if is_voice(k) => {
            "How many dB louder a full accent makes the hit."
        }
        ("drum.snare", "tune_hz") => "The pitch of the drum shell under the rattle.",
        ("drum.snare", "tone") => "Brightness of the noise: low is a fat snare, high a crisp one.",
        ("drum.snare", "snappy") => "Balance between the drum tone (0) and the noise rattle (1).",
        ("drum.snare", "decay_ms") => "How long the rattle rings; the drum tone is shorter.",
        ("drum.rim", "tune_hz") => "The pitch of the knock: low is a thick stick on a big drum, high a thin one on a small drum.",
        ("drum.rim", "decay_ms") => "How long the knock and the wires ring (time to fall 60 dB). Short is dry.",
        ("drum.rim", "body") => "The drum under the stick: 0 is only wood, 1 a hollow knock.",
        ("drum.rim", "wires") => "The rattle of the snare wires after the knock: 0 is a drum with the wires off.",
        ("drum.rim", "tone") => "How hard the stick is: low is dull and soft, high a sharp crack.",
        ("drum.snap", "tune_hz") => "The pitch of the snap: low is a big hand, high a small one.",
        ("drum.snap", "decay_ms") => "How long the faint tail after the snap lasts.",
        ("drum.snap", "body") => "How hollow the hand is: 0 is a dry click, 1 rings.",
        ("drum.snap", "tone") => "Brightness of the click: low is soft and dull, high is crisp.",
        ("drum.clap", "bursts") => "How many hands: the quick noise bursts before the tail.",
        ("drum.clap", "spread_ms") => "The gap between bursts: tight is one clap, wide is a crowd.",
        ("drum.clap", "decay_ms") => "How long the tail after the last burst rings.",
        ("drum.clap", "tone") => "The colour of the noise: low is thick, high is thin and sharp.",
        ("drum.hat", "tune_st") => "Shifts the metallic ring up or down in semitones.",
        ("drum.hat", "tone") => "Low cut of the metal: higher is thinner and sizzlier.",
        ("drum.hat", "closed_ms") => "Tick: how long a closed hit rings.",
        ("drum.hat", "open_ms") => "Ring: how long an open hit rings.",
        ("drum.cymbal" | "drum.ride", "tune_st") => "The size of the cymbal, in semitones: lower is bigger and heavier.",
        ("drum.cymbal", "decay_ms") => "How long the crash rings (time to fall 60 dB). The brightest part dies in about half of it.",
        ("drum.cymbal" | "drum.ride", "tone") => "Low is dark and thick, high is bright and thin.",
        ("drum.cymbal", "wash") => "Low is ringing metal, high is a rush of air.",
        ("drum.ride", "decay_ms") => "How long the shimmer rings (time to fall 60 dB). The ping dies in half of it.",
        ("drum.ride", "ping") => "The stroke of the stick: 0 is only the shimmer, 1 is a clear ping on top of a softer one.",
        ("midi.note", "note") => {
            "The MIDI note number that fires this gate: 36 kick, 37 rim, 38 snare, 39 clap, 40 snap, 42 closed hat, 45 tom, 46 open hat, 49 crash, 51 ride, 54 shaker, 56 cowbell."
        }
        ("midi.note", "channel") => "Which MIDI channel it listens to: ALL, or 1 to 16 (drums are 10).",
        _ => return None,
    })
}

/// What a jack carries. `None` when the name says it all.
pub fn port_help(kind: &str, port: &str) -> Option<&'static str> {
    Some(match (kind, port) {
        ("ringmod", "a" | "b") => {
            "Multiplied with the other input. With a slow wave on one input and a knob or \
             macro on the other, it works as a depth control."
        }
        ("vca", "cv") => "Adds to Gain: an envelope here opens the VCA for each note.",
        ("vca", "in") => "The signal to be made louder or quieter.",
        ("osc.va", "pitch") => "Pitch in semitones from the Frequency setting.",
        ("osc.va", "sync") => "Restarts the wave on each rising edge (hard sync).",
        ("shape", "gate") => "Each rising gate plucks the line.",
        ("osc.fm" | "osc.fm6" | "osc.wt" | "shape", "pitch") => {
            "Pitch in semitones from the Frequency setting."
        }
        ("osc.fm", "pm") => {
            "Phase modulation: the signal here bends this operator's phase by Index. Patch \
             another operator's out here."
        }
        ("osc.fm6", "gate") => {
            "A rising gate starts the note; falling starts every operator's release."
        }
        ("osc.fm6", "velocity") => "Key velocity, used by operators whose Vel is above 0.",
        ("osc.wt", "pos") => "Moves Position at audio rate: an LFO or envelope sweeps the table.",
        ("filter.svf" | "filter.ladder", "cutoff_cv") => {
            "Moves the cutoff exponentially: +1 is one octave up."
        }
        ("filter.svf", "resonance_cv") => "Adds to Resonance.",
        ("filter.svf", "lp") => "Low-pass: keeps lows.",
        ("filter.svf", "bp") => "Band-pass: keeps a band around the cutoff.",
        ("filter.svf", "hp") => "High-pass: keeps highs.",
        ("compressor", "sc") => {
            "Sidechain: when patched, this sound (not the input) decides how much to turn down."
        }
        ("compressor", "gr") => "How many dB it is turning down right now (0 = none).",
        (k, "gate") if is_voice(k) => {
            "A rising edge fires the drum. Patch a sequencer, clock or MIDI Note gate here."
        }
        ("drum.hat", "closed") => {
            "A rising edge plays a short closed hit, and cuts off an open one."
        }
        ("drum.hat", "open") => "A rising edge plays a long open hit.",
        (k, "accent") if is_voice(k) => {
            "High on a hit makes it louder by Accent dB. Read when the drum fires."
        }
        (k, "velocity") if is_voice(k) => {
            "How hard the hit is, 0 to 1. Unpatched means full. Read when the drum fires."
        }
        ("midi.note", "gate") => "A short pulse on each press of the chosen note.",
        ("midi.note", "velocity") => {
            "How hard that note was pressed, 0 to 1, held until the next one."
        }
        ("filter.comb", "in") => "The sound to ring: a click, a noise burst or a held tone.",
        ("filter.comb", "pitch") => "Pitch in semitones from the Frequency setting.",
        ("filter.formant", "in") => "A buzzy or noisy sound to give a vowel to.",
        ("vocoder", "in") => {
            "The synth to make speak (carrier): a saw or supersaw chord works best."
        }
        ("vocoder", "mod") => "The voice (modulator): an Audio in, or a patched robot phrase.",
        ("audio.in", "out") => "Sound from outside: the input device, or the host's audio input.",
        ("filter.svf", "notch") => "Notch: removes a band around the cutoff and keeps the rest.",
        ("env.adsr", "gate") => "Starts the envelope while high, releases it when low.",
        ("lfo" | "delay", "clock") => "A clock for Sync to follow.",
        ("lfo", "reset") => "Restarts the wave at Phase.",
        ("lfo", "beat") => {
            "A tempo module's beat, for Sync to follow in place of a clock: locked from the start."
        }
        ("delay", "bpm") => {
            "A tempo module's bpm, for Sync to follow in place of a clock: locked from the start."
        }
        ("tempo", "bpm") => {
            "The tempo in beats per minute: the patch clock's, else the host's, else 120."
        }
        ("tempo", "beat") => "Rises from 0 to 1 over each beat and falls back on the beat.",
        ("arp", "clock") => "Each rising edge plays the next note of the held keys.",
        ("arp", "reset") => "A rising edge starts the pattern over on its first note.",
        ("arp", "gate") => "High while a note sounds: patch it to an envelope's gate.",
        ("arp", "pitch") => "The note being played: patch it to an oscillator's pitch.",
        ("arp", "velocity") => "How hard the key for this note was pressed, 0 to 1.",
        ("seq", "clock") => "Each rising edge plays the next step.",
        ("seq", "reset") => "Jumps back to the first step.",
        ("drum.grid", "clock") => "Each rising edge plays the next step of every row.",
        ("drum.grid", "reset") => "The next clock edge plays the first step again.",
        ("drum.grid", "pattern") => {
            "Adds to the pattern chosen on the face: 0 is A, 1/3 is B, 2/3 is C, 1 is D."
        }
        ("drum.grid", "kick" | "snare" | "clap" | "chat" | "ohat" | "tom" | "perc1" | "perc2") => {
            "A gate for this row. Its level carries the step's velocity: patch it to a drum's gate."
        }
        ("quantizer", "in") => "The pitch to snap to the scale.",
        ("quantizer", "out") => "The pitch, moved onto the nearest note of the scale.",
        ("quantizer", "trig") => {
            "A short pulse each time the note changes: patch it to an envelope's gate."
        }
        ("sample.hold", "in") => "The signal to take values from: noise, an LFO, a sequence.",
        ("sample.hold", "clock") => {
            "Each rising edge takes a new value (Sample), or holds it (Track, when low)."
        }
        ("slew", "in") => "The signal to smooth.",
        ("attenuverter", "in") => "The signal to scale and shift.",
        ("logic", "a" | "b") => "A gate input: high from 0.5 up.",
        ("logic", "and") => "High while both A and B are high.",
        ("logic", "or") => "High while A or B (or both) is high.",
        ("logic", "xor") => "High while exactly one of A and B is high.",
        ("logic", "not") => "High while A is low.",
        ("comparator", "in") => "The signal to compare with the threshold.",
        ("comparator", "out") => "High while the signal is above the threshold.",
        ("crossfade", "a" | "b") => "One of the two signals to blend.",
        ("crossfade", "fade") => "Adds to Mix: an LFO or envelope here moves the blend.",
        ("pan", "in") => "The mono signal to place.",
        ("pan", "pan") => "Adds to Pan: an LFO here sweeps the sound across the stereo field.",
        ("random", "clock") => "Each rising edge picks the next value.",
        ("random", "reset") => "A rising edge returns to the start: the same values come again.",
        ("clock.div", "clock") => "The clock to divide.",
        ("mixer", p) if p.starts_with("in") => "One channel of the mix.",
        ("out", _) => "Reaches your speakers or headphones.",
        _ => return None,
    })
}

/// What a module is for, beyond `ModuleInfo.explain`: how it is used in the factory sounds.
pub fn module_note(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "macro" => {
            "A macro's own value is only a position, 0–1. What it changes is listed under its \
             destinations: every route from its output, with its own depth and direction. \
             Four is plenty; m5 to m8 are there for a sound that needs more."
        }
        "tempo" => {
            "Only reads the tempo: it has nothing to set. With no clock and no host it runs at \
             120 bpm. While the clock or host is stopped the beat keeps running at the last \
             tempo, and lands back on the position when it plays again."
        }
        "ringmod" => {
            "In several factory sounds a macro feeds one input and an LFO the other, so the \
             macro sets how much the LFO moves its destinations."
        }
        "arp" => {
            "Works from the keys you play: it hears the keyboard directly, so it needs no cable \
             from midi.in. Patch its pitch and gate to a voice instead of (or beside) midi.in. \
             Drive it from a clock: its rate setting slows the notes (1/16 = every pulse), \
             and clock.div in front of it slows them further."
        }
        "midi.in" => {
            "Its settings apply to the voices this keyboard drives, not to other keyboards. \
             The wheel jack carries the modulation wheel (0–1): route it to any knob."
        }
        _ => return None,
    })
}

/// Perform cards that are not a single parameter: (title, help).
pub fn special_pin_help(key: &str) -> Option<&'static str> {
    Some(match key {
        crate::perform::TRANSPORT => {
            "Starts, stops and restarts this clock and every sequencer it drives. Runtime \
             only: it never changes the saved sound."
        }
        crate::perform::BANKS => {
            "Launches one of this sequencer's four patterns (banks A–D) on the next step or bar."
        }
        crate::perform::CUE_PADS => {
            "Each cue switches several sequencers to their chosen banks together."
        }
        _ => return None,
    })
}

/// `20 Hz – 20.00 kHz · exponential · default 1.00 kHz`, or the stepped choices.
pub fn range_text(kind: &str, p: &ParamInfo) -> String {
    let def = routing::fmt_value(p, p.default);
    if p.taper == Taper::Stepped {
        let n = (p.max - p.min).round() as usize + 1;
        let names: Vec<String> = match routing::step_labels(kind, p.name) {
            Some(l) => l.iter().take(n).map(|s| s.to_string()).collect(),
            None => (0..n).map(|k| format!("{}", p.min + k as f32)).collect(),
        };
        let default = routing::step_labels(kind, p.name)
            .and_then(|l| l.get((p.default - p.min).round() as usize).copied())
            .map_or(def, str::to_string);
        return format!("Choices: {} · default {default}", names.join(", "));
    }
    let taper = match p.taper {
        Taper::Exponential => "exponential",
        Taper::Cubic => "fine near the centre",
        _ => "linear",
    };
    let unit = if p.unit.is_empty() { " (no unit)" } else { "" };
    format!(
        "{} – {}{unit} · {taper} · default {def}",
        routing::fmt_value(p, p.min),
        routing::fmt_value(p, p.max)
    )
}

/// Module title as the rack shows it, `Ladder Filter`, never with its id; numbering among
/// same-named modules is `names::names_of`'s job, as the caller's list decides.
pub fn module_title(kind: &str) -> String {
    crate::names::rack_name(kind).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kabl_modules::{registry, PortDirection};

    /// Every parameter of every built-in kind has authored help, and every module a
    /// description. A new module or param added without help fails here.
    #[test]
    fn every_builtin_param_has_help() {
        for info in registry::all_infos() {
            assert!(
                !info.explain.trim().is_empty(),
                "{} has no explain",
                info.kind
            );
            for p in info.params {
                assert!(
                    param_help(info.kind, p.name).is_some(),
                    "{}.{} has no help",
                    info.kind,
                    p.name
                );
            }
        }
    }

    #[test]
    fn every_drum_voice_input_has_help() {
        let voices: Vec<_> = registry::all_infos()
            .iter()
            .filter(|i| is_voice(i.kind))
            .collect();
        assert!(voices.len() >= 5, "only {} drum voices", voices.len());
        for info in voices {
            for p in info.ports {
                assert!(
                    p.direction == PortDirection::Output || port_help(info.kind, p.name).is_some(),
                    "{}.{} has no help",
                    info.kind,
                    p.name
                );
            }
        }
    }

    #[test]
    fn range_text_uses_units_and_step_names() {
        let svf = registry::info_for("filter.svf").unwrap();
        assert_eq!(
            range_text("filter.svf", &svf.params[0]),
            "20 Hz – 20.00 kHz · exponential · default 1.00 kHz"
        );
        let osc = registry::info_for("osc.va").unwrap();
        let wave = osc.params.iter().find(|p| p.name == "waveform").unwrap();
        assert_eq!(
            range_text("osc.va", wave),
            "Choices: SIN, TRI, SAW, SQR · default SAW"
        );
        let lfo = registry::info_for("lfo").unwrap();
        let sync = lfo.params.iter().find(|p| p.name == "sync").unwrap();
        assert!(range_text("lfo", sync).starts_with("Choices: FREE, 1/16"));
    }

    #[test]
    fn tempo_ports_have_help() {
        for (kind, port) in [
            ("tempo", "bpm"),
            ("tempo", "beat"),
            ("lfo", "beat"),
            ("delay", "bpm"),
        ] {
            assert!(port_help(kind, port).is_some(), "{kind}.{port} has no help");
        }
        assert!(registry::info_for("tempo").unwrap().params.is_empty());
    }

    #[test]
    fn sequencer_bank_params_share_their_slot_help() {
        assert_eq!(param_help("seq", "c.v2"), param_help("seq", "v2"));
        assert!(param_help("seq", "d.r8").unwrap().contains("Chance"));
    }
}
