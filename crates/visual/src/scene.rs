//! The state both looks draw from. Records change it, time calms it down, and `input` packs it
//! into the one uniform block the shaders read.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::gpu::Look;
use crate::lines::Lines;
use crate::source::Bytes;
use kabl_telemetry::{Kind, Record, Role};

/// Array sizes of the uniform block; `gpu.rs` writes the same numbers into the shaders.
pub const ROWS: usize = 32;
pub const CELLS: usize = 16;
pub const HITS: usize = 32;
pub const RINGS: usize = 64;

/// Hits at most this many seconds apart count as together.
const TOGETHER: f64 = 0.01;

/// Palettes from `tools/examples/av_proof.rs`; a bank change moves to the next one.
const PALETTES: [[[f32; 3]; 4]; 5] = [
    [
        [1.00, 0.52, 0.14],
        [0.18, 0.72, 1.00],
        [1.00, 0.86, 0.50],
        [0.85, 0.30, 0.75],
    ],
    [
        [1.00, 0.24, 0.48],
        [0.38, 0.40, 1.00],
        [1.00, 0.72, 0.40],
        [0.30, 1.00, 0.85],
    ],
    [
        [0.40, 1.00, 0.55],
        [0.15, 0.55, 1.00],
        [0.95, 1.00, 0.60],
        [1.00, 0.45, 0.25],
    ],
    [
        [0.70, 0.45, 1.00],
        [1.00, 0.40, 0.30],
        [0.60, 0.95, 1.00],
        [1.00, 0.85, 0.35],
    ],
    [
        [1.00, 0.80, 0.35],
        [1.00, 0.35, 0.20],
        [0.55, 0.85, 1.00],
        [0.90, 0.90, 0.95],
    ],
];

struct Source {
    module: u64,
    role: Role,
    port: u16,
    /// Row of a Step source in the lattice, while there is room.
    row: Option<usize>,
    held: u8,
    /// Bits of the last `aux` of a Step record.
    bank: Option<u32>,
    level: f32,
}

struct Row {
    heat: [f32; CELLS],
    playhead: f32,
    held: u8,
}

struct Hit {
    row: usize,
    cell: usize,
    pitch: f32,
    age: f32,
    pos: u64,
    /// Row and cell of a hit in another row at the same time.
    mate: Option<(usize, usize)>,
}

struct Ring {
    /// Negative until the ring starts.
    age: f32,
    life: f32,
    /// Final radius in picture heights.
    reach: f32,
    alpha: f32,
    color: [f32; 3],
    /// Sent by a gate of the music, not by the clock or a bank change.
    gate: bool,
}

pub struct Scene {
    /// Number of slots in the current table; `None` before the first one.
    slots: Option<u16>,
    /// Only the slots in use: a table that claims 65535 of them costs nothing by itself.
    sources: BTreeMap<u16, Source>,
    /// Modules with more than one gate: drum grids, whose gates have no pitch.
    grids: BTreeSet<u64>,
    pub lines: Lines,
    rows: Vec<Row>,
    hits: VecDeque<Hit>,
    rings: VecDeque<Ring>,
    palette: usize,
    colors: [[f32; 3]; 4],
    punch: f32,
    flash: f32,
    spin: f32,
    /// Smoothed number of held notes.
    hold: f32,
    time: f32,
    /// Last frame in units of 1/60 s: the feedback constants are per frame at 60 Hz.
    step: f32,
    frame: u32,
    clock: Option<Record>,
    /// Times (CLOCK_MONOTONIC, ns) of the events that no finished frame shows yet.
    pub undrawn: Vec<f64>,
    pub events: u64,
    /// As the engine reports them.
    pub drops: u64,
    pub unknown: u64,
}

/// Values reach a feedback image, where one NaN would stay for ever.
fn bounded(x: f32, lo: f32, hi: f32) -> f32 {
    if x.is_finite() {
        x.clamp(lo, hi)
    } else {
        0.0
    }
}

impl Scene {
    pub fn new() -> Self {
        Scene {
            slots: None,
            sources: BTreeMap::new(),
            grids: BTreeSet::new(),
            lines: Lines::new(),
            rows: Vec::new(),
            hits: VecDeque::new(),
            rings: VecDeque::new(),
            palette: 0,
            colors: PALETTES[0],
            punch: 0.0,
            flash: 0.0,
            spin: 0.0,
            hold: 0.0,
            time: 0.0,
            step: 0.0,
            frame: 0,
            clock: None,
            undrawn: Vec::new(),
            events: 0,
            drops: 0,
            unknown: 0,
        }
    }

    pub fn apply(&mut self, bytes: &Bytes) {
        let Some(rec) = Record::from_bytes(bytes) else {
            self.unknown += 1;
            return;
        };
        let line = self.lines.read(&rec);
        match rec.kind {
            Kind::Table => {
                self.slots = Some(rec.index);
                self.sources.clear();
                self.grids.clear();
                self.lines.table();
                self.rows.clear();
                self.hits.clear();
            }
            Kind::Source => self.add_source(&rec),
            Kind::Clock => {
                if rec.value >= 1.0 {
                    self.clock = Some(rec);
                }
            }
            Kind::Drops => self.drops = rec.data,
            Kind::Scalar => {
                if let Some(s) = self.sources.get_mut(&rec.source) {
                    // The maximum keeps an attack that is shorter than the scalar interval.
                    let level = if s.role == Role::Env {
                        rec.aux
                    } else {
                        rec.value
                    };
                    s.level = bounded(level, -1.0, 1.0);
                }
            }
            Kind::GateOn | Kind::GateOff | Kind::Step => self.event(&rec),
            Kind::Line => {
                let source = self.sources.get(&rec.source);
                let shape = source.filter(|s| s.role == Role::Line);
                if let (Some(line), Some(shape)) = (line, shape) {
                    let clock = self.clock.filter(|c| c.pos <= line.pos);
                    let made = clock.map(|c| c.data as f64);
                    self.lines.show(shape.module, line, made);
                }
            }
        }
    }

    fn add_source(&mut self, rec: &Record) {
        if self.slots.is_none_or(|slots| rec.source >= slots) {
            return;
        }
        let Entry::Vacant(slot) = self.sources.entry(rec.source) else {
            return;
        };
        if rec.role == Role::Step && rec.index > 0 {
            self.grids.insert(rec.data);
        }
        let row = (rec.role == Role::Step && self.rows.len() < ROWS).then_some(self.rows.len());
        slot.insert(Source {
            module: rec.data,
            role: rec.role,
            port: rec.index,
            row,
            held: 0,
            bank: None,
            level: 0.0,
        });
        if row.is_some() {
            self.rows.push(Row {
                heat: [0.0; CELLS],
                playhead: -1.0,
                held: 0,
            });
        }
    }

    fn event(&mut self, rec: &Record) {
        let Some(source) = self.sources.get_mut(&rec.source) else {
            return;
        };
        self.events += 1;
        // Events come after the Clock of their block, so an earlier one means an engine reset.
        if self.clock.is_some_and(|c| rec.pos < c.pos) {
            self.clock = None;
        }
        let rate = self.clock.map_or(48000.0, |c| c.value as f64);
        if let Some(c) = self.clock {
            let since = (rec.pos - c.pos) as f64 / rate;
            self.undrawn.push(c.data as f64 + since * 1e9);
        }

        let cell = rec.index as usize % CELLS;
        if rec.kind == Kind::Step {
            if let Some(row) = source.row {
                self.rows[row].playhead = cell as f32;
            }
            let bank = rec.aux.to_bits();
            // All sources change bank on the same step; the fresh flash marks the change as done.
            if source.bank.is_some_and(|b| b != bank) && self.flash < 0.8 {
                self.palette = (self.palette + 1) % PALETTES.len();
                self.flash = 1.0;
                for k in 0..3 {
                    self.rings.push_back(Ring {
                        age: -0.09 * k as f32,
                        life: 1.8,
                        reach: 1.1,
                        alpha: 1.4,
                        color: [1.0, 0.95, 0.85],
                        gate: false,
                    });
                }
            }
            source.bank = Some(bank);
            return;
        }

        source.held = rec.held;
        if let Some(row) = source.row {
            self.rows[row].held = rec.held;
        }
        if rec.kind == Kind::GateOff {
            return;
        }
        let pitch = bounded(rec.aux, -60.0, 60.0);
        let grid = self.grids.contains(&source.module);
        if matches!(source.role, Role::Key | Role::Step) && !grid {
            let feeder = (source.module, source.port);
            self.lines.note(feeder, rec.voice, pitch);
        }
        if source.role == Role::Clock {
            self.punch = 1.0;
            self.rings.push_back(Ring {
                age: 0.0,
                life: 0.7,
                reach: 0.55,
                alpha: 0.22,
                color: self.colors[2],
                gate: false,
            });
        } else {
            let color = match source.row {
                Some(row) => self.colors[row % 4],
                None => self.colors[(source.port as usize + 3) % 4],
            };
            self.rings.push_back(Ring {
                age: 0.0,
                life: 1.2,
                reach: 0.45 + 0.01 * pitch.max(-24.0),
                alpha: 0.7,
                color,
                gate: true,
            });
        }
        if let Some(row) = source.row {
            self.rows[row].heat[cell] = 1.0;
            let mate = self
                .hits
                .back()
                .filter(|h| h.row != row && h.pos.abs_diff(rec.pos) as f64 <= TOGETHER * rate)
                .map(|h| (h.row, h.cell));
            self.hits.push_back(Hit {
                row,
                cell,
                pitch,
                age: 0.0,
                pos: rec.pos,
                mate,
            });
        }
        while self.hits.len() > HITS {
            self.hits.pop_front();
        }
        while self.rings.len() > RINGS {
            self.rings.pop_front();
        }
    }

    pub fn advance(&mut self, dt: f32) {
        self.time += dt;
        self.step = dt * 60.0;
        self.frame = self.frame.wrapping_add(1);
        for row in &mut self.rows {
            for heat in &mut row.heat {
                *heat *= (-dt / 4.0).exp();
            }
        }
        self.punch *= (-9.0 * dt).exp();
        self.flash *= (-2.5 * dt).exp();
        for hit in &mut self.hits {
            hit.age += dt;
        }
        self.hits.retain(|h| h.age < 1.0);
        for ring in &mut self.rings {
            ring.age += dt;
        }
        self.rings.retain(|r| r.age < r.life);

        let blend = 1.0 - (-1.5 * dt).exp();
        for (color, target) in self.colors.iter_mut().zip(PALETTES[self.palette]) {
            for (c, t) in color.iter_mut().zip(target) {
                *c += (t - *c) * blend;
            }
        }
        let notes: u32 = self
            .sources
            .values()
            .filter(|s| s.role == Role::Key)
            .map(|s| s.held as u32)
            .sum();
        self.hold += (notes as f32 - self.hold) * (1.0 - (-8.0 * dt).exp());
        self.spin += dt * (0.12 + 0.5 * self.macro_level(1) + 0.4 * self.lfo());
        // Without new scalars the picture calms down.
        for s in self.sources.values_mut() {
            if matches!(s.role, Role::Env | Role::Lfo) {
                s.level *= (-dt).exp();
            }
        }
    }

    /// The lines, except for a piece that has no Shape.
    pub fn look(&self) -> Look {
        let complete = self.slots.is_some_and(|n| n as usize == self.sources.len());
        if complete && self.sources.values().all(|s| s.role != Role::Line) {
            Look::Lattice
        } else {
            Look::Lines
        }
    }

    fn levels(&self, role: Role) -> impl Iterator<Item = f32> + '_ {
        let sources = self.sources.values();
        sources.filter(move |s| s.role == role).map(|s| s.level)
    }

    /// The first four macros are energy, motion, space and glow, as in the proof.
    fn macro_level(&self, n: usize) -> f32 {
        self.levels(Role::Macro).nth(n).map_or(0.5, |v| v.max(0.0))
    }

    fn lfo(&self) -> f32 {
        self.levels(Role::Lfo).next().unwrap_or(0.0)
    }

    /// The uniform block for a picture of `size` pixels: `struct Scene` in `gpu.rs`.
    pub fn input(&self, size: (u32, u32)) -> Vec<u8> {
        let [energy, motion, space, glow] = [0, 1, 2, 3].map(|n| self.macro_level(n));
        let (lfo, step) = (self.lfo(), self.step);
        let envs = self.levels(Role::Env).count().max(1) as f32;
        let env = self.levels(Role::Env).map(|v| v.max(0.0)).sum::<f32>() / envs;

        let zoom: f32 = 1.0035 + 0.006 * energy + 0.012 * self.punch;
        let turn = 0.0015 + 0.004 * lfo * motion;
        let twist = 0.010 * (motion - 0.3) + 0.004 * (self.time * 0.21).sin();
        let decay: f32 = 0.88 + 0.085 * space;
        let hue = 0.004 + 0.01 * motion;

        let mut v = vec![
            size.0 as f32,
            size.1 as f32,
            (self.frame % 65536) as f32,
            self.rows.len() as f32,
            zoom.powf(step),
            turn * step,
            twist * step,
            decay.powf(step),
            hue * step,
            step,
            self.punch,
            self.flash,
            self.spin,
            self.hold,
            env,
            glow,
        ];
        let mut array = |len: usize, items: &mut dyn Iterator<Item = [f32; 4]>| {
            let end = v.len() + len * 4;
            v.extend(items.flatten());
            v.resize(end, 0.0);
        };
        array(4, &mut self.colors.iter().map(|c| [c[0], c[1], c[2], 0.0]));
        array(
            ROWS,
            &mut self
                .rows
                .iter()
                .map(|r| [r.playhead, r.held as f32, 0.0, 0.0]),
        );
        array(
            ROWS * CELLS / 4,
            &mut self.rows.iter().flat_map(|r| {
                let (quads, _) = r.heat.as_chunks::<4>();
                quads.iter().copied()
            }),
        );
        array(
            HITS * 2,
            &mut self.hits.iter().flat_map(|h| {
                let (row, cell) = h.mate.unwrap_or_default();
                let mated = h.mate.is_some() as u8 as f32;
                [
                    [h.row as f32, h.cell as f32, h.age, h.pitch],
                    // `alive` tells a hit from the empty rest of the array.
                    [row as f32, cell as f32, mated, 1.0],
                ]
            }),
        );
        array(
            RINGS * 2,
            &mut self.rings.iter().flat_map(|r| {
                let [red, green, blue] = r.color;
                [
                    [r.age, r.life, r.reach, r.alpha],
                    [red, green, blue, r.gate as u8 as f32],
                ]
            }),
        );
        v.into_iter().flat_map(f32::to_le_bytes).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kabl_telemetry::{Line, LINE_POINTS};

    fn rec(kind: Kind, source: u16, index: u16, pos: u64) -> Record {
        Record {
            pos,
            data: 0,
            value: 1.0,
            aux: 0.0,
            source,
            index,
            kind,
            role: Role::Step,
            voice: 0,
            held: 1,
        }
    }

    fn send(scene: &mut Scene, records: &[Record]) {
        for r in records {
            scene.apply(&r.to_bytes());
        }
    }

    fn clock(pos: u64, ns: u64) -> Record {
        Record {
            data: ns,
            value: 1000.0,
            role: Role::None,
            ..rec(Kind::Clock, 0, 0, pos)
        }
    }

    #[test]
    fn scene_follows_records() {
        let mut s = Scene::new();
        // Nothing is known yet: ignored, not counted.
        send(&mut s, &[rec(Kind::GateOn, 0, 0, 0)]);
        assert_eq!(s.events, 0);

        let table = |n| rec(Kind::Table, 0, n, 0);
        let key = Record {
            role: Role::Key,
            ..rec(Kind::Source, 2, 0, 0)
        };
        send(
            &mut s,
            &[
                table(3),
                rec(Kind::Source, 0, 0, 0),
                rec(Kind::Source, 1, 1, 0),
                key,
            ],
        );
        assert_eq!(s.rows.len(), 2);

        // Before the first Clock an event draws but has no time.
        send(&mut s, &[rec(Kind::GateOn, 0, 18, 0)]);
        assert_eq!(s.rows[0].heat[2], 1.0);
        assert!(s.undrawn.is_empty());
        s.advance(4.0);
        assert!((s.rows[0].heat[2] - (-1.0f32).exp()).abs() < 1e-6);

        // Event time counts from the latest Clock, at 1000 samples a second.
        send(
            &mut s,
            &[
                clock(100, 5_000_000_000),
                rec(Kind::GateOn, 0, 3, 150),
                rec(Kind::GateOn, 1, 3, 155),
                rec(Kind::GateOn, 0, 4, 300),
            ],
        );
        assert_eq!(s.undrawn, [5.05e9, 5.055e9, 5.2e9]);
        let mates: Vec<_> = s.hits.iter().map(|h| h.mate).collect();
        assert_eq!(mates, [None, Some((0, 3)), None]);

        // `held` is the engine's count, not a tally of the gates seen here.
        let off = Record {
            held: 2,
            ..rec(Kind::GateOff, 0, 0, 310)
        };
        send(&mut s, &[off]);
        assert_eq!(s.rows[0].held, 2);
        let chord = Record {
            held: 4,
            ..rec(Kind::GateOn, 2, 0, 320)
        };
        send(&mut s, &[chord]);
        s.advance(1.0);
        assert!((s.hold - 4.0).abs() < 0.01);

        // Two sources change bank on one step: one palette move, three shockwaves.
        let bank = |source, index, aux| Record {
            aux,
            ..rec(Kind::Step, source, index, 400)
        };
        send(&mut s, &[bank(0, 6, 0.0), bank(1, 6, 0.0)]);
        assert_eq!((s.rows[0].playhead, s.palette), (6.0, 0));
        let before = s.rings.len();
        send(&mut s, &[bank(0, 7, 1.0), bank(1, 7, 1.0)]);
        assert_eq!((s.rows[1].playhead, s.palette), (7.0, 1));
        assert_eq!(s.rings.len(), before + 3);
        s.advance(1.0);
        send(&mut s, &[bank(0, 8, 2.0)]);
        assert_eq!(s.palette, 2);

        // The engine starts again at 0: no latency sample until the next Clock.
        s.undrawn.clear();
        send(&mut s, &[rec(Kind::GateOn, 0, 0, 20)]);
        assert_eq!(s.rows[0].heat[0], 1.0);
        assert!(s.undrawn.is_empty());
        send(&mut s, &[clock(0, 7), rec(Kind::GateOn, 0, 0, 20)]);
        assert_eq!(s.undrawn, [2e7 + 7.0]);

        // Lines show their voice, but are no events.
        let line = Line {
            pos: 0,
            source: 2,
            voice: 0,
            held: true,
            resting: false,
            points: [0.5; LINE_POINTS],
        };
        let shape = Record {
            role: Role::Line,
            ..rec(Kind::Source, 2, 0, 0)
        };
        let events = s.events;
        send(&mut s, &[shape]);
        send(&mut s, &line.records().collect::<Vec<_>>());
        assert_eq!((s.unknown, s.events), (0, events));
        assert_eq!(s.lines.take_undrawn().count(), 0, "slot 2 is a Key source");

        // Unknown kinds are counted; NaN and infinity do not reach the shaders.
        let mut bad = rec(Kind::GateOn, 0, 0, 0).to_bytes();
        bad[28] = 99;
        s.apply(&bad);
        assert_eq!(s.unknown, 1);
        let env = Record {
            role: Role::Env,
            ..rec(Kind::Source, 0, 0, 0)
        };
        let nan = Record {
            aux: f32::NAN,
            ..rec(Kind::Scalar, 0, 0, 0)
        };
        let drops = Record {
            data: 9,
            ..rec(Kind::Drops, 0, 0, 0)
        };
        send(&mut s, &[table(1), env, nan, drops]);
        assert_eq!(s.drops, 9);
        assert!(s.levels(Role::Env).eq([0.0]));

        // The new table replaced everything: slot 0 is no Step source and slot 1 is gone.
        assert!(s.rows.is_empty() && s.hits.is_empty());
        let events = s.events;
        send(&mut s, &[rec(Kind::GateOn, 1, 0, 30)]);
        assert_eq!(s.events, events);
    }
}
