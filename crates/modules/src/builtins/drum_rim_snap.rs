//! `drum.rim`, a dry wooden rim click, and `drum.snap`, a finger snap. Triggering, declicking and
//! decay times follow the other voices (see `drums`).

use crate::dsp::{Svf, SvfCoeffs};
use crate::info::{Category, ModuleInfo, ParamInfo, Rate};
use crate::io::ProcessIo;
use crate::module::Module;
use crate::view::ModuleView;

use super::drums::{
    attack_len, db, drive, drive_consts, exp, hit_gain, lin, max_hz, p, t60, Declick, Edge, Rng,
    ACCENT, FLOOR, LEVEL, NO_QUALITY, TAU, THUMP_PORTS, VEL_SENS,
};

/// One step of an envelope that dies before the voice does: 0 below 1e-6, so it never reaches
/// subnormals.
#[inline]
fn fall(env: f32, k: f32) -> f32 {
    let e = env * k;
    if e < 1e-6 {
        0.0
    } else {
        e
    }
}

/// The sine of `phase` after one step of `hz / sr`.
#[inline]
fn sine(phase: &mut f32, step: f32) -> f32 {
    *phase += step;
    *phase -= phase.floor();
    (TAU * *phase).sin()
}

/// The part of a voice that differs between the two: its envelopes and phases, `default()` being
/// their state at the start of a hit.
pub trait Tone: Copy + Default + Send + 'static {
    /// Its last three params are `LEVEL`, `VEL_SENS` and `ACCENT`.
    const INFO: &'static ModuleInfo;
    const SEED: u32;
    /// What a block needs from the params.
    type Block;
    /// The block's values and the band-pass of the noise.
    fn block(io: &ProcessIo, sr: f32) -> (Self::Block, SvfCoeffs);
    /// The sample `age` samples into the hit from that sample's band-passed `noise`, before the
    /// hit gain and level, and whether the hit goes on after it.
    fn next(&mut self, b: &Self::Block, noise: f32, age: u32) -> (f32, bool);
}

/// A one-shot voice around a `Tone`: trigger, noise source, hit gain and declick.
#[derive(Debug, Clone, Copy)]
pub struct Shot<T> {
    tone: T,
    trig: Edge,
    declick: Declick,
    rng: Rng,
    bp: Svf,
    gain: f32,
    active: bool,
    age: u32,
    sample_rate: f32,
}

pub type Rim = Shot<RimTone>;
pub type Snap = Shot<SnapTone>;

impl<T: Tone> Shot<T> {
    pub fn new() -> Self {
        Shot {
            tone: T::default(),
            trig: Edge(false),
            declick: Declick::default(),
            rng: Rng(T::SEED),
            bp: Svf::new(),
            gain: 1.0,
            active: false,
            age: 0,
            sample_rate: 48000.0,
        }
    }
}

impl<T: Tone> Default for Shot<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Tone> Module for Shot<T> {
    module_sample_rate_basics!(*T::INFO);

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let sr = self.sample_rate;
        let n = io.block_len();
        let (gate, accent, vel) = (io.input(0), io.input(1), io.input(2));
        let (block, bp) = T::block(io, sr);
        let shared = T::INFO.params.len() - 3;
        let level = db(p(io, shared, -60.0, 12.0));
        let sens = p(io, shared + 1, 0.0, 1.0);
        let acc_db = p(io, shared + 2, 0.0, 24.0);
        let rn = attack_len(sr);
        for (i, o) in io.output(0)[..n].iter_mut().enumerate() {
            if self.trig.rising(gate.at(i)) {
                self.declick.hit();
                self.tone = T::default();
                self.gain = hit_gain(vel, accent, gate.at(i), i, sens, acc_db);
                (self.active, self.age) = (true, 0);
            }
            let mut y = 0.0;
            if self.active {
                let white = self.rng.white();
                let noise = self.bp.process_with_coeffs_multi(white, &bp).bandpass;
                let (x, on) = self.tone.next(&block, noise, self.age);
                y = x * self.gain * level;
                self.age = self.age.saturating_add(1);
                if !on {
                    self.active = false;
                    self.bp = Svf::new();
                }
            }
            *o = self.declick.apply(y, rn);
        }
    }

    fn view(&self, out: &mut ModuleView) {
        out.valid = self.active;
        out.position = self.age as f32 / self.sample_rate;
    }

    fn reset(&mut self) {
        let sample_rate = self.sample_rate;
        *self = Self::new();
        self.sample_rate = sample_rate;
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<Self>() {
            *self = *o;
        }
    }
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

#[derive(Debug, Clone, Copy)]
pub struct RimTone {
    ph1: f32,
    ph2: f32,
    low: f32,
    high: f32,
    tick: f32,
}

impl Default for RimTone {
    fn default() -> Self {
        RimTone {
            ph1: 0.0,
            ph2: 0.0,
            low: 1.0,
            high: 1.0,
            tick: 1.0,
        }
    }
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
}

impl Tone for RimTone {
    const INFO: &'static ModuleInfo = &RIM_INFO;
    const SEED: u32 = 0x3C6E_F372;
    type Block = RimBlock;

    fn block(io: &ProcessIo, sr: f32) -> (RimBlock, SvfCoeffs) {
        let tune = p(io, 0, 20.0, 10000.0);
        let decay = p(io, 1, 5.0, 10000.0);
        let (g, norm) = drive_consts(p(io, 4, 0.0, 36.0));
        let block = RimBlock {
            s1: tune.min(max_hz(sr)) / sr,
            s2: (tune * 2.27).min(max_hz(sr)) / sr,
            k_low: t60(decay, sr),
            k_high: t60(0.55 * decay, sr),
            k_tick: t60(4.0, sr),
            w_high: 0.25 + 0.45 * p(io, 3, 0.0, 1.0),
            w_tick: 1.2 * p(io, 2, 0.0, 1.0),
            g,
            norm,
        };
        (block, SvfCoeffs::compute(3500f32.min(max_hz(sr)), 0.5, sr))
    }

    #[inline]
    fn next(&mut self, b: &RimBlock, noise: f32, _age: u32) -> (f32, bool) {
        let x = sine(&mut self.ph1, b.s1) * 0.75 * self.low
            + sine(&mut self.ph2, b.s2) * b.w_high * self.high
            + noise * b.w_tick * self.tick;
        self.low *= b.k_low;
        self.high = fall(self.high, b.k_high);
        self.tick = fall(self.tick, b.k_tick);
        (drive(x, b.g, b.norm), self.low >= FLOOR / b.g)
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

#[derive(Debug, Clone, Copy)]
pub struct SnapTone {
    phase: f32,
    first: f32,
    /// Held at 1 until the second burst starts, `SECOND_MS` into the hit.
    second: f32,
    tail: f32,
    body: f32,
}

impl Default for SnapTone {
    fn default() -> Self {
        SnapTone {
            phase: 0.0,
            first: 1.0,
            second: 1.0,
            tail: 1.0,
            body: 1.0,
        }
    }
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
}

impl Tone for SnapTone {
    const INFO: &'static ModuleInfo = &SNAP_INFO;
    const SEED: u32 = 0xA54F_F53A;
    type Block = SnapBlock;

    fn block(io: &ProcessIo, sr: f32) -> (SnapBlock, SvfCoeffs) {
        let tune = p(io, 0, 20.0, 10000.0).min(max_hz(sr));
        let res = 0.6 + 0.25 * (1.0 - p(io, 3, 0.0, 1.0));
        let block = SnapBlock {
            step: 0.45 * tune / sr,
            w_body: p(io, 2, 0.0, 1.0),
            k_burst: t60(30.0, sr),
            k_tail: t60(p(io, 1, 5.0, 10000.0), sr),
            k_body: t60(25.0, sr),
            wait: (SECOND_MS * 0.001 * sr) as u32,
            rise: 1.0 / (RISE_MS * 0.001 * sr),
        };
        (block, SvfCoeffs::compute(tune, res, sr))
    }

    #[inline]
    fn next(&mut self, b: &SnapBlock, noise: f32, age: u32) -> (f32, bool) {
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
        ((x * 1.3).tanh(), env >= FLOOR)
    }
}
