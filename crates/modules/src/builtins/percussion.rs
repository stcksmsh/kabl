//! Hand percussion: `drum.shaker` and `drum.cowbell`. They follow the conventions of the drum
//! voices (`drums`): the same jacks, velocity and accent on the trigger sample, a click-free
//! retrigger, and nothing to compute while silent.

use crate::dsp::{triangle_blamp, Svf, SvfCoeffs};
use crate::info::{Category, ModuleInfo, ParamInfo, Rate};
use crate::io::ProcessIo;
use crate::module::{Module, QualityConfig};
use crate::view::ModuleView;

use super::drums::{
    attack_len, db, drive, drive_consts, exp, hit_gain, lin, max_hz, p, t60, Declick, Edge, Rng,
    ACCENT, FLOOR, LEVEL, LN_1000, NO_QUALITY, TAU, THUMP_PORTS, VEL_SENS,
};

// ---- shaker ----------------------------------------------------------------------------------

const S_ATTACK: usize = 0;
const S_DECAY: usize = 1;
const S_GRAIN: usize = 2;
const S_TONE: usize = 3;
const S_LEVEL: usize = 4;
const S_VEL: usize = 5;
const S_ACCENT: usize = 6;

const SHAKER_PARAMS: &[ParamInfo] = &[
    exp("attack_ms", 1.0, 60.0, 12.0, "ms"),
    exp("decay_ms", 20.0, 400.0, 90.0, "ms"),
    lin("grain", 0.0, 1.0, 0.4, ""),
    lin("tone", 0.0, 1.0, 0.5, ""),
    LEVEL,
    VEL_SENS,
    ACCENT,
];

pub static SHAKER_INFO: ModuleInfo = ModuleInfo {
    kind: "drum.shaker",
    name: "Shaker",
    category: Category::Source,
    rate: Rate::Global,
    explain: "A shaker: a soft swell of bright noise with a rattle in it. Attack is how slowly the beads land, Grain how loose they are, Tone how bright. Send it a gate on every 16th.",
    lesson: None,
    requires: &[],
    ports: THUMP_PORTS,
    params: SHAKER_PARAMS,
    quality: NO_QUALITY,
    skin: None,
    width_units: 8,
    advanced: &["level_db", "vel_sens", "accent_db"],
};

/// Where the rise starts: not 0, so the hit sounds on the sample of its gate.
const RISE_FROM: f32 = 0.05;

/// The shaker envelope at `t` seconds after a hit, for the face: a straight rise over
/// `attack_ms`, then a fall with a 60 dB time of `decay_ms`.
pub fn shaker_curve(attack_ms: f32, decay_ms: f32, t: f32) -> f32 {
    let attack = attack_ms * 0.001;
    if t < attack {
        RISE_FROM + (1.0 - RISE_FROM) * t / attack
    } else {
        (-LN_1000 * (t - attack) / (decay_ms * 0.001)).exp()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Shaker {
    trig: Edge,
    declick: Declick,
    rng: Rng,
    hp: Svf,
    lp: Svf,
    env: f32,
    rising: bool,
    /// The grain's current random value, its smoothed copy and the samples until the next one.
    grain: f32,
    smooth: f32,
    count: u32,
    gain: f32,
    active: bool,
    age: u32,
    sample_rate: f32,
}

impl Shaker {
    pub fn new() -> Self {
        Shaker {
            trig: Edge(false),
            declick: Declick::default(),
            rng: Rng(0x510E_527F),
            hp: Svf::new(),
            lp: Svf::new(),
            env: 0.0,
            rising: false,
            grain: 0.0,
            smooth: 0.0,
            count: 0,
            gain: 1.0,
            active: false,
            age: 0,
            sample_rate: 48000.0,
        }
    }
}

impl Default for Shaker {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for Shaker {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn info(&self) -> &'static ModuleInfo {
        &SHAKER_INFO
    }
    fn prepare(&mut self, sample_rate: f32, _max_block: usize, _q: &QualityConfig) {
        self.sample_rate = sample_rate;
    }

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let sr = self.sample_rate;
        let n = io.block_len();
        let (gate, accent, vel) = (io.input(0), io.input(1), io.input(2));
        let rise = (1.0 - RISE_FROM) / (p(io, S_ATTACK, 0.5, 1000.0) * 0.001 * sr);
        let k = t60(p(io, S_DECAY, 5.0, 10000.0), sr);
        let grain = p(io, S_GRAIN, 0.0, 1.0);
        let grain_len = ((0.0011 * sr) as u32).max(1);
        let a_grain = 1.0 - (-1.0 / (0.0005 * sr)).exp();
        let corner = 2800.0 * 2.5f32.powf(p(io, S_TONE, 0.0, 1.0));
        let hp = SvfCoeffs::compute(corner.min(max_hz(sr)), 0.3, sr);
        let lp = SvfCoeffs::compute((2.0 * corner).min(max_hz(sr)), 0.3, sr);
        let level = db(p(io, S_LEVEL, -60.0, 12.0));
        let (sens, acc_db) = (p(io, S_VEL, 0.0, 1.0), p(io, S_ACCENT, 0.0, 24.0));
        let rn = attack_len(sr);
        let out = &mut io.output(0)[..n];
        for (i, o) in out.iter_mut().enumerate() {
            if self.trig.rising(gate.at(i)) {
                self.declick.hit();
                (self.env, self.rising) = (RISE_FROM, true);
                self.gain = hit_gain(vel, accent, gate.at(i), i, sens, acc_db);
                self.active = true;
                self.age = 0;
            }
            if !self.active {
                *o = self.declick.apply(0.0, rn);
                continue;
            }
            if self.count == 0 {
                self.count = grain_len;
                self.grain = 0.5 + 0.5 * self.rng.white();
            }
            self.count -= 1;
            self.smooth += a_grain * (self.grain - self.smooth);
            let x = self
                .hp
                .process_with_coeffs_multi(self.rng.white(), &hp)
                .highpass;
            let x = self.lp.process_with_coeffs(x, &lp)
                * self.env
                * (1.0 - grain + 1.6 * grain * self.smooth);
            *o = self.declick.apply((x * 2.0).tanh() * self.gain * level, rn);
            self.age = self.age.saturating_add(1);
            if self.rising {
                self.env += rise;
                if self.env >= 1.0 {
                    (self.env, self.rising) = (1.0, false);
                }
            } else {
                self.env *= k;
                if self.env < FLOOR {
                    self.active = false;
                    (self.hp, self.lp) = (Svf::new(), Svf::new());
                }
            }
        }
    }

    fn view(&self, out: &mut ModuleView) {
        out.valid = self.active;
        out.position = self.age as f32 / self.sample_rate;
    }

    fn reset(&mut self) {
        *self = Shaker {
            sample_rate: self.sample_rate,
            ..Shaker::new()
        };
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<Shaker>() {
            *self = *o;
        }
    }
}

// ---- cowbell ---------------------------------------------------------------------------------

const B_TUNE: usize = 0;
const B_DECAY: usize = 1;
const B_TONE: usize = 2;
const B_DRIVE: usize = 3;
const B_LEVEL: usize = 4;
const B_VEL: usize = 5;
const B_ACCENT: usize = 6;

const COWBELL_PARAMS: &[ParamInfo] = &[
    exp("tune_hz", 300.0, 1200.0, 560.0, "Hz"),
    exp("decay_ms", 40.0, 1000.0, 280.0, "ms"),
    lin("tone", 0.0, 1.0, 0.5, ""),
    lin("drive_db", 0.0, 30.0, 8.0, "dB"),
    LEVEL,
    VEL_SENS,
    ACCENT,
];

pub static COWBELL_INFO: ModuleInfo = ModuleInfo {
    kind: "drum.cowbell",
    name: "Cowbell",
    category: Category::Source,
    rate: Rate::Global,
    explain: "A cowbell: two clashing tones driven together, a hard knock and then a short ring. Tune sets the size of the bell, Tone goes from woody to clanky. Send it a gate.",
    lesson: None,
    requires: &[],
    ports: THUMP_PORTS,
    params: COWBELL_PARAMS,
    quality: NO_QUALITY,
    skin: None,
    width_units: 8,
    advanced: &["level_db", "vel_sens", "accent_db"],
};

/// The three partials over `tune_hz`: two triangles, then the sine of the ring.
const RATIOS: [f32; 3] = [1.0, 1.54, 2.83];

#[derive(Debug, Clone, Copy)]
pub struct Cowbell {
    trig: Edge,
    declick: Declick,
    phase: [f32; 3],
    bp: Svf,
    /// The knock, the body and the ring.
    env: [f32; 3],
    gain: f32,
    active: bool,
    age: u32,
    sample_rate: f32,
}

impl Cowbell {
    pub fn new() -> Self {
        Cowbell {
            trig: Edge(false),
            declick: Declick::default(),
            phase: [0.0; 3],
            bp: Svf::new(),
            env: [0.0; 3],
            gain: 1.0,
            active: false,
            age: 0,
            sample_rate: 48000.0,
        }
    }
}

impl Default for Cowbell {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for Cowbell {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn info(&self) -> &'static ModuleInfo {
        &COWBELL_INFO
    }
    fn prepare(&mut self, sample_rate: f32, _max_block: usize, _q: &QualityConfig) {
        self.sample_rate = sample_rate;
    }

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let sr = self.sample_rate;
        let n = io.block_len();
        let (gate, accent, vel) = (io.input(0), io.input(1), io.input(2));
        let tune = p(io, B_TUNE, 1.0, 10000.0);
        let dt = RATIOS.map(|r| (tune * r).min(max_hz(sr)) / sr);
        let decay = p(io, B_DECAY, 5.0, 10000.0);
        let k = [60.0, decay, 0.25 * decay].map(|ms| t60(ms, sr));
        let tone = p(io, B_TONE, 0.0, 1.0);
        let bp = SvfCoeffs::compute(2200f32.min(max_hz(sr)), 0.5, sr);
        let (g, norm) = drive_consts(p(io, B_DRIVE, 0.0, 36.0));
        let level = db(p(io, B_LEVEL, -60.0, 12.0));
        let (sens, acc_db) = (p(io, B_VEL, 0.0, 1.0), p(io, B_ACCENT, 0.0, 24.0));
        let rn = attack_len(sr);
        let out = &mut io.output(0)[..n];
        for (i, o) in out.iter_mut().enumerate() {
            if self.trig.rising(gate.at(i)) {
                self.declick.hit();
                self.phase = [0.0; 3];
                self.env = [0.6, 0.4, 0.35];
                self.gain = hit_gain(vel, accent, gate.at(i), i, sens, acc_db);
                self.active = true;
                self.age = 0;
            }
            if !self.active {
                *o = self.declick.apply(0.0, rn);
                continue;
            }
            for (ph, dt) in self.phase.iter_mut().zip(dt) {
                *ph += dt;
                if *ph >= 1.0 {
                    *ph -= 1.0;
                }
            }
            let [a, b, c] = self.phase;
            let dry = drive(
                0.5 * (triangle_blamp(a, dt[0]) + triangle_blamp(b, dt[1])),
                g,
                norm,
            );
            let band = self.bp.process_with_coeffs_multi(dry, &bp).bandpass * bp.k;
            let [knock, body, ring] = self.env;
            let x = (dry + tone * (band - dry)) * (knock + body) + (TAU * c).sin() * ring * tone;
            *o = self.declick.apply((x * 2.0).tanh() * self.gain * level, rn);
            self.age = self.age.saturating_add(1);
            for (e, k) in self.env.iter_mut().zip(k) {
                *e *= k;
                if *e < 1e-6 {
                    *e = 0.0;
                }
            }
            // A short Decay makes the knock the longer part, so both have to be over.
            if self.env[0] < FLOOR && self.env[1] < FLOOR {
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
        *self = Cowbell {
            sample_rate: self.sample_rate,
            ..Cowbell::new()
        };
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<Cowbell>() {
            *self = *o;
        }
    }
}
