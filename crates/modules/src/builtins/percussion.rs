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

/// What one kind of voice adds to `Voice`: its sound at full level.
pub trait Synth: Copy + Send + 'static {
    /// The params as read once per block.
    type Block;
    fn new() -> Self;
    fn info() -> &'static ModuleInfo;
    fn block(io: &ProcessIo, sr: f32) -> Self::Block;
    fn hit(&mut self);
    /// The next sample, and whether the hit goes on after it.
    fn next(&mut self, b: &Self::Block) -> (f32, bool);
}

/// Gain into the `tanh` that bounds a voice: brings a default hit to the level of the drums.
const TRIM: f32 = 2.0;

/// The part every voice shares: the trigger, hit gain, level, fade-in and playhead. The params
/// of a voice end with `LEVEL`, `VEL_SENS` and `ACCENT`.
#[derive(Debug, Clone, Copy)]
pub struct Voice<S> {
    synth: S,
    trig: Edge,
    declick: Declick,
    gain: f32,
    active: bool,
    age: u32,
    sample_rate: f32,
}

impl<S: Synth> Voice<S> {
    pub fn new() -> Self {
        Voice {
            synth: S::new(),
            trig: Edge(false),
            declick: Declick::default(),
            gain: 1.0,
            active: false,
            age: 0,
            sample_rate: 48000.0,
        }
    }
}

impl<S: Synth> Default for Voice<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Synth> Module for Voice<S> {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn info(&self) -> &'static ModuleInfo {
        S::info()
    }
    fn prepare(&mut self, sample_rate: f32, _max_block: usize, _q: &QualityConfig) {
        self.sample_rate = sample_rate;
    }

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let sr = self.sample_rate;
        let n = io.block_len();
        let (gate, accent, vel) = (io.input(0), io.input(1), io.input(2));
        let block = S::block(io, sr);
        let shared = S::info().params.len() - 3;
        let level = db(p(io, shared, -60.0, 12.0));
        let (sens, acc_db) = (p(io, shared + 1, 0.0, 1.0), p(io, shared + 2, 0.0, 24.0));
        let rn = attack_len(sr);
        for (i, o) in io.output(0)[..n].iter_mut().enumerate() {
            if self.trig.rising(gate.at(i)) {
                self.declick.hit();
                self.synth.hit();
                self.gain = hit_gain(vel, accent, gate.at(i), i, sens, acc_db);
                (self.active, self.age) = (true, 0);
            }
            let mut x = 0.0;
            if self.active {
                (x, self.active) = self.synth.next(&block);
                x = (x * TRIM).tanh() * self.gain * level;
                self.age = self.age.saturating_add(1);
            }
            *o = self.declick.apply(x, rn);
        }
    }

    fn view(&self, out: &mut ModuleView) {
        out.valid = self.active;
        out.position = self.age as f32 / self.sample_rate;
    }

    fn reset(&mut self) {
        *self = Voice {
            sample_rate: self.sample_rate,
            ..Voice::new()
        };
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<Self>() {
            *self = *o;
        }
    }
}

// ---- shaker ----------------------------------------------------------------------------------

const S_ATTACK: usize = 0;
const S_DECAY: usize = 1;
const S_GRAIN: usize = 2;
const S_TONE: usize = 3;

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

pub type Shaker = Voice<ShakerSynth>;

#[derive(Debug, Clone, Copy)]
pub struct ShakerSynth {
    rng: Rng,
    hp: Svf,
    lp: Svf,
    env: f32,
    rising: bool,
    /// The grain's current random value, its smoothed copy and the samples until the next one.
    grain: f32,
    smooth: f32,
    count: u32,
}

pub struct ShakerBlock {
    /// What the rise adds per sample, and what the fall multiplies by.
    rise: f32,
    fall: f32,
    grain: f32,
    /// Samples per random value, and the smoothing coefficient.
    grain_len: u32,
    grain_lp: f32,
    hp: SvfCoeffs,
    lp: SvfCoeffs,
}

impl Synth for ShakerSynth {
    type Block = ShakerBlock;

    fn new() -> Self {
        ShakerSynth {
            rng: Rng(0x510E_527F),
            hp: Svf::new(),
            lp: Svf::new(),
            env: 0.0,
            rising: false,
            grain: 0.0,
            smooth: 0.0,
            count: 0,
        }
    }

    fn info() -> &'static ModuleInfo {
        &SHAKER_INFO
    }

    fn block(io: &ProcessIo, sr: f32) -> ShakerBlock {
        let corner = 2800.0 * 2.5f32.powf(p(io, S_TONE, 0.0, 1.0));
        ShakerBlock {
            rise: (1.0 - RISE_FROM) / (p(io, S_ATTACK, 0.5, 1000.0) * 0.001 * sr),
            fall: t60(p(io, S_DECAY, 5.0, 10000.0), sr),
            grain: p(io, S_GRAIN, 0.0, 1.0),
            grain_len: ((0.0011 * sr) as u32).max(1),
            grain_lp: 1.0 - (-1.0 / (0.0005 * sr)).exp(),
            hp: SvfCoeffs::compute(corner.min(max_hz(sr)), 0.3, sr),
            lp: SvfCoeffs::compute((2.0 * corner).min(max_hz(sr)), 0.3, sr),
        }
    }

    fn hit(&mut self) {
        (self.env, self.rising) = (RISE_FROM, true);
    }

    #[inline]
    fn next(&mut self, b: &ShakerBlock) -> (f32, bool) {
        if self.count == 0 {
            self.count = b.grain_len;
            self.grain = 0.5 + 0.5 * self.rng.white();
        }
        self.count -= 1;
        self.smooth += b.grain_lp * (self.grain - self.smooth);
        let noise = self
            .hp
            .process_with_coeffs_multi(self.rng.white(), &b.hp)
            .highpass;
        let x = self.lp.process_with_coeffs(noise, &b.lp)
            * self.env
            * (1.0 - b.grain + 1.6 * b.grain * self.smooth);
        if self.rising {
            self.env += b.rise;
            if self.env >= 1.0 {
                (self.env, self.rising) = (1.0, false);
            }
            return (x, true);
        }
        self.env *= b.fall;
        let on = self.env >= FLOOR;
        if !on {
            (self.hp, self.lp) = (Svf::new(), Svf::new());
        }
        (x, on)
    }
}

// ---- cowbell ---------------------------------------------------------------------------------

const B_TUNE: usize = 0;
const B_DECAY: usize = 1;
const B_TONE: usize = 2;
const B_DRIVE: usize = 3;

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

pub type Cowbell = Voice<CowbellSynth>;

#[derive(Debug, Clone, Copy)]
pub struct CowbellSynth {
    phase: [f32; 3],
    bp: Svf,
    /// The knock, the body and the ring.
    env: [f32; 3],
}

pub struct CowbellBlock {
    /// Phase steps of the partials, and what each envelope multiplies by.
    dt: [f32; 3],
    fall: [f32; 3],
    tone: f32,
    bp: SvfCoeffs,
    /// The drive's gain and normalisation.
    drive: (f32, f32),
}

impl Synth for CowbellSynth {
    type Block = CowbellBlock;

    fn new() -> Self {
        CowbellSynth {
            phase: [0.0; 3],
            bp: Svf::new(),
            env: [0.0; 3],
        }
    }

    fn info() -> &'static ModuleInfo {
        &COWBELL_INFO
    }

    fn block(io: &ProcessIo, sr: f32) -> CowbellBlock {
        let tune = p(io, B_TUNE, 1.0, 10000.0);
        let decay = p(io, B_DECAY, 5.0, 10000.0);
        CowbellBlock {
            dt: RATIOS.map(|r| (tune * r).min(max_hz(sr)) / sr),
            fall: [60.0, decay, 0.25 * decay].map(|ms| t60(ms, sr)),
            tone: p(io, B_TONE, 0.0, 1.0),
            bp: SvfCoeffs::compute(2200f32.min(max_hz(sr)), 0.5, sr),
            drive: drive_consts(p(io, B_DRIVE, 0.0, 36.0)),
        }
    }

    fn hit(&mut self) {
        self.phase = [0.0; 3];
        self.env = [0.6, 0.4, 0.35];
    }

    #[inline]
    fn next(&mut self, b: &CowbellBlock) -> (f32, bool) {
        for (ph, dt) in self.phase.iter_mut().zip(b.dt) {
            *ph += dt;
            if *ph >= 1.0 {
                *ph -= 1.0;
            }
        }
        let [low, high, top] = self.phase;
        let pair = 0.5 * (triangle_blamp(low, b.dt[0]) + triangle_blamp(high, b.dt[1]));
        let dry = drive(pair, b.drive.0, b.drive.1);
        let band = self.bp.process_with_coeffs_multi(dry, &b.bp).bandpass * b.bp.k;
        let [knock, body, ring] = self.env;
        let x = (dry + b.tone * (band - dry)) * (knock + body) + (TAU * top).sin() * ring * b.tone;
        for (e, k) in self.env.iter_mut().zip(b.fall) {
            *e *= k;
            if *e < 1e-6 {
                *e = 0.0;
            }
        }
        // A short Decay makes the knock the longer part, so both have to be over.
        let on = self.env[0] >= FLOOR || self.env[1] >= FLOOR;
        if !on {
            self.bp = Svf::new();
        }
        (x, on)
    }
}
