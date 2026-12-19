//! `tempo`: reads the tempo of whatever plays the sound. It can neither set, start, stop nor
//! reset that tempo: it has no params and no inputs, and its outputs are continuous (no gates).
//!
//! - `bpm` is the tempo in beats per minute (the raw number, 120.0 at 120 bpm).
//! - `beat` is a ramp from 0 up to 1 over each beat, falling back to 0 on the beat.
//!
//! The engine hands it a source before every block with [`Tempo::follow`]: the patch's
//! reference `clock` when there is one, else the host transport, else nothing, which means
//! 120 bpm. A clock in a host follows the host, so the two agree. Within a block the ramp
//! advances at the source's bpm, as the clock's own phase does, and at the next block it jumps
//! to where the source says: a tempo change, a host loop or a relocation shows up there.
//!
//! When the source is stopped (or there is none) the ramp keeps running from where it was at
//! the source's last tempo, so an LFO or delay patched to it keeps moving while the transport
//! is stopped; it lands back on the source's position once that runs again.

use crate::info::{Category, ModuleInfo, PortDirection, PortInfo, PortType, QualitySupport, Rate};
use crate::io::ProcessIo;
use crate::module::{Module, QualityConfig};

const PORTS: &[PortInfo] = &[
    PortInfo {
        name: "bpm",
        port_type: PortType::Cv,
        direction: PortDirection::Output,
        width: 1,
    },
    PortInfo {
        name: "beat",
        port_type: PortType::UnipolarCv,
        direction: PortDirection::Output,
        width: 1,
    },
];

pub static TEMPO_INFO: ModuleInfo = ModuleInfo {
    kind: "tempo",
    name: "Tempo",
    category: Category::Modulator,
    rate: Rate::Global,
    explain: "Reads the tempo the sound is played at: the patch's clock, else the host, else 120 bpm. Patch bpm to a delay and beat to an LFO to lock them to the beat. It never changes the tempo.",
    lesson: None,
    requires: &[],
    ports: PORTS,
    params: &[],
    quality: QualitySupport {
        oversampling: false,
        anti_aliasing: false,
        interpolation: false,
    },
    skin: None,
    width_units: 4,
    advanced: &[],
};

/// Tempo with no clock and no host.
pub const DEFAULT_BPM: f64 = 120.0;

#[derive(Clone, Copy)]
pub struct Tempo {
    /// Position in beats. f64, like the clock's phase.
    beats: f64,
    bpm: f64,
    /// The source's position for the next block, when it is running.
    pending: Option<f64>,
    sample_rate: f32,
}

impl Tempo {
    pub fn new() -> Self {
        Tempo {
            beats: 0.0,
            bpm: DEFAULT_BPM,
            pending: None,
            sample_rate: 48000.0,
        }
    }

    /// Audio-thread call before each block: `(beats, bpm, running)` of the source, or `None`
    /// for no source. No allocation.
    pub fn follow(&mut self, source: Option<(f64, f64, bool)>) {
        let Some((beats, bpm, running)) = source else {
            (self.bpm, self.pending) = (DEFAULT_BPM, None);
            return;
        };
        if bpm.is_finite() && bpm > 0.0 {
            self.bpm = bpm;
        }
        self.pending = (running && beats.is_finite()).then_some(beats);
    }

    pub fn bpm(&self) -> f64 {
        self.bpm
    }

    /// Position in beats at the start of the next block.
    pub fn beats(&self) -> f64 {
        self.beats
    }
}

impl Default for Tempo {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for Tempo {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn info(&self) -> &'static ModuleInfo {
        &TEMPO_INFO
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize, _quality: &QualityConfig) {
        self.sample_rate = sample_rate;
    }

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        if let Some(b) = self.pending.take() {
            self.beats = b;
        }
        let n = io.block_len();
        let bpm = self.bpm as f32;
        io.output(0)[..n].fill(bpm);
        let inc = self.bpm / 60.0 / self.sample_rate as f64;
        let start = self.beats;
        for (i, o) in io.output(1)[..n].iter_mut().enumerate() {
            let f = (start + inc * i as f64).rem_euclid(1.0) as f32;
            // Just under a whole beat rounds up to 1.0 in f32: that is the next beat's start.
            *o = if f >= 1.0 { 0.0 } else { f };
        }
        self.beats = start + inc * n as f64;
    }

    fn reset(&mut self) {
        *self = Tempo {
            sample_rate: self.sample_rate,
            ..Tempo::new()
        };
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<Tempo>() {
            *self = Tempo {
                sample_rate: self.sample_rate,
                ..*o
            };
        }
    }
}
