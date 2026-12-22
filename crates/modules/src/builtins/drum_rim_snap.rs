//! `drum.rim`, a dry wooden rim click, and `drum.snap`, a finger snap. Triggering and
//! declicking are in `drum_voice`; decay times follow the other voices (see `drums`).

use crate::dsp::{Svf, SvfCoeffs};
use crate::info::{Category, ModuleInfo, ParamInfo, Rate};
use crate::io::ProcessIo;

use super::drum_voice::{fall, Synth, Voice};
use super::drums::{
    drive, drive_consts, exp, lin, max_hz, p, t60, Rng, ACCENT, FLOOR, LEVEL, NO_QUALITY, TAU,
    THUMP_PORTS, VEL_SENS,
};

/// The sine of `phase` after one step of `hz / sr`.
#[inline]
fn sine(phase: &mut f32, step: f32) -> f32 {
    *phase += step;
    *phase -= phase.floor();
    (TAU * *phase).sin()
}

// ---- rim -------------------------------------------------------------------------------------

const RIM_PARAMS: &[ParamInfo] = &[
    exp("tune_hz", 300.0, 2500.0, 820.0, "Hz"),
    exp("decay_ms", 10.0, 300.0, 45.0, "ms"),
    lin("tick", 0.0, 1.0, 0.4, ""),
    lin("tone", 0.0, 1.0, 0.5, ""),
    lin("drive_db", 0.0, 30.0, 6.0, "dB"),
    LEVEL,
    VEL_SENS,
    ACCENT,
];

pub static RIM_INFO: ModuleInfo = ModuleInfo {
    kind: "drum.rim",
    name: "Rim",
    category: Category::Source,
    rate: Rate::Global,
    explain: "A rim click: two short tuned tones and a tick of noise, like a stick on the edge of a drum. Tune is the pitch of the wood, Tone its upper ring, Tick the stick. Send it a gate.",
    lesson: None,
    requires: &[],
    ports: THUMP_PORTS,
    params: RIM_PARAMS,
    quality: NO_QUALITY,
    skin: None,
    width_units: 8,
    advanced: &["level_db", "vel_sens", "accent_db"],
};

pub type Rim = Voice<RimSynth>;

#[derive(Debug, Clone, Copy)]
pub struct RimSynth {
    rng: Rng,
    bp: Svf,
    ph1: f32,
    ph2: f32,
    low: f32,
    high: f32,
    tick: f32,
}

pub struct RimBlock {
    /// Phase steps of the two sines.
    s1: f32,
    s2: f32,
    k_low: f32,
    k_high: f32,
    k_tick: f32,
    w_high: f32,
    w_tick: f32,
    /// Drive gain and its normalisation.
    g: f32,
    norm: f32,
    bp: SvfCoeffs,
}

impl Synth for RimSynth {
    const INFO: &'static ModuleInfo = &RIM_INFO;
    type Block = RimBlock;

    fn new() -> Self {
        RimSynth {
            rng: Rng(0x3C6E_F372),
            bp: Svf::new(),
            ph1: 0.0,
            ph2: 0.0,
            low: 1.0,
            high: 1.0,
            tick: 1.0,
        }
    }

    fn block(io: &ProcessIo, sr: f32) -> RimBlock {
        let tune = p(io, 0, 20.0, 10000.0);
        let decay = p(io, 1, 5.0, 10000.0);
        let (g, norm) = drive_consts(p(io, 4, 0.0, 36.0));
        RimBlock {
            s1: tune.min(max_hz(sr)) / sr,
            s2: (tune * 2.27).min(max_hz(sr)) / sr,
            k_low: t60(decay, sr),
            k_high: t60(0.55 * decay, sr),
            k_tick: t60(4.0, sr),
            w_high: 0.25 + 0.45 * p(io, 3, 0.0, 1.0),
            w_tick: 1.2 * p(io, 2, 0.0, 1.0),
            g,
            norm,
            bp: SvfCoeffs::compute(3500f32.min(max_hz(sr)), 0.5, sr),
        }
    }

    fn hit(&mut self) {
        *self = RimSynth {
            rng: self.rng,
            bp: self.bp,
            ..Self::new()
        };
    }

    #[inline]
    fn next(&mut self, b: &RimBlock, _age: u32) -> (f32, bool) {
        let white = self.rng.white();
        let noise = self.bp.process_with_coeffs_multi(white, &b.bp).bandpass;
        let x = sine(&mut self.ph1, b.s1) * 0.75 * self.low
            + sine(&mut self.ph2, b.s2) * b.w_high * self.high
            + noise * b.w_tick * self.tick;
        self.low *= b.k_low;
        self.high = fall(self.high, b.k_high);
        self.tick = fall(self.tick, b.k_tick);
        let on = self.low >= FLOOR / b.g;
        if !on {
            self.bp = Svf::new();
        }
        (drive(x, b.g, b.norm), on)
    }
}

// ---- snap ------------------------------------------------------------------------------------

const SNAP_PARAMS: &[ParamInfo] = &[
    exp("tune_hz", 800.0, 4000.0, 1900.0, "Hz"),
    exp("decay_ms", 30.0, 500.0, 110.0, "ms"),
    lin("body", 0.0, 1.0, 0.35, ""),
    lin("tone", 0.0, 1.0, 0.5, ""),
    LEVEL,
    VEL_SENS,
    ACCENT,
];

pub static SNAP_INFO: ModuleInfo = ModuleInfo {
    kind: "drum.snap",
    name: "Snap",
    category: Category::Source,
    rate: Rate::Global,
    explain: "A finger snap: two quick bursts of tuned noise and a short tail. Tune is the size of the hand, Body the knock under it, Tone goes from hollow to airy. Send it a gate.",
    lesson: None,
    requires: &[],
    ports: THUMP_PORTS,
    params: SNAP_PARAMS,
    quality: NO_QUALITY,
    skin: None,
    width_units: 8,
    advanced: &["level_db", "vel_sens", "accent_db"],
};

/// When the second burst starts after the hit, and its linear rise, in ms.
const SECOND_MS: f32 = 9.0;
const RISE_MS: f32 = 0.5;

pub type Snap = Voice<SnapSynth>;

#[derive(Debug, Clone, Copy)]
pub struct SnapSynth {
    rng: Rng,
    bp: Svf,
    phase: f32,
    first: f32,
    /// Held at 1 until the second burst starts, `SECOND_MS` into the hit.
    second: f32,
    tail: f32,
    body: f32,
}

pub struct SnapBlock {
    /// Phase step of the body.
    step: f32,
    w_body: f32,
    k_burst: f32,
    k_tail: f32,
    k_body: f32,
    /// Samples to the second burst, and its rise per sample.
    wait: u32,
    rise: f32,
    bp: SvfCoeffs,
}

impl Synth for SnapSynth {
    const INFO: &'static ModuleInfo = &SNAP_INFO;
    type Block = SnapBlock;

    fn new() -> Self {
        SnapSynth {
            rng: Rng(0xA54F_F53A),
            bp: Svf::new(),
            phase: 0.0,
            first: 1.0,
            second: 1.0,
            tail: 1.0,
            body: 1.0,
        }
    }

    fn block(io: &ProcessIo, sr: f32) -> SnapBlock {
        let tune = p(io, 0, 20.0, 10000.0).min(max_hz(sr));
        let res = 0.6 + 0.25 * (1.0 - p(io, 3, 0.0, 1.0));
        SnapBlock {
            step: 0.45 * tune / sr,
            w_body: p(io, 2, 0.0, 1.0),
            k_burst: t60(30.0, sr),
            k_tail: t60(p(io, 1, 5.0, 10000.0), sr),
            k_body: t60(25.0, sr),
            wait: (SECOND_MS * 0.001 * sr) as u32,
            rise: 1.0 / (RISE_MS * 0.001 * sr),
            bp: SvfCoeffs::compute(tune, res, sr),
        }
    }

    fn hit(&mut self) {
        *self = SnapSynth {
            rng: self.rng,
            bp: self.bp,
            ..Self::new()
        };
    }

    #[inline]
    fn next(&mut self, b: &SnapBlock, age: u32) -> (f32, bool) {
        let white = self.rng.white();
        let noise = self.bp.process_with_coeffs_multi(white, &b.bp).bandpass;
        let mut env = self.first + 0.35 * self.tail;
        if age >= b.wait {
            env += 0.55 * self.second * ((age - b.wait) as f32 * b.rise).min(1.0);
            self.second = fall(self.second, b.k_burst);
        }
        let x = noise * env + sine(&mut self.phase, b.step) * b.w_body * self.body;
        self.first = fall(self.first, b.k_burst);
        self.tail *= b.k_tail;
        self.body = fall(self.body, b.k_body);
        // The first burst alone is far above the floor until the second one has started.
        let on = env >= FLOOR;
        if !on {
            self.bp = Svf::new();
        }
        ((x * 1.3).tanh(), on)
    }
}
