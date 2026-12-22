//! `drum.rim`, a dry wooden rim click, and `drum.snap`, a finger snap. Triggering, declicking and
//! decay times follow the other voices (see `drums`).

use crate::dsp::{Svf, SvfCoeffs};
use crate::info::{Category, ModuleInfo, ParamInfo, Rate};
use crate::io::ProcessIo;
use crate::module::{Module, QualityConfig};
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

// ---- rim -------------------------------------------------------------------------------------

const R_TUNE: usize = 0;
const R_DECAY: usize = 1;
const R_TICK: usize = 2;
const R_TONE: usize = 3;
const R_DRIVE: usize = 4;
const R_LEVEL: usize = 5;
const R_VEL: usize = 6;
const R_ACCENT: usize = 7;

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
pub struct Rim {
    trig: Edge,
    declick: Declick,
    rng: Rng,
    ph1: f32,
    ph2: f32,
    low: f32,
    high: f32,
    tick: f32,
    bp: Svf,
    gain: f32,
    active: bool,
    age: u32,
    sample_rate: f32,
}

impl Rim {
    pub fn new() -> Self {
        Rim {
            trig: Edge(false),
            declick: Declick::default(),
            rng: Rng(0x3C6E_F372),
            ph1: 0.0,
            ph2: 0.0,
            low: 0.0,
            high: 0.0,
            tick: 0.0,
            bp: Svf::new(),
            gain: 1.0,
            active: false,
            age: 0,
            sample_rate: 48000.0,
        }
    }
}

impl Default for Rim {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for Rim {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn info(&self) -> &'static ModuleInfo {
        &RIM_INFO
    }
    fn prepare(&mut self, sample_rate: f32, _max_block: usize, _q: &QualityConfig) {
        self.sample_rate = sample_rate;
    }

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let sr = self.sample_rate;
        let n = io.block_len();
        let (gate, accent, vel) = (io.input(0), io.input(1), io.input(2));
        let tune = p(io, R_TUNE, 20.0, 10000.0);
        let (s1, s2) = (
            tune.min(max_hz(sr)) / sr,
            (tune * 2.27).min(max_hz(sr)) / sr,
        );
        let decay = p(io, R_DECAY, 5.0, 10000.0);
        let (k1, k2, kt) = (t60(decay, sr), t60(0.55 * decay, sr), t60(4.0, sr));
        let bp = SvfCoeffs::compute(3500f32.min(max_hz(sr)), 0.5, sr);
        let w_tick = 1.2 * p(io, R_TICK, 0.0, 1.0);
        let w_high = 0.25 + 0.45 * p(io, R_TONE, 0.0, 1.0);
        let (g, norm) = drive_consts(p(io, R_DRIVE, 0.0, 36.0));
        let level = db(p(io, R_LEVEL, -60.0, 12.0));
        let (sens, acc_db) = (p(io, R_VEL, 0.0, 1.0), p(io, R_ACCENT, 0.0, 24.0));
        let rn = attack_len(sr);
        let floor = FLOOR / g;
        let out = &mut io.output(0)[..n];
        for (i, o) in out.iter_mut().enumerate() {
            if self.trig.rising(gate.at(i)) {
                self.declick.hit();
                (self.ph1, self.ph2) = (0.0, 0.0);
                (self.low, self.high, self.tick) = (1.0, 1.0, 1.0);
                self.gain = hit_gain(vel, accent, gate.at(i), i, sens, acc_db);
                self.active = true;
                self.age = 0;
            }
            if !self.active {
                *o = self.declick.apply(0.0, rn);
                continue;
            }
            let noise = self
                .bp
                .process_with_coeffs_multi(self.rng.white(), &bp)
                .bandpass;
            let x = sine(&mut self.ph1, s1) * 0.75 * self.low
                + sine(&mut self.ph2, s2) * w_high * self.high
                + noise * w_tick * self.tick;
            *o = self
                .declick
                .apply(drive(x, g, norm) * self.gain * level, rn);
            self.low *= k1;
            self.high = fall(self.high, k2);
            self.tick = fall(self.tick, kt);
            self.age = self.age.saturating_add(1);
            if self.low < floor {
                self.active = false;
                self.bp = Svf::new();
            }
        }
    }

    fn view(&self, out: &mut ModuleView) {
        out.valid = self.active;
        out.position = self.age as f32 / self.sample_rate;
    }

    fn reset(&mut self) {
        *self = Rim {
            sample_rate: self.sample_rate,
            ..Rim::new()
        };
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<Rim>() {
            *self = *o;
        }
    }
}

// ---- snap ------------------------------------------------------------------------------------

const N_TUNE: usize = 0;
const N_DECAY: usize = 1;
const N_BODY: usize = 2;
const N_TONE: usize = 3;
const N_LEVEL: usize = 4;
const N_VEL: usize = 5;
const N_ACCENT: usize = 6;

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

#[derive(Debug, Clone, Copy)]
pub struct Snap {
    trig: Edge,
    declick: Declick,
    rng: Rng,
    phase: f32,
    first: f32,
    /// Held at 1 until the second burst starts, `SECOND_MS` after the hit by `age`.
    second: f32,
    tail: f32,
    body: f32,
    bp: Svf,
    gain: f32,
    active: bool,
    age: u32,
    sample_rate: f32,
}

/// When the second burst starts after the hit, and its linear rise, in ms.
const SECOND_MS: f32 = 9.0;
const RISE_MS: f32 = 0.5;

impl Snap {
    pub fn new() -> Self {
        Snap {
            trig: Edge(false),
            declick: Declick::default(),
            rng: Rng(0xA54F_F53A),
            phase: 0.0,
            first: 0.0,
            second: 0.0,
            tail: 0.0,
            body: 0.0,
            bp: Svf::new(),
            gain: 1.0,
            active: false,
            age: 0,
            sample_rate: 48000.0,
        }
    }
}

impl Default for Snap {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for Snap {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn info(&self) -> &'static ModuleInfo {
        &SNAP_INFO
    }
    fn prepare(&mut self, sample_rate: f32, _max_block: usize, _q: &QualityConfig) {
        self.sample_rate = sample_rate;
    }

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let sr = self.sample_rate;
        let n = io.block_len();
        let (gate, accent, vel) = (io.input(0), io.input(1), io.input(2));
        let tune = p(io, N_TUNE, 20.0, 10000.0).min(max_hz(sr));
        let res = 0.6 + 0.25 * (1.0 - p(io, N_TONE, 0.0, 1.0));
        let bp = SvfCoeffs::compute(tune, res, sr);
        let step = 0.45 * tune / sr;
        let kt = t60(p(io, N_DECAY, 5.0, 10000.0), sr);
        let (kn, kb) = (t60(30.0, sr), t60(25.0, sr));
        let wait = (SECOND_MS * 0.001 * sr) as u32;
        let rise = 1.0 / (RISE_MS * 0.001 * sr);
        let w_body = p(io, N_BODY, 0.0, 1.0);
        let level = db(p(io, N_LEVEL, -60.0, 12.0));
        let (sens, acc_db) = (p(io, N_VEL, 0.0, 1.0), p(io, N_ACCENT, 0.0, 24.0));
        let rn = attack_len(sr);
        let out = &mut io.output(0)[..n];
        for (i, o) in out.iter_mut().enumerate() {
            if self.trig.rising(gate.at(i)) {
                self.declick.hit();
                self.phase = 0.0;
                (self.first, self.second, self.tail, self.body) = (1.0, 1.0, 1.0, 1.0);
                self.gain = hit_gain(vel, accent, gate.at(i), i, sens, acc_db);
                self.active = true;
                self.age = 0;
            }
            if !self.active {
                *o = self.declick.apply(0.0, rn);
                continue;
            }
            let mut env = self.first + 0.35 * self.tail;
            if self.age >= wait {
                env += 0.55 * self.second * ((self.age - wait) as f32 * rise).min(1.0);
                self.second = fall(self.second, kn);
            }
            let noise = self
                .bp
                .process_with_coeffs_multi(self.rng.white(), &bp)
                .bandpass;
            let x = noise * env + sine(&mut self.phase, step) * w_body * self.body;
            *o = self.declick.apply((x * 1.3).tanh() * self.gain * level, rn);
            self.first = fall(self.first, kn);
            self.tail *= kt;
            self.body = fall(self.body, kb);
            self.age = self.age.saturating_add(1);
            // The first burst alone is far above the floor until the second one has started.
            if env < FLOOR {
                self.active = false;
                self.bp = Svf::new();
            }
        }
    }

    fn view(&self, out: &mut ModuleView) {
        out.valid = self.active;
        out.position = self.age as f32 / self.sample_rate;
    }

    fn reset(&mut self) {
        *self = Snap {
            sample_rate: self.sample_rate,
            ..Snap::new()
        };
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<Snap>() {
            *self = *o;
        }
    }
}
