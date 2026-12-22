//! `shape`: one closed line that is heard as the waveform (scanned synthesis). A ring of 128
//! masses on springs moves slowly enough to see (its fastest wobble is 15 Hz), and the oscillator
//! reads it round and round at the pitch of the note. A rising `gate` plucks the line.
//!
//! The ring steps `STEPS_PER_S` times a second, counted in samples, so its motion does not depend
//! on the sample rate or the block size. The output crossfades from the line before a step to the
//! line after it.
//!
//! Before its first note Shape is silent and does almost nothing. After that the line keeps
//! moving: the module sees the gate, not the envelope behind it, so it cannot tell when a
//! released note has died away. The next note plucks the line where it is; nothing is reset.
//!
//! A hand can hold the line (`Module::push`): it pulls the points near it towards its height
//! until it lets go, and the springs take the line back.
//!
//! Not in the catalog (`registry::KNOWN_KINDS`) yet.

use std::f32::consts::TAU;

use crate::info::{
    Category, ModuleInfo, ParamInfo, PortDirection, PortInfo, PortType, QualitySupport, Rate, Taper,
};
use crate::io::ProcessIo;
use crate::module::{Module, Push};
use crate::view::{ModuleView, VIEW_CYCLE};

const PORTS: &[PortInfo] = &[
    PortInfo {
        name: "pitch",
        port_type: PortType::Pitch,
        direction: PortDirection::Input,
        width: 1,
    },
    PortInfo {
        name: "gate",
        port_type: PortType::Gate,
        direction: PortDirection::Input,
        width: 1,
    },
    PortInfo {
        name: "out",
        port_type: PortType::Audio,
        direction: PortDirection::Output,
        width: 1,
    },
];

const PARAMS: &[ParamInfo] = &[ParamInfo {
    name: "base_hz",
    min: 20.0,
    max: 20000.0,
    default: 261.63, // C4, as in `osc.va`: what a "pitch" input of 0 semitones plays.
    unit: "Hz",
    taper: Taper::Exponential,
    smoothing_ms: 5.0,
}];

pub static SHAPE_INFO: ModuleInfo = ModuleInfo {
    kind: "shape",
    name: "Shape",
    category: Category::Source,
    rate: Rate::Voice,
    explain: "A closed line on springs that you hear as a waveform. Each note plucks it, and it \
              swings back.",
    lesson: None,
    requires: &[],
    ports: PORTS,
    params: PARAMS,
    quality: QualitySupport {
        oversampling: false,
        anti_aliasing: true, // The line is band-limited for the note; see `State::set_band`.
        interpolation: false,
    },
    skin: None,
    width_units: 6,
    advanced: &[],
};

const PITCH_IN: usize = 0;
const GATE_IN: usize = 1;
const OUT: usize = 0;
const BASE_HZ_PARAM: usize = 0;

const RING: usize = VIEW_CYCLE;
/// The ring's band-limited copy that the oscillator reads, twice as dense.
const TABLE: usize = 2 * RING;
const STEPS_PER_S: f64 = 750.0;

/// Spring to each neighbour, per second squared: a dent travels sqrt(TENSION) points a second,
/// and the fastest wobble of the ring is sqrt(4 * TENSION) / TAU = 15 Hz.
const TENSION: f32 = 2200.0;
/// Pull towards the rest line, damping, and extra damping of sharp corners.
const HOME: f32 = 60.0;
const LOSS: f32 = 0.8;
const SMOOTH: f32 = 1.0;
/// The line the ring settles on: height and turns per second of each harmonic. The overtones
/// turn slowly against each other, so a held note stays alive.
const REST: [(f32, f64); 5] = [
    (0.26, 0.0),
    (0.14, 0.13),
    (0.09, -0.19),
    (0.06, 0.29),
    (0.04, -0.37),
];
/// How far above the rest line a note lifts the ring where it plucks it.
const PLUCK: f32 = 0.5;

/// A hand's pull towards its height, its grip on the points it holds, and its half width in
/// points.
const HAND_PULL: f32 = 2500.0;
const HAND_GRIP: f32 = 60.0;
const HAND_WIDTH: f32 = 2.0;

/// Harmonics fade out over the last `BAND_EDGE_HZ` below this, so a high note does not fold back.
const BAND_HZ: f32 = 20000.0;
const BAND_EDGE_HZ: f32 = 5000.0;

type Line = [f32; RING];

/// A closed line at `phase` (0..1), Catmull-Rom between its points.
#[inline]
fn read(line: &[f32], phase: f32) -> f32 {
    let n = line.len();
    let p = phase * n as f32;
    let i = p as usize;
    let t = p - i as f32;
    let [a, b, c, d] = [n - 1, 0, 1, 2].map(|k| line[(i + k) % n]);
    b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
}

/// How strongly something `width` points wide at `place` (0..1) reaches ring point `i`: 1 there,
/// falling off both ways round the ring.
fn near(i: usize, place: f32, width: f32) -> f32 {
    let d = ((i as f32 / RING as f32 - place + 0.5).rem_euclid(1.0) - 0.5) * RING as f32;
    (-0.5 * (d / width).powi(2)).exp()
}

/// Takes the mean out: an offset of the whole line is nothing to hear.
fn center(line: &mut Line) {
    let mean = line.iter().sum::<f32>() / RING as f32;
    line.iter_mut().for_each(|y| *y -= mean);
}

/// Everything a voice carries across a live edit. `Copy`, so `carry_from` takes it whole.
#[derive(Clone, Copy)]
struct State {
    ring: Line,
    speed: Line,
    /// Seconds since the first note.
    age: f64,
    /// Samples since the last note began.
    held: u64,
    /// Where the last step was, in samples times `STEPS_PER_S`: the next is due at the sample
    /// rate.
    clock: f64,
    /// The table before and after the last step.
    table: [[f32; TABLE]; 2],
    /// The table's response to one ring point, twice over so any rotation is one slice.
    kernel: [f32; 2 * TABLE],
    /// The pitch the kernel is band-limited for; 0 before the first.
    kernel_hz: f32,
    /// `narrow` has run since the last step, or there is no sound yet to narrow.
    narrowed: bool,
    phase: f32,
    gate_high: bool,
    /// A note has begun since the last step.
    plucked: bool,
    /// A note has been played.
    awake: bool,
    /// The hand on the line, its values made safe.
    push: Option<Push>,
}

impl State {
    const NEW: State = State {
        ring: [0.0; RING],
        speed: [0.0; RING],
        age: 0.0,
        held: 0,
        clock: 0.0,
        table: [[0.0; TABLE]; 2],
        kernel: [0.0; 2 * TABLE],
        kernel_hz: 0.0,
        narrowed: true,
        phase: 0.0,
        gate_high: false,
        plucked: false,
        awake: false,
        push: None,
    };

    /// The line the ring is pulled towards now.
    fn rest(&self, cos: &[f32; TABLE]) -> Line {
        let mut line = [0.0; RING];
        for (h, (height, turns)) in (1..).zip(REST) {
            let (s, c) = (TAU * (turns * self.age).fract() as f32).sin_cos();
            for (i, y) in line.iter_mut().enumerate() {
                let k = 2 * h * i;
                let sin = cos[(k + TABLE * 3 / 4) % TABLE];
                *y += height * (c * sin + s * cos[k % TABLE]);
            }
        }
        line
    }

    /// Lifts the ring to a point `PLUCK` above the rest line and lets go, softer for high notes.
    /// The rest of the ring carries on, and notes in a row cannot pile up.
    fn pluck(&mut self, cos: &[f32; TABLE], hz: f32) {
        let note = 69.0 + 12.0 * (hz / 440.0).log2();
        let width = 2.0 + 3.0 * ((note - 40.0) / 50.0).clamp(0.0, 1.0);
        let place = (note * 0.29).rem_euclid(1.0);
        let lift = PLUCK + read(&self.rest(cos), place) - read(&self.ring, place);
        for (i, (y, v)) in self.ring.iter_mut().zip(&mut self.speed).enumerate() {
            let near = near(i, place, width);
            *y += lift * near;
            *v *= 1.0 - near;
        }
        center(&mut self.ring);
    }

    /// The ring's own motion over one step.
    fn swing(&mut self, cos: &[f32; TABLE]) {
        let dt = (1.0 / STEPS_PER_S) as f32;
        self.age += 1.0 / STEPS_PER_S;
        let rest = self.rest(cos);
        let (y, v) = (self.ring, self.speed);
        for i in 0..RING {
            let (l, r) = ((i + RING - 1) % RING, (i + 1) % RING);
            let mut a = TENSION * (y[l] - 2.0 * y[i] + y[r])
                + SMOOTH * (v[l] - 2.0 * v[i] + v[r])
                + HOME * (rest[i] - y[i])
                - LOSS * v[i];
            if let Some(p) = self.push {
                a += near(i, p.place, HAND_WIDTH)
                    * (HAND_PULL * (p.height - y[i]) - HAND_GRIP * v[i]);
            }
            self.speed[i] = v[i] + a * dt;
            self.ring[i] = (y[i] + self.speed[i] * dt).clamp(-1.0, 1.0);
        }
        center(&mut self.ring);
        center(&mut self.speed);
    }

    /// Band-limits the table for a note at `hz`. A pitch that has moved less than a tenth of a
    /// semitone keeps the kernel it has: building one costs more than a step.
    fn set_band(&mut self, cos: &[f32; TABLE], hz: f32, sample_rate: f32) {
        let top = BAND_HZ.min(0.48 * sample_rate);
        // Below this the ring's highest harmonic is in the clear and every kernel is the same.
        let hz = hz.max((top - BAND_EDGE_HZ) / (RING / 2) as f32);
        if (hz - self.kernel_hz).abs() < 0.006 * self.kernel_hz {
            return;
        }
        self.kernel_hz = hz;
        self.kernel = [0.0; 2 * TABLE];
        for h in 1..RING / 2 {
            let w = ((top - h as f32 * hz) / BAND_EDGE_HZ).clamp(0.0, 1.0);
            if w == 0.0 {
                break;
            }
            let w = w * w * (3.0 - 2.0 * w) * (2.0 / RING as f32);
            for (t, k) in self.kernel[..TABLE].iter_mut().enumerate() {
                *k += w * cos[h * t % TABLE];
            }
        }
        self.kernel.copy_within(..TABLE, TABLE);
    }

    fn step(&mut self, cos: &[f32; TABLE], hz: f32, sample_rate: f32) {
        if std::mem::take(&mut self.plucked) {
            self.pluck(cos, hz);
        }
        self.swing(cos);
        self.set_band(cos, hz, sample_rate);
        self.table = [self.table[1], self.spread(&self.ring)];
        self.narrowed = false;
    }

    /// The band-limited table of a line.
    fn spread(&self, line: &Line) -> [f32; TABLE] {
        let mut table = [0.0; TABLE];
        for (i, y) in line.iter().enumerate() {
            let k = &self.kernel[TABLE - 2 * i..2 * TABLE - 2 * i];
            for (t, k) in table.iter_mut().zip(k) {
                *t += y * k;
            }
        }
        table
    }

    /// After a jump up in pitch, takes out of both tables at once what would fold back: the next
    /// step would only fade it out. Up to two semitones the band edge still covers. At most once
    /// a step, so a pitch that races up and down cannot run up the cost.
    fn narrow(&mut self, cos: &[f32; TABLE], hz: f32, sample_rate: f32) {
        if self.narrowed || hz < 1.12 * self.kernel_hz {
            return;
        }
        self.narrowed = true;
        self.set_band(cos, hz, sample_rate);
        // The even points of a table are its line.
        let lines = self.table.map(|t| std::array::from_fn(|i| t[2 * i]));
        self.table = lines.map(|line| self.spread(&line));
    }
}

pub struct Shape {
    s: State,
    /// One turn of a cosine.
    cos: [f32; TABLE],
    sample_rate: f32,
}

impl Shape {
    pub fn new() -> Self {
        Shape {
            s: State::NEW,
            cos: std::array::from_fn(|i| (TAU * i as f32 / TABLE as f32).cos()),
            sample_rate: 48000.0,
        }
    }

    /// The line as it is now.
    pub fn ring(&self) -> &[f32; VIEW_CYCLE] {
        &self.s.ring
    }
}

impl Default for Shape {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for Shape {
    module_sample_rate_basics!(SHAPE_INFO);

    fn process(&mut self, io: &mut ProcessIo) {
        let pitch = io.input(PITCH_IN);
        let gate = io.input(GATE_IN);
        let base_hz = io.param(BASE_HZ_PARAM);
        let n = io.block_len();
        let sr = self.sample_rate;
        let s = &mut self.s;
        let out = &mut io.output(OUT)[..n];

        let mut playing = (f32::NAN, f32::NAN);
        let mut hz = 0.0;
        for (i, out) in out.iter_mut().enumerate() {
            let high = gate.at(i) > 0.5;
            if high && !s.gate_high {
                s.plucked = true;
                s.held = 0;
                if !s.awake {
                    s.awake = true;
                    s.ring = s.rest(&self.cos);
                    // The first step is due at once; the sound fades in from 0 over it.
                    s.clock = sr as f64;
                }
            }
            s.gate_high = high;
            if !s.awake {
                *out = 0.0;
                continue;
            }
            let now = (pitch.at(i), base_hz.at(i));
            if now != playing {
                playing = now;
                // `min` first: it also turns a pitch that is not a number into one.
                hz = (now.1 * 2f32.powf(now.0 / 12.0)).min(0.5 * sr).max(1.0);
                s.narrow(&self.cos, hz, sr);
            }
            if s.clock >= sr as f64 {
                s.clock -= sr as f64;
                s.step(&self.cos, hz, sr);
            }
            let t = (s.clock / sr as f64) as f32;
            s.clock += STEPS_PER_S;
            s.held += 1;
            let [a, b] = [0, 1].map(|k| read(&s.table[k], s.phase));
            *out = a + (b - a) * t;
            s.phase += hz / sr;
            if s.phase >= 1.0 {
                s.phase -= 1.0;
            }
        }
    }

    /// The line itself; `position` is the seconds since its last note began, by which the face
    /// tap finds the voice played last (`kabl_engine::facetap`).
    fn view(&self, out: &mut ModuleView) {
        if self.s.awake {
            out.valid = true;
            out.position = (self.s.held as f64 / self.sample_rate as f64) as f32;
            out.cycle = self.s.ring;
        }
    }

    fn push(&mut self, at: Option<Push>) {
        self.s.push = at
            .filter(|p| p.place.is_finite() && p.height.is_finite())
            .map(|p| Push {
                height: p.height.clamp(-1.0, 1.0),
                ..p
            });
    }

    fn reset(&mut self) {
        self.s = State::NEW;
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<Shape>() {
            self.s = o.s;
        }
    }
}
