//! Proof of the smallest V2 pillar, "Shape": one curve that is heard as the waveform and seen as
//! the line. Throwaway: no product code depends on it.
//!
//! Scanned synthesis. Every voice owns a closed ring of 128 masses on springs that moves slowly
//! enough to see, and an oscillator reads the ring as its waveform at the pitch of the note. The
//! ring lives in the audio code only; the picture gets a copy per block through one bounded queue
//! and the notes and the mouse push come back through another.
//!
//!     cargo run --release -p kabl-tools --example shape_proof
//!     cargo run --release -p kabl-tools --example shape_proof -- --render OUT_DIR
//!     cargo run --release -p kabl-tools --example shape_proof -- --secs 20
//!
//! `--secs` holds eight notes and a push by itself, prints the callback times and closes.
//!
//! Two rows play a piano layout from A: `Z X C V B N M , . /` are the white keys and
//! `S F G J K L` the black ones (`H` falls on E-F, where there is none, so it is free for help).

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use eframe::egui::{self, Key};
use kabl_engine::ftz::FtzGuard;
use kabl_modules::builtins::Reverb;
use kabl_modules::module::{QualityConfig, QualityTier};
use kabl_modules::{Module, ProcessIo, Signal};
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const RING: usize = 128;
/// The ring's band-limited copy that the oscillator reads, twice as dense.
const TABLE: usize = 256;
const BLOCK: usize = 64;
const VOICES: usize = 8;

/// Spring to each neighbour, per second squared: a dent travels sqrt(TENSION) points a second,
/// and the fastest wobble of the ring is sqrt(4 * TENSION) / TAU = 15 Hz.
const TENSION: f32 = 2200.0;
/// Pull towards the rest shape (a held dent is sqrt(TENSION / HOME) = 6 points wide to each
/// side), damping, and extra damping of sharp corners.
const HOME: f32 = 60.0;
const LOSS: f32 = 0.8;
const SMOOTH: f32 = 1.0;
/// The curve the ring settles on: height and turns per second of each harmonic. The overtones
/// turn slowly against each other, so a held note stays alive.
const REST: [(f32, f32); 5] = [
    (0.26, 0.0),
    (0.14, 0.13),
    (0.09, -0.19),
    (0.06, 0.29),
    (0.04, -0.37),
];
/// The mouse: a spring from the line to the pointer, its damping, and its width in points.
const HAND_PULL: f32 = 2500.0;
const HAND_GRIP: f32 = 60.0;
const HAND_WIDTH: f32 = 2.0;

const ATTACK_S: f32 = 0.010;
const RELEASE_S: f32 = 0.3;
/// How long a taken-over voice fades before its new note starts.
const TAKEOVER_S: f32 = 0.005;
const LEVEL: f32 = 0.8;
/// decay s, damping Hz, mix %, predelay ms, width %.
const SPACE: [f32; 5] = [2.6, 5000.0, 24.0, 15.0, 100.0];

type Shape = [f32; RING];

#[derive(Clone, Copy)]
struct Push {
    note: u8,
    /// Where along the ring (0..1) and how high the pointer is (-1..1).
    x: f32,
    y: f32,
}

#[derive(Clone, Copy)]
enum Act {
    On(u8),
    Off(u8),
    AllOff,
    Push(Option<Push>),
}

/// Takes effect at sample `at`, or at the next sample if that has passed.
struct Cmd {
    at: u64,
    act: Act,
}

/// What the picture knows about a voice.
#[derive(Clone, Copy)]
struct Line {
    ring: Shape,
    env: f32,
    note: u8,
    start: u64,
}

#[derive(Clone, Copy)]
struct Frame {
    block: u64,
    lines: [Line; VOICES],
}

/// A closed curve at `phase` (0..1), Catmull-Rom between its points. The oscillator and the
/// picture both read through this.
fn read(curve: &[f32], phase: f32) -> f32 {
    let n = curve.len();
    let p = phase * n as f32;
    let i = p as usize;
    let t = p - i as f32;
    let [a, b, c, d] = [n - 1, 0, 1, 2].map(|k| curve[(i + k) % n]);
    b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
}

fn hz(note: u8) -> f64 {
    440.0 * 2f64.powf((note as f64 - 69.0) / 12.0)
}

struct Voice {
    line: Line,
    vel: Shape,
    /// The response of the table to one ring point, twice over so any rotation is one slice.
    kernel: [f32; 2 * TABLE],
    /// The table at the start and at the end of the block.
    table: [[f32; TABLE]; 2],
    phase: f64,
    inc: f64,
    age: f32,
    gate: bool,
    /// The note waiting for this voice to fade out.
    next: Option<u8>,
    fade: f32,
    pan: [f32; 2],
}

impl Voice {
    fn rest(&self, cos: &[f32; TABLE]) -> Shape {
        let mut shape = [0.0; RING];
        for (h, (height, turns)) in (1..).zip(REST) {
            let (s, c) = (TAU * (turns * self.age).fract()).sin_cos();
            for (i, y) in shape.iter_mut().enumerate() {
                let k = 2 * h * i;
                let sin = cos[(k + TABLE * 3 / 4) % TABLE];
                *y += height * (c * sin + s * cos[k % TABLE]);
            }
        }
        shape
    }

    fn start(&mut self, cos: &[f32; TABLE], sr: f32, note: u8, at: u64) {
        self.phase = 0.0;
        self.inc = hz(note) / sr as f64;
        self.age = 0.0;
        self.gate = true;
        self.next = None;
        self.vel = [0.0; RING];
        self.line.env = 0.0;
        self.line.note = note;
        self.line.start = at;
        // The strike: a dent on top of the rest shape, softer for high notes.
        let up = (note as f32 - 40.0) / 50.0;
        let width = 2.0 + 3.0 * up.clamp(0.0, 1.0);
        let place = (note as f32 * 0.29).fract();
        let rest = self.rest(cos);
        for i in 0..RING {
            let d = ((i as f32 / RING as f32 - place + 0.5).rem_euclid(1.0) - 0.5) * RING as f32;
            self.line.ring[i] = rest[i] + 0.5 * (-0.5 * (d / width).powi(2)).exp();
        }
        center(&mut self.line.ring);
        // Harmonics above hearing are left out, so a high note does not fold back.
        let f = hz(note) as f32;
        for t in 0..TABLE {
            let k = (1..RING / 2)
                .map(|h| (h, ((20000.0 - h as f32 * f) / 5000.0).clamp(0.0, 1.0)))
                .map(|(h, w)| w * w * (3.0 - 2.0 * w) * cos[h * t % TABLE])
                .sum::<f32>()
                * (2.0 / RING as f32);
            self.kernel[t] = k;
            self.kernel[t + TABLE] = k;
        }
        self.retable();
        self.table[0] = self.table[1];
        let side = ((note as f32 - 60.0) / 60.0).clamp(-0.35, 0.35);
        let level = LEVEL * 2f32.powf((57.0 - note as f32) / 36.0);
        self.pan = [0.5 - side, 0.5 + side].map(|p| level * p.sqrt());
    }

    fn sounding(&self) -> bool {
        self.gate || self.line.env > 0.0
    }

    /// One block of the ring's own motion.
    fn step(&mut self, cos: &[f32; TABLE], push: Option<Push>, dt: f32) {
        self.age += dt;
        let rest = self.rest(cos);
        let (y, v) = (self.line.ring, self.vel);
        for i in 0..RING {
            let (l, r) = ((i + RING - 1) % RING, (i + 1) % RING);
            let mut a = TENSION * (y[l] - 2.0 * y[i] + y[r])
                + SMOOTH * (v[l] - 2.0 * v[i] + v[r])
                + HOME * (rest[i] - y[i])
                - LOSS * v[i];
            if let Some(p) = push {
                let d = ((i as f32 / RING as f32 - p.x + 0.5).rem_euclid(1.0) - 0.5) * RING as f32;
                let near = (-0.5 * (d / HAND_WIDTH).powi(2)).exp();
                a += near * (HAND_PULL * (p.y - y[i]) - HAND_GRIP * v[i]);
            }
            self.vel[i] = v[i] + a * dt;
            self.line.ring[i] = (y[i] + self.vel[i] * dt).clamp(-1.0, 1.0);
        }
        center(&mut self.line.ring);
        center(&mut self.vel);
    }

    fn retable(&mut self) {
        self.table[0] = self.table[1];
        let mut table = [0.0; TABLE];
        for (i, y) in self.line.ring.iter().enumerate() {
            let k = &self.kernel[TABLE - 2 * i..2 * TABLE - 2 * i];
            for (t, k) in table.iter_mut().zip(k) {
                *t += y * k;
            }
        }
        self.table[1] = table;
    }

    /// `t` runs over the block, from the table at its start to the one at its end.
    fn sample(&mut self, cos: &[f32; TABLE], sr: f32, now: u64, t: f32) -> f32 {
        let env = &mut self.line.env;
        if let Some(note) = self.next {
            *env -= self.fade;
            if *env <= 0.0 {
                self.start(cos, sr, note, now);
            }
        } else if self.gate {
            *env += (1.0 - *env) / (ATTACK_S * sr);
        } else {
            *env -= *env / (RELEASE_S * sr);
            if *env < 1e-4 {
                *env = 0.0;
            }
        }
        let [a, b] = [0, 1].map(|k| read(&self.table[k], self.phase as f32));
        self.phase = (self.phase + self.inc).fract();
        (a + (b - a) * t) * self.line.env
    }
}

/// Without this a push would shift the whole line, which nobody can hear.
fn center(s: &mut Shape) {
    let mean = s.iter().sum::<f32>() / RING as f32;
    s.iter_mut().for_each(|y| *y -= mean);
}

struct Synth {
    sr: f32,
    cos: [f32; TABLE],
    voices: [Voice; VOICES],
    push: Option<Push>,
    space: Reverb,
    now: u64,
    out: [[f32; BLOCK]; 2],
    pos: usize,
    /// The voices of the last block summed before level, pan and space.
    dry: [f32; BLOCK],
    cmds: Consumer<Cmd>,
    frames: Producer<Frame>,
}

impl Synth {
    fn new(sr: f32) -> (Self, Producer<Cmd>, Consumer<Frame>) {
        let (cmd_tx, cmds) = RingBuffer::new(1024);
        let (frames, frame_rx) = RingBuffer::new(256);
        let cos = std::array::from_fn(|i| (TAU * i as f32 / TABLE as f32).cos());
        let mut space = Reverb::new();
        let tier = QualityTier::Live;
        space.prepare(sr, BLOCK, &QualityConfig { tier });
        let voices = std::array::from_fn(|_| {
            let mut v = Voice {
                line: Line {
                    ring: [0.0; RING],
                    env: 0.0,
                    note: 0,
                    start: 0,
                },
                vel: [0.0; RING],
                kernel: [0.0; 2 * TABLE],
                table: [[0.0; TABLE]; 2],
                phase: 0.0,
                inc: 0.0,
                age: 0.0,
                gate: false,
                next: None,
                fade: 0.0,
                pan: [0.0; 2],
            };
            // A silent voice still has a moving ring: "another voice's line" is never a flat one.
            v.start(&cos, sr, 57, 0);
            v.gate = false;
            v
        });
        let synth = Synth {
            sr,
            cos,
            voices,
            push: None,
            space,
            now: 0,
            out: [[0.0; BLOCK]; 2],
            pos: BLOCK,
            dry: [0.0; BLOCK],
            cmds,
            frames,
        };
        (synth, cmd_tx, frame_rx)
    }

    fn act(&mut self, act: Act, now: u64) {
        match act {
            Act::On(note) => {
                // A silent voice, the longest unused first; else the oldest note.
                let key = |v: &&mut Voice| (v.sounding(), v.line.start);
                let v = self.voices.iter_mut().min_by_key(key).unwrap();
                if v.sounding() {
                    v.fade = v.line.env.max(1e-3) / (TAKEOVER_S * self.sr);
                    v.next = Some(note);
                    v.gate = false;
                    v.line.start = now;
                } else {
                    v.start(&self.cos, self.sr, note, now);
                }
            }
            Act::Off(note) => {
                for v in &mut self.voices {
                    match v.next {
                        Some(n) if n == note => v.next = None,
                        None if v.line.note == note => v.gate = false,
                        _ => {}
                    }
                }
            }
            Act::AllOff => {
                self.push = None;
                for v in &mut self.voices {
                    v.next = None;
                    v.gate = false;
                }
            }
            Act::Push(p) => {
                self.push = p
                    .filter(|p| p.x.is_finite() && p.y.is_finite())
                    .map(|p| Push {
                        y: p.y.clamp(-1.0, 1.0),
                        ..p
                    })
            }
        }
    }

    fn block(&mut self) {
        let dt = BLOCK as f32 / self.sr;
        for v in &mut self.voices {
            let push = self.push.filter(|p| p.note == v.line.note && v.sounding());
            v.step(&self.cos, push, dt);
            if v.sounding() {
                v.retable();
            }
        }
        let mut dry = [[0.0; BLOCK]; 2];
        self.dry = [0.0; BLOCK];
        for i in 0..BLOCK {
            let now = self.now + i as u64;
            while self.cmds.peek().is_ok_and(|c| c.at <= now) {
                let act = self.cmds.pop().unwrap().act;
                self.act(act, now);
            }
            let t = (i + 1) as f32 / BLOCK as f32;
            for v in self.voices.iter_mut().filter(|v| v.sounding()) {
                let y = v.sample(&self.cos, self.sr, now, t);
                self.dry[i] += y;
                dry[0][i] += y * v.pan[0];
                dry[1][i] += y * v.pan[1];
            }
        }
        let ins = [Signal::Buffer(&dry[0]), Signal::Buffer(&dry[1])];
        let [l, r] = &mut self.out;
        let params = SPACE.map(Signal::Scalar);
        self.space
            .process(&mut ProcessIo::new(&ins, &mut [l, r], &params, BLOCK));
        for s in self.out.iter_mut().flatten() {
            *s = 0.8 * (*s / 0.8).tanh();
        }
        // A picture that fell behind misses frames; the sound never waits for it.
        let _ = self.frames.push(Frame {
            block: self.now / BLOCK as u64,
            lines: std::array::from_fn(|k| self.voices[k].line),
        });
        self.now += BLOCK as u64;
    }

    /// The audio callback.
    fn fill(&mut self, data: &mut [f32], channels: usize) {
        let _ftz = FtzGuard::new();
        for out in data.chunks_mut(channels) {
            if self.pos == BLOCK {
                self.block();
                self.pos = 0;
            }
            let [l, r] = [0, 1].map(|c| self.out[c][self.pos]);
            self.pos += 1;
            match out {
                [m] => *m = 0.5 * (l + r),
                _ => {
                    out.fill(0.0);
                    (out[0], out[1]) = (l, r);
                }
            }
        }
    }
}

// ---- the three versions ------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Version {
    True,
    OtherVoice,
    Late,
}
use Version::*;

const ORDERS: [[Version; 3]; 6] = [
    [True, OtherVoice, Late],
    [True, Late, OtherVoice],
    [OtherVoice, True, Late],
    [OtherVoice, Late, True],
    [Late, True, OtherVoice],
    [Late, OtherVoice, True],
];

/// 100 ms of blocks at 48 kHz (109 ms at 44.1 kHz).
const LATE_BLOCKS: u64 = 75;
const HISTORY: usize = 160;

fn shown(history: &VecDeque<Frame>, version: Version) -> Option<Frame> {
    let last = history.back()?;
    let mut f = *last;
    match version {
        True => {}
        Late => f = *(history.iter().rev()).find(|f| f.block + LATE_BLOCKS <= last.block)?,
        // Each note keeps its colour, place and loudness but gets the curve of the voice that
        // started before it (the first one: of the newest).
        OtherVoice => {
            for (k, line) in f.lines.iter_mut().enumerate() {
                let others = last.lines.iter().enumerate().filter(|(j, _)| *j != k);
                line.ring = others
                    .max_by_key(|(_, o)| (o.start < line.start, o.start))
                    .unwrap()
                    .1
                    .ring;
            }
        }
    }
    Some(f)
}

// ---- picture -----------------------------------------------------------------------------------

const W: usize = 1280;
const H: usize = 720;
/// Pixels for a ring height of 1.
const TALL: f32 = 190.0;

fn base_y(note: u8) -> f32 {
    (H as f32 / 2.0 - (note as f32 - 62.0) * 7.0).clamp(110.0, H as f32 - 110.0)
}

fn line_y(l: &Line, x: f32) -> f32 {
    base_y(l.note) - TALL * l.env * read(&l.ring, x.clamp(0.0, 0.9999))
}

/// One hue per pitch class.
fn colour(note: u8) -> [f32; 3] {
    let h = (note % 12) as f32 / 12.0 + 0.55;
    [0.0, 2.0 / 3.0, 1.0 / 3.0].map(|o| {
        let c = ((h + o).fract() * 6.0 - 3.0).abs() - 1.0;
        0.22 + 0.78 * c.clamp(0.0, 1.0)
    })
}

/// Pixels are stored by column, because the glow of a line is drawn column by column.
struct Canvas {
    now: Vec<[f32; 3]>,
    trail: Vec<[f32; 3]>,
    rgb: Vec<u8>,
}

impl Canvas {
    fn new() -> Self {
        Canvas {
            now: vec![[0.0; 3]; W * H],
            trail: vec![[0.0; 3]; W * H],
            rgb: vec![0; W * H * 3],
        }
    }

    fn draw(&mut self, lines: &[Line], hand: Option<Push>, dt: f32) {
        const THREADS: usize = 8;
        let keep = 0.965f32.powf(dt * 60.0);
        let strips = (self.now.chunks_mut(W / THREADS * H))
            .zip(self.trail.chunks_mut(W / THREADS * H))
            .enumerate();
        std::thread::scope(|s| {
            for (k, (now, trail)) in strips {
                s.spawn(move || draw_columns(k * W / THREADS, now, trail, lines, hand, keep));
            }
        });
        let (now, trail) = (&self.now, &self.trail);
        std::thread::scope(|s| {
            for (k, rows) in self.rgb.chunks_mut(H / THREADS * W * 3).enumerate() {
                s.spawn(move || {
                    for (i, px) in rows.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                        let i = i + k * H / THREADS * W;
                        let at = i % W * H + i / W;
                        // Fine noise hides the steps of the dark glow.
                        let noise = (i as u32).wrapping_mul(2654435761) >> 24;
                        for c in 0..3 {
                            let v = [0.012, 0.013, 0.022][c] + now[at][c] + trail[at][c];
                            px[c] = (v / (0.6 + v) * 262.0 + noise as f32 / 256.0) as u8;
                        }
                    }
                });
            }
        });
    }
}

/// Redraws the columns from `left` on, one strip of the canvas.
fn draw_columns(
    left: usize,
    now: &mut [[f32; 3]],
    trail: &mut [[f32; 3]],
    lines: &[Line],
    hand: Option<Push>,
    keep: f32,
) {
    now.fill([0.0; 3]);
    trail.iter_mut().flatten().for_each(|v| *v *= keep);
    let width = now.len() / H;
    let columns = || (left..).zip(0..width);
    for l in lines.iter().filter(|l| l.env > 0.003) {
        let tint = colour(l.note);
        let y_at = |x: f32| line_y(l, x.rem_euclid(W as f32) / W as f32);
        for (x, column) in columns() {
            let x = x as f32;
            let y = y_at(x);
            // Distance to the line, not to the point above: a steep line stays as thin.
            let steep = (0.5 * (y_at(x + 1.0) - y_at(x - 1.0))).hypot(1.0);
            let reach = 34.0 * steep;
            let from = (y - reach).max(0.0) as usize;
            let to = ((y + reach).max(0.0) as usize).min(H);
            for row in from..to {
                let d = (row as f32 - y).abs() / steep;
                let core = (-(d / 1.5).powi(2)).exp() * l.env;
                let halo = 0.22 * (1.0 - d / 34.0).max(0.0).powi(3) * l.env;
                let at = column * H + row;
                for c in 0..3 {
                    now[at][c] += tint[c] * (2.2 * core + halo) + 0.9 * core;
                    trail[at][c] += tint[c] * core * (1.0 - keep) * 0.9;
                }
            }
        }
    }
    if let Some(p) = hand {
        let (cx, cy) = (p.x.rem_euclid(1.0) * W as f32, base_y(p.note) - TALL * p.y);
        for (x, column) in columns().filter(|c| (c.0 as f32 - cx).abs() < 30.0) {
            for row in 0..H {
                let d = (x as f32 - cx).hypot(row as f32 - cy);
                let v = 1.2 * (6.5 - d).clamp(0.0, 1.0) + 0.25 * (1.0 - d / 30.0).max(0.0).powi(2);
                now[column * H + row].iter_mut().for_each(|c| *c += v);
            }
        }
    }
}

// ---- live window -------------------------------------------------------------------------------

/// Semitones above A.
const KEYS: [(Key, u8); 16] = [
    (Key::Z, 0),
    (Key::S, 1),
    (Key::X, 2),
    (Key::C, 3),
    (Key::F, 4),
    (Key::V, 5),
    (Key::G, 6),
    (Key::B, 7),
    (Key::N, 8),
    (Key::J, 9),
    (Key::M, 10),
    (Key::K, 11),
    (Key::Comma, 12),
    (Key::L, 13),
    (Key::Period, 14),
    (Key::Slash, 15),
];

struct App {
    _stream: cpal::Stream,
    cmds: Producer<Cmd>,
    frames: Consumer<Frame>,
    times: Consumer<(u32, u32)>,
    errors: Arc<AtomicU32>,
    history: VecDeque<Frame>,
    canvas: Canvas,
    texture: Option<egui::TextureHandle>,
    held: Vec<(Key, u8)>,
    low: u8,
    grabbed: Option<u8>,
    order: [Version; 3],
    version: usize,
    help: bool,
    reveal: bool,
    last: Instant,
    /// `--secs`: when to close, and the measured callbacks (frames, ns).
    until: Option<Instant>,
    measured: Vec<(u32, u32)>,
    /// Pictures, and the time spent drawing them.
    drawn: (u32, Duration),
}

impl App {
    fn send(&mut self, act: Act) {
        let _ = self.cmds.push(Cmd { at: 0, act });
    }

    fn key(&mut self, key: Key, pressed: bool) {
        if !pressed {
            if let Some(i) = self.held.iter().position(|h| h.0 == key) {
                let (_, note) = self.held.swap_remove(i);
                self.send(Act::Off(note));
            }
            return;
        }
        match key {
            Key::ArrowUp => self.low = (self.low + 12).min(81),
            Key::ArrowDown => self.low = (self.low - 12).max(33),
            Key::Num1 => self.version = 0,
            Key::Num2 => self.version = 1,
            Key::Num3 => self.version = 2,
            Key::H => self.help = !self.help,
            Key::R => self.reveal = !self.reveal,
            _ => {
                let up = KEYS.iter().find(|k| k.0 == key);
                if let Some(&(_, up)) = up.filter(|_| self.held.iter().all(|h| h.0 != key)) {
                    self.held.push((key, self.low + up));
                    self.send(Act::On(self.low + up));
                }
            }
        }
    }

    /// The pointer takes the line nearest to where the button went down and keeps it.
    fn mouse(&mut self, pointer: Option<egui::Vec2>, frame: &Frame) {
        let Some(p) = pointer else {
            if self.grabbed.take().is_some() {
                self.send(Act::Push(None));
            }
            return;
        };
        let far = |l: &Line| (line_y(l, p.x) - p.y * H as f32).abs();
        let lines = frame.lines.iter().filter(|l| l.env > 0.05);
        if self.grabbed.is_none() {
            self.grabbed = lines
                .min_by(|a, b| far(a).total_cmp(&far(b)))
                .map(|l| l.note);
        }
        if let Some(note) = self.grabbed {
            let y = (base_y(note) - p.y * H as f32) / TALL;
            self.send(Act::Push(Some(Push { note, x: p.x, y })));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        while let Ok(f) = self.frames.pop() {
            if self.history.len() == HISTORY {
                self.history.pop_front();
            }
            self.history.push_back(f);
        }
        let rect = ui.max_rect();
        let (events, down, at) = ui.input(|i| {
            let p = &i.pointer;
            (i.raw.events.clone(), p.primary_down(), p.latest_pos())
        });
        for e in events {
            match e {
                egui::Event::Key {
                    key,
                    physical_key,
                    pressed,
                    repeat: false,
                    ..
                } => self.key(physical_key.unwrap_or(key), pressed),
                // `--secs` holds its own notes, whoever has the focus.
                egui::Event::WindowFocused(false) if self.until.is_none() => {
                    self.held.clear();
                    self.grabbed = None;
                    self.send(Act::AllOff);
                }
                _ => {}
            }
        }
        if let Some(f) = shown(&self.history, self.order[self.version]) {
            if self.until.is_none() {
                let p = at.filter(|_| down).map(|p| (p - rect.min) / rect.size());
                self.mouse(p, &f);
            }
            let dt = self.last.elapsed().as_secs_f32().min(0.1);
            self.last = Instant::now();
            let t = Instant::now();
            self.canvas.draw(&f.lines, None, dt);
            self.drawn.0 += 1;
            self.drawn.1 += t.elapsed();
        }
        let image = egui::ColorImage::from_rgb([W, H], &self.canvas.rgb);
        let linear = egui::TextureOptions::LINEAR;
        let tex = match &mut self.texture {
            Some(t) => {
                t.set(image, linear);
                t
            }
            none => none.insert(ui.ctx().load_texture("shape", image, linear)),
        };
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        let paint = ui.painter();
        paint.image(tex.id(), rect, uv, egui::Color32::WHITE);
        let text = |dy: f32, s: String| {
            let pos = rect.left_bottom() + egui::vec2(16.0, -dy);
            let font = egui::FontId::proportional(14.0);
            let grey = egui::Color32::from_gray(150);
            paint.text(pos, egui::Align2::LEFT_BOTTOM, s, font, grey);
        };
        if self.help {
            text(
                14.0,
                format!(
                    "Z to / and S to L play   up/down octave   drag pushes a line   \
                     1 2 3 version (now {})   R reveal   H hide",
                    self.version + 1
                ),
            );
        }
        if self.reveal {
            let name = self.order.map(|v| match v {
                True => "true line",
                OtherVoice => "another voice's line",
                Late => "true line, 100 ms late",
            });
            text(
                36.0,
                format!("1 = {}   2 = {}   3 = {}", name[0], name[1], name[2]),
            );
        }
        let failed = self.errors.swap(0, Ordering::Relaxed);
        if failed > 0 {
            eprintln!("shape_proof: {failed} audio stream error(s) (dropout or device change)");
        }
        while let Ok(t) = self.times.pop() {
            if self.until.is_some() {
                self.measured.push(t);
            }
        }
        if self.until.is_some_and(|t| Instant::now() > t) {
            self.until = None;
            let heard = self
                .history
                .back()
                .map_or(0, |f| f.lines.iter().filter(|l| l.env > 0.5).count());
            report(&mut self.measured, heard);
            let (n, t) = self.drawn;
            println!("{n} pictures, {:.1?} each", t / n.max(1));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ui.ctx().request_repaint();
    }
}

fn report(measured: &mut [(u32, u32)], heard: usize) {
    let (Some(&(size, _)), n) = (measured.last(), measured.len()) else {
        eprintln!("no callback ran");
        return;
    };
    measured.sort_by_key(|m| m.1);
    let us = |q: f64| measured[((n - 1) as f64 * q) as usize].1 as f64 / 1000.0;
    println!(
        "{n} callbacks, last of {size} frames, {heard} voices still held: median {:.1} us, p99.9 {:.1} us, max {:.1} us",
        us(0.5),
        us(0.999),
        us(1.0)
    );
}

fn live(secs: Option<f32>) -> Result<(), String> {
    let err = |what: &str, e: cpal::Error| format!("{what}: {e}");
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no audio output device")?;
    let config = device
        .default_output_config()
        .map_err(|e| err("no usable audio output", e))?;
    let (sr, channels) = (config.sample_rate() as f32, config.channels() as usize);
    let mut stream = config.config();
    stream.buffer_size = cpal::BufferSize::Fixed(256);
    let (mut synth, mut cmds, frames) = Synth::new(sr);
    let (mut time_tx, times) = RingBuffer::new(4096);
    let errors = Arc::new(AtomicU32::new(0));
    let failed = errors.clone();
    let stream = device
        .build_output_stream(
            stream,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let t = Instant::now();
                synth.fill(data, channels);
                let ns = t.elapsed().as_nanos() as u32;
                let _ = time_tx.push(((data.len() / channels) as u32, ns));
            },
            move |_| {
                failed.fetch_add(1, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|e| err("cannot open the audio output", e))?;
    if secs.is_some() {
        let notes = [45, 52, 57, 60, 64, 67, 71, 74].map(Act::On);
        let push = Act::Push(Some(Push {
            note: 60,
            x: 0.4,
            y: 0.9,
        }));
        for act in notes.into_iter().chain([push]) {
            let _ = cmds.push(Cmd { at: 0, act });
        }
    }
    stream
        .play()
        .map_err(|e| err("cannot start the audio output", e))?;
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_micros() as usize);
    let app = App {
        _stream: stream,
        cmds,
        frames,
        times,
        errors,
        history: VecDeque::with_capacity(HISTORY),
        canvas: Canvas::new(),
        texture: None,
        held: Vec::new(),
        low: 57,
        grabbed: None,
        order: ORDERS[seed % 6],
        version: 0,
        help: true,
        reveal: false,
        last: Instant::now(),
        until: secs.map(|s| Instant::now() + Duration::from_secs_f32(s)),
        measured: Vec::new(),
        drawn: (0, Duration::ZERO),
    };
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([W as f32, H as f32]),
        ..Default::default()
    };
    let create: eframe::AppCreator = Box::new(|cc| {
        kabl_ui::theme::install_fonts(&cc.egui_ctx);
        Ok(Box::new(app))
    });
    eframe::run_native("Shape", opts, create).map_err(|e| format!("cannot open the window: {e}"))
}

// ---- offline clip ------------------------------------------------------------------------------

/// Start, length, note.
const SOLO: [(f64, f64, u8); 6] = [
    (0.5, 3.5, 57),
    (4.1, 2.3, 64),
    (6.5, 2.4, 67),
    (9.0, 4.2, 62),
    (13.3, 2.1, 60),
    (15.5, 3.8, 69),
];
const CHORDS: [(f64, f64, [u8; 5]); 3] = [
    (20.0, 4.2, [45, 52, 60, 67, 71]),
    (24.5, 4.2, [41, 53, 57, 64, 67]),
    (29.0, 4.3, [48, 55, 62, 64, 71]),
];
const PHRASE: [(f64, f64, u8); 6] = [
    (0.0, 0.42, 64),
    (0.5, 0.42, 67),
    (1.0, 0.9, 69),
    (2.0, 0.42, 72),
    (2.5, 0.42, 71),
    (3.0, 2.6, 64),
];
/// Whole seconds, so that all three start on the same sample of a block and sound the same.
const PHRASE_AT: [f64; 3] = [36.0, 43.0, 50.0];
const CLIP_SECS: f64 = 58.0;
/// Which of `ORDERS` the letters A, B and C follow.
const CLIP_ORDER: usize = 2;

/// The hand: start, length, note, then x and y at the start, middle and end.
type Gesture = (f64, f64, u8, [f32; 3], [f32; 3]);
const PUSHES: [Gesture; 5] = [
    (1.5, 2.3, 57, [0.30, 0.34, 0.42], [0.3, 1.0, 0.7]),
    (9.9, 3.1, 62, [0.75, 0.62, 0.30], [-0.2, -1.0, -0.6]),
    (16.3, 2.6, 69, [0.50, 0.50, 0.65], [0.0, 1.0, -0.9]),
    (21.5, 2.2, 71, [0.20, 0.35, 0.60], [0.2, 1.0, 0.8]),
    (30.6, 2.2, 48, [0.70, 0.60, 0.35], [-0.2, -1.0, -0.9]),
];
const PHRASE_PUSHES: [Gesture; 2] = [
    (3.5, 0.7, 64, [0.35, 0.35, 0.38], [0.3, 1.0, 0.9]),
    (4.5, 0.8, 64, [0.70, 0.66, 0.60], [-0.3, -1.0, -0.9]),
];

fn hand_at(t: f64) -> Option<Push> {
    let phrase = PHRASE_AT
        .iter()
        .flat_map(|at| PHRASE_PUSHES.map(|p| (p.0 + at, p.1, p.2, p.3, p.4)));
    let (at, len, note, x, y) = PUSHES
        .into_iter()
        .chain(phrase)
        .find(|p| (p.0..p.0 + p.1).contains(&t))?;
    let u = ((t - at) / len) as f32 * 2.0;
    let k = (u as usize).min(1);
    let u = u - k as f32;
    let ease = u * u * (3.0 - 2.0 * u);
    let mid = |v: [f32; 3]| v[k] + (v[k + 1] - v[k]) * ease;
    Some(Push {
        note,
        x: mid(x),
        y: mid(y),
    })
}

fn render(dir: &std::path::Path) -> Result<(), String> {
    const SR: usize = 48000;
    const FPS: usize = 60;
    const STEP: usize = SR / FPS;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;

    let mut score: Vec<(u64, Act)> = Vec::new();
    let mut note = |at: f64, len: f64, n: u8| {
        score.push(((at * SR as f64) as u64, Act::On(n)));
        score.push((((at + len) * SR as f64) as u64, Act::Off(n)));
    };
    for (at, len, n) in SOLO {
        note(at, len, n);
    }
    for (at, len, notes) in CHORDS {
        for (k, n) in notes.into_iter().enumerate() {
            note(at + 0.07 * k as f64, len - 0.07 * k as f64, n);
        }
    }
    for at in PHRASE_AT {
        for (t, len, n) in PHRASE {
            note(at + t, len, n);
        }
    }
    let n_frames = (CLIP_SECS * FPS as f64) as usize;
    for i in 0..n_frames {
        let act = Act::Push(hand_at(i as f64 / FPS as f64));
        score.push(((i * STEP) as u64, act));
    }
    score.sort_by_key(|s| s.0);
    let mut score = score.into_iter().peekable();

    // Which letter is which is for the pull request, not for the clip.
    let order = ORDERS[CLIP_ORDER];
    let (mut synth, mut cmds, mut frame_rx) = Synth::new(SR as f32);
    let mut history = VecDeque::new();
    let mut audio = vec![0.0f32; n_frames * STEP * 2];
    let mut pictures = Vec::with_capacity(n_frames);
    for (i, chunk) in audio.chunks_mut(STEP * 2).enumerate() {
        let t = i as f64 / FPS as f64;
        let version = PHRASE_AT
            .iter()
            .rposition(|at| t >= at - 0.5)
            .map_or(True, |k| order[k]);
        // The state at the moment the frame is shown.
        pictures.push(shown(&history, version));
        while let Some((at, act)) = score.next_if(|s| s.0 < ((i + 1) * STEP) as u64) {
            cmds.push(Cmd { at, act }).map_err(|e| e.to_string())?;
        }
        synth.fill(chunk, 2);
        while let Ok(f) = frame_rx.pop() {
            history.push_back(f);
        }
        while history.len() > HISTORY {
            history.pop_front();
        }
    }

    let wav = dir.join("shape-proof.wav");
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: SR as u32,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(&wav, spec).map_err(|e| e.to_string())?;
    for s in &audio {
        w.write_sample(*s).map_err(|e| e.to_string())?;
    }
    w.finalize().map_err(|e| e.to_string())?;

    let font = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../crates/ui/assets/IBMPlexSans-Medium.ttf"
    );
    let letters: Vec<String> = ["A", "B", "C"]
        .iter()
        .zip(PHRASE_AT)
        .map(|(c, at)| {
            format!(
                "drawtext=fontfile={font}:text='{c}':fontsize=72:fontcolor=white@0.85:x=56:y=44:enable='between(t,{},{})'",
                at - 0.5,
                at + 6.2
            )
        })
        .collect();
    let out = dir.join("shape-proof.mp4");
    let mut ff = std::process::Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo"])
        .args(["-pix_fmt", "rgb24", "-s", &format!("{W}x{H}")])
        .args(["-r", &FPS.to_string(), "-i", "-", "-i"])
        .arg(&wav)
        .args(["-vf", &letters.join(",")])
        .args(["-c:v", "libx264", "-preset", "slow", "-crf", "19"])
        .args(["-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k"])
        .args(["-movflags", "+faststart"])
        .arg(&out)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    let mut pipe = ff.stdin.take().unwrap();
    let mut canvas = Canvas::new();
    for (i, f) in pictures.iter().enumerate() {
        let t = i as f64 / FPS as f64;
        // No hand in the comparison: it is about what is heard and the line.
        let hand = hand_at(t).filter(|_| t < PHRASE_AT[0]);
        let lines = f.as_ref().map_or(&[][..], |f| &f.lines);
        canvas.draw(lines, hand, 1.0 / FPS as f32);
        pipe.write_all(&canvas.rgb)
            .map_err(|e| format!("ffmpeg: {e}"))?;
    }
    drop(pipe);
    if !ff.wait().is_ok_and(|s| s.success()) {
        return Err("ffmpeg failed".into());
    }
    std::fs::remove_file(&wav).map_err(|e| e.to_string())?;
    println!("wrote {}, letters A B C = {order:?}", out.display());
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        [] => live(None),
        ["--render", dir] => render(dir.as_ref()),
        ["--secs", s] if s.parse::<u16>().is_ok() => live(s.parse().ok()),
        _ => Err("usage: shape_proof [--render OUT_DIR | --secs N]".into()),
    };
    if let Err(e) = done {
        eprintln!("shape_proof: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    const SR: f32 = 48000.0;

    thread_local! {
        static WATCH: Cell<bool> = const { Cell::new(false) };
        static HEAP_USES: Cell<usize> = const { Cell::new(0) };
    }
    struct Counting;
    fn count() {
        if WATCH.get() {
            HEAP_USES.set(HEAP_USES.get() + 1);
        }
    }
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            count();
            System.alloc(l)
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            count();
            System.dealloc(p, l)
        }
    }
    #[global_allocator]
    static HEAP: Counting = Counting;

    struct Rig {
        synth: Synth,
        cmds: Producer<Cmd>,
        frames: Consumer<Frame>,
        history: VecDeque<Frame>,
    }

    impl Rig {
        fn new() -> Self {
            let (synth, cmds, frames) = Synth::new(SR);
            let history = VecDeque::new();
            Rig {
                synth,
                cmds,
                frames,
                history,
            }
        }
        fn send(&mut self, act: Act) {
            self.cmds.push(Cmd { at: 0, act }).unwrap();
        }
        /// Renders blocks and returns the sound before level, pan and space. `each` gets the
        /// history after every block.
        fn run(&mut self, secs: f32, mut each: impl FnMut(&VecDeque<Frame>)) -> Vec<f32> {
            let mut dry = Vec::new();
            for _ in 0..(secs * SR) as usize / BLOCK {
                self.synth.block();
                dry.extend(self.synth.dry);
                self.history.push_back(self.frames.pop().unwrap());
                if self.history.len() > HISTORY {
                    self.history.pop_front();
                }
                each(&self.history);
            }
            dry
        }
    }

    fn rms(x: impl Iterator<Item = f32>) -> f32 {
        let (sum, n) = x.fold((0.0, 0), |(s, n), v| (s + v * v, n + 1));
        (sum / n as f32).sqrt()
    }

    /// How far, as a share of the sound, the line that `version` shows is from what is heard.
    fn mismatch(version: Version) -> f32 {
        let mut rig = Rig::new();
        rig.send(Act::On(40));
        rig.run(0.5, |_| {});
        rig.send(Act::Off(40));
        rig.run(4.0, |_| {});
        rig.send(Act::On(33));
        let mut lines = Vec::new();
        let dry = rig.run(1.0, |h| {
            let f = shown(h, version).unwrap();
            lines.push(*f.lines.iter().find(|l| l.note == 33).unwrap_or(&f.lines[0]));
        });
        let heard = SR as usize / 4..SR as usize;
        let diff = heard.clone().map(|n| {
            let phase = (n as f64 * hz(33) / SR as f64).fract() as f32;
            let line = &lines[n / BLOCK];
            read(&line.ring, phase) * line.env - dry[n]
        });
        rms(diff) / rms(heard.map(|n| dry[n]))
    }

    #[test]
    fn the_line_is_the_sound() {
        let (own, other, late) = (mismatch(True), mismatch(OtherVoice), mismatch(Late));
        println!("mismatch: own {own}, other voice {other}, late {late}");
        assert!(own < 0.01, "{own}");
        assert!(
            other > 0.1,
            "another voice's line passes for the sound: {other}"
        );
        assert!(late > 0.01, "the late line passes for the sound: {late}");
    }

    #[test]
    fn a_push_bends_line_and_sound() {
        let last_line = |rig: &Rig| {
            let lines = rig.history.back().unwrap().lines;
            *lines.iter().find(|l| l.note == 45).unwrap()
        };
        let mut rigs = [Rig::new(), Rig::new()];
        let push = |y| {
            Act::Push(Some(Push {
                note: 45,
                x: 0.3,
                y,
            }))
        };
        let [still, bent] = rigs.each_mut().map(|r| {
            r.send(Act::On(45));
            r.run(0.2, |_| {})
        });
        assert_eq!(still, bent);
        rigs[1].send(push(1.0));
        let [still, bent] = rigs.each_mut().map(|r| r.run(0.5, |_| {}));
        let tail = still.len() - 4800..still.len();
        let sound = rms(tail.map(|n| bent[n] - still[n]));
        let [a, b] = rigs.each_ref().map(|r| last_line(r).ring);
        let line = rms((0..RING).map(|i| b[i] - a[i]));
        println!("bend: line {line}, sound {sound}");
        assert!(line > 0.1, "{line}");
        // The same bend in both: one cycle of the sound is the ring.
        assert!((sound / line - 1.0).abs() < 0.1, "{sound} {line}");

        let check = |h: &VecDeque<Frame>| {
            let f = h.back().unwrap();
            assert!(f.lines.iter().flat_map(|l| l.ring).all(|y| y.abs() < 1.5));
        };
        let rig = &mut rigs[1];
        let mut dry = rig.run(60.0, check);
        // And shaken from end to end as fast as commands can arrive, far beyond the limits.
        for k in 0..2000 {
            let y = if k % 2 == 0 { 1e9 } else { -1e9 };
            rig.send(push(y));
            dry.extend(rig.run(0.004, check));
        }
        rig.send(push(f32::NAN));
        dry.extend(rig.run(0.1, check));
        assert!(dry.iter().all(|y| y.abs() < 1.6));
        assert!(rig.synth.out.iter().flatten().all(|y| y.abs() < 0.8));
    }

    #[test]
    fn nothing_allocates() {
        let mut rig = Rig::new();
        let mut data = vec![0.0; 512];
        let mut allocs = 0;
        // Twelve notes on eight voices, all pushed, some released, the frame queue left to fill.
        for k in 0..400u32 {
            let note = 40 + (k % 12) as u8 * 3;
            rig.send(Act::On(note));
            let (x, y) = (k as f32 * 0.01, (k as f32 * 0.3).sin());
            rig.send(Act::Push(Some(Push { note, x, y })));
            if k % 5 == 0 {
                rig.send(Act::Off(note));
            }
            if k % 90 == 89 {
                rig.send(Act::AllOff);
            }
            WATCH.set(true);
            rig.synth.fill(&mut data, 2);
            WATCH.set(false);
            allocs += HEAP_USES.replace(0);
        }
        assert_eq!(allocs, 0);
        assert_eq!(rig.frames.slots(), 256);
        // The counter does count.
        WATCH.set(true);
        drop(std::hint::black_box(Box::new(1)));
        WATCH.set(false);
        assert_eq!(HEAP_USES.get(), 2);
    }

    /// Energy away from the note's harmonics, in dB against the total.
    fn stray_db(x: &[f32], f: f32) -> f32 {
        let n = x.len();
        let (mut stray, mut total) = (0.0f64, 0.0f64);
        for bin in 1..n / 2 {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            let turn = std::f64::consts::TAU * bin as f64 / n as f64;
            for (i, s) in x.iter().enumerate() {
                let u = std::f64::consts::TAU * i as f64 / n as f64;
                // Blackman-Harris: side lobes at -92 dB.
                let w = 0.35875 - 0.48829 * u.cos() + 0.14128 * (2.0 * u).cos()
                    - 0.01168 * (3.0 * u).cos();
                let (sin, cos) = (turn * i as f64).sin_cos();
                re += *s as f64 * w * cos;
                im += *s as f64 * w * sin;
            }
            let p = re * re + im * im;
            total += p;
            let at = bin as f32 * SR / n as f32 / f;
            // Within 60 Hz of a harmonic: the window's own width and the ring's slow motion.
            if at < 0.5 || (at - at.round()).abs() * f > 60.0 {
                stray += p;
            }
        }
        (10.0 * (stray / total).log10()) as f32
    }

    #[test]
    fn high_notes_stay_clean() {
        for y in [None, Some(1.0)] {
            let mut rig = Rig::new();
            rig.send(Act::On(96));
            rig.send(Act::Push(y.map(|y| Push {
                note: 96,
                x: 0.6,
                y,
            })));
            rig.run(0.5, |_| {});
            // Before the space: the plate's own slow vibrato spreads every harmonic by design.
            let voice = rig.run(0.1, |_| {});
            let db = stray_db(&voice[..4096], hz(96) as f32);
            println!("stray energy with push {y:?}: {db} dB");
            assert!(db < -50.0, "{db} dB with push {y:?}");
        }
    }

    #[test]
    fn a_takeover_does_not_click() {
        // The ninth note takes the oldest voice, or starts on the free one when the oldest was
        // never played.
        let [(rig, taken), (_, free)] = [0, 1].map(|first| {
            let mut rig = Rig::new();
            for k in first..8 {
                rig.send(Act::On(45 + 2 * k));
            }
            rig.run(1.0, |_| {});
            rig.send(Act::On(76));
            let dry = rig.run(0.05, |_| {});
            let step = dry.windows(2).map(|w| (w[1] - w[0]).abs());
            (rig, step.fold(0.0, f32::max))
        });
        println!("largest step: taken over {taken}, free voice {free}");
        assert!(taken < 1.3 * free);
        let f = rig.history.back().unwrap();
        assert!(f.lines.iter().any(|l| l.note == 76) && f.lines.iter().all(|l| l.note != 45));
    }
}
