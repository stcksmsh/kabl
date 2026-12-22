//! `kit` and `kit.slot`: a drum kit and one of its slots. A slot refers to a hit, a Sound whose
//! entry module is a `drum.pad`; a cable from the slot's `out` to the kit's `slots` makes it part
//! of the kit. The engine expands both before compiling (`kabl_engine::kit`), so the modules here
//! only write silence, like `sound`: a slot without a hit is silent, and after an expansion both
//! are left unconnected. Their stored values belong to the expansion, so neither declares params;
//! [`SLOT_PARAMS`] says what a slot stores.
//!
//! `kit.strip`: one slot's channel, inserted by the expansion only. The hit comes in on `in` and
//! goes out on `out` after choke and mute, and panned on `bus`.
//!
//! **Choke.** `mask` is the end of the kit's `drum.pad` chain: on every sample it has the bit of
//! each slot that hits. A bit in `choked_by` fades the slot linearly to silence over 5 ms, and it
//! stays there until the slot's own bit (`index`) brings it back over 0.4 ms. When both come on
//! one sample the slot sounds. A strip nothing choked passes its input unchanged.
//!
//! **Mute** glides over 5 ms. A muted slot's pad still sets its bit, so it still chokes.
//!
//! **Pan** is constant power scaled to exactly 1 on both sides at the centre, so a hard pan is
//! 3 dB up on its side (`pan` is 3 dB down at the centre).
//!
//! `kit.sum`: adds the panned outs of two strips to the sum so far, inserted by the expansion only.
//! The sum is not in the strips, so no slot depends on another slot's audio.
//!
//! None of the four is in the catalog (`registry::KNOWN_KINDS`).

use std::f32::consts::{FRAC_PI_4, SQRT_2};

use crate::info::{
    Category, ModuleInfo, ParamInfo, PortInfo, PortType, QualitySupport, Rate, Taper,
};
use crate::io::ProcessIo;
use crate::module::{Module, QualityConfig};

use super::fx::{param, port, STEREO_OUT};

/// Slots a kit plays: one bit each in the choke mask, exact in an `f32`.
pub const KIT_SLOTS: usize = 24;

const LEVEL: ParamInfo = param("level_db", -60.0, 6.0, 0.0, "dB", Taper::Linear);

/// What a `kit.slot` stores besides its hit's own values (`k.<inner>.<param>`, `mN`). A `kit`
/// stores `level_db`, with the same range.
pub const SLOT_PARAMS: &[ParamInfo] = &[
    param("note", 0.0, 127.0, 36.0, "note", Taper::Stepped),
    // -1 = none, for both.
    param("pedal_note", -1.0, 127.0, -1.0, "note", Taper::Stepped),
    param("open_note", -1.0, 127.0, -1.0, "note", Taper::Stepped),
    LEVEL,
    param("pan", -1.0, 1.0, 0.0, "", Taper::Linear),
    param("transpose", -24.0, 24.0, 0.0, "st", Taper::Linear),
    // 0 = no group.
    param("choke", 0.0, 8.0, 0.0, "", Taper::Stepped),
    param("mute", 0.0, 1.0, 0.0, "", Taper::Stepped),
    param("solo", 0.0, 1.0, 0.0, "", Taper::Stepped),
    param("velocity", 0.0, 1.0, 1.0, "", Taper::Stepped),
];

const NO_QUALITY: QualitySupport = QualitySupport {
    oversampling: false,
    anti_aliasing: false,
    interpolation: false,
};

pub static KIT_INFO: ModuleInfo = ModuleInfo {
    kind: "kit",
    name: "Kit",
    category: Category::Source,
    rate: Rate::Global,
    explain: "A drum kit: plays the drums in its slots from the keyboard, or from a sequencer \
              cabled to its note jacks.",
    lesson: None,
    requires: &[],
    ports: &[
        port("gate", PortType::Gate, true),
        port("pitch", PortType::Pitch, true),
        port("velocity", PortType::UnipolarCv, true),
        port("slots", PortType::Audio, true),
        STEREO_OUT,
    ],
    params: &[],
    quality: NO_QUALITY,
    skin: None,
    width_units: 6,
    advanced: &[],
};

pub static KIT_SLOT_INFO: ModuleInfo = ModuleInfo {
    kind: "kit.slot",
    name: "Kit Slot",
    category: Category::Source,
    rate: Rate::Global,
    explain: "One drum of a kit. Its own gate plays it without the kit's notes, and its out \
              carries it alone.",
    lesson: None,
    requires: &[],
    ports: &[
        port("gate", PortType::Gate, true),
        port("open", PortType::Gate, true),
        port("velocity", PortType::UnipolarCv, true),
        port("accent", PortType::UnipolarCv, true),
        port("out", PortType::Audio, false),
    ],
    params: &[],
    quality: NO_QUALITY,
    skin: None,
    width_units: 6,
    advanced: &[],
};

/// What a `kit` (2 channels) and a `kit.slot` (1) run as: silence on `out`.
pub struct KitStub {
    info: &'static ModuleInfo,
    channels: usize,
}

impl KitStub {
    pub fn kit() -> Self {
        KitStub {
            info: &KIT_INFO,
            channels: 2,
        }
    }

    pub fn slot() -> Self {
        KitStub {
            info: &KIT_SLOT_INFO,
            channels: 1,
        }
    }
}

impl Module for KitStub {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn info(&self) -> &'static ModuleInfo {
        self.info
    }

    fn prepare(&mut self, _sample_rate: f32, _max_block: usize, _quality: &QualityConfig) {}

    fn process(&mut self, io: &mut ProcessIo) {
        let n = io.block_len();
        for ch in 0..self.channels {
            io.output(ch)[..n].fill(0.0);
        }
    }

    fn reset(&mut self) {}
}

const fn stereo(name: &'static str, input: bool) -> PortInfo {
    PortInfo {
        width: 2,
        ..port(name, PortType::Audio, input)
    }
}

const STRIP_PARAMS: &[ParamInfo] = &[
    param("index", 0.0, 23.0, 0.0, "", Taper::Stepped),
    param("choked_by", 0.0, 16_777_215.0, 0.0, "", Taper::Stepped),
    param("mute", 0.0, 1.0, 0.0, "", Taper::Stepped),
    param("pan", -1.0, 1.0, 0.0, "", Taper::Linear),
];

pub static KIT_STRIP_INFO: ModuleInfo = ModuleInfo {
    kind: "kit.strip",
    name: "Kit Strip",
    category: Category::Utility,
    rate: Rate::Global,
    explain: "Chokes, mutes and pans one drum of a kit.",
    lesson: None,
    requires: &[],
    ports: &[
        port("in", PortType::Audio, true),
        port("mask", PortType::Cv, true),
        port("out", PortType::Audio, false),
        stereo("bus", false),
    ],
    params: STRIP_PARAMS,
    quality: NO_QUALITY,
    skin: None,
    width_units: 4,
    advanced: &[],
};

const FADE_S: f32 = 0.005;
const RISE_S: f32 = 0.0004;

pub struct KitStrip {
    sample_rate: f32,
    choked: bool,
    /// The gain the choke leaves, 1 when nothing choked the slot.
    choke: f32,
    /// The gain the mute leaves; negative until the first block.
    mute: f32,
}

impl KitStrip {
    pub fn new() -> Self {
        KitStrip {
            sample_rate: 48000.0,
            choked: false,
            choke: 1.0,
            mute: -1.0,
        }
    }
}

impl Default for KitStrip {
    fn default() -> Self {
        Self::new()
    }
}

/// The left and right gain at `pan`.
fn pan_gains(pan: f32) -> [f32; 2] {
    if pan == 0.0 || !pan.is_finite() {
        return [1.0; 2];
    }
    let (sin, cos) = ((pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4).sin_cos();
    [SQRT_2 * cos, SQRT_2 * sin]
}

impl Module for KitStrip {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn info(&self) -> &'static ModuleInfo {
        &KIT_STRIP_INFO
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize, _quality: &QualityConfig) {
        self.sample_rate = sample_rate;
    }

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let n = io.block_len();
        let p = |k: usize| io.param(k).at(0);
        // Float to integer casts saturate, and take a NaN as 0.
        let own = 1u32 << (p(0) as u32).min(KIT_SLOTS as u32 - 1);
        let rivals = p(1) as u32;
        let open = if p(2) >= 0.5 { 0.0 } else { 1.0 };
        let pan = io.param(3);
        let mut at = pan.at(0);
        let [mut left, mut right] = pan_gains(at);
        if self.mute < 0.0 {
            self.mute = open;
        }
        let fall = 1.0 / (FADE_S * self.sample_rate);
        let rise = 1.0 / (RISE_S * self.sample_rate);
        let (input, mask) = (io.input(0), io.input(1));
        for i in 0..n {
            let hits = mask.at(i) as u32;
            if hits & own != 0 {
                self.choked = false;
            } else if hits & rivals != 0 {
                self.choked = true;
            }
            self.choke = if self.choked {
                (self.choke - fall).max(0.0)
            } else {
                (self.choke + rise).min(1.0)
            };
            self.mute += (open - self.mute).clamp(-fall, fall);
            if pan.at(i) != at {
                at = pan.at(i);
                [left, right] = pan_gains(at);
            }
            let y = input.at(i) * (self.choke * self.mute);
            io.output(0)[i] = y;
            io.output(1)[i] = y * left;
            io.output(2)[i] = y * right;
        }
    }

    fn reset(&mut self) {
        *self = KitStrip {
            sample_rate: self.sample_rate,
            ..KitStrip::new()
        };
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<KitStrip>() {
            (self.choked, self.choke, self.mute) = (o.choked, o.choke, o.mute);
        }
    }
}

pub static KIT_SUM_INFO: ModuleInfo = ModuleInfo {
    kind: "kit.sum",
    name: "Kit Sum",
    category: Category::Utility,
    rate: Rate::Global,
    explain: "Adds two drums of a kit to its sum.",
    lesson: None,
    requires: &[],
    ports: &[
        stereo("bus", true),
        stereo("a", true),
        stereo("b", true),
        STEREO_OUT,
    ],
    params: &[],
    quality: NO_QUALITY,
    skin: None,
    width_units: 4,
    advanced: &[],
};

pub struct KitSum;

impl Module for KitSum {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn info(&self) -> &'static ModuleInfo {
        &KIT_SUM_INFO
    }

    fn prepare(&mut self, _sample_rate: f32, _max_block: usize, _quality: &QualityConfig) {}

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let n = io.block_len();
        for ch in 0..2 {
            let [bus, a, b] = [0, 2, 4].map(|k| io.input(k + ch));
            for (i, y) in io.output(ch)[..n].iter_mut().enumerate() {
                *y = bus.at(i) + a.at(i) + b.at(i);
            }
        }
    }

    fn reset(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Signal;

    /// The own out of a strip fed 1, over `len` samples in blocks of 64.
    fn run(m: &mut KitStrip, len: usize, params: [f32; 4], mask: f32) -> Vec<f32> {
        let mut out = [[0f32; 64]; 3];
        let mut own = Vec::new();
        for _ in 0..len / 64 {
            let ins = [1.0, mask].map(Signal::Scalar);
            let ps = params.map(Signal::Scalar);
            let mut refs: Vec<&mut [f32]> = out.iter_mut().map(|b| &mut b[..]).collect();
            m.process(&mut ProcessIo::new(&ins, &mut refs, &ps, 64));
            own.extend_from_slice(&out[0]);
        }
        own
    }

    #[test]
    fn mute_glides_and_a_swap_carries_the_gains() {
        let (open, muted) = ([0.0, 2.0, 0.0, 0.0], [0.0, 2.0, 1.0, 0.0]);
        let mut a = KitStrip::new();
        assert!(run(&mut a, 128, open, 0.0).iter().all(|&y| y == 1.0));
        let fade = run(&mut a, 128, muted, 0.0);
        // The recompiled graph's strip goes on from there.
        let mut b = KitStrip::new();
        b.carry_from(&a);
        let fade = [vec![1.0], fade, run(&mut b, 192, muted, 0.0)].concat();
        for w in fade.windows(2) {
            assert!((0.0..1.01 / 240.0).contains(&(w[0] - w[1])), "{w:?}");
        }
        assert!(fade[230] > 0.0 && fade[241..].iter().all(|&y| y == 0.0));
        // One that starts muted is silent at once.
        assert_eq!(run(&mut KitStrip::new(), 64, muted, 0.0), [0.0; 64]);

        // A choke stays through a swap, until the strip's own bit.
        let mut a = KitStrip::new();
        run(&mut a, 320, open, 2.0);
        let mut b = KitStrip::new();
        b.carry_from(&a);
        assert_eq!(run(&mut b, 64, open, 0.0), [0.0; 64]);
        assert_eq!(run(&mut b, 64, open, 3.0)[20..], [1.0; 44]);
    }
}
