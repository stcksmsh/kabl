//! `midi.note`: one MIDI note number as a trigger. The engine hands it every note-on (like
//! `arp`); a note-on of its `note` (on `channel`, 0 = all; General MIDI drums are channel 10)
//! raises `gate` and sets `velocity` (0..1). One module per drum: 36 kick, 38 snare, 39 clap,
//! 42 closed hat, 46 open hat, 45 tom in the General MIDI map. The module is also a plain
//! "when this key is pressed" trigger for anything with a gate input.
//!
//! It is a global module and takes no part in voices, so its gate is not averaged over voice
//! lanes (a `midi.in` gate would be). Each hit is a 10 ms pulse starting on the sample of the
//! note-on (the host's or the controller's offset inside the block); the length is fixed because
//! a drum voice reacts to the rising edge only. A second hit while the pulse is still high drops
//! the gate for one sample first, so every hit has an edge. `velocity` takes the note's velocity
//! on that sample and holds it.
//!
//! The engine pushes events from the audio thread into a fixed queue of 32 per block (more are
//! dropped). A note that lands beyond the end of the block it was pushed for plays in the next.
//! `drum.pad` shares that queue and the pulse.

use crate::info::{
    Category, ModuleInfo, ParamInfo, PortDirection, PortInfo, PortType, QualitySupport, Rate, Taper,
};
use crate::io::ProcessIo;
use crate::module::{Module, QualityConfig};

const QUEUE: usize = 32;
const PULSE_S: f32 = 0.010;

const PORTS: &[PortInfo] = &[
    PortInfo {
        name: "gate",
        port_type: PortType::Gate,
        direction: PortDirection::Output,
        width: 1,
    },
    PortInfo {
        name: "velocity",
        port_type: PortType::UnipolarCv,
        direction: PortDirection::Output,
        width: 1,
    },
];

const PARAMS: &[ParamInfo] = &[
    ParamInfo {
        name: "note",
        min: 0.0,
        max: 127.0,
        default: 36.0,
        unit: "note",
        taper: Taper::Linear,
        smoothing_ms: 0.0,
    },
    // 0 = ALL, else MIDI channel 1..16.
    ParamInfo {
        name: "channel",
        min: 0.0,
        max: 16.0,
        default: 0.0,
        unit: "ch",
        taper: Taper::Linear,
        smoothing_ms: 0.0,
    },
];

pub static MIDI_NOTE_INFO: ModuleInfo = ModuleInfo {
    kind: "midi.note",
    name: "MIDI Note",
    category: Category::Sequencer,
    rate: Rate::Global,
    explain: "Fires a gate when one MIDI note is played, with its velocity. Set Note to the drum's key (36 kick, 38 snare, 39 clap, 42 closed hat, 46 open hat) and patch the gate into a drum voice.",
    lesson: None,
    requires: &[],
    ports: PORTS,
    params: PARAMS,
    quality: QualitySupport {
        oversampling: false,
        anti_aliasing: false,
        interpolation: false,
    },
    skin: None,
    width_units: 5,
    advanced: &["channel"],
};

#[derive(Debug, Clone, Copy)]
pub(super) struct Hit {
    offset: u32,
    pub(super) velocity: f32,
    pub(super) note: u8,
    /// MIDI channel 0..=15.
    ch: u8,
}

/// Note-ons waiting for their sample, ordered by offset.
pub(super) struct HitQueue {
    hits: [Hit; QUEUE],
    n: usize,
    /// Hits already played in the running block.
    next: usize,
}

impl HitQueue {
    pub(super) fn new() -> Self {
        HitQueue {
            hits: [Hit {
                offset: 0,
                velocity: 0.0,
                note: 0,
                ch: 0,
            }; QUEUE],
            n: 0,
            next: 0,
        }
    }

    /// Queues a note-on at `offset` samples into the next block; dropped when the queue is full.
    pub(super) fn push(&mut self, offset: usize, ch: u8, note: u8, velocity: u8) {
        if self.n == QUEUE {
            return;
        }
        let hit = Hit {
            offset: offset as u32,
            velocity: f32::from(velocity.min(127)) / 127.0,
            note,
            ch: ch & 0x0F,
        };
        // After every hit at or before this offset (arrival order within an offset).
        let at = self.hits[..self.n].partition_point(|h| h.offset <= hit.offset);
        self.hits.copy_within(at..self.n, at + 1);
        self.hits[at] = hit;
        self.n += 1;
    }

    /// The next hit due by sample `i` of the running block.
    #[inline]
    pub(super) fn due(&mut self, i: usize) -> Option<Hit> {
        let h = *self.hits[..self.n].get(self.next)?;
        if h.offset as usize > i {
            return None;
        }
        self.next += 1;
        Some(h)
    }

    /// Ends a block of `n` samples: whatever lands beyond it plays in the next one.
    pub(super) fn end_block(&mut self, n: usize) {
        self.hits.copy_within(self.next..self.n, 0);
        self.n -= std::mem::take(&mut self.next);
        for h in &mut self.hits[..self.n] {
            h.offset = h.offset.saturating_sub(n as u32);
        }
    }
}

/// A trigger output: high for a fixed time from each hit.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Pulse {
    /// Gate samples left.
    high: u32,
    /// A hit landed on the high pulse: this sample is low.
    pub(super) dip: bool,
}

impl Pulse {
    /// The pulse length at `sample_rate`.
    pub(super) fn samples(sample_rate: f32) -> u32 {
        ((PULSE_S * sample_rate) as u32).max(2)
    }

    /// A hit on this sample: a retrigger drops the gate for it, the pulse runs on after.
    #[inline]
    pub(super) fn hit(&mut self, samples: u32) {
        self.dip |= self.high > 0;
        self.high = samples + u32::from(self.dip);
    }

    /// Whether the output is high on this sample; moves to the next.
    #[inline]
    pub(super) fn step(&mut self) -> bool {
        let dip = std::mem::take(&mut self.dip);
        let up = self.high > 0 && !dip;
        self.high = self.high.saturating_sub(1);
        up
    }
}

pub struct MidiNote {
    queue: HitQueue,
    pulse: Pulse,
    velocity: f32,
    /// The params last seen by `process`, so `note_on` keeps only its own notes. Before the
    /// first `process` they are unknown and every note is kept (and checked there), so a note in
    /// the first block of a new patch is not lost.
    note: u8,
    channel: u8,
    known: bool,
    sample_rate: f32,
}

impl MidiNote {
    pub fn new() -> Self {
        MidiNote {
            queue: HitQueue::new(),
            pulse: Pulse::default(),
            velocity: 0.0,
            note: 36,
            channel: 0,
            known: false,
            sample_rate: 48000.0,
        }
    }

    /// Audio thread: a note-on on MIDI channel `ch` (0..=15) at `offset` samples into the next
    /// block. No allocation.
    pub fn note_on(&mut self, offset: usize, ch: u8, note: u8, velocity: u8) {
        if !self.known || self.hears(note, ch) {
            self.queue.push(offset, ch, note, velocity);
        }
    }

    /// Whether a note-on of `note` on channel `ch` (0..=15) is this module's.
    fn hears(&self, note: u8, ch: u8) -> bool {
        note == self.note && (self.channel == 0 || self.channel == (ch & 0x0F) + 1)
    }
}

impl Default for MidiNote {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for MidiNote {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn info(&self) -> &'static ModuleInfo {
        &MIDI_NOTE_INFO
    }
    fn prepare(&mut self, sample_rate: f32, _max_block: usize, _q: &QualityConfig) {
        self.sample_rate = sample_rate;
    }

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let n = io.block_len();
        self.note = io.param(0).at(0).round().clamp(0.0, 127.0) as u8;
        self.channel = io.param(1).at(0).round().clamp(0.0, 16.0) as u8;
        self.known = true;
        let samples = Pulse::samples(self.sample_rate);
        for i in 0..n {
            while let Some(h) = self.queue.due(i) {
                if self.hears(h.note, h.ch) {
                    self.pulse.hit(samples);
                    self.velocity = h.velocity;
                }
            }
            io.output(0)[i] = f32::from(u8::from(self.pulse.step()));
            io.output(1)[i] = self.velocity;
        }
        self.queue.end_block(n);
    }

    fn reset(&mut self) {
        let sample_rate = self.sample_rate;
        *self = MidiNote::new();
        self.sample_rate = sample_rate;
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<MidiNote>() {
            self.pulse = o.pulse;
            self.velocity = o.velocity;
            self.note = o.note;
            self.channel = o.channel;
            self.known = o.known;
        }
    }
}
