//! Cymbals: `drum.cymbal` (a crash) and `drum.ride`, two sounds for `drum_voice` on one source
//! of metal.

use crate::dsp::{Svf, SvfCoeffs};
use crate::info::{Category, ModuleInfo, ParamInfo, Rate};
use crate::io::ProcessIo;

use super::drum_voice::{fall, Synth, Voice};
use super::drums::{
    exp, lin, max_hz, p, square, t60, Rng, ACCENT, FLOOR, LEVEL, NO_QUALITY, TAU, THUMP_PORTS,
    VEL_SENS,
};

// ---- metal -----------------------------------------------------------------------------------

/// The squares of each voice (Hz), chosen by us with no simple ratio between any two.
pub const CYMBAL_HZ: [f32; 6] = [263.0, 391.5, 487.0, 619.0, 742.3, 977.0];
pub const RIDE_HZ: [f32; 6] = [318.0, 467.0, 583.7, 811.0, 1049.0, 1283.0];

/// How far each square bends the frequency of the next one. Unbent, the six are a steady chord
/// with a few loud lines; bent, each line breaks into a dense cluster, as the many modes of a
/// struck plate do. Much more than this and the metal is plain noise.
const BEND: f32 = 0.22;

/// What brings the slope of the squares to the level of white noise, in seconds.
const EDGE_S: f32 = 125e-6;

/// Six square waves in a ring, averaged. The phases run on from hit to hit, so no two hits are
/// quite the same.
#[derive(Debug, Clone, Copy)]
struct Metal {
    phase: [f32; 6],
    /// The squares' last sample, each of which bends the next square.
    last: [f32; 6],
    average: f32,
}

/// The phase steps of the squares and the gain of their slope.
struct MetalBlock {
    steps: [f32; 6],
    edge: f32,
}

impl MetalBlock {
    /// The squares at `hz`, shifted by the frequency ratio `tune`.
    fn new(hz: [f32; 6], tune: f32, sr: f32) -> Self {
        MetalBlock {
            steps: hz.map(|f| (f * tune).min(max_hz(sr) / (1.0 + BEND)) / sr),
            edge: EDGE_S * sr,
        }
    }
}

impl Metal {
    fn new() -> Self {
        Metal {
            phase: [0.0, 0.31, 0.13, 0.57, 0.77, 0.42],
            last: [0.0; 6],
            average: 0.0,
        }
    }

    /// The slope of the average: its harmonics are level up to the treble, where the plain
    /// squares would leave a low chord under a dull top.
    #[inline]
    fn next(&mut self, b: &MetalBlock) -> f32 {
        let last = self.last;
        for j in 0..6 {
            let dt = b.steps[j] * (1.0 + BEND * last[(j + 5) % 6]);
            let ph = self.phase[j] + dt;
            self.phase[j] = if ph >= 1.0 { ph - 1.0 } else { ph };
            self.last[j] = square(self.phase[j], dt);
        }
        let before = self.average;
        self.average = self.last.iter().sum::<f32>() * (1.0 / 6.0);
        (self.average - before) * b.edge
    }
}

/// The frequency ratio of `tune_st`, and what `tone` multiplies a band's frequency by.
fn tune_tone(io: &ProcessIo, tune: usize, tone: usize) -> (f32, f32) {
    (
        2f32.powf(p(io, tune, -24.0, 24.0) / 12.0),
        0.7 * 2f32.powf(p(io, tone, 0.0, 1.0)),
    )
}

/// The band-pass around `hz`.
fn band(hz: f32, sr: f32) -> SvfCoeffs {
    SvfCoeffs::compute(hz.min(max_hz(sr)), 0.5, sr)
}

// ---- cymbal ----------------------------------------------------------------------------------

const C_TUNE: usize = 0;
const C_DECAY: usize = 1;
const C_TONE: usize = 2;
const C_WASH: usize = 3;

const CYMBAL_PARAMS: &[ParamInfo] = &[
    lin("tune_st", -12.0, 12.0, 0.0, "st"),
    exp("decay_ms", 300.0, 4000.0, 1200.0, "ms"),
    lin("tone", 0.0, 1.0, 0.5, ""),
    lin("wash", 0.0, 1.0, 0.6, ""),
    LEVEL,
    VEL_SENS,
    ACCENT,
];

pub static CYMBAL_INFO: ModuleInfo = ModuleInfo {
    kind: "drum.cymbal",
    name: "Cymbal",
    category: Category::Source,
    rate: Rate::Global,
    explain: "A crash cymbal: a bright splash that darkens as it rings out. Wash goes from ringing metal to a rush of air, Tone sets how bright it is. Send it a gate on the first beat of a section.",
    lesson: None,
    requires: &[],
    ports: THUMP_PORTS,
    params: CYMBAL_PARAMS,
    quality: NO_QUALITY,
    skin: None,
    width_units: 8,
    advanced: &["level_db", "vel_sens", "accent_db"],
};

/// Gain into the `tanh` that bounds the voice: brings a default hit to the level of the drums.
const CYMBAL_TRIM: f32 = 1.5;

pub type Cymbal = Voice<CymbalSynth>;

#[derive(Debug, Clone, Copy)]
pub struct CymbalSynth {
    metal: Metal,
    rng: Rng,
    /// The low band, which lasts, and the high band, which dies first; then their envelopes.
    bands: [Svf; 2],
    env: [f32; 2],
}

pub struct CymbalBlock {
    metal: MetalBlock,
    wash: f32,
    bands: [SvfCoeffs; 2],
    fall: [f32; 2],
}

impl Synth for CymbalSynth {
    const INFO: &'static ModuleInfo = &CYMBAL_INFO;
    type Block = CymbalBlock;

    fn new() -> Self {
        CymbalSynth {
            metal: Metal::new(),
            rng: Rng(0x9B05_688C),
            bands: [Svf::new(); 2],
            env: [0.0; 2],
        }
    }

    fn block(io: &ProcessIo, sr: f32) -> CymbalBlock {
        let (tune, tone) = tune_tone(io, C_TUNE, C_TONE);
        let decay = p(io, C_DECAY, 10.0, 20000.0);
        CymbalBlock {
            metal: MetalBlock::new(CYMBAL_HZ, tune, sr),
            wash: p(io, C_WASH, 0.0, 1.0),
            bands: [3200.0, 8000.0].map(|hz| band(hz * tone, sr)),
            fall: [decay, 0.45 * decay].map(|ms| t60(ms, sr)),
        }
    }

    fn hit(&mut self) {
        self.env = [1.0; 2];
    }

    #[inline]
    fn next(&mut self, b: &CymbalBlock, _age: u32) -> (f32, bool) {
        let metal = self.metal.next(&b.metal);
        let x = metal + b.wash * (self.rng.white() - metal);
        let [low, high] = &mut self.bands;
        let y = low.process_with_coeffs_multi(x, &b.bands[0]).bandpass * self.env[0]
            + high.process_with_coeffs_multi(x, &b.bands[1]).bandpass * self.env[1];
        self.env[0] *= b.fall[0];
        self.env[1] = fall(self.env[1], b.fall[1]);
        let on = self.env[0] >= FLOOR;
        if !on {
            self.bands = [Svf::new(); 2];
        }
        ((y * CYMBAL_TRIM).tanh(), on)
    }
}

// ---- ride ------------------------------------------------------------------------------------

const R_TUNE: usize = 0;
const R_DECAY: usize = 1;
const R_TONE: usize = 2;
const R_PING: usize = 3;

const RIDE_PARAMS: &[ParamInfo] = &[
    lin("tune_st", -12.0, 12.0, 0.0, "st"),
    exp("decay_ms", 200.0, 3000.0, 900.0, "ms"),
    lin("tone", 0.0, 1.0, 0.5, ""),
    lin("ping", 0.0, 1.0, 0.55, ""),
    LEVEL,
    VEL_SENS,
    ACCENT,
];

pub static RIDE_INFO: ModuleInfo = ModuleInfo {
    kind: "drum.ride",
    name: "Ride",
    category: Category::Source,
    rate: Rate::Global,
    explain: "A ride cymbal: the ping of the stick over a soft, steady shimmer. Ping sets how clearly each stroke speaks, Tone how bright the shimmer is. Send it a gate on every 8th.",
    lesson: None,
    requires: &[],
    ports: THUMP_PORTS,
    params: RIDE_PARAMS,
    quality: NO_QUALITY,
    skin: None,
    width_units: 8,
    advanced: &["level_db", "vel_sens", "accent_db"],
};

/// Gain into the `tanh` that bounds the voice: brings a default hit to the level of the drums.
const RIDE_TRIM: f32 = 1.6;

/// The two sines of the ping (Hz).
const PING_HZ: [f32; 2] = [3120.0, 4710.0];

/// How far the metal shakes the phase of the ping, in cycles. Steady sines are a toy bell;
/// shaken, each is a small cluster of tones that belongs to the ring.
const PING_SHAKE: f32 = 0.4;

pub type Ride = Voice<RideSynth>;

#[derive(Debug, Clone, Copy)]
pub struct RideSynth {
    metal: Metal,
    rng: Rng,
    bp: Svf,
    ping: [f32; 2],
    /// The ring, the ping and the tick of the stick.
    env: [f32; 3],
}

pub struct RideBlock {
    metal: MetalBlock,
    ping_steps: [f32; 2],
    bp: SvfCoeffs,
    /// The level of the ring under the ping, and of the ping.
    ring: f32,
    ping: f32,
    fall: [f32; 3],
}

impl Synth for RideSynth {
    const INFO: &'static ModuleInfo = &RIDE_INFO;
    type Block = RideBlock;

    fn new() -> Self {
        RideSynth {
            metal: Metal::new(),
            rng: Rng(0x1F83_D9AB),
            bp: Svf::new(),
            ping: [0.0, 0.4],
            env: [0.0; 3],
        }
    }

    fn block(io: &ProcessIo, sr: f32) -> RideBlock {
        let (tune, tone) = tune_tone(io, R_TUNE, R_TONE);
        let decay = p(io, R_DECAY, 10.0, 20000.0);
        let ping = p(io, R_PING, 0.0, 1.0);
        RideBlock {
            metal: MetalBlock::new(RIDE_HZ, tune, sr),
            ping_steps: PING_HZ.map(|f| (f * tune).min(max_hz(sr)) / sr),
            bp: band(5500.0 * tone, sr),
            ring: 1.0 - 0.6 * ping,
            ping,
            fall: [decay, 0.5 * decay, 3.0].map(|ms| t60(ms, sr)),
        }
    }

    fn hit(&mut self) {
        self.env = [1.0, 0.25, 0.5];
    }

    #[inline]
    fn next(&mut self, b: &RideBlock, _age: u32) -> (f32, bool) {
        let (metal, white) = (self.metal.next(&b.metal), self.rng.white());
        let [ring, ping, tick] = self.env;
        let mut tones = 0.0;
        for (ph, dt) in self.ping.iter_mut().zip(b.ping_steps) {
            *ph += dt;
            if *ph >= 1.0 {
                *ph -= 1.0;
            }
            tones += (TAU * (*ph + PING_SHAKE * self.metal.average)).sin();
        }
        let x = self
            .bp
            .process_with_coeffs_multi(0.75 * metal + 0.25 * white, &b.bp)
            .bandpass;
        let y = x * ring * b.ring + (tones * ping + white * tick) * b.ping;
        self.env[0] *= b.fall[0];
        self.env[1] = fall(ping, b.fall[1]);
        self.env[2] = fall(tick, b.fall[2]);
        let on = self.env[0] >= FLOOR;
        if !on {
            self.bp = Svf::new();
        }
        ((y * RIDE_TRIM).tanh(), on)
    }
}
