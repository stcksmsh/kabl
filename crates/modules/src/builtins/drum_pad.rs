//! `drum.pad`: the entry module of a drum hit. It turns a MIDI note or a gate edge into one drum
//! trigger with velocity, accent, a closed/open choice and a tune, so a drum voice behind it does
//! not care where the hit came from. The engine hands it every note-on and the mod wheel.
//!
//! **What fires.** With `listen` on, a note-on of `note` or `pedal` fires the `gate` output and one
//! of `open` fires the `open` output; `note` = -1 takes every other key too, and the wheel then
//! picks closed (below 0.5) or open. An edge on the `gate` jack fires `gate`, unless `pitch` is
//! patched: then the key that pitch names is looked up like a MIDI note. An edge on the `open` jack
//! fires `open`. A number set for both outputs is a closed hit.
//!
//! **Output.** The pulses are `midi.note`'s: 10 ms, with a one-sample dip before a hit that lands on
//! a high pulse. A jack hit right as a pulse ends dips too, or the two pulses would join without an
//! edge; a note there joins them, as in `midi.note`. `velocity` and `accent` take the hit's values
//! on its sample and hold them. When several hits share a sample the held values are the `gate`
//! jack's, else the `open` jack's, else the last note's.
//!
//! **Mask.** Pads chain their `mask` jacks: each adds `2^index` on the sample its pulse rises, so
//! the end of the chain says which pads hit on every sample (24 bits, exact in an `f32`).

use crate::info::{
    Category, ModuleInfo, ParamInfo, PortInfo, PortType, QualitySupport, Rate, Taper,
};
use crate::io::{ProcessIo, Signal};
use crate::module::{Module, QualityConfig};

use super::fx::{param, port};
use super::midi_note::{HitQueue, Pulse};

const IN_GATE: usize = 0;
const IN_PITCH: usize = 1;
const IN_OPEN: usize = 2;
const IN_VELOCITY: usize = 3;
const IN_ACCENT: usize = 4;
const IN_MASK: usize = 5;

/// The first two outputs are the pulses, in this order everywhere below.
const GATE: usize = 0;
const OPEN: usize = 1;
const OUT_VELOCITY: usize = 2;
const OUT_ACCENT: usize = 3;
const OUT_WHEEL: usize = 4;
const OUT_PITCH: usize = 5;
const OUT_MASK: usize = 6;

const PORTS: &[PortInfo] = &[
    port("gate", PortType::Gate, true),
    port("pitch", PortType::Pitch, true),
    port("open", PortType::Gate, true),
    port("velocity", PortType::UnipolarCv, true),
    port("accent", PortType::UnipolarCv, true),
    port("mask", PortType::Cv, true),
    port("gate", PortType::Gate, false),
    port("open", PortType::Gate, false),
    port("velocity", PortType::UnipolarCv, false),
    port("accent", PortType::UnipolarCv, false),
    port("wheel", PortType::UnipolarCv, false),
    port("pitch", PortType::Pitch, false),
    port("mask", PortType::Cv, false),
];

const PARAMS: &[ParamInfo] = &[
    // -1 = any key.
    param("note", -1.0, 127.0, -1.0, "note", Taper::Stepped),
    // -1 = none.
    param("pedal", -1.0, 127.0, -1.0, "note", Taper::Stepped),
    param("open", -1.0, 127.0, -1.0, "note", Taper::Stepped),
    param("listen", 0.0, 1.0, 1.0, "", Taper::Stepped),
    param("tune", -24.0, 24.0, 0.0, "st", Taper::Linear),
    param("velocity", 0.0, 1.0, 1.0, "", Taper::Stepped),
    param("index", 0.0, 23.0, 0.0, "", Taper::Stepped),
];

pub static DRUM_PAD_INFO: ModuleInfo = ModuleInfo {
    kind: "drum.pad",
    name: "Drum Pad",
    category: Category::Sequencer,
    rate: Rate::Global,
    explain: "Turns a MIDI note or a gate into a drum hit. Set Note to the drum's key (or any key), patch gate and velocity into a drum voice, and open into a hat's open jack.",
    lesson: None,
    requires: &[],
    ports: PORTS,
    params: PARAMS,
    quality: QualitySupport {
        oversampling: false,
        anti_aliasing: false,
        interpolation: false,
    },
    skin: None,
    width_units: 8,
    advanced: &["listen", "index"],
};

/// `x` limited to `lo..=hi`; a NaN or an infinity becomes `lo`.
#[inline]
fn bound(x: f32, lo: f32, hi: f32) -> f32 {
    if x.is_finite() {
        x.clamp(lo, hi)
    } else {
        lo
    }
}

/// Rising edge through 0.5. A NaN or infinite sample is skipped: it neither fires nor lets a held
/// gate fire again after it.
#[inline]
fn rising(high: &mut bool, x: f32) -> bool {
    let was = *high;
    if x.is_finite() {
        *high = x > 0.5;
    }
    *high && !was
}

pub struct DrumPad {
    hits: HitQueue,
    /// The `gate` and `open` outputs, and their level on the last sample.
    pulses: [Pulse; 2],
    up: [bool; 2],
    velocity: f32,
    accent: f32,
    wheel: f32,
    /// Whether the `gate` and `open` jacks were high on the last sample.
    jacks: [bool; 2],
    /// The params last seen by `process`; -1 = any key (`note`) or none (`pedal`, `open`).
    note: i32,
    pedal: i32,
    open: i32,
    listen: bool,
    /// False before the first `process`: every note is kept and checked there.
    known: bool,
    sample_rate: f32,
}

impl DrumPad {
    pub fn new() -> Self {
        DrumPad {
            hits: HitQueue::new(),
            pulses: [Pulse::default(); 2],
            up: [false; 2],
            velocity: 0.0,
            accent: 0.0,
            wheel: 0.0,
            jacks: [false; 2],
            note: -1,
            pedal: -1,
            open: -1,
            listen: true,
            known: false,
            sample_rate: 48000.0,
        }
    }

    /// Audio thread: a note-on at `offset` samples into the next block. No allocation.
    pub fn note_on(&mut self, offset: usize, note: u8, velocity: u8) {
        if !self.known || (self.listen && self.pick(i32::from(note)).is_some()) {
            self.hits.push(offset, 0, note, velocity);
        }
    }

    /// Audio thread: the mod wheel (0..=127), from the start of the next block. No allocation.
    pub fn set_wheel(&mut self, value: u8) {
        self.wheel = f32::from(value.min(127)) / 127.0;
    }

    /// A hit from a jack on output `out`.
    #[inline]
    fn jack_hit(&mut self, out: usize, samples: u32) {
        self.pulses[out].dip |= self.up[out];
        self.pulses[out].hit(samples);
    }

    /// The output MIDI key `key` fires, if it is one of this pad's.
    fn pick(&self, key: i32) -> Option<usize> {
        if !(0..=127).contains(&key) {
            None
        } else if key == self.note || key == self.pedal {
            Some(GATE)
        } else if key == self.open {
            Some(OPEN)
        } else if self.note < 0 {
            Some(if self.wheel >= 0.5 { OPEN } else { GATE })
        } else {
            None
        }
    }
}

impl Default for DrumPad {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for DrumPad {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn info(&self) -> &'static ModuleInfo {
        &DRUM_PAD_INFO
    }
    fn prepare(&mut self, sample_rate: f32, _max_block: usize, _q: &QualityConfig) {
        self.sample_rate = sample_rate;
    }

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let n = io.block_len();
        let p = |k: usize| bound(io.param(k).at(0), PARAMS[k].min, PARAMS[k].max);
        self.note = p(0).round() as i32;
        self.pedal = p(1).round() as i32;
        self.open = p(2).round() as i32;
        self.listen = p(3) >= 0.5;
        let tune = p(4);
        let dynamic = p(5) >= 0.5;
        let bit = (1u32 << p(6).round() as u32) as f32;
        self.known = true;
        let wheel = if self.note < 0 { self.wheel } else { 1.0 };
        let pulse = Pulse::samples(self.sample_rate);
        let inputs: [Signal; 6] = std::array::from_fn(|k| io.input(k));

        for i in 0..n {
            // The velocity the last hit on this sample brings, before the velocity jack.
            let mut hit = None;
            while let Some(h) = self.hits.due(i) {
                if let Some(out) = self.pick(i32::from(h.note)).filter(|_| self.listen) {
                    self.pulses[out].hit(pulse);
                    hit = Some(h.velocity);
                }
            }
            let (gate, open) = (inputs[IN_GATE].at(i), inputs[IN_OPEN].at(i));
            if rising(&mut self.jacks[OPEN], open) {
                self.jack_hit(OPEN, pulse);
                hit = Some(2.0 * open - 1.0);
            }
            if rising(&mut self.jacks[GATE], gate) {
                let out = if inputs[IN_PITCH].is_scalar() {
                    Some(GATE)
                } else {
                    // Semitone 0 is MIDI note 60; a non-finite pitch is no key.
                    let key = 60.0 + inputs[IN_PITCH].at(i);
                    self.pick(if key.is_finite() {
                        key.round() as i32
                    } else {
                        -1
                    })
                };
                if let Some(out) = out {
                    self.jack_hit(out, pulse);
                    hit = Some(2.0 * gate - 1.0);
                }
            }
            if let Some(own) = hit {
                (self.velocity, self.accent) = if dynamic {
                    let jack = inputs[IN_VELOCITY];
                    let v = if jack.is_scalar() { own } else { jack.at(i) };
                    (bound(v, 0.0, 1.0), bound(inputs[IN_ACCENT].at(i), 0.0, 1.0))
                } else {
                    (1.0, 0.0)
                };
            }

            let mut rose = false;
            for k in [GATE, OPEN] {
                let up = self.pulses[k].step();
                rose |= up && !self.up[k];
                self.up[k] = up;
                io.output(k)[i] = f32::from(u8::from(up));
            }
            io.output(OUT_VELOCITY)[i] = self.velocity;
            io.output(OUT_ACCENT)[i] = self.accent;
            io.output(OUT_WHEEL)[i] = wheel;
            io.output(OUT_PITCH)[i] = tune;
            let mask = inputs[IN_MASK].at(i);
            let mask = if mask.is_finite() { mask } else { 0.0 };
            io.output(OUT_MASK)[i] = if rose { mask + bit } else { mask };
        }
        self.hits.end_block(n);
    }

    fn reset(&mut self) {
        let sample_rate = self.sample_rate;
        *self = DrumPad::new();
        self.sample_rate = sample_rate;
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<DrumPad>() {
            self.pulses = o.pulses;
            self.up = o.up;
            self.velocity = o.velocity;
            self.accent = o.accent;
            self.wheel = o.wheel;
            self.jacks = o.jacks;
        }
    }
}
