//! The telemetry feed (cargo feature `av`): gates, sequencer steps, control levels and the line
//! of every Shape voice of the playing graph, as `kabl_telemetry::Record`s in a bounded ring for
//! a visual process.
//!
//! Each graph carries a `Feed`: one tap per instance and an event buffer, both allocated when it
//! is compiled. An instance's outputs are read right after its step, before a later step can
//! reuse the buffers. At block end the graph that is fading in, else the active one, drains into
//! the ring (`Link`). Nothing here allocates, waits or reads a clock.

use std::ops::Range;

use kabl_core::ModuleId;
use kabl_modules::builtins::{DrumGrid, Seq, GRID_ROWS, MACROS};
use kabl_modules::{Module, ModuleView, VIEW_CYCLE};
use kabl_telemetry::{Kind, Line, Record, Role, LINE_PIECES};
use rtrb::Producer;

use crate::graph::BLOCK;

/// The tapped outputs: module kind, output ports, role.
const TAPPED: [(&str, Range<usize>, Role); 8] = [
    ("clock", 0..1, Role::Clock),
    ("seq", 0..1, Role::Step),
    ("drum.grid", 0..GRID_ROWS, Role::Step),
    ("midi.in", 0..1, Role::Key),
    ("env.adsr", 0..1, Role::Env),
    ("lfo", 0..1, Role::Lfo),
    ("macro", 0..MACROS, Role::Macro),
    ("shape", 0..1, Role::Line),
];
/// The pitch output of the kinds that have one.
const PITCH: [(&str, usize); 2] = [("seq", 1), ("midi.in", 1)];

/// A gate is high above this.
const THRESHOLD: f32 = 0.5;
/// The gate input of the kinds that send lines.
const LINE_GATE: usize = 1;
/// Blocks between scalars.
const SCALAR_BLOCKS: u64 = 4;
/// Blocks between two lines of a voice.
const LINE_BLOCKS: usize = 4;
/// The way the fastest point of a line goes in a second. A Shape never stops: at rest it drifts,
/// by less than 0.43 (the turns of its rest line). At or under this a line stands still.
const STILL: f32 = 0.55;
/// A line that stands still moves again when a point jumps this far between two looks: a hand is
/// on it.
const JUMP: f32 = 0.01;
/// A voice is silent with its envelopes at or under this.
const SILENT: f32 = 1e-4;

const EMPTY: Record = Record {
    pos: 0,
    data: 0,
    value: 0.0,
    aux: 0.0,
    source: 0,
    index: 0,
    kind: Kind::Table,
    role: Role::None,
    voice: 0,
    held: 0,
};

/// One output of one module, over all its voices.
struct Source {
    module: ModuleId,
    port: usize,
    role: Role,
    voices: usize,
    /// Where its voices start in `Feed::high`.
    gates: usize,
    held: u8,
    /// Maximum over voices of this block's last sample, and of every sample since the last
    /// scalar. NaN until fed (`f32::max` drops it).
    last: f32,
    max: f32,
}

/// What one instance feeds: `ports` sources from `first` on.
#[derive(Clone, Copy)]
struct Tap {
    first: usize,
    ports: usize,
    voice: usize,
    pitch: Option<usize>,
    /// Its place in `Feed::lines`.
    line: Option<usize>,
}

/// The line of one voice of one module.
struct LineTap {
    slot: u16,
    /// `None`: one instance for all voices.
    voice: Option<usize>,
    held: bool,
    /// The line at the last look; `seen` once there was one since the start.
    points: [f32; VIEW_CYCLE],
    seen: bool,
    /// Looked at in this block.
    due: bool,
    /// How far the fastest point went since the look before.
    step: f32,
    /// Looks in the current second, and the sum of their steps.
    looks: u32,
    way: f32,
    still: bool,
    /// The line it came to rest with is out.
    told: bool,
}

impl LineTap {
    /// Takes the voice's line at the end of this block.
    fn look(&mut self, module: &dyn Module, gate: &[f32; BLOCK]) {
        let mut view = ModuleView::default();
        module.view(&mut view);
        if !view.valid {
            return;
        }
        let moved = self.points.iter().zip(&view.cycle);
        self.step = moved.fold(0.0, |m, (a, b)| m.max((a - b).abs()));
        self.points = view.cycle;
        self.held = gate[BLOCK - 1] > THRESHOLD;
        self.due = true;
    }

    /// After a look: whether the line stands still. `sounds`: the voice is not silent. `second`:
    /// looks in a second.
    fn settle(&mut self, sounds: bool, second: u32) {
        let seen = std::mem::replace(&mut self.seen, true);
        let moves = sounds || !seen || self.step > JUMP;
        self.still &= !moves;
        self.looks += 1;
        self.way += self.step;
        if self.looks >= second {
            self.still = !moves && self.way <= STILL;
            (self.looks, self.way) = (0, 0.0);
        }
        self.told &= self.still;
    }
}

/// The taps inside one graph and the events of the block being rendered.
pub(crate) struct Feed {
    /// A ring is attached and this graph reports to it.
    pub on: bool,
    /// Parallel to the graph's instances.
    taps: Box<[Option<Tap>]>,
    sources: Box<[Source]>,
    /// Per gate source and voice: the last sample was high. `None` before the first sample.
    high: Box<[Option<bool>]>,
    /// Per source: the step and bank last seen (sequencers only).
    steps: Box<[Option<(usize, usize)>]>,
    /// Holds a gate edge on every sample of every voice, so a push never allocates.
    events: Vec<Record>,
    lines: Box<[LineTap]>,
    /// Per voice: the highest envelope at the end of this block. Empty in a graph without
    /// envelopes, whose voices never fall silent.
    envelopes: Box<[f32]>,
    /// Looks at a line in a second.
    second: u32,
    /// Blocks reported, for the turns of the lines.
    block: usize,
    announced: bool,
}

impl Feed {
    /// Allocates for the graph's `instances`: (module id, voice), channel, kind.
    pub fn new<'a>(
        instances: impl Iterator<Item = ((ModuleId, Option<usize>), u8, &'a str)>,
        voice_count: usize,
        sample_rate: f32,
    ) -> Self {
        let mut sources: Vec<Source> = Vec::new();
        let mut gates = 0;
        let mut taps = Vec::new();
        let mut lines = Vec::new();
        for ((module, voice), channel, kind) in instances {
            let tapped = TAPPED.iter().find(|t| t.0 == kind && channel == 0);
            taps.push(tapped.map(|(_, ports, role)| {
                let first = sources.iter().position(|s| s.module == module);
                let first = first.unwrap_or_else(|| {
                    let first = sources.len();
                    let voices = voice.map_or(1, |_| voice_count);
                    for port in ports.clone() {
                        sources.push(Source {
                            module,
                            port,
                            role: *role,
                            voices,
                            gates,
                            held: 0,
                            last: f32::NAN,
                            max: f32::NAN,
                        });
                        if is_gate(*role) {
                            gates += voices;
                        }
                    }
                    first
                });
                let line = (*role == Role::Line).then_some(lines.len());
                if line.is_some() {
                    lines.push(LineTap {
                        slot: first as u16,
                        voice,
                        held: false,
                        points: [0.0; VIEW_CYCLE],
                        seen: false,
                        due: false,
                        looks: 0,
                        way: 0.0,
                        step: 0.0,
                        still: false,
                        told: false,
                    });
                }
                Tap {
                    first,
                    ports: ports.len(),
                    voice: voice.unwrap_or(0),
                    pitch: PITCH.iter().find(|p| p.0 == kind).map(|p| p.1),
                    line,
                }
            }));
        }
        let enveloped = sources.iter().any(|s| s.role == Role::Env);
        Feed {
            on: false,
            envelopes: vec![0.0; if enveloped { voice_count } else { 0 }].into(),
            taps: taps.into(),
            high: vec![Some(false); gates].into(),
            steps: vec![None; sources.len()].into(),
            events: Vec::with_capacity(gates * BLOCK + sources.len()),
            sources: sources.into(),
            lines: lines.into(),
            second: (sample_rate / (LINE_BLOCKS * BLOCK) as f32).ceil() as u32,
            block: 0,
            announced: false,
        }
    }

    /// Reports from the next block on, with a new table. `silent`: the graph starts from rest,
    /// so a gate high on its first sample rises there; otherwise that gate was already high.
    pub fn start(&mut self, silent: bool) {
        self.on = true;
        self.announced = false;
        self.high.fill(silent.then_some(false));
        self.steps.fill(None);
        for s in &mut self.sources {
            (s.held, s.last, s.max) = (0, f32::NAN, f32::NAN);
        }
        for l in &mut self.lines {
            (l.seen, l.due, l.still, l.told) = (false, false, false, false);
            (l.looks, l.way) = (0, 0.0);
        }
    }

    /// Reads one block of `instance`'s outputs, or its line where it has one. Event positions
    /// are offsets until `block_end`.
    pub fn feed(
        &mut self,
        instance: usize,
        module: &dyn Module,
        inputs: &[[f32; BLOCK]],
        outputs: &[usize],
        buffers: &[[f32; BLOCK]],
    ) {
        let Some(tap) = self.taps[instance] else {
            return;
        };
        if let Some(line) = tap.line {
            if (self.block + line).is_multiple_of(LINE_BLOCKS) {
                self.lines[line].look(module, &inputs[LINE_GATE]);
            }
            return;
        }
        let any = module.as_any();
        let playing = if let Some(s) = any.downcast_ref::<Seq>() {
            Some((s.step(), s.bank()))
        } else {
            any.downcast_ref::<DrumGrid>()
                .map(|g| (g.step(), g.pattern()))
        };
        if let Some((step, bank)) = playing {
            let seen = self.steps[tap.first].replace((step, bank));
            // Until the table is out a move only updates `steps`: they follow the table.
            if self.announced && seen != Some((step, bank)) {
                self.events.push(step_record(tap.first, (step, bank)));
            }
        }
        for slot in tap.first..tap.first + tap.ports {
            let source = &mut self.sources[slot];
            let buf = &buffers[outputs[source.port]];
            if !is_gate(source.role) {
                source.last = source.last.max(buf[BLOCK - 1]);
                source.max = buf.iter().fold(source.max, |m, &x| m.max(x));
                if source.role == Role::Env {
                    // One envelope for all voices counts for each.
                    let own = if source.voices == 1 {
                        &mut self.envelopes[..]
                    } else {
                        &mut self.envelopes[tap.voice..=tap.voice]
                    };
                    own.iter_mut().for_each(|e| *e = e.max(buf[BLOCK - 1]));
                }
                continue;
            }
            let state = &mut self.high[source.gates + tap.voice];
            let mut high = state.unwrap_or_else(|| {
                let already = buf[0] > THRESHOLD;
                source.held += already as u8;
                already
            });
            for (i, &x) in buf.iter().enumerate() {
                if (x > THRESHOLD) == high {
                    continue;
                }
                high = !high;
                let edge = Record {
                    pos: i as u64,
                    kind: Kind::GateOff,
                    role: source.role,
                    source: slot as u16,
                    voice: tap.voice as u8,
                    ..EMPTY
                };
                self.events.push(if high {
                    Record {
                        kind: Kind::GateOn,
                        index: playing.map_or(0, |p| p.0 as u16),
                        value: x,
                        aux: tap.pitch.map_or(0.0, |p| buffers[outputs[p]][i]),
                        ..edge
                    }
                } else {
                    edge
                });
            }
            *state = Some(high);
        }
    }

    /// Sends the block that started at `pos`.
    pub fn block_end(&mut self, link: &mut Link, generation: u64, pos: u64) {
        let Some(tx) = &mut link.tx else { return };
        let sequencers = self.steps.iter().flatten().count();
        if !self.announced && tx.slots() > self.sources.len() + sequencers {
            self.announced = true;
            link.send(Record {
                pos,
                data: generation,
                index: self.sources.len() as u16,
                ..EMPTY
            });
            for (slot, s) in self.sources.iter().enumerate() {
                link.send(Record {
                    pos,
                    data: s.module,
                    value: s.voices as f32,
                    source: slot as u16,
                    index: s.port as u16,
                    kind: Kind::Source,
                    role: s.role,
                    ..EMPTY
                });
            }
            for (slot, step) in self.steps.iter().enumerate() {
                if let Some(playing) = *step {
                    link.send(Record {
                        pos,
                        ..step_record(slot, playing)
                    });
                }
            }
        }
        link.report_drops(pos);
        // Instances run voice by voice; the ring gets time order. On one sample, rises come
        // before falls: a note that takes over from another never drops `held` to 0.
        self.events
            .sort_unstable_by_key(|r| (r.pos, r.source, r.kind as u8, r.voice));
        for mut event in self.events.drain(..) {
            let held = &mut self.sources[event.source as usize].held;
            match event.kind {
                Kind::GateOn => *held += 1,
                Kind::GateOff => *held -= 1,
                _ => {}
            }
            if event.kind != Kind::Step {
                event.held = *held;
            }
            event.pos += pos;
            if self.announced {
                link.send(event);
            } else {
                link.dropped += 1;
            }
        }
        let due = self.announced && (pos / BLOCK as u64).is_multiple_of(SCALAR_BLOCKS);
        for (slot, s) in self.sources.iter_mut().enumerate() {
            if is_gate(s.role) || s.role == Role::Line {
                continue;
            }
            if due && link.has_room(1) {
                link.send(Record {
                    pos: pos + BLOCK as u64 - 1,
                    value: s.last,
                    aux: s.max,
                    source: slot as u16,
                    kind: Kind::Scalar,
                    role: s.role,
                    ..EMPTY
                });
                s.max = f32::NAN;
            }
            s.last = f32::NAN;
        }
        self.send_lines(link, pos + BLOCK as u64 - 1);
        self.block = self.block.wrapping_add(1);
    }

    /// Sends the lines this block looked at, as they were at `pos`.
    fn send_lines(&mut self, link: &mut Link, pos: u64) {
        let loud = |envelopes: &[f32]| envelopes.iter().any(|&e| e > SILENT);
        for l in self.lines.iter_mut().filter(|l| l.due) {
            l.due = false;
            let fades = !self.envelopes.is_empty();
            let own = l.voice.map_or(0..self.envelopes.len(), |v| v..v + 1);
            let sounds = l.held || !fades || loud(&self.envelopes[own]);
            l.settle(sounds, self.second);
            if l.told || !self.announced {
                continue;
            }
            let sent = link.send_line(&Line {
                pos,
                source: l.slot,
                voice: l.voice.unwrap_or(0) as u8,
                held: l.held,
                points: l.points,
            });
            l.told = sent && l.still;
        }
        self.envelopes.fill(0.0);
    }
}

fn step_record(slot: usize, (step, bank): (usize, usize)) -> Record {
    Record {
        kind: Kind::Step,
        role: Role::Step,
        source: slot as u16,
        index: step as u16,
        aux: bank as f32,
        ..EMPTY
    }
}

fn is_gate(role: Role) -> bool {
    matches!(role, Role::Clock | Role::Step | Role::Key)
}

/// The engine's end of the ring.
#[derive(Default)]
pub(crate) struct Link {
    pub tx: Option<Producer<Record>>,
    /// Events dropped since the engine started, and the count last sent.
    pub dropped: u64,
    reported: u64,
}

impl Link {
    pub fn send(&mut self, r: Record) {
        if let Some(tx) = &mut self.tx {
            self.dropped += tx.push(r).is_err() as u64;
        }
    }

    /// Sends a line where all of it goes in under half; whether it did. One left out is no drop.
    fn send_line(&mut self, line: &Line) -> bool {
        if !self.has_room(LINE_PIECES) {
            return false;
        }
        let Some(tx) = &mut self.tx else { return false };
        let Ok(chunk) = tx.write_chunk_uninit(LINE_PIECES) else {
            return false;
        };
        chunk.fill_from_iter(line.records()) == LINE_PIECES
    }

    /// Sample `pos` belongs to `mono_ns`.
    pub fn clock(&mut self, pos: u64, mono_ns: u64, sample_rate: f32) {
        self.send(Record {
            pos,
            data: mono_ns,
            value: sample_rate,
            kind: Kind::Clock,
            ..EMPTY
        });
    }

    fn report_drops(&mut self, pos: u64) {
        let Some(tx) = &mut self.tx else { return };
        let count = Record {
            pos,
            data: self.dropped,
            kind: Kind::Drops,
            ..EMPTY
        };
        if self.dropped != self.reported && tx.push(count).is_ok() {
            self.reported = self.dropped;
        }
    }

    /// `n` more records can go in, each while the ring is under half full.
    fn has_room(&self, n: usize) -> bool {
        self.tx.as_ref().is_some_and(|tx| {
            let size = tx.buffer().capacity();
            2 * (size - tx.slots() + n - 1) < size
        })
    }
}
