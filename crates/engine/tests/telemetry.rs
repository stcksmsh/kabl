//! The telemetry feed (`telemetry.rs`): events on the exact sample, a table that fits the patch,
//! honest drop counts, the line of every Shape voice, no effect on the sound and
//! no allocation.

use std::collections::BTreeMap;

use assert_no_alloc::{assert_no_alloc, AllocDisabler};
use basedrop::Collector;
use kabl_core::{CableState, Composite, Definition, ModuleState, PatchState, PortRef, Vec2};
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::{KeyEvent, MidiEvent, Source};
use kabl_engine::patch_engine::{Command, PatchEngine};
use kabl_engine::runtime::RuntimeTarget;
use kabl_modules::builtins::seq::param_index;
use kabl_modules::builtins::{cell_index, make_code, with_code, Shape, DRUM_GRID_INFO, SEQ_INFO};
use kabl_modules::module::Push;
use kabl_telemetry::{Kind, Line, LineReader, Record, Role, LINE_PIECES, LOUDEST};
use rtrb::{Consumer, RingBuffer};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

const SR: f32 = 48000.0;

fn module(kind: &str, params: &[(&str, f32)]) -> ModuleState {
    ModuleState {
        kind: kind.to_string(),
        pos: Vec2 { x: 0.0, y: 0.0 },
        params: params.iter().map(|&(k, v)| (k.to_string(), v)).collect(),
    }
}

fn patch(modules: &[(u64, ModuleState)], cables: &[(u64, &str, u64, &str)]) -> PatchState {
    let mut p = PatchState::new();
    p.modules.extend(modules.iter().cloned());
    let port = |id, port: &str| PortRef::Module {
        id,
        port: port.into(),
    };
    for (i, &(from, fp, to, tp)) in cables.iter().enumerate() {
        p.cables.insert(
            i as u64 + 1,
            CableState {
                from: port(from, fp),
                to: port(to, tp),
                params: BTreeMap::new(),
                steps: Vec::new(),
            },
        );
    }
    p
}

const CLOCK: u64 = 11;
const SEQ: u64 = 12;
const GRID: u64 = 13;

/// A clock that ticks off the block grid, a sequencer (step k plays pitch k + 3, steps 2 and 5
/// rest) and a drum grid. Left out = sequencer gate, right = the grid's second row.
fn beat() -> PatchState {
    let mut seq = module("seq", &[("g3", 0.0), ("g6", 0.0)]);
    for k in 0..8 {
        let name = SEQ_INFO.params[param_index(0, k)].name;
        seq.params.insert(name.into(), k as f32 + 3.0);
    }
    patch(
        &[
            (CLOCK, module("clock", &[("bpm", 293.0)])),
            (SEQ, seq),
            (GRID, module("drum.grid", &[])),
            (14, module("join", &[])),
            (15, module("out", &[])),
        ],
        &[
            (CLOCK, "gate", SEQ, "clock"),
            (CLOCK, "gate", GRID, "clock"),
            (SEQ, "gate", 14, "left"),
            (GRID, DRUM_GRID_INFO.ports[4].name, 14, "right"),
            (14, "out", 15, "in"),
        ],
    )
}

const MIDI: u64 = 1;
const ENV: u64 = 3;

/// A keyboard voice, MIDI In → Osc → VCA ← ADSR, to Output.
fn keys() -> PatchState {
    let env = [("attack_ms", 10.0), ("decay_ms", 2.0), ("sustain", 0.5)];
    patch(
        &[
            (MIDI, module("midi.in", &[])),
            (2, module("osc.wt", &[])),
            (ENV, module("env.adsr", &env)),
            (4, module("vca", &[("gain", 0.0)])),
            (5, module("out", &[])),
        ],
        &[
            (MIDI, "pitch", 2, "pitch"),
            (MIDI, "gate", ENV, "gate"),
            (2, "out", 4, "in"),
            (ENV, "out", 4, "cv"),
            (4, "out", 5, "in"),
        ],
    )
}

struct Rig {
    e: PatchEngine,
    rx: Consumer<Record>,
    c: Collector,
    /// Output so far.
    out: Vec<(f32, f32)>,
    /// (slot, module) of the Shapes in the last table, by module.
    shape_slots: Vec<(u16, u64)>,
    /// Per voice: blocks since the last line of each Shape, kept by `check_lines`.
    ages: Vec<[usize; 2]>,
}

impl Rig {
    fn new(p: &PatchState, voices: usize, ring: usize) -> Rig {
        let c = Collector::new();
        let mut e = PatchEngine::new(&c.handle(), p, SR, voices).unwrap();
        let (tx, rx) = RingBuffer::new(ring);
        e.telemetry(Some(tx));
        Rig {
            e,
            rx,
            c,
            out: Vec::new(),
            shape_slots: Vec::new(),
            ages: Vec::new(),
        }
    }

    fn run(&mut self, blocks: usize) {
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        for _ in 0..blocks {
            assert_no_alloc(|| self.e.process_block(&mut l, &mut r));
            self.out.extend(l.into_iter().zip(r));
        }
    }

    fn on(&mut self, note: u8, offset: usize) {
        let e = KeyEvent::On {
            note,
            velocity: 100,
        };
        self.key(e, offset);
    }

    fn off(&mut self, note: u8, offset: usize) {
        self.key(KeyEvent::Off { note }, offset);
    }

    fn key(&mut self, e: KeyEvent, offset: usize) {
        assert_no_alloc(|| {
            self.e
                .key_at(MidiEvent::new(Source::Controller, 0, e), offset)
        });
    }

    fn swap(&mut self, p: &PatchState, generation: u64) {
        let mut g = self.e.build_swap(&self.c.handle(), p).unwrap();
        g.generation = generation;
        assert_no_alloc(|| self.e.receive_swap(g));
    }

    /// A swap whose document replaces the one playing.
    fn load(&mut self, p: &PatchState, generation: u64) {
        let mut g = self.e.build_swap(&self.c.handle(), p).unwrap();
        (g.generation, g.fresh) = (generation, true);
        assert_no_alloc(|| self.e.receive_swap(g));
    }

    fn drain(&mut self) -> Vec<Record> {
        std::iter::from_fn(|| self.rx.pop().ok()).collect()
    }
}

fn of(records: &[Record], kind: Kind) -> Vec<Record> {
    records.iter().copied().filter(|r| r.kind == kind).collect()
}

/// The slot of output `port` of `module` in the last table.
fn slot(records: &[Record], module: u64, port: u16) -> u16 {
    let s = records
        .iter()
        .rfind(|r| r.kind == Kind::Source && (r.data, r.index) == (module, port));
    s.expect("a source").source
}

fn is_gate(r: &Record) -> bool {
    matches!(r.kind, Kind::GateOn | Kind::GateOff)
}

fn is_event(r: &Record) -> bool {
    is_gate(r) || matches!(r.kind, Kind::Step | Kind::Clock)
}

/// (position, rose, voice, held) of every gate edge of `source`.
fn edges(records: &[Record], source: u16) -> Vec<(u64, bool, u8, u8)> {
    records
        .iter()
        .filter(|r| is_gate(r) && r.source == source)
        .map(|r| (r.pos, r.kind == Kind::GateOn, r.voice, r.held))
        .collect()
}

#[test]
fn edges_are_sample_accurate() {
    let mut rig = Rig::new(&beat(), 4, 1 << 16);
    rig.run(1500);
    let got = rig.drain();
    let heard = |side: fn(&(f32, f32)) -> f32| {
        let mut high = false;
        let mut edges = Vec::new();
        for (i, x) in rig.out.iter().map(side).enumerate() {
            if (x > 0.5) != high {
                high = !high;
                edges.push((i as u64, high, 0, high as u8));
            }
        }
        edges
    };
    let seq = slot(&got, SEQ, 0);
    let row = slot(&got, GRID, 1);
    let (left, right) = (heard(|x| x.0), heard(|x| x.1));
    assert!(left.len() > 40 && right.len() > 8);
    assert!(left.iter().any(|e| e.0 % BLOCK as u64 != 0));
    assert_eq!(edges(&got, seq), left);
    assert_eq!(edges(&got, row), right);
    // Steps 2 and 5 rest; the pitch and the level are those of the step on that sample.
    let played: Vec<_> = of(&got, Kind::GateOn)
        .into_iter()
        .filter(|r| r.source == seq)
        .map(|r| (r.index, r.aux, r.value))
        .collect();
    for (r, step) in played.iter().zip([0u16, 1, 3, 4, 6, 7].iter().cycle()) {
        assert_eq!(*r, (*step, *step as f32 + 3.0, 1.0));
    }
    let hits = of(&got, Kind::GateOn).into_iter();
    for r in hits.filter(|r| r.source == row) {
        assert_eq!(r.value, rig.out[r.pos as usize].1);
        assert_eq!((r.role, r.index % 4), (Role::Step, 0));
    }
    // One step record per move, for the sequencer and for the grid's first row only.
    let grid = slot(&got, GRID, 0);
    for source in [seq, grid] {
        let steps: Vec<u16> = of(&got, Kind::Step)
            .iter()
            .filter(|r| r.source == source)
            .map(|r| r.index)
            .collect();
        assert!(steps.len() > 25);
        assert!(steps
            .windows(2)
            .all(|w| w[1] == w[0] + 1 || (w[1] == 0 && w[0] % 8 == 7)));
    }
    assert!(of(&got, Kind::Step)
        .iter()
        .all(|r| r.source == seq || r.source == grid));

    // A played chord, on and off inside blocks, one key both in the same block.
    let mut rig = Rig::new(&keys(), 4, 1 << 12);
    rig.on(60, 0);
    rig.on(64, 5);
    rig.on(67, 63);
    rig.run(1);
    rig.on(72, 10);
    rig.off(72, 40);
    rig.run(1);
    rig.off(64, 17);
    rig.run(1);
    let got = rig.drain();
    let want = [
        (0, true, 0, 1),
        (5, true, 1, 2),
        (63, true, 2, 3),
        (74, true, 3, 4),
        (104, false, 3, 3),
        (145, false, 1, 2),
    ];
    assert_eq!(edges(&got, slot(&got, MIDI, 0)), want);
}

#[test]
fn chords_keep_their_voices() {
    let mut rig = Rig::new(&keys(), 4, 1 << 14);
    rig.on(60, 7);
    rig.run(100);
    let one = rig.drain();
    let env = slot(&one, ENV, 0);
    let held = *of(&one, Kind::Scalar).last().unwrap();
    assert_eq!((held.source, held.role), (env, Role::Env));
    assert_eq!((held.value, held.aux), (0.5, 0.5));
    // A second voice rises through the level the first one holds: the maximum follows
    // whichever is higher.
    rig.on(67, 9);
    rig.run(100);
    let two = rig.drain();
    let levels: Vec<_> = of(&two, Kind::Scalar)
        .iter()
        .map(|r| (r.value, r.aux))
        .collect();
    assert!(levels.iter().all(|&(v, max)| v >= 0.5 && max >= v));
    assert_eq!(levels[0], (0.5, 0.5), "the new voice is still below");
    assert!(levels.iter().any(|l| l.0 > 0.9), "{levels:?}");
    assert!(levels.iter().any(|l| l.1 > 0.99), "{levels:?}");
    assert_eq!(*levels.last().unwrap(), (0.5, 0.5));
    // One key replaces another on one sample: the chord never reads as released.
    rig.off(60, 30);
    rig.on(62, 30);
    rig.run(1);
    rig.off(67, 1);
    rig.off(62, 2);
    rig.run(1);
    let three = rig.drain();
    let all: Vec<Record> = [one, two, three].concat();
    let notes: Vec<_> = all
        .iter()
        .filter(|r| is_gate(r))
        .map(|r| (r.role, r.kind, r.voice, r.held, r.aux))
        .collect();
    let on = |voice, held, pitch| (Role::Key, Kind::GateOn, voice, held, pitch);
    let off = |voice, held| (Role::Key, Kind::GateOff, voice, held, 0.0);
    assert_eq!(
        notes,
        [
            on(0, 1, 0.0),
            on(1, 2, 7.0),
            on(2, 3, 2.0),
            off(0, 2),
            off(1, 1),
            off(2, 0)
        ]
    );
}

#[test]
fn the_table_fits_the_patch() {
    let mut full = module("drum.grid", &[]);
    for row in 0..8 {
        for chunk in 0..4 {
            let hits = (0..4).fold(0.0, |c, step| with_code(c, step, make_code(3, 0)));
            let name = DRUM_GRID_INFO.params[cell_index(0, row, chunk)].name;
            full.params.insert(name.into(), hits);
        }
    }
    let mut p = keys();
    let knobs: Vec<(String, f32)> = (0..8)
        .map(|k| (format!("m{}", k + 1), k as f32 / 10.0))
        .collect();
    let knobs: Vec<_> = knobs.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    p.modules.extend([
        (CLOCK, module("clock", &[("bpm", 293.0)])),
        (SEQ, module("seq", &[])),
        (20, full.clone()),
        (21, full),
        (22, module("macro", &knobs)),
        (23, module("lfo", &[("rate_hz", 5.0)])),
    ]);
    let clocked = patch(
        &[],
        &[
            (CLOCK, "gate", SEQ, "clock"),
            (CLOCK, "gate", 20, "clock"),
            (CLOCK, "gate", 21, "clock"),
        ],
    );
    let cables = clocked.cables.into_iter().map(|(id, c)| (id + 100, c));
    p.cables.extend(cables);

    let mut rig = Rig::new(&p, 8, 1 << 14);
    for note in 60..68 {
        rig.on(note, 3);
    }
    rig.run(200);
    let got = rig.drain();
    assert_eq!(rig.e.telemetry_dropped(), 0);
    assert_eq!((got[0].kind, got[0].index), (Kind::Table, 29));
    let sources = &got[1..30];
    assert!(sources.iter().all(|r| r.kind == Kind::Source));
    let mut announced: Vec<_> = sources.iter().map(|r| (r.data, r.index, r.role)).collect();
    announced.sort_by_key(|a| (a.0, a.1));
    let mut want = vec![
        (MIDI, 0, Role::Key),
        (ENV, 0, Role::Env),
        (CLOCK, 0, Role::Clock),
        (SEQ, 0, Role::Step),
    ];
    for grid in [20, 21] {
        want.extend((0..8).map(|row| (grid, row, Role::Step)));
    }
    want.extend((0..8).map(|k| (22, k, Role::Macro)));
    want.push((23, 0, Role::Lfo));
    assert_eq!(announced, want);
    for (i, s) in sources.iter().enumerate() {
        assert_eq!(s.source as usize, i);
        let voices = if matches!(s.role, Role::Key | Role::Env) {
            8.0
        } else {
            1.0
        };
        assert_eq!(s.value, voices, "{s:?}");
        let mine = |r: &&Record| r.source == s.source && r.role == s.role;
        let reports = |kind| of(&got, kind).iter().filter(mine).copied().next_back();
        match s.role {
            Role::Env | Role::Lfo => assert!(reports(Kind::Scalar).is_some(), "{s:?}"),
            Role::Macro => {
                let level = reports(Kind::Scalar).expect("a level").value;
                assert!((level - s.index as f32 / 10.0).abs() < 1e-3, "{s:?}");
            }
            _ => assert!(reports(Kind::GateOn).is_some(), "{s:?}"),
        }
    }
    let chord = edges(&got, slot(&got, MIDI, 0));
    let want: Vec<_> = (0..8).map(|v| (3, true, v, v + 1)).collect();
    assert_eq!(chord, want);

    let mut rig = Rig::new(&PatchState::new(), 4, 16);
    rig.run(10);
    let got = rig.drain();
    assert_eq!((got.len(), got[0].kind, got[0].index), (1, Kind::Table, 0));
}

#[test]
fn overflow_is_counted() {
    let mut big = Rig::new(&keys(), 4, 1 << 14);
    let mut small = Rig::new(&keys(), 4, 8);
    let step = |rig: &mut Rig, i: usize| {
        if i.is_multiple_of(4) {
            rig.e.telemetry_clock(i as u64);
        }
        rig.on(60, 3);
        rig.on(64, 3);
        rig.off(60, 20);
        rig.off(64, 21);
        rig.run(1);
    };
    for i in 0..40 {
        step(&mut big, i);
        step(&mut small, i);
    }
    let first = small.drain();
    assert_eq!(first.len(), 8);
    let last_scalar = first.iter().rposition(|r| r.kind == Kind::Scalar);
    assert!(last_scalar.is_none_or(|i| i < 4), "scalars leave room");
    let lost = small.e.telemetry_dropped();
    assert!(lost > 100);

    let mut later = Vec::new();
    for i in 40..60 {
        step(&mut big, i);
        step(&mut small, i);
        later.extend(small.drain());
    }
    assert_eq!(small.e.telemetry_dropped(), lost, "a drained ring recovers");
    let engine = later.iter().find(|r| r.kind != Kind::Clock).unwrap();
    assert_eq!(engine.kind, Kind::Drops, "told before the next events");
    let told: Vec<u64> = of(&later, Kind::Drops).iter().map(|r| r.data).collect();
    assert_eq!(told, [lost], "told once per change");
    let sent = big.drain();
    let count = |records: &[Record]| records.iter().filter(|r| is_event(r)).count();
    assert_eq!(big.e.telemetry_dropped(), 0);
    assert!(of(&sent, Kind::Drops).is_empty());
    assert_eq!(count(&sent), 60 * 4 + 15);
    assert_eq!(count(&first) + count(&later) + lost as usize, count(&sent));

    // The table waits for room for all of it; until then a block's events are lost.
    let mut rig = Rig::new(&keys(), 4, 4);
    rig.e.telemetry_clock(0);
    rig.e.telemetry_clock(1);
    rig.on(60, 0);
    rig.run(1);
    assert_eq!(rig.drain().len(), 2);
    assert_eq!(rig.e.telemetry_dropped(), 1);
    rig.on(64, 0);
    rig.run(1);
    let kinds: Vec<Kind> = rig.drain().iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [Kind::Table, Kind::Source, Kind::Source, Kind::Drops]
    );
    assert_eq!(rig.e.telemetry_dropped(), 2);
    rig.off(60, 0);
    rig.run(1);
    let held: Vec<u8> = rig
        .drain()
        .iter()
        .filter(|r| is_gate(r))
        .map(|r| r.held)
        .collect();
    assert_eq!(held, [1], "lost events still count in `held`");
}

#[test]
fn a_new_graph_and_a_reset_start_over() {
    let mut rig = Rig::new(&keys(), 4, 1 << 12);
    rig.on(60, 5);
    rig.run(20);
    rig.drain();
    rig.swap(&keys(), 7);
    rig.run(1);
    rig.on(64, 9);
    rig.run(100);
    rig.off(60, 11);
    rig.run(1);
    let got = rig.drain();
    let tables: Vec<_> = of(&got, Kind::Table)
        .iter()
        .map(|r| (r.data, r.pos))
        .collect();
    assert_eq!(tables, [(7, 20 * BLOCK as u64)]);
    let at = |block: u64, offset: u64| block * BLOCK as u64 + offset;
    // The held note is no new note, and nothing is reported twice while both graphs run.
    assert_eq!(
        edges(&got, slot(&got, MIDI, 0)),
        [(at(21, 9), true, 1, 2), (at(121, 11), false, 0, 1)]
    );

    // A reset releases everything and starts at sample 0.
    rig.e.reset();
    rig.on(72, 0);
    rig.run(1);
    let got = rig.drain();
    assert_eq!((got[0].kind, got[0].pos), (Kind::Table, 0));
    assert_eq!(edges(&got, slot(&got, MIDI, 0)), [(0, true, 0, 1)]);

    // A ring attached while a note sounds counts it, but it does not start there.
    let (tx, rx) = RingBuffer::new(1 << 12);
    rig.e.telemetry(Some(tx));
    rig.rx = rx;
    rig.run(1);
    rig.off(72, 2);
    rig.run(1);
    let got = rig.drain();
    assert_eq!(edges(&got, slot(&got, MIDI, 0)), [(130, false, 0, 0)]);
}

/// The clock and the sequencer of `beat()` rose on the first sample after the last table.
fn starts_on_the_beat(got: &[Record], generation: u64) {
    let table = *of(got, Kind::Table).last().unwrap();
    assert_eq!(table.data, generation);
    for (module, pitch) in [(CLOCK, 0.0), (SEQ, 3.0)] {
        let source = slot(got, module, 0);
        let first = got
            .iter()
            .find(|r| r.pos >= table.pos && r.source == source && is_gate(r));
        let r = first.expect("an edge");
        assert_eq!((r.kind, r.pos, r.held), (Kind::GateOn, table.pos, 1));
        assert_eq!((r.index, r.aux), (0, pitch));
    }
}

#[test]
fn a_load_reports_its_first_beat() {
    let mut rig = Rig::new(&beat(), 4, 1 << 12);
    rig.run(20);
    rig.drain();
    rig.load(&beat(), 1);
    rig.run(1);
    starts_on_the_beat(&rig.drain(), 1);
    // This one waits for the fade above to end.
    rig.load(&beat(), 2);
    rig.run(100);
    let got = rig.drain();
    assert!(of(&got, Kind::Table)[0].pos > 21 * BLOCK as u64);
    starts_on_the_beat(&got, 2);
    // A ring attached between the load and its first block misses nothing either.
    rig.load(&beat(), 3);
    let (tx, rx) = RingBuffer::new(1 << 12);
    rig.e.telemetry(Some(tx));
    rig.rx = rx;
    rig.run(1);
    starts_on_the_beat(&rig.drain(), 3);
}

/// Runs 100 blocks that start with a table: right after it, the sequencer and the grid each say
/// where they stand, and from then on each move is told once.
fn says_where_it_stands(rig: &mut Rig, what: &str) {
    let start = rig.e.rendered_samples();
    let mut got = Vec::new();
    let mut want = [(SEQ, Vec::new()), (GRID, Vec::new())];
    for _ in 0..100 {
        let pos = rig.e.rendered_samples();
        rig.run(1);
        got.extend(rig.drain());
        rig.e.seqs(|id, step, bank, _| {
            let (_, told) = want.iter_mut().find(|w| w.0 == id).unwrap();
            let now = (step as u16, bank as f32);
            if told.last().is_none_or(|&(_, last)| last != now) {
                told.push((pos, now));
            }
        });
    }
    let tables: Vec<u64> = of(&got, Kind::Table).iter().map(|r| r.pos).collect();
    assert_eq!(tables, [start], "{what}");
    let after = got.iter().rposition(|r| r.kind == Kind::Source).unwrap() + 1;
    for r in &got[after..after + 2] {
        assert_eq!((r.kind, r.pos), (Kind::Step, start), "{what}");
    }
    for (module, want) in want {
        assert!(want.len() > 2, "{what}: it moves");
        let source = slot(&got, module, 0);
        let told: Vec<_> = of(&got, Kind::Step)
            .iter()
            .filter(|r| r.source == source)
            .map(|r| (r.pos, (r.index, r.aux)))
            .collect();
        assert_eq!(told, want, "{what}: {module}");
    }
}

#[test]
fn sequencers_say_where_they_stand() {
    let mut p = beat();
    for (id, param, bank) in [(SEQ, "bank", 1.0), (GRID, "pattern", 2.0)] {
        let m = p.modules.get_mut(&id).unwrap();
        m.params.insert(param.into(), bank);
    }
    let mut rig = Rig::new(&p, 4, 1 << 12);
    says_where_it_stands(&mut rig, "from the start");
    rig.swap(&p, 1);
    says_where_it_stands(&mut rig, "an edit");
    let (tx, rx) = RingBuffer::new(1 << 12);
    rig.e.telemetry(Some(tx));
    rig.rx = rx;
    says_where_it_stands(&mut rig, "attached half way");
    rig.load(&p, 2);
    says_where_it_stands(&mut rig, "a load");
    rig.e.reset();
    says_where_it_stands(&mut rig, "a reset");

    // The table waits until the steps fit too, wherever in a step that happens.
    for wait in 1..60 {
        let mut rig = Rig::new(&p, 4, 40);
        (0..28).for_each(|i| rig.e.telemetry_clock(i));
        rig.run(wait);
        let got = rig.drain();
        assert!(got
            .iter()
            .all(|r| matches!(r.kind, Kind::Clock | Kind::Drops)));
        says_where_it_stands(&mut rig, &format!("after {wait} full blocks"));
    }
}

/// Keys and swaps against `rig`, its consumer gone half way if `leave`. Every audio-thread call
/// runs under `assert_no_alloc`.
fn play(rig: &mut Rig, p: &PatchState, leave: bool) {
    for i in 0..600 {
        if i % 100 == 50 {
            rig.swap(p, i as u64);
            rig.swap(p, i as u64 + 1);
        }
        match i % 40 {
            0 => (60..66).for_each(|n| rig.on(n, 11)),
            30 => (60..66).for_each(|n| rig.off(n, 50)),
            _ => {}
        }
        assert_no_alloc(|| rig.e.telemetry_clock(i as u64));
        rig.run(1);
        if leave && i == 300 {
            rig.rx = RingBuffer::new(1).1;
        }
    }
}

/// `keys()` with `beat()` beside it.
fn band() -> PatchState {
    let mut p = keys();
    let mut b = beat();
    b.modules.remove(&15);
    p.modules.extend(b.modules);
    b.cables.retain(|&id, _| id != 5);
    p.cables
        .extend(b.cables.into_iter().map(|(id, c)| (id + 100, c)));
    p
}

#[test]
fn nothing_allocates() {
    for p in [band(), shapes()] {
        for (ring, leave) in [(1 << 16, false), (40, false), (40, true), (2, false)] {
            let mut rig = Rig::new(&p, 4, ring);
            play(&mut rig, &p, leave);
            assert_eq!(rig.e.telemetry_dropped() > 0, ring < 1 << 16, "ring {ring}");
        }
    }
}

#[test]
fn the_sound_is_the_same() {
    the_sound_of_a_patch_is_the_same(&band());
    the_sound_of_a_patch_is_the_same(&shapes());
}

fn the_sound_of_a_patch_is_the_same(p: &PatchState) {
    let render = |ring: Option<usize>, detach: bool| {
        let mut rig = Rig::new(p, 4, ring.unwrap_or(1));
        if ring.is_none() {
            rig.e.telemetry(None);
        }
        play(&mut rig, p, false);
        if detach {
            rig.e.telemetry(None);
        }
        play(&mut rig, p, false);
        assert_eq!(rig.drain().is_empty(), ring.is_none());
        rig.out
            .iter()
            .map(|x| (x.0.to_bits(), x.1.to_bits()))
            .collect::<Vec<_>>()
    };
    let without = render(None, false);
    assert!(without.iter().any(|&x| x.0 != 0));
    assert!(without == render(Some(1 << 16), false), "attached");
    assert!(without == render(Some(40), false), "overflowing");
    assert!(without == render(Some(1 << 16), true), "detached half way");
}

/// FNV-1a over `records`, without the levels of the scalars: those go through the system's libm.
fn digest(records: &[Record]) -> u64 {
    let bytes = records.iter().flat_map(|&r| {
        let scalar = r.kind == Kind::Scalar;
        let (value, aux) = if scalar { (0.0, 0.0) } else { (r.value, r.aux) };
        Record { value, aux, ..r }.to_bytes()
    });
    bytes.fold(0xcbf29ce484222325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

#[test]
fn a_patch_without_shape_sends_what_it_always_sent() {
    let p = band();
    let mut rig = Rig::new(&p, 4, 1 << 16);
    play(&mut rig, &p, false);
    let got = rig.drain();
    assert_eq!((got.len(), digest(&got)), (1170, 8262433215473869694));
}

const SHAPES: [u64; 2] = [30, 31];

/// Two Shapes on the keyboard, each through a VCA; the second is inside a composite.
fn shapes() -> PatchState {
    let env = [("attack_ms", 10.0), ("sustain", 1.0), ("release_ms", 300.0)];
    let [a, b] = SHAPES;
    let mut p = patch(
        &[
            (MIDI, module("midi.in", &[])),
            (ENV, module("env.adsr", &env)),
            (a, module("shape", &[])),
            (b, module("shape", &[("base_hz", 392.0)])),
            (40, module("vca", &[("gain", 0.0)])),
            (41, module("vca", &[("gain", 0.0)])),
            (14, module("join", &[])),
            (15, module("out", &[])),
        ],
        &[
            (MIDI, "gate", ENV, "gate"),
            (MIDI, "pitch", a, "pitch"),
            (MIDI, "gate", a, "gate"),
            (MIDI, "pitch", b, "pitch"),
            (MIDI, "gate", b, "gate"),
            (a, "out", 40, "in"),
            (b, "out", 41, "in"),
            (ENV, "out", 40, "cv"),
            (ENV, "out", 41, "cv"),
            (40, "out", 14, "left"),
            (41, "out", 14, "right"),
            (14, "out", 15, "in"),
        ],
    );
    let composite = Composite {
        name: "Voice".into(),
        help: String::new(),
        definition: Definition {
            id: "test.voice".into(),
            version: 1,
        },
        parent: None,
        members: [b, 41].into(),
        pos: Vec2 { x: 0.0, y: 0.0 },
        ports: BTreeMap::new(),
        controls: BTreeMap::new(),
        next_interface: 1,
        panel: None,
        snapshots: Vec::new(),
    };
    p.composites.insert(1, composite);
    p
}

/// The whole lines in `records`, once they have been bytes.
fn lines(records: &[Record]) -> Vec<Line> {
    let mut reader = LineReader::new();
    let wire = records.iter().map(Record::to_bytes);
    wire.filter_map(|b| {
        let r = Record::from_bytes(&b).expect("a known kind");
        reader.read(&r).copied()
    })
    .collect()
}

impl Rig {
    /// A hand on the line of both Shapes, or let go.
    fn push(&mut self, at: Option<Push>) {
        for module in SHAPES {
            assert_no_alloc(|| self.e.command(&Command::Push { module, at }));
        }
    }

    fn ring(&mut self, shape: usize, voice: usize) -> [f32; 128] {
        let m = self.e.active_mut().module_mut(SHAPES[shape], Some(voice));
        *m.unwrap().as_any().downcast_ref::<Shape>().unwrap().ring()
    }

    /// Runs `blocks` blocks with the ring read after each. Every line is its voice's ring on that
    /// sample, and each of the first `sounding` voices of both Shapes, and no other, sends one at
    /// least every 4 blocks, also from one call to the next. Returns the number of lines.
    fn check_lines(&mut self, blocks: usize, sounding: usize, held: bool) -> usize {
        self.ages.resize(sounding, [0; 2]);
        let mut count = 0;
        for block in 0..blocks {
            self.run(1);
            let got = self.drain();
            if let Some(table) = of(&got, Kind::Table).first() {
                assert_eq!(table.pos, self.e.rendered_samples() - BLOCK as u64);
                let sources = got.iter().filter(|r| r.kind == Kind::Source);
                let sources = sources.filter(|r| r.role == Role::Line);
                self.shape_slots = sources.map(|r| (r.source, r.data)).collect();
                self.shape_slots.sort_by_key(|s| s.1);
            }
            self.ages.iter_mut().flatten().for_each(|age| *age += 1);
            let lines = lines(&got);
            assert_eq!(of(&got, Kind::Line).len(), lines.len() * LINE_PIECES);
            count += lines.len();
            for line in lines {
                let what = format!("block {block}: {} of {}", line.voice, line.source);
                assert_eq!(line.pos, self.e.rendered_samples() - 1, "{what}");
                let mut slots = self.shape_slots.iter();
                let shape = slots
                    .position(|s| s.0 == line.source)
                    .expect("in the table");
                let voice = line.voice as usize;
                assert!(voice < sounding, "{what} never played");
                let ring = self.ring(shape, voice);
                for (a, b) in line.points.iter().zip(ring) {
                    assert!((a - b).abs() <= 1e-4, "{what}: {a}, not {b}");
                }
                assert_eq!((line.held, line.resting), (held, false), "{what}");
                self.ages[voice][shape] = 0;
            }
            for (voice, age) in self.ages.iter().enumerate() {
                assert!(
                    age.iter().all(|&a| a < 4),
                    "block {block}: voice {voice} is late"
                );
            }
        }
        count
    }
}

const HAND: Option<Push> = Some(Push {
    place: 0.3,
    height: 1.0,
});

#[test]
fn lines_are_the_rings_of_every_voice() {
    let p = shapes();
    let mut rig = Rig::new(&p, 8, 1 << 13);
    // Nothing before the first note.
    assert_eq!(rig.check_lines(100, 0, false), 0);
    assert_eq!(
        rig.shape_slots.iter().map(|s| s.1).collect::<Vec<_>>(),
        SHAPES
    );
    for note in [45, 52, 57] {
        rig.on(note, 0);
    }
    assert_eq!(rig.check_lines(400, 3, true), 400 * 2 * 3 / 4);
    rig.push(HAND);
    rig.check_lines(400, 3, true);
    rig.push(None);
    // The graph that fades in reports, from a table of its own, and an edit at any block keeps
    // the pace.
    let mut turns = Vec::new();
    for k in 0..4 {
        rig.check_lines(40 + k, 3, true);
        assert!(!rig.e.is_swapping());
        turns.push(rig.e.rendered_samples() / BLOCK as u64 % 4);
        rig.swap(&p, 7);
        assert!(rig.e.is_swapping());
    }
    turns.sort();
    assert_eq!(turns, [0, 1, 2, 3]);
    rig.check_lines(100, 3, true);
    // All eight voices, and a ninth note that takes one over.
    for note in 60..66 {
        rig.on(note, 0);
    }
    assert_eq!(rig.check_lines(750, 8, true), 750 * 2 * 8 / 4);
    for note in (45..70).filter(|n| [45, 52, 57, 60, 61, 62, 63, 64, 65].contains(n)) {
        rig.off(note, 0);
    }
    rig.check_lines(400, 8, false);
    // A reset is silent and starts at 0 again.
    rig.e.reset();
    assert_eq!(rig.check_lines(20, 0, false), 0);
    rig.on(45, 0);
    rig.check_lines(40, 1, true);
}

#[test]
fn a_line_goes_out_whole_or_not_at_all() {
    // Read now and then, rings of every size around a line's.
    for size in 8..140 {
        let mut rig = Rig::new(&shapes(), 4, size);
        let mut got = Vec::new();
        for i in 0..60 {
            if i == 2 {
                (60..64).for_each(|n| rig.on(n, 0));
            }
            rig.run(1);
            if i % 7 < 4 {
                got.extend(rig.drain());
            }
        }
        got.extend(rig.drain());
        let pieces = of(&got, Kind::Line).len();
        assert_eq!(pieces, lines(&got).len() * LINE_PIECES, "ring {size}");
        assert_eq!(pieces > 0, size >= 61, "ring {size}: {pieces}");
        assert_eq!(rig.e.telemetry_dropped(), 0, "ring {size}");
    }

    // Nobody reads: lines leave the second quarter of the ring to the levels, and both leave half
    // of it to the events.
    let mut rig = Rig::new(&shapes(), 4, 128);
    (60..64).for_each(|n| rig.on(n, 0));
    rig.run(400);
    assert_eq!(rig.e.telemetry_dropped(), 0, "a line left out is no drop");
    for _ in 0..8 {
        (60..64).for_each(|n| rig.off(n, 3));
        (60..64).for_each(|n| rig.on(n, 9));
        rig.run(1);
    }
    assert_eq!(
        rig.e.telemetry_dropped(),
        0,
        "a line in the place of an event"
    );
    let got = rig.drain();
    assert!(!lines(&got).is_empty());
    let last = got.iter().rposition(|r| r.kind == Kind::Line).unwrap();
    assert!(last < 128 / 4, "{last}");
    assert!(of(&got[last..], Kind::Scalar).len() >= 128 / 4);
    assert_eq!(of(&got, Kind::GateOn).len(), 4 + 8 * 4);
    assert_eq!(of(&got, Kind::GateOff).len(), 8 * 4);

    // Full: only the events count as lost, and once it is read the lines are back.
    rig.run(400);
    for _ in 0..40 {
        (60..64).for_each(|n| rig.off(n, 3));
        (60..64).for_each(|n| rig.on(n, 9));
        rig.run(4);
    }
    let lost = rig.e.telemetry_dropped();
    let got = rig.drain();
    let events = got.iter().filter(|r| is_gate(r)).count();
    assert_eq!(events + lost as usize, 40 * 8);
    assert_eq!(of(&got, Kind::Line).len(), lines(&got).len() * LINE_PIECES);
    rig.run(4);
    assert!(!lines(&rig.drain()).is_empty());
}

/// The lines of the next `secs` seconds.
fn played(rig: &mut Rig, secs: f32) -> Vec<Line> {
    let mut got = Vec::new();
    for _ in 0..(secs * SR) as usize / BLOCK {
        rig.run(1);
        got.extend(rig.drain());
    }
    lines(&got)
}

/// The resting lines of 10 s: 9 to 12 a second from each of `voices` of both Shapes, no others.
fn check_rest(rig: &mut Rig, voices: &[u8]) {
    let got = played(rig, 10.0);
    assert!(got.iter().all(|l| l.resting && !l.held));
    let mut counts = BTreeMap::new();
    for l in &got {
        *counts.entry((l.voice, l.source)).or_insert(0) += 1;
    }
    assert_eq!(counts.len(), voices.len() * 2);
    assert!(counts.keys().all(|(voice, _)| voices.contains(voice)));
    assert!(
        counts.values().all(|n| (90..=120).contains(n)),
        "{counts:?}"
    );
}

#[test]
fn a_resting_line_is_sent_slowly() {
    let mut rig = Rig::new(&shapes(), 4, 1 << 13);
    (0..3).for_each(|k| rig.on(45 + 7 * k, 0));
    // Held lines never rest, however long.
    let held = played(&mut rig, 60.0);
    assert!(held.len() >= 60 * 750 * 2 * 3 / 4, "{}", held.len());
    assert!(held.iter().all(|l| l.held && !l.resting));
    (0..3).for_each(|k| rig.off(45 + 7 * k, 0));
    let off = rig.e.rendered_samples();
    let rest = played(&mut rig, 30.0);
    let first = rest.iter().find(|l| l.resting).expect("a resting line");
    let swung = (first.pos - off) as f32 / SR;
    println!("lines rest {swung} s after the release");
    assert!(swung > 1.3, "the voice sounded less than a second ago");
    check_rest(&mut rig, &[0, 1, 2]);

    // A hand wakes them, on the voices that have played, and so does a note. The hand has to move
    // the line first.
    let awake = |rig: &mut Rig, blocks: usize| {
        rig.run(blocks);
        let got = lines(&rig.drain());
        let mut v: Vec<u8> = got.iter().filter(|l| !l.resting).map(|l| l.voice).collect();
        v.sort();
        v
    };
    rig.push(HAND);
    rig.run(4);
    rig.drain();
    assert_eq!(awake(&mut rig, 4), [0, 0, 1, 1, 2, 2]);
    rig.push(None);
    played(&mut rig, 30.0);
    check_rest(&mut rig, &[0, 1, 2]);
    rig.on(60, 0);
    assert_eq!(awake(&mut rig, 4), [3, 3]);
    rig.off(60, 0);
    played(&mut rig, 30.0);
    check_rest(&mut rig, &[0, 1, 2, 3]);
    // The voices rest in the graph after an edit too.
    rig.swap(&shapes(), 1);
    played(&mut rig, 5.0);
    check_rest(&mut rig, &[0, 1, 2, 3]);
}

#[test]
fn only_a_wired_envelope_keeps_a_voice_awake() {
    let mut wired = shapes();
    let env = wired.modules.get_mut(&ENV).unwrap();
    env.params.insert("release_ms".into(), 10_000.0);
    let mut unwired = wired.clone();
    unwired
        .cables
        .retain(|_, c| c.from.module_id() != Some(ENV));
    let mut without = unwired.clone();
    without.modules.remove(&ENV);
    without.cables.retain(|_, c| c.to.module_id() != Some(ENV));
    for (p, rests) in [(wired, false), (unwired, true), (without, true)] {
        let mut rig = Rig::new(&p, 4, 1 << 13);
        rig.on(45, 0);
        played(&mut rig, 1.0);
        rig.off(45, 0);
        played(&mut rig, 6.0);
        if rests {
            check_rest(&mut rig, &[0]);
        } else {
            let got = played(&mut rig, 1.0);
            assert_eq!(got.len() / 2, 750 / 4);
            assert!(got.iter().all(|l| !l.resting));
        }
    }
}

/// Every line of the next `secs` seconds says the pitch that `plays` gives for its Shape, voice
/// and time in samples.
fn check_pitch(rig: &mut Rig, what: &str, secs: f32, plays: impl Fn(u64, u8, u64) -> f32) {
    let mut got = Vec::new();
    for _ in 0..(secs * SR) as usize / BLOCK {
        rig.run(1);
        got.extend(rig.drain());
    }
    for r in got.iter().filter(|r| r.role == Role::Line) {
        if r.kind == Kind::Source && !rig.shape_slots.contains(&(r.source, r.data)) {
            rig.shape_slots.push((r.source, r.data));
        }
    }
    let lines = lines(&got);
    assert!(lines.len() > 50, "{what}: {} lines", lines.len());
    for l in lines {
        let shape = rig.shape_slots.iter().find(|s| s.0 == l.source).unwrap().1;
        let want = plays(shape, l.voice, l.pos);
        let who = format!("{what}: voice {} of {shape} at {}", l.voice, l.pos);
        assert!(
            (l.pitch - want).abs() <= 1.0 / 16.0,
            "{who}: {}, not {want}",
            l.pitch
        );
    }
}

#[test]
fn a_line_says_what_its_voice_plays() {
    let semitones = |hz: f32| 12.0 * (hz / 261.63).log2();
    let bases = |shape| {
        if shape == SHAPES[0] {
            0.0
        } else {
            semitones(392.0)
        }
    };
    let chord = [-15.0, -8.0, -3.0, 24.0];
    let mut rig = Rig::new(&shapes(), 4, 1 << 13);
    for (k, note) in [45, 52, 57, 84].into_iter().enumerate() {
        rig.on(note, 17 * k);
    }
    check_pitch(&mut rig, "a chord", 0.2, |shape, voice, _| {
        chord[voice as usize] + bases(shape)
    });
    for (bend, by) in [(16383, 2.0), (0, -2.0), (10240, 0.5), (8192, 0.0)] {
        rig.key(KeyEvent::Bend(bend), 0);
        check_pitch(&mut rig, "a bend", 0.2, |shape, voice, _| {
            chord[voice as usize] + by + bases(shape)
        });
    }
    // The knob, while the chord is held.
    for hz in [277.18, 65.4] {
        let target = RuntimeTarget::Param {
            id: SHAPES[0],
            kind: "shape",
            index: 0,
        };
        assert!(rig.e.active_mut().set_runtime(target, hz, true));
        rig.run(48);
        rig.drain();
        check_pitch(&mut rig, "base_hz", 0.2, |shape, voice, _| {
            let base = if shape == SHAPES[0] {
                semitones(hz)
            } else {
                bases(shape)
            };
            chord[voice as usize] + base
        });
    }

    // Nothing plugged into the pitch: every voice plays the base.
    let mut p = shapes();
    let pitch = |to: &PortRef| matches!(to, PortRef::Module { port, .. } if port == "pitch");
    p.cables.retain(|_, c| !pitch(&c.to));
    let mut rig = Rig::new(&p, 4, 1 << 13);
    rig.on(45, 0);
    rig.on(84, 0);
    check_pitch(&mut rig, "no pitch", 0.2, |shape, _, _| bases(shape));

    // A glide, a straight line over an octave in 0.1 s: the line has the end of its block.
    let mut p = shapes();
    let midi = p.modules.get_mut(&MIDI).unwrap();
    midi.params
        .extend([("glide".into(), 1.0), ("glide_ms".into(), 100.0)]);
    let mut rig = Rig::new(&p, 1, 1 << 13);
    rig.on(48, 0);
    check_pitch(&mut rig, "before the glide", 0.2, |shape, _, _| {
        -12.0 + bases(shape)
    });
    let start = rig.e.rendered_samples();
    rig.on(60, 0);
    check_pitch(&mut rig, "the glide", 0.2, |shape, _, pos| {
        let part = (pos - start) as f32 / (0.1 * SR);
        -12.0 * (1.0 - part.min(1.0)) + bases(shape)
    });
}

/// Per voice of the lines, whether they say that it sounds: all of them, or none.
fn sounding(lines: &[Line]) -> BTreeMap<u8, bool> {
    let mut voices = BTreeMap::new();
    for l in lines {
        let first = *voices.entry(l.voice).or_insert(l.sounding);
        assert_eq!(first, l.sounding, "voice {} at {}", l.voice, l.pos);
    }
    voices
}

#[test]
fn a_line_says_if_its_voice_sounds() {
    let mut rig = Rig::new(&shapes(), 4, 1 << 13);
    rig.on(45, 0);
    assert_eq!(sounding(&played(&mut rig, 1.0)), [(0, true)].into());
    rig.off(45, 0);
    let out = played(&mut rig, 30.0);
    assert!(out.iter().all(|l| l.sounding != l.resting));
    // Voice 0 has rested for long. Voice 1 rings, voice 2 is held.
    rig.on(52, 0);
    rig.on(57, 0);
    played(&mut rig, 0.5);
    rig.off(52, 0);
    played(&mut rig, 0.1);
    for generation in 1..5 {
        rig.swap(&shapes(), generation);
        let got = played(&mut rig, 0.04);
        // The new graph sends the line of a silent voice at the full rate, not resting.
        assert!(got.iter().any(|l| l.voice == 0 && !l.resting));
        let want = [(0, false), (1, true), (2, true)];
        assert_eq!(sounding(&got), want.into(), "edit {generation}");
    }
    played(&mut rig, 30.0);
    rig.swap(&shapes(), 5);
    assert_eq!(
        sounding(&played(&mut rig, 0.1)),
        [(0, false), (1, false), (2, true)].into()
    );
    // A note brings a silent voice back.
    rig.on(64, 0);
    rig.on(69, 0);
    assert_eq!(
        sounding(&played(&mut rig, 0.1)),
        [(0, true), (1, false), (2, true), (3, true)].into()
    );

    // Without an envelope only the graph before the edit knows that the voice has been played: it
    // was let go a moment ago and has not rested.
    let mut p = shapes();
    p.cables.retain(|_, c| c.from.module_id() != Some(ENV));
    let mut rig = Rig::new(&p, 4, 1 << 13);
    rig.on(45, 0);
    played(&mut rig, 0.5);
    rig.off(45, 0);
    for generation in 1..5 {
        assert_eq!(sounding(&played(&mut rig, 0.1)), [(0, true)].into());
        rig.swap(&p, generation);
    }
    // Two graphs after it has rested, no longer.
    played(&mut rig, 30.0);
    for generation in 5..7 {
        rig.swap(&p, generation);
        assert_eq!(sounding(&played(&mut rig, 0.1)), [(0, false)].into());
    }
}

/// 3 ms, at every place between two looks, with an envelope and without one: some never have
/// their gate high at a look.
#[test]
fn a_short_note_sounds() {
    let mut without = shapes();
    without
        .cables
        .retain(|_, c| c.from.module_id() != Some(ENV));
    for p in [shapes(), without] {
        let mut missed = 0;
        for start in (0..256).step_by(32) {
            for edit in [false, true] {
                let mut rig = Rig::new(&p, 1, 1 << 13);
                // The voice has rested, so its line goes out now and then.
                rig.on(45, 0);
                rig.run(8);
                rig.off(45, 0);
                let rests = |rig: &mut Rig| {
                    rig.run(200);
                    lines(&rig.drain()).last().is_some_and(|l| l.resting)
                };
                assert!((0..40).any(|_| rests(&mut rig)), "it never rests");
                rig.run(start / BLOCK);
                rig.on(60, start % BLOCK);
                let end = start % BLOCK + 144;
                rig.run(end / BLOCK);
                rig.off(60, end % BLOCK);
                rig.run(1);
                if edit {
                    rig.swap(&p, 1);
                }
                rig.run(8);
                let got = lines(&rig.drain());
                missed += got.iter().all(|l| !l.held) as usize;
                let last = &got[got.len() - 2..];
                assert!(
                    last.iter().all(|l| l.sounding && !l.resting),
                    "{start}, edit {edit}: {got:?}"
                );
            }
        }
        assert!(missed > 0, "every note was seen at a look");
    }
}

/// The strikes that the lines of voice 0 of the first Shape count, one line after the other.
fn strikes(got: &[Line], before: u8) -> usize {
    let mut last = before;
    let mut count = 0;
    for l in got
        .iter()
        .filter(|l| l.voice == 0 && l.source == got[0].source)
    {
        assert!(
            [last, (last + 1) % 4].contains(&l.strikes),
            "after {last}: {l:?}"
        );
        count += (l.strikes != last) as usize;
        last = l.strikes;
    }
    count
}

#[test]
fn a_line_counts_the_strikes_of_its_voice() {
    // Notes and gaps down to one block, from every place between two looks. No two strikes are
    // closer than a look.
    for start in (0..256).step_by(16) {
        let mut rig = Rig::new(&shapes(), 1, 1 << 13);
        rig.on(45, 0);
        let mut got = played(&mut rig, 0.1);
        rig.run(start / BLOCK);
        for (note, gap) in [(20, 20), (3, 8), (4, 1), (1, 4), (3, 3), (4, 1)] {
            rig.off(45, start % BLOCK);
            rig.run(gap);
            rig.on(45, start % BLOCK);
            rig.run(note);
        }
        // The key of a voice that is held, struck again: the gate is low for one sample.
        rig.on(45, start % BLOCK);
        got.extend(played(&mut rig, 0.1));
        let last = got.last().unwrap();
        assert!(last.held);
        // Eight strikes with the first one, none lost and none twice.
        assert_eq!(strikes(&got, 0), 8, "start {start}");
        // A held key and its release are no strikes.
        let before = last.strikes;
        rig.off(45, 0);
        assert_eq!(strikes(&played(&mut rig, 0.5), before), 0);
    }
}

/// What a line says outlasts all that can happen to the graph and the ring.
#[test]
fn strikes_and_sounding_outlast_the_graph() {
    let last = |got: &[Line]| *got.iter().rfind(|l| l.voice == 0).expect("a line");
    let mut rig = Rig::new(&shapes(), 1, 1 << 13);
    rig.on(45, 0);
    let mut before = last(&played(&mut rig, 0.1));
    assert_eq!((before.strikes, before.sounding), (1, true));

    // An edit that waits for the fade of the one before; a key is struck in the first fade, while
    // the second edit waits, or in its fade.
    for when in 0..3 {
        rig.swap(&shapes(), 1);
        rig.run(1);
        rig.swap(&shapes(), 2);
        let fade = rig.e.crossfade_samples() / BLOCK;
        rig.run([0, fade / 2, fade + 2][when]);
        rig.off(45, 0);
        rig.run(1);
        rig.on(45, 0);
        let got = played(&mut rig, 0.2);
        assert!(!rig.e.is_swapping(), "both edits are done");
        assert_eq!(strikes(&got, before.strikes), 1, "strike {when}");
        assert!(got.iter().all(|l| l.sounding), "strike {when}");
        before = last(&got);
    }

    type Event = fn(&mut Rig);
    let events: [(&str, Event); 3] = [
        ("a load that has the same modules", |rig| {
            rig.load(&shapes(), 3)
        }),
        ("a reset", |rig| rig.e.reset()),
        ("a ring that is taken away", |rig| {
            rig.e.telemetry(None);
            rig.run(400);
            let (tx, rx) = RingBuffer::new(1 << 13);
            rig.e.telemetry(Some(tx));
            rig.rx = rx;
        }),
    ];
    for (what, event) in events {
        // A voice that was let go long ago, and one that is let go before the event.
        for wait in [6.0, 0.1] {
            rig.off(45, 0);
            before = last(&played(&mut rig, wait));
            event(&mut rig);
            let got = played(&mut rig, 0.1);
            assert_eq!(strikes(&got, before.strikes), 0, "{what}");
            if wait > 1.0 {
                assert!(got.iter().all(|l| !l.sounding), "{what}");
            }
            rig.on(45, 0);
            let got = played(&mut rig, 0.1);
            assert_eq!(strikes(&got, before.strikes), 1, "{what}, after {wait} s");
            assert!(last(&got).sounding && last(&got).held, "{what}");
        }
    }
}

#[test]
fn a_line_says_how_loud_its_voice_is() {
    let mut rig = Rig::new(&shapes(), 1, 1 << 13);
    rig.on(45, 0);
    played(&mut rig, 0.1);
    assert!(played(&mut rig, 0.1).iter().all(|l| l.loudness == LOUDEST));
    rig.off(45, 0);
    let start = rig.out.len() as u64;
    let got = played(&mut rig, 5.0);
    assert!(got.windows(2).all(|w| w[0].loudness >= w[1].loudness));
    for level in 0..LOUDEST {
        // Seven equal parts of the 80 dB, 9.2 times the 300 ms of the release.
        let want = 0.3 * 10_000f32.ln() * (LOUDEST - level) as f32 / LOUDEST as f32;
        let at = got.iter().find(|l| l.loudness == level).unwrap().pos - start;
        let off = at as f32 / SR - want;
        assert!(off.abs() < 0.02, "loudness {level} is off by {off} s");
    }
    // It is silent long before it rests.
    assert!(got.iter().any(|l| l.loudness == 0 && l.sounding));

    // Without an envelope there is nothing to go by.
    let mut p = shapes();
    p.cables.retain(|_, c| c.from.module_id() != Some(ENV));
    let mut rig = Rig::new(&p, 1, 1 << 13);
    rig.on(45, 0);
    played(&mut rig, 0.1);
    rig.off(45, 0);
    let got = played(&mut rig, 7.0);
    assert!(got.iter().all(|l| l.loudness == LOUDEST * l.sounding as u8));
    assert!(got.last().unwrap().loudness == 0);
}
