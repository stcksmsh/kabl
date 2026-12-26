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
use kabl_modules::{Module, ModuleView, Signal, VIEW_CYCLE};
use kabl_telemetry::{Kind, Line, Record, Role, LINE_PIECES, LOUDEST};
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
/// The pitch and gate inputs and the base frequency of the kinds that send lines.
const LINE_PITCH: usize = 0;
const LINE_GATE: usize = 1;
const LINE_BASE_HZ: usize = 0;
/// The base frequency that plays a pitch of 0 as C4.
const C4_HZ: f32 = 261.63;
/// Blocks between scalars.
const SCALAR_BLOCKS: u64 = 4;
/// Blocks between two lines of a voice.
const LINE_BLOCKS: u64 = 4;
/// Lines a second of a resting voice, about.
const RESTING: f32 = 10.0;
/// The speed of the fastest point of a line, per second. A Shape never stops: at rest it drifts,
/// by less than 0.43 (the turns of its rest line). At or under this a line stands still.
const STILL: f32 = 0.75;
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
    /// An envelope that something listens to.
    envelope: bool,
    /// Its place in `Feed::lines`.
    line: Option<usize>,
}

/// The line of one voice of one module.
struct LineTap {
    slot: u16,
    /// `None`: one instance for all voices.
    voice: Option<usize>,
    /// Its place in `Link::voices`.
    state: usize,
    /// Spreads the voices over the blocks. The same in every graph, so an edit keeps the pace.
    turn: u64,
    held: bool,
    /// A note began since the look before, however short.
    struck: bool,
    /// The pitch input, in semitones from what `base_hz` plays.
    pitch: f32,
    base_hz: f32,
    /// The line at the last look.
    points: [f32; VIEW_CYCLE],
    /// Looked at in this block.
    due: bool,
    /// How far the fastest point went since the look before.
    step: f32,
    /// Looks in a row without a gate, an envelope or movement.
    quiet: u32,
}

impl LineTap {
    /// Takes the voice's line at the end of this block. `second`: looks in a second.
    fn look(
        &mut self,
        module: &dyn Module,
        inputs: &[[f32; BLOCK]],
        params: &[Signal],
        second: f32,
    ) {
        let mut view = ModuleView::default();
        module.view(&mut view);
        if !view.valid {
            return;
        }
        let moved = self.points.iter().zip(&view.cycle);
        self.step = moved.fold(0.0, |m, (a, b)| m.max((a - b).abs()));
        self.points = view.cycle;
        self.held = inputs[LINE_GATE][BLOCK - 1] > THRESHOLD;
        // A note began on the first sample after the look before at the earliest, one look ago.
        // One sample more and it was counted then; the rest is for the rounding.
        self.struck = view.position * second < 1.0 + 0.5 / (LINE_BLOCKS * BLOCK as u64) as f32;
        self.pitch = inputs[LINE_PITCH][BLOCK - 1];
        self.base_hz = params[LINE_BASE_HZ].at(BLOCK - 1);
        self.due = true;
    }
}

/// What a voice's next line needs to know from the ones before (`Line`).
#[derive(Clone, Copy, Default)]
struct Voice {
    sounding: bool,
    strikes: u8,
}

/// Per voice that sends lines, by module and voice.
type Voices = Box<[((ModuleId, Option<usize>), Voice)]>;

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
    /// This graph's own until its first block end, then `Link` has it.
    voices: Voices,
    /// `voices` is in `Link`.
    joined: bool,
    /// Voices may sound from before `start`.
    carried: bool,
    /// Per voice: the highest envelope at the end of this block.
    envelopes: Box<[f32]>,
    /// There is a wired envelope to go by.
    enveloped: bool,
    /// Looks at a line in a second.
    second: f32,
    /// The number of the block being rendered, by its position.
    block: u64,
    announced: bool,
}

impl Feed {
    /// Allocates for the graph's `instances`: (module id, voice), channel, kind. `wired`: a cable
    /// leaves the module.
    pub fn new<'a>(
        instances: impl Iterator<Item = ((ModuleId, Option<usize>), u8, &'a str)>,
        voice_count: usize,
        sample_rate: f32,
        wired: impl Fn(ModuleId) -> bool,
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
                        state: 0,
                        turn: module % LINE_BLOCKS + voice.unwrap_or(0) as u64,
                        held: false,
                        struck: false,
                        pitch: 0.0,
                        base_hz: C4_HZ,
                        points: [0.0; VIEW_CYCLE],
                        due: false,
                        step: 0.0,
                        quiet: 0,
                    });
                }
                Tap {
                    first,
                    ports: ports.len(),
                    voice: voice.unwrap_or(0),
                    pitch: PITCH.iter().find(|p| p.0 == kind).map(|p| p.1),
                    envelope: *role == Role::Env && wired(module),
                    line,
                }
            }));
        }
        let key = |l: &LineTap| (sources[l.slot as usize].module, l.voice);
        let mut voices: Vec<_> = lines.iter().map(|l| (key(l), Voice::default())).collect();
        voices.sort_unstable_by_key(|v| v.0);
        for l in &mut lines {
            l.state = voices.partition_point(|v| v.0 < key(l));
        }
        Feed {
            on: false,
            envelopes: vec![0.0; voice_count].into(),
            enveloped: taps.iter().flatten().any(|t: &Tap| t.envelope),
            taps: taps.into(),
            high: vec![Some(false); gates].into(),
            steps: vec![None; sources.len()].into(),
            events: Vec::with_capacity(gates * BLOCK + sources.len()),
            sources: sources.into(),
            lines: lines.into(),
            voices: voices.into(),
            joined: false,
            carried: false,
            second: sample_rate / (LINE_BLOCKS * BLOCK as u64) as f32,
            block: 0,
            announced: false,
        }
    }

    /// Reports from the next block on, which starts at `pos`, with a new table. `silent`: the
    /// graph starts from rest, so a gate high on its first sample rises there; otherwise that
    /// gate was already high.
    pub fn start(&mut self, silent: bool, pos: u64) {
        self.on = true;
        self.carried = !silent;
        self.block = pos / BLOCK as u64;
        self.announced = false;
        self.high.fill(silent.then_some(false));
        self.steps.fill(None);
        for s in &mut self.sources {
            (s.held, s.last, s.max) = (0, f32::NAN, f32::NAN);
        }
        for l in &mut self.lines {
            (l.due, l.quiet) = (false, 0);
        }
    }

    /// Reads one block of `instance`'s outputs, or its line where it has one. Event positions
    /// are offsets until `block_end`.
    pub fn feed(
        &mut self,
        instance: usize,
        module: &dyn Module,
        inputs: &[[f32; BLOCK]],
        params: &[Signal],
        outputs: &[usize],
        buffers: &[[f32; BLOCK]],
    ) {
        let Some(tap) = self.taps[instance] else {
            return;
        };
        if let Some(line) = tap.line {
            let line = &mut self.lines[line];
            if (self.block + line.turn).is_multiple_of(LINE_BLOCKS) {
                line.look(module, inputs, params, self.second);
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
                if tap.envelope {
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
        if link.tx.is_none() {
            return;
        }
        self.join(link, pos);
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
            if due && link.has_room(1, 2) {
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
        self.block = pos / BLOCK as u64 + 1;
        link.end = pos + BLOCK as u64;
    }

    /// Takes over the voices from the graph that reported until `pos`. Whether they sound only
    /// where the reports have no gap; their strikes always, so that a new one is never the count
    /// that the picture saw last. The boxes trade places, so nothing is allocated or freed.
    fn join(&mut self, link: &mut Link, pos: u64) {
        let known = std::mem::take(&mut self.carried) && link.end == pos;
        if !self.joined {
            self.joined = true;
            std::mem::swap(&mut self.voices, &mut link.voices);
            let mut old = self.voices.iter().peekable();
            for (key, voice) in &mut link.voices {
                while old.next_if(|o| o.0 < *key).is_some() {}
                if let Some((_, was)) = old.next_if(|o| o.0 == *key) {
                    voice.strikes = was.strikes;
                    voice.sounding = known && was.sounding;
                }
            }
        } else if link.end != pos {
            link.voices.iter_mut().for_each(|v| v.1.sounding = false);
        }
    }

    /// Sends the lines this block looked at, as they were at `pos`. A voice that has been quiet
    /// for a second rests: its line goes out about `RESTING` times a second.
    fn send_lines(&mut self, link: &mut Link, pos: u64) {
        let pause = LINE_BLOCKS * (self.second / RESTING).round().max(1.0) as u64;
        for l in self.lines.iter_mut().filter(|l| l.due) {
            l.due = false;
            let own = l.voice.map_or(0..self.envelopes.len(), |v| v..v + 1);
            let envelope = self.envelopes[own].iter().fold(0.0, |m: f32, &e| m.max(e));
            let sounds = l.held || l.struck || envelope > SILENT;
            let moves = l.step * self.second > STILL;
            l.quiet = if sounds || moves {
                0
            } else {
                l.quiet.saturating_add(1)
            };
            let resting = l.quiet as f32 >= self.second;
            let voice = &mut link.voices[l.state].1;
            voice.sounding = !resting && (voice.sounding || sounds);
            voice.strikes = (voice.strikes + l.struck as u8) % 4;
            let Voice { sounding, strikes } = *voice;
            if !self.announced || resting && !(self.block + l.turn).is_multiple_of(pause) {
                continue;
            }
            link.send_line(&Line {
                pos,
                source: l.slot,
                voice: l.voice.unwrap_or(0) as u8,
                held: l.held,
                resting,
                sounding,
                strikes,
                loudness: if self.enveloped {
                    loudness(envelope)
                } else {
                    LOUDEST * sounding as u8
                },
                pitch: l.pitch + 12.0 * (l.base_hz / C4_HZ).log2(),
                points: l.points,
            });
        }
        self.envelopes.fill(0.0);
    }
}

/// `Line::loudness` of an envelope: the decibels between silence and 1 in `LOUDEST` equal steps.
fn loudness(envelope: f32) -> u8 {
    if envelope > SILENT {
        let part = 1.0 - envelope.log10() / SILENT.log10();
        ((part * LOUDEST as f32).ceil() as u8).clamp(1, LOUDEST)
    } else {
        0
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
    /// Of the graph that reports, and the position after its last block.
    voices: Voices,
    end: u64,
}

impl Link {
    pub fn send(&mut self, r: Record) {
        if let Some(tx) = &mut self.tx {
            self.dropped += tx.push(r).is_err() as u64;
        }
    }

    /// Sends a line where all of it goes in under a quarter, which leaves the levels theirs. One
    /// left out is no drop.
    fn send_line(&mut self, line: &Line) {
        if !self.has_room(LINE_PIECES, 4) {
            return;
        }
        let Some(tx) = &mut self.tx else { return };
        if let Ok(chunk) = tx.write_chunk_uninit(LINE_PIECES) {
            chunk.fill_from_iter(line.records());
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

    /// `n` more records can go in, each while less than one part in `share` of the ring is full.
    fn has_room(&self, n: usize, share: usize) -> bool {
        self.tx.as_ref().is_some_and(|tx| {
            let size = tx.buffer().capacity();
            share * (size - tx.slots() + n - 1) < size
        })
    }
}
