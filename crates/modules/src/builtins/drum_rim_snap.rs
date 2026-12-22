//! `drum.rim`, a stick on the rim of a drum, and `drum.snap`, a finger snap. Both are one short
//! contact, brighter when it is harder, that knocks a few damped modes (`Contact`, `Modes`).
//! Triggering and declicking are in `drum_voice`; decay times follow the other voices (see
//! `drums`).

use crate::info::{Category, ModuleInfo, ParamInfo, Rate};
use crate::io::{ProcessIo, Signal};
use crate::module::Module;
use crate::view::ModuleView;

use super::drum_voice::{fall, Synth, Voice};
use super::drums::{
    exp, hit_gain, lin, max_hz, p, t60, Rng, ACCENT, FLOOR, LEVEL, LN_1000, NO_QUALITY, TAU,
    THUMP_PORTS, VEL_SENS,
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

/// How hard a hit on the first sample of the block is, 0 to 1: its velocity as far as `vel_sens`
/// (param `sens`) lets it through.
fn strength(io: &ProcessIo, sens: usize) -> f32 {
    let s = p(io, sens, 0.0, 1.0);
    hit_gain(
        io.input(2),
        Signal::Scalar(0.0),
        io.input(0).at(0),
        0,
        s,
        0.0,
    )
}

/// What fresh noise adds to the fixed noise of a contact: the hits differ, but are one sound.
const FRESH: f32 = 0.12;

/// The force between the two things that meet: a knock and a rough burst of noise, softened by
/// two one-pole low-passes. The noise starts from the same seed at every hit.
#[derive(Debug, Clone, Copy)]
struct Contact {
    texture: Rng,
    rough: f32,
    lp: [f32; 2],
    /// The last two samples of the force.
    past: [f32; 2],
    /// Coefficient of the low-passes for this hit.
    soft: f32,
}

impl Contact {
    fn new(seed: u32) -> Self {
        Contact {
            texture: Rng(seed),
            rough: 0.0,
            lp: [0.0; 2],
            past: [0.0; 2],
            soft: 0.0,
        }
    }

    /// The low-pass coefficient at strength `s`: soft hits stay in contact for longer.
    fn soft(hz: f32, s: f32, sr: f32) -> f32 {
        1.0 - (-TAU * (hz * (0.1 + 0.9 * s)).min(max_hz(sr)) / sr).exp()
    }

    /// Samples to hold each value of the noise for: at any rate it plays at about 48 kHz, so that
    /// its fixed part stays the same sound.
    fn hold(sr: f32) -> u32 {
        (sr / 48000.0).round().max(1.0) as u32
    }

    /// The change of the force over two samples, which has nothing at 0 Hz. `knock` counts on the
    /// first sample only.
    #[inline]
    fn next(&mut self, knock: f32, noise: f32, hold: u32, age: u32, rng: &mut Rng) -> f32 {
        if age.is_multiple_of(hold) {
            self.rough = (self.texture.white() + FRESH * rng.white()) / hold as f32;
        }
        let x = noise * self.rough + if age == 0 { knock } else { 0.0 };
        self.lp[0] += self.soft * (x - self.lp[0]);
        self.lp[1] += self.soft * (self.lp[0] - self.lp[1]);
        let y = self.lp[1] - self.past[1];
        self.past = [self.lp[1], self.past[0]];
        y
    }
}

/// `N` damped sines that only sound when something knocks them.
#[derive(Debug, Clone, Copy)]
struct Modes<const N: usize> {
    y1: [f32; N],
    y2: [f32; N],
    /// The level of each mode in this hit: no two hits land on the same spot.
    vary: [f32; N],
}

#[derive(Debug, Clone, Copy)]
struct ModeCoeffs<const N: usize> {
    a1: [f32; N],
    a2: [f32; N],
    gain: [f32; N],
}

impl<const N: usize> ModeCoeffs<N> {
    /// Each mode is `(hz, decay in ms, gain)`.
    fn new(modes: [(f32, f32, f32); N], sr: f32) -> Self {
        let r = modes.map(|(_, ms, _)| t60(ms, sr));
        let w = modes.map(|(hz, ..)| TAU * hz.min(max_hz(sr)) / sr);
        ModeCoeffs {
            a1: std::array::from_fn(|i| 2.0 * r[i] * w[i].cos()),
            a2: r.map(|r| r * r),
            gain: modes.map(|(.., gain)| gain),
        }
    }
}

impl<const N: usize> Modes<N> {
    fn new() -> Self {
        Modes {
            y1: [0.0; N],
            y2: [0.0; N],
            vary: [1.0; N],
        }
    }

    fn hit(spread: f32, rng: &mut Rng) -> Self {
        Modes {
            vary: [0.0; N].map(|_| 1.0 + spread * rng.white()),
            ..Self::new()
        }
    }

    #[inline]
    fn next(&mut self, x: f32, c: &ModeCoeffs<N>) -> f32 {
        let mut sum = 0.0;
        for i in 0..N {
            let y = x + c.a1[i] * self.y1[i] - c.a2[i] * self.y2[i];
            // The fast modes would reach subnormals long before the slow ones end.
            let y = if y.abs() < 1e-15 { 0.0 } else { y };
            self.y2[i] = self.y1[i];
            self.y1[i] = y;
            sum += c.gain[i] * self.vary[i] * y;
        }
        sum
    }
}

// ---- rim -------------------------------------------------------------------------------------

const RIM_PARAMS: &[ParamInfo] = &[
    exp("tune_hz", 250.0, 900.0, 430.0, "Hz"),
    exp("decay_ms", 20.0, 250.0, 60.0, "ms"),
    lin("stick", 0.0, 1.0, 0.5, ""),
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
    explain: "A stick on the rim of a drum: a hard, dry knock of wood on metal. Tune is the size of the stick and drum, Stick how hard the wood is, Tone the balance of knock and crack. Send it a gate.",
    lesson: None,
    requires: &[],
    ports: THUMP_PORTS,
    params: RIM_PARAMS,
    quality: NO_QUALITY,
    skin: None,
    width_units: 8,
    advanced: &["level_db", "vel_sens", "accent_db"],
};

/// This noise and that of `SNAP_SEED` were picked among 150 for the most even spectrum.
const RIM_SEED: u32 = 0x2591_F1C0;

/// The modes of the rim: frequency over `tune_hz`, share of `decay_ms`, gain. The shell, then
/// the bending of the stick (1, 2.63, 4.83 and 7.1) between modes of the hoop.
const RIM_MODES: [(f32, f32, f32); 8] = [
    (0.62, 0.90, 0.17),
    (1.00, 1.00, 0.22),
    (1.71, 0.62, 0.36),
    (2.63, 0.46, 0.48),
    (3.42, 0.36, 0.60),
    (4.83, 0.27, 0.85),
    (7.10, 0.18, 1.20),
    (10.6, 0.12, 1.50),
];

pub type Rim = Struck<RimSynth>;

#[derive(Debug, Clone, Copy)]
pub struct RimSynth {
    rng: Rng,
    contact: Contact,
    modes: Modes<8>,
    noise: f32,
    ring: f32,
}

pub struct RimBlock {
    soft: f32,
    hold: u32,
    noise: f32,
    direct: f32,
    k_noise: f32,
    k_ring: f32,
    modes: ModeCoeffs<8>,
}

impl Synth for RimSynth {
    const INFO: &'static ModuleInfo = &RIM_INFO;
    type Block = RimBlock;

    fn new() -> Self {
        RimSynth {
            rng: Rng(0x1F83_D9AB),
            contact: Contact::new(RIM_SEED),
            modes: Modes::new(),
            noise: 1.0,
            ring: 1.0,
        }
    }

    fn block(io: &ProcessIo, sr: f32) -> RimBlock {
        let (tune, decay) = (p(io, 0, 20.0, 10000.0), p(io, 1, 5.0, 10000.0));
        let (stick, tone) = (p(io, 2, 0.0, 1.0), p(io, 3, 0.0, 1.0));
        // Up to 3 dB per octave over the tune, up or down.
        let tilt = tone - 0.5;
        let modes = RIM_MODES.map(|(ratio, share, gain)| {
            (
                tune * ratio,
                decay * share,
                gain * ratio.max(1.0).powf(tilt),
            )
        });
        RimBlock {
            soft: Contact::soft(2000.0 * 9f32.powf(stick), strength(io, 5), sr),
            hold: Contact::hold(sr),
            noise: 0.42,
            direct: 1.6 * (sr / 48000.0).powi(2),
            k_noise: t60(3.0, sr),
            k_ring: t60(decay, sr),
            modes: ModeCoeffs::new(modes, sr),
        }
    }

    fn hit(&mut self) {
        self.contact = Contact::new(RIM_SEED);
        self.modes = Modes::hit(0.2, &mut self.rng);
        (self.noise, self.ring) = (1.0, 1.0);
    }

    #[inline]
    fn next(&mut self, b: &RimBlock, age: u32) -> (f32, bool) {
        if age == 0 {
            self.contact.soft = b.soft;
        }
        let x = self
            .contact
            .next(0.8, b.noise * self.noise, b.hold, age, &mut self.rng);
        let y = b.direct * x + self.modes.next(x, &b.modes);
        self.noise = fall(self.noise, b.k_noise);
        self.ring *= b.k_ring;
        ((0.5 * y).tanh(), self.ring >= FLOOR)
    }
}

// ---- snap ------------------------------------------------------------------------------------

const SNAP_PARAMS: &[ParamInfo] = &[
    exp("tune_hz", 900.0, 3500.0, 1700.0, "Hz"),
    exp("decay_ms", 20.0, 300.0, 80.0, "ms"),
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
    explain: "A finger snap: the crack of a finger on the palm, coloured by the hollow of the hand. Tune is the size of the hand, Body the hollow under the crack, Tone how bright it is. Send it a gate.",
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

/// When the rest of the hand lands after the finger, in ms, and how loud that is.
const SECOND_MS: f32 = 4.5;
const SECOND: f32 = 0.4;

/// The hollows of the hand: frequency over `tune_hz`, Q, gain. `body` is the level of the first.
const SNAP_MODES: [(f32, f32, f32); 4] = [
    (0.50, 3.5, 1.00),
    (1.00, 4.0, 0.80),
    (1.60, 4.0, 0.60),
    (2.65, 3.0, 0.55),
];

pub type Snap = Struck<SnapSynth>;

#[derive(Debug, Clone, Copy)]
pub struct SnapSynth {
    rng: Rng,
    contact: Contact,
    modes: Modes<4>,
    burst: f32,
    tail: f32,
}

pub struct SnapBlock {
    soft: f32,
    hold: u32,
    noise: f32,
    direct: f32,
    k_burst: f32,
    k_tail: f32,
    /// Samples to the second contact.
    wait: u32,
    modes: ModeCoeffs<4>,
}

impl Synth for SnapSynth {
    const INFO: &'static ModuleInfo = &SNAP_INFO;
    type Block = SnapBlock;

    fn new() -> Self {
        SnapSynth {
            rng: Rng(0x5BE0_CD19),
            contact: Contact::new(SNAP_SEED),
            modes: Modes::new(),
            burst: 1.0,
            tail: 1.0,
        }
    }

    fn block(io: &ProcessIo, sr: f32) -> SnapBlock {
        let (tune, decay) = (p(io, 0, 20.0, 10000.0), p(io, 1, 20.0, 10000.0));
        let (body, tone) = (p(io, 2, 0.0, 1.0), p(io, 3, 0.0, 1.0));
        let mut modes = SNAP_MODES.map(|(ratio, q, gain)| {
            let hz = tune * ratio;
            // The 60 dB time of a resonance of quality `q`.
            (hz, q * LN_1000 / (0.5 * TAU * hz) * 1000.0, gain)
        });
        modes[0].2 *= body;
        SnapBlock {
            soft: Contact::soft(3000.0 * 4f32.powf(tone), strength(io, 5), sr),
            hold: Contact::hold(sr),
            noise: 0.45,
            direct: 0.5 * (sr / 48000.0).powi(2),
            k_burst: t60(6.0, sr),
            k_tail: t60(decay, sr),
            wait: (SECOND_MS * 0.001 * sr) as u32,
            modes: ModeCoeffs::new(modes, sr),
        }
    }

    fn hit(&mut self) {
        self.contact = Contact::new(SNAP_SEED);
        self.modes = Modes::hit(0.1, &mut self.rng);
        (self.burst, self.tail) = (1.0, 1.0);
    }

    #[inline]
    fn next(&mut self, b: &SnapBlock, age: u32) -> (f32, bool) {
        if age == 0 {
            self.contact.soft = b.soft;
        }
        if age == b.wait {
            self.burst += SECOND;
        }
        let env = self.burst + 0.06 * self.tail;
        let x = self
            .contact
            .next(1.6, b.noise * env, b.hold, age, &mut self.rng);
        let y = b.direct * x + self.modes.next(x, &b.modes);
        self.burst = fall(self.burst, b.k_burst);
        self.tail *= b.k_tail;
        ((0.55 * y).tanh(), self.tail >= FLOOR)
    }
}
