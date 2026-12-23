//! `drum.rim`, a side stick, and `drum.snap`, a finger snap. Both are one short contact that
//! knocks a bank of damped resonators, with a fading hiss in some of them (`Strike`). Their
//! tables were fitted to measurements of recordings (see `docs/drums/README.md`). Triggering and
//! declicking are in `drum_voice`; decay times follow the other voices (see `drums`).

use std::cell::OnceCell;

use crate::info::{Category, ModuleInfo, ParamInfo, Rate};
use crate::io::{ProcessIo, Signal};
use crate::module::Module;
use crate::view::ModuleView;

use super::drum_voice::{fall, Synth, Voice};
use super::drums::{
    exp, hit_gain, lin, max_hz, p, t60, Rng, ACCENT, FLOOR, LEVEL, LN_1000, NO_QUALITY, TAU,
    THUMP_PORTS,
};

/// A `Voice` whose blocks are cut at every rising edge of the gate, so that a hit always starts
/// on the first sample `Synth::block` sees, and `strength` can read how hard it is there.
#[derive(Debug, Clone, Copy)]
pub struct Struck<S>(Voice<S>);

impl<S: Synth> Struck<S> {
    pub fn new() -> Self {
        Struck(Voice::new())
    }
}

impl<S: Synth> Default for Struck<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Synth> Module for Struck<S> {
    fn info(&self) -> &'static ModuleInfo {
        S::INFO
    }

    fn prepare(
        &mut self,
        sample_rate: f32,
        max_block: usize,
        quality: &crate::module::QualityConfig,
    ) {
        self.0.prepare(sample_rate, max_block, quality);
    }

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let n = io.block_len();
        let inputs = [0, 1, 2].map(|k| io.input(k));
        let mut params = [Signal::Scalar(0.0); 8];
        for (k, v) in params.iter_mut().enumerate().take(S::INFO.params.len()) {
            *v = Signal::Scalar(io.param(k).at(0));
        }
        let high = |v: f32| v > 0.5;
        let mut from = 0;
        while from < n {
            let edge = match inputs[0] {
                Signal::Buffer(g) => g[from..n]
                    .windows(2)
                    .position(|w| high(w[1]) && !high(w[0])),
                Signal::Scalar(_) => None,
            };
            let to = edge.map_or(n, |i| from + i + 1);
            let part = inputs.map(|s| match s {
                Signal::Buffer(b) => Signal::Buffer(&b[from..to]),
                held => held,
            });
            let out = &mut io.output(0)[from..to];
            self.0
                .process(&mut ProcessIo::new(&part, &mut [out], &params, to - from));
            from = to;
        }
    }

    fn view(&self, out: &mut ModuleView) {
        self.0.view(out);
    }

    fn reset(&mut self) {
        self.0.reset();
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<Self>() {
            *self = *o;
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// More than the other drums have: a soft stick or finger hit is much quieter than a full one.
const VEL_SENS: ParamInfo = lin("vel_sens", 0.0, 1.0, 0.85, "");

/// How hard a hit on the first sample of the block is, 0 to 1: its velocity as far as `vel_sens`
/// (param `sens`) lets it through.
fn strength(io: &ProcessIo, sens: usize) -> f32 {
    let s = p(io, sens, 0.0, 1.0);
    let gate = io.input(0).at(0);
    hit_gain(io.input(2), Signal::Scalar(0.0), gate, 0, s, 0.0)
}

/// What fresh noise adds to the fixed noise of a hit: the hits differ, but are one sound.
const FRESH: f32 = 0.12;

/// How the contact of a `Strike` is made: the corner of its low-passes at full strength in Hz, and the level
/// and length in ms of the rough part of the force.
struct Touch {
    hz: f32,
    rough: f32,
    ms: f32,
    /// How fast the contact goes by, at most 1: slower, it is the same contact an equal part lower.
    pace: f32,
}

/// One resonator: its frequency, the time its ring takes to fall 60 dB, its level when the
/// contact knocks it, and the level and 60 dB time of the hiss in it.
#[derive(Clone, Copy)]
struct Part {
    hz: f32,
    ms: f32,
    knock: f32,
    hiss: f32,
    hiss_ms: f32,
}

/// 0 for what is far too quiet to hear: the fast parts would reach subnormals long before the slow
/// ones end.
#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-15 {
        0.0
    } else {
        x
    }
}

/// The 60 dB time in ms of a resonance of quality `q`.
fn ring_ms(q: f32, hz: f32) -> f32 {
    q * LN_1000 / (0.5 * TAU * hz) * 1000.0
}

/// How the resonators turn at each sample: the radius, and the cosine and sine of the angle.
type Turn<const N: usize> = [[f32; N]; 3];

/// A `Strike` for one block.
struct Coeffs<const N: usize> {
    turn: Turn<N>,
    a1: [f32; N],
    a2: [f32; N],
    knock: [f32; N],
    hiss: [f32; N],
    k_hiss: [f32; N],
    /// For a hit on the first sample of the block: the level its hiss starts from, and the
    /// coefficient of its low-passes.
    first_hiss: [f32; N],
    soft: f32,
    rough: f32,
    k_rough: f32,
    pace: f32,
    /// Samples to hold each value of the noise for: at any rate it plays at about 48 kHz, so
    /// that its fixed part stays the same sound.
    hold: u32,
    /// Makes up for the change over two samples being smaller at a higher rate.
    rate: f32,
    k_life: f32,
}

impl<const N: usize> Coeffs<N> {
    /// `strength` is from 0 to 1: a soft hit stays in contact for longer, so it is duller, and so is
    /// the hiss it leaves.
    fn new(parts: [Part; N], touch: Touch, strength: f32, sr: f32) -> Self {
        let w = parts.map(|q| TAU * q.hz.min(max_hz(sr)) / sr);
        let r = parts.map(|q| t60(q.ms, sr));
        let hz = touch.hz * (0.1 + 0.9 * strength);
        let passed = |part: f32, corner: f32| 1.0 / (1.0 + (part / corner).powi(2));
        let life = parts.iter().fold(0f32, |m, q| m.max(q.ms).max(q.hiss_ms));
        let (cos, sin) = (w.map(f32::cos), w.map(f32::sin));
        Coeffs {
            turn: [r, cos, sin],
            a1: std::array::from_fn(|i| 2.0 * r[i] * cos[i]),
            a2: r.map(|r| r * r),
            knock: std::array::from_fn(|i| parts[i].knock * sin[i]),
            hiss: std::array::from_fn(|i| parts[i].hiss * sin[i]),
            first_hiss: parts.map(|q| passed(q.hz, hz) / passed(q.hz, touch.hz)),
            k_hiss: parts.map(|q| t60(q.hiss_ms, sr)),
            soft: 1.0 - (-TAU * (hz / touch.pace).min(max_hz(sr)) / sr).exp(),
            rough: touch.rough,
            k_rough: t60(touch.ms, sr),
            pace: touch.pace,
            hold: (sr / 48000.0).round().max(1.0) as u32,
            rate: sr / 48000.0,
            k_life: t60(life, sr),
        }
    }
}

/// A contact, `N` resonators that it knocks, and the hiss that goes on in them after it.
#[derive(Debug, Clone, Copy)]
struct Strike<const N: usize> {
    /// Makes the hits differ. The noise itself starts from `seed` at every hit.
    rng: Rng,
    seed: u32,
    texture: Rng,
    /// Samples of the contact so far, the last two of them (knock and hiss), and how far the output
    /// is from the first to the second.
    step: u32,
    contact: [[f32; 2]; 2],
    phase: f32,
    noise: f32,
    /// The last two samples of the noise.
    was: [f32; 2],
    rough: f32,
    soft: f32,
    lp: [f32; 2],
    /// The last two samples of the force.
    past: [f32; 2],
    /// What `y1` and `y2` were made with.
    turn: Turn<N>,
    y1: [f32; N],
    y2: [f32; N],
    hiss: [f32; N],
    /// The level of each resonator in this hit: no two hits land on the same spot.
    vary: [f32; N],
    life: f32,
}

impl<const N: usize> Strike<N> {
    fn new(rng: Rng, seed: u32) -> Self {
        Strike {
            rng,
            seed,
            texture: Rng(seed),
            step: 0,
            contact: [[0.0; 2]; 2],
            phase: 0.0,
            noise: 0.0,
            was: [0.0; 2],
            rough: 1.0,
            soft: 0.0,
            lp: [0.0; 2],
            past: [0.0; 2],
            turn: [[1.0; N], [0.0; N], [1.0; N]],
            y1: [0.0; N],
            y2: [0.0; N],
            hiss: [1.0; N],
            vary: [1.0; N],
            life: 1.0,
        }
    }

    fn hit(&mut self, spread: f32) {
        *self = Strike {
            turn: self.turn,
            ..Self::new(self.rng, self.seed)
        };
        for v in &mut self.vary {
            *v += spread * self.rng.white();
        }
    }

    /// Before the first sample of a block. When the resonators change, their last two samples would
    /// stand for a ring of another strength, and a knob that keeps moving would feed it without end.
    /// So `y2` becomes what it would be, had a ring of the same strength and phase turned as it
    /// does now.
    fn retune(&mut self, c: &Coeffs<N>) {
        if self.turn == c.turn {
            return;
        }
        let ([r, cos, sin], [r2, cos2, sin2]) = (&self.turn, &c.turn);
        for i in 0..N {
            let y = self.y1[i];
            let quarter = (r[i] * self.y2[i] - y * cos[i]) / sin[i];
            self.y2[i] = (y * cos2[i] + quarter * sin2[i]) / r2[i];
        }
        self.turn = c.turn;
    }

    /// The next sample of the contact: what it knocks the resonators with, and the hiss.
    #[inline]
    fn contact(&mut self, c: &Coeffs<N>) -> [f32; 2] {
        if self.step.is_multiple_of(c.hold) {
            self.noise = (self.texture.white() + FRESH * self.rng.white()) / c.hold as f32;
        }
        let force = c.rough * self.rough * self.noise + if self.step == 0 { 1.0 } else { 0.0 };
        self.rough = fall(self.rough, c.k_rough);
        self.lp[0] += self.soft * (force - self.lp[0]);
        self.lp[1] += self.soft * (self.lp[0] - self.lp[1]);
        // The change over two samples has nothing at 0 Hz.
        let knock = (self.lp[1] - self.past[1]) * c.rate;
        let hiss = (self.noise - self.was[1]) * c.rate;
        self.past = [self.lp[1], self.past[0]];
        self.was = [self.noise, self.was[0]];
        self.step = self.step.wrapping_add(1);
        [knock, hiss]
    }

    #[inline]
    fn next(&mut self, c: &Coeffs<N>, age: u32) -> (f32, bool) {
        if age == 0 {
            (self.soft, self.hiss) = (c.soft, c.first_hiss);
        }
        self.phase = if age == 0 { 2.0 } else { self.phase + c.pace };
        if self.phase > 1.0 {
            self.phase -= 1.0;
            self.contact = [self.contact[1], self.contact(c)];
        }
        // At a pace of 1 this is the newest sample, exactly.
        let [knock, hiss] = std::array::from_fn(|k| {
            c.pace * (self.contact[0][k] * (1.0 - self.phase) + self.contact[1][k] * self.phase)
        });

        // Four running sums, so that the compiler can use vectors.
        let mut sum = [0.0; 4];
        for i in 0..N {
            let x = knock * c.knock[i] + hiss * c.hiss[i] * self.hiss[i];
            let y = x + c.a1[i] * self.y1[i] - c.a2[i] * self.y2[i];
            self.y2[i] = self.y1[i];
            self.y1[i] = flush(y);
            self.hiss[i] = flush(self.hiss[i] * c.k_hiss[i]);
            sum[i % 4] += self.vary[i] * y;
        }
        self.life *= c.k_life;
        (sum.iter().sum(), self.life >= FLOOR)
    }
}

/// The knobs of a voice, and its coefficients once a sample of the block needs them.
pub struct Knobs<const N: usize> {
    /// The params before the shared three.
    knobs: [f32; 5],
    strength: f32,
    sr: f32,
    coeffs: OnceCell<Coeffs<N>>,
}

impl<const N: usize> Knobs<N> {
    fn new(io: &ProcessIo, info: &ModuleInfo, sr: f32) -> Self {
        let own = info.params.len() - 3;
        let mut knobs = [0.0; 5];
        for (k, v) in knobs.iter_mut().enumerate().take(own) {
            *v = p(io, k, info.params[k].min, info.params[k].max);
        }
        Knobs {
            knobs,
            strength: strength(io, own + 1),
            sr,
            coeffs: OnceCell::new(),
        }
    }

    /// The coefficients of the block, which `strike` is moved to when they are made.
    #[inline]
    fn coeffs(&self, make: fn(&Self) -> Coeffs<N>, strike: &mut Strike<N>) -> &Coeffs<N> {
        self.coeffs.get_or_init(|| {
            let c = make(self);
            strike.retune(&c);
            c
        })
    }
}

// ---- rim -------------------------------------------------------------------------------------

/// The default tune, which the tables are for.
const RIM_TUNE: f32 = 1100.0;
const RIM_PARAMS: &[ParamInfo] = &[
    exp("tune_hz", 550.0, 2200.0, RIM_TUNE, "Hz"),
    exp("decay_ms", 30.0, 300.0, 100.0, "ms"),
    lin("body", 0.0, 1.0, 0.5, ""),
    lin("wires", 0.0, 1.0, 0.5, ""),
    lin("tone", 0.0, 1.0, 0.5, ""),
    LEVEL,
    VEL_SENS,
    ACCENT,
];

pub static RIM_INFO: ModuleInfo = ModuleInfo {
    kind: "drum.rim",
    name: "Rim",
    category: Category::Source,
    rate: Rate::Global,
    explain: "A side stick: the stick lies on the drum and its end knocks on the rim. Tune is the pitch of the knock, Body the drum under it, Wires the rattle of the snare, Tone how hard the stick is. Send it a gate.",
    lesson: None,
    requires: &[],
    ports: THUMP_PORTS,
    params: RIM_PARAMS,
    quality: NO_QUALITY,
    skin: None,
    width_units: 8,
    advanced: &["level_db", "vel_sens", "accent_db"],
};

const RIM_SEED: u32 = 0x2591_F1C0;
/// Of the noise bands: wide enough to have no pitch.
const RIM_Q: f32 = 2.0;

/// Fitted to the recordings, as the tables are.
const RIM_TOUCH: Touch = Touch {
    hz: 19030.0,
    rough: 0.71,
    ms: 4.52,
    pace: 1.0,
};

/// The rings of the stick and the drum: frequency over the tune, 60 dB time over `decay_ms`, and
/// level, whose sign is the phase.
const RIM_MODES: [(f32, f32, f32); 13] = [
    (0.211, 0.64, -0.104),
    (0.244, 0.738, 0.835),
    (0.437, 1.09, -0.158),
    (0.651, 0.639, -0.41),
    (0.823, 1.06, -0.215),
    (0.953, 1.35, 0.133),
    (1.03, 1.24, 0.0843),
    (1.1, 1.46, -0.364),
    (1.19, 0.993, -0.316),
    (1.28, 1.06, 0.178),
    (1.38, 0.865, -0.262),
    (1.68, 0.388, 0.403),
    (1.9, 0.58, -0.255),
];

/// The noise bands: frequency over the tune, levels of the knock and of the hiss, and 60 dB time of
/// the hiss over `decay_ms`.
const RIM_BANDS: [(f32, f32, f32, f32); 7] = [
    (0.32, -0.251, 0.161, 3.31),
    (0.909, 0.475, 0.197, 3.64),
    (1.64, 0.097, 0.153, 1.97),
    (2.64, -0.411, 0.0216, 3.36),
    (4.09, -1.6, 0.00123, 1.05),
    (6.36, -0.145, 0.000574, 0.963),
    (10.0, 0.269, 0.000762, 0.854),
];

const RIM_N: usize = RIM_MODES.len() + RIM_BANDS.len();

pub type Rim = Struck<RimSynth>;

#[derive(Debug, Clone, Copy)]
pub struct RimSynth(Strike<RIM_N>);

fn rim_coeffs(b: &Knobs<RIM_N>) -> Coeffs<RIM_N> {
    let [tune, decay, body, wires, tone] = b.knobs;
    // A higher ring passes more of the knock: half of that is taken back.
    let loud = (RIM_TUNE / tune).sqrt();
    let part = |hz: f32, knock: f32| {
        // Up to 3 dB per octave over the tune, up or down, and the drum below 0.4 of it.
        let level = loud * hz.powf(tone - 0.5) * if hz < 0.4 { 2.0 * body } else { 1.0 };
        (tune * hz, knock * level, level)
    };
    let parts = std::array::from_fn(|i| {
        if i < RIM_MODES.len() {
            let (hz, share, knock) = RIM_MODES[i];
            let (hz, knock, _) = part(hz, knock);
            Part {
                hz,
                ms: decay * share,
                knock,
                hiss: 0.0,
                hiss_ms: decay,
            }
        } else {
            let (hz, knock, hiss, share) = RIM_BANDS[i - RIM_MODES.len()];
            let (hz, knock, level) = part(hz, knock);
            Part {
                hz,
                ms: ring_ms(RIM_Q, hz),
                knock,
                hiss: 2.0 * wires * level * hiss,
                hiss_ms: decay * share,
            }
        }
    });
    let touch = Touch {
        hz: RIM_TOUCH.hz * tune / RIM_TUNE * 9f32.powf(tone - 0.5),
        ..RIM_TOUCH
    };
    // Most of a side stick is below the corner of any contact, so the corner has to move far for
    // a soft hit to be duller.
    Coeffs::new(parts, touch, b.strength.powi(4), b.sr)
}

impl Synth for RimSynth {
    const INFO: &'static ModuleInfo = &RIM_INFO;
    type Block = Knobs<RIM_N>;

    fn new() -> Self {
        RimSynth(Strike::new(Rng(0x1F83_D9AB), RIM_SEED))
    }

    fn block(io: &ProcessIo, sr: f32) -> Self::Block {
        Knobs::new(io, Self::INFO, sr)
    }

    fn hit(&mut self) {
        self.0.hit(0.15);
    }

    #[inline]
    fn next(&mut self, b: &Self::Block, age: u32) -> (f32, bool) {
        let c = b.coeffs(rim_coeffs, &mut self.0);
        let (y, on) = self.0.next(c, age);
        (y.tanh(), on)
    }
}

// ---- snap ------------------------------------------------------------------------------------

/// The default tune, which the tables are for.
const SNAP_TUNE: f32 = 2150.0;
const SNAP_PARAMS: &[ParamInfo] = &[
    exp("tune_hz", 1100.0, 4400.0, SNAP_TUNE, "Hz"),
    exp("decay_ms", 30.0, 500.0, 150.0, "ms"),
    lin("body", 0.0, 1.0, 0.5, ""),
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
    explain: "A finger snap: one click of the finger on the palm, ringing for a few milliseconds in the hollow of the hand, and a faint tail. Tune is the size of the hand, Body how hollow it is, Tone how bright. Send it a gate.",
    lesson: None,
    requires: &[],
    ports: THUMP_PORTS,
    params: SNAP_PARAMS,
    quality: NO_QUALITY,
    skin: None,
    width_units: 8,
    advanced: &["level_db", "vel_sens", "accent_db"],
};

const SNAP_SEED: u32 = 0xC0C6_9672;

/// Fitted to the recordings, as the tables are.
const SNAP_TOUCH: Touch = Touch {
    hz: 17660.0,
    rough: 0.271,
    ms: 2.03,
    pace: 1.0,
};

/// The rings of the hand, then the noise bands: frequency over the tune, quality, levels of the knock
/// and of the hiss, and 60 dB time of the hiss over `decay_ms`.
const SNAP_PARTS: [(f32, f32, f32, f32, f32); 16] = [
    (0.856, 15.4, -0.473, 0.0, 0.0),
    (0.995, 15.2, -0.877, 0.0, 0.0),
    (1.13, 9.09, -0.223, 0.0, 0.0),
    (1.33, 12.3, 0.555, 0.0, 0.0),
    (2.14, 11.9, 0.32, 0.0, 0.0),
    (2.58, 6.22, -0.197, 0.0, 0.0),
    (3.4, 11.1, -0.334, 0.0, 0.0),
    (4.56, 12.6, 1.11, 0.0, 0.0),
    (0.153, 1.5, -0.267, 0.05, 0.459),
    (0.698, 2.0, -0.64, 0.0118, 1.08),
    (1.0, 7.0, 0.0372, 0.0159, 1.58),
    (1.26, 4.0, 0.217, 0.00667, 1.44),
    (1.91, 2.5, 0.121, 0.00852, 1.27),
    (2.84, 2.5, -0.0671, 0.0156, 0.663),
    (4.09, 2.5, 0.257, 0.000722, 0.577),
    (5.81, 2.5, 0.687, 0.000757, 0.566),
];

const SNAP_N: usize = SNAP_PARTS.len();

pub type Snap = Struck<SnapSynth>;

#[derive(Debug, Clone, Copy)]
pub struct SnapSynth(Strike<SNAP_N>);

fn snap_coeffs(b: &Knobs<SNAP_N>) -> Coeffs<SNAP_N> {
    let [tune, decay, body, tone, _] = b.knobs;
    let parts = SNAP_PARTS.map(|(hz, q, knock, hiss, share)| {
        let level = hz.powf(tone - 0.5);
        // The hollow is what rings: it holds a resonance for up to three times as long, or less.
        let q = if hiss == 0.0 {
            q * 9f32.powf(body - 0.5)
        } else {
            q
        };
        Part {
            hz: tune * hz,
            ms: ring_ms(q, tune * hz),
            knock: knock * level,
            hiss: hiss * level,
            hiss_ms: decay * share,
        }
    });
    let touch = Touch {
        hz: SNAP_TOUCH.hz * tune / SNAP_TUNE * 9f32.powf(tone - 0.5),
        // The rough part of the contact takes most of the loud ring at 4.56 times the default tune
        // away. A lower ring needs a slower contact for that, or a low snap gets a bright top.
        pace: (tune / SNAP_TUNE).min(1.0),
        ..SNAP_TOUCH
    };
    Coeffs::new(parts, touch, b.strength, b.sr)
}

impl Synth for SnapSynth {
    const INFO: &'static ModuleInfo = &SNAP_INFO;
    type Block = Knobs<SNAP_N>;

    fn new() -> Self {
        SnapSynth(Strike::new(Rng(0x5BE0_CD19), SNAP_SEED))
    }

    fn block(io: &ProcessIo, sr: f32) -> Self::Block {
        Knobs::new(io, Self::INFO, sr)
    }

    fn hit(&mut self) {
        self.0.hit(0.1);
    }

    #[inline]
    fn next(&mut self, b: &Self::Block, age: u32) -> (f32, bool) {
        let c = b.coeffs(snap_coeffs, &mut self.0);
        let (y, on) = self.0.next(c, age);
        (y.tanh(), on)
    }
}
