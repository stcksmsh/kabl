//! The telemetry feed (cargo feature `av`): gates, sequencer steps and control levels of the
//! playing graph, as `kabl_telemetry::Record`s in a bounded ring for a visual process.
//!
//! Each graph carries a `Feed`: one tap per instance and an event buffer, both allocated when it
//! is compiled. An instance's outputs are read right after its step, before a later step can
//! reuse the buffers. At block end the graph that is fading in, else the active one, drains into
//! the ring (`Link`). Nothing here allocates, waits or reads a clock.

use std::ops::Range;

use kabl_core::ModuleId;
use kabl_modules::builtins::{DrumGrid, Seq, GRID_ROWS, MACROS};
use kabl_modules::Module;
use kabl_telemetry::{Kind, Record, Role};
use rtrb::Producer;

use crate::graph::BLOCK;

/// The tapped outputs: module kind, output ports, role.
const TAPPED: [(&str, Range<usize>, Role); 7] = [
    ("clock", 0..1, Role::Clock),
    ("seq", 0..1, Role::Step),
    ("drum.grid", 0..GRID_ROWS, Role::Step),
    ("midi.in", 0..1, Role::Key),
    ("env.adsr", 0..1, Role::Env),
    ("lfo", 0..1, Role::Lfo),
    ("macro", 0..MACROS, Role::Macro),
];
/// The pitch output of the kinds that have one.
const PITCH: [(&str, usize); 2] = [("seq", 1), ("midi.in", 1)];

/// A gate is high above this.
const THRESHOLD: f32 = 0.5;
/// Blocks between scalars.
const SCALAR_BLOCKS: u64 = 4;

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
    announced: bool,
}

impl Feed {
    /// Allocates for the graph's `instances`: (module id, voice), channel, kind.
    pub fn new<'a>(
        instances: impl Iterator<Item = ((ModuleId, Option<usize>), u8, &'a str)>,
        voice_count: usize,
    ) -> Self {
        let mut sources: Vec<Source> = Vec::new();
        let mut gates = 0;
        let mut taps = Vec::new();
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
                Tap {
                    first,
                    ports: ports.len(),
                    voice: voice.unwrap_or(0),
                    pitch: PITCH.iter().find(|p| p.0 == kind).map(|p| p.1),
                }
            }));
        }
        Feed {
            on: false,
            taps: taps.into(),
            high: vec![Some(false); gates].into(),
            steps: vec![None; sources.len()].into(),
            events: Vec::with_capacity(gates * BLOCK + sources.len()),
            sources: sources.into(),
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
    }

    /// Reads one block of `instance`'s outputs. Event positions are offsets until `block_end`.
    pub fn feed(
        &mut self,
        instance: usize,
        module: &dyn Module,
        outputs: &[usize],
        buffers: &[[f32; BLOCK]],
    ) {
        let Some(tap) = self.taps[instance] else {
            return;
        };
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
            if is_gate(s.role) {
                continue;
            }
            if due && link.under_half() {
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

    fn under_half(&self) -> bool {
        self.tx.as_ref().is_some_and(|tx| {
            let size = tx.buffer().capacity();
            2 * (size - tx.slots()) < size
        })
    }
}
