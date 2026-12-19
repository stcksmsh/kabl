//! `lfo` (brief section 8: "sine/tri/saw/square/S&H, rate in Hz"). Wraps `dsp::FullLfo`.
//!
//! Waveform selection is a discrete choice, not a continuous value, but `ParamInfo` (brief
//! section 8) only models float ranges — no enum-param variant exists. Represented as a stepped
//! float param (`0..=5`, rounded in `process`), the standard modular-software convention for a
//! "pick one of N" knob. Documented here since it's not obvious from `ParamInfo`'s shape alone.
//! New shapes are appended, so a stored value keeps its meaning.
//!
//! Waveform 5, PUMP, is the sidechain pump a clock used to make by retriggering an `env.adsr`:
//! an exponential ADSR (`dsp::FullAdsr`, the same curve as `env.adsr`) whose gate is high for
//! the first `pump_gate` 16ths of every cycle and which retriggers at every cycle start, even
//! when the gate spans the whole cycle. The times are in ms, as on `env.adsr`, so the shape
//! matches the envelope it replaces at any tempo; only its start and gate follow the cycle.
//! A clock's 16th pulse is high for half a 16th, stretched to `0.5 * (1 + swing / 200)` for the
//! first pulse of a swung pair, so `pump_gate` 0.5 (or that stretch) copies a clock-driven
//! envelope. Unlike the other shapes it is unipolar, 0..1 like the envelope. With `sync` FREE
//! the cycle counts as one beat (four 16ths). The pump params do nothing for other shapes.
//!
//! Clock sync (`sync` other than FREE): one cycle lasts `SYNC_TICKS` clock pulses (16ths).
//! - The pulse period comes from the interval between rising `clock` edges, taken once it
//!   agrees within 10 % with the one before it (the delay's rule): the long interval across a
//!   Stop or the short one of a Restart never counts as tempo. Until one is accepted
//!   (acquiring) the LFO runs at `rate_hz`.
//! - Locked, each edge also says where the phase should be: pulse count / cycle length plus
//!   `phase`. The error is spread over the next pulse, at most half the synced rate faster or
//!   slower, so acquisition glides instead of jumping (a big error takes up to a cycle).
//! - The clock stopping keeps the last accepted rate: the modulation goes on.
//! - `reset` (only the input: a transport Restart does nothing unless patched) jumps to
//!   `phase` and restarts the pulse count: at once if the clock is high (the Restart pulse),
//!   else on the next clock edge. Without sync it jumps at once.
//!
//! Tempo sync (`beat` patched from a `tempo` module, `sync` other than FREE) replaces the clock
//! path: no pulses, no acquisition. The LFO counts the falls of the beat ramp, so its place in
//! the cycle is `(16ths since the start or the last reset) / SYNC_TICKS + phase`, taken afresh
//! every sample: the rate follows the tempo and the phase never drifts. `reset` puts the cycle
//! start on the nearest 16th. Unpatched, `beat` changes nothing.
//!
//! `status` reports free / acquiring / synced / held for the UI.

use crate::dsp::{FullAdsr, FullLfo, LfoWaveform};
use crate::info::{
    Category, ModuleInfo, ParamInfo, PortDirection, PortInfo, PortType, QualitySupport, Rate, Taper,
};
use crate::io::ProcessIo;
use crate::module::{Module, StateReader, StateWriter};
use crate::view::ModuleView;

const PORTS: &[PortInfo] = &[
    PortInfo {
        name: "clock",
        port_type: PortType::Gate,
        direction: PortDirection::Input,
        width: 1,
    },
    PortInfo {
        name: "reset",
        port_type: PortType::Gate,
        direction: PortDirection::Input,
        width: 1,
    },
    PortInfo {
        name: "beat",
        port_type: PortType::UnipolarCv,
        direction: PortDirection::Input,
        width: 1,
    },
    PortInfo {
        name: "out",
        port_type: PortType::Cv,
        direction: PortDirection::Output,
        width: 1,
    },
];

/// Cycle length in clock pulses (16ths) per `sync` step after FREE: 1/16 … 8 bars.
pub const SYNC_TICKS: [u32; 8] = [1, 2, 4, 8, 16, 32, 64, 128];
pub const SYNC_LABELS: [&str; 9] = [
    "FREE", "1/16", "1/8", "1/4", "1/2", "1BAR", "2BAR", "4BAR", "8BAR",
];

const PARAMS: &[ParamInfo] = &[
    ParamInfo {
        name: "rate_hz",
        min: 0.01,
        max: 100.0,
        default: 2.0,
        unit: "Hz",
        taper: Taper::Exponential,
        smoothing_ms: 0.0,
    },
    ParamInfo {
        name: "waveform",
        min: 0.0,
        max: 5.0,
        default: 0.0, // Sine
        unit: "",
        taper: Taper::Stepped,
        smoothing_ms: 0.0,
    },
    ParamInfo {
        name: "sync",
        min: 0.0,
        max: SYNC_TICKS.len() as f32,
        default: 0.0, // FREE
        unit: "",
        taper: Taper::Stepped,
        smoothing_ms: 0.0,
    },
    ParamInfo {
        name: "phase",
        min: 0.0,
        max: 360.0,
        default: 0.0,
        unit: "°",
        taper: Taper::Linear,
        smoothing_ms: 0.0,
    },
    ParamInfo {
        name: "attack_ms",
        min: 0.1,
        max: 10000.0,
        default: 1.0,
        unit: "ms",
        taper: Taper::Exponential,
        smoothing_ms: 0.0,
    },
    ParamInfo {
        name: "decay_ms",
        min: 0.1,
        max: 10000.0,
        default: 150.0,
        unit: "ms",
        taper: Taper::Exponential,
        smoothing_ms: 0.0,
    },
    ParamInfo {
        name: "sustain",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
        taper: Taper::Linear,
        smoothing_ms: 0.0,
    },
    ParamInfo {
        name: "release_ms",
        min: 0.1,
        max: 10000.0,
        default: 50.0,
        unit: "ms",
        taper: Taper::Exponential,
        smoothing_ms: 0.0,
    },
    ParamInfo {
        name: "pump_gate",
        min: 0.0,
        max: 16.0,
        default: 0.5,
        unit: "16ths",
        taper: Taper::Linear,
        smoothing_ms: 0.0,
    },
];

pub static LFO_INFO: ModuleInfo = ModuleInfo {
    kind: "lfo",
    name: "LFO",
    category: Category::Modulator,
    rate: Rate::Voice,
    explain: "A slow wave for making other things wobble, sweep, or pulse. Patch a clock, or a \
              tempo module's beat, to sync one cycle to a musical length.",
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
    width_units: 7,
    advanced: &[
        "sync",
        "phase",
        "attack_ms",
        "decay_ms",
        "sustain",
        "release_ms",
        "pump_gate",
    ],
};

const OUT: usize = 0;
const RATE_PARAM: usize = 0;
const WAVEFORM_PARAM: usize = 1;
const SYNC_PARAM: usize = 2;
const PHASE_PARAM: usize = 3;
/// attack_ms, decay_ms, sustain, release_ms, pump_gate.
const PUMP_PARAMS: usize = 4;
const PUMP_WAVEFORM: i32 = 5;
const BEAT_IN: usize = 2;
/// The tempo path counts 16ths modulo the longest cycle (8 bars), which every cycle divides.
const WRAP_16THS: f64 = 128.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LfoSync {
    /// `sync` is FREE.
    Free,
    /// Synced but no tempo accepted yet, or still gliding onto the beat.
    Acquiring,
    Synced,
    /// No clock edge for over two pulses: running on at the last tempo.
    Held,
}

fn waveform_from_param(v: f32) -> LfoWaveform {
    match v.round() as i32 {
        1 => LfoWaveform::Triangle,
        2 => LfoWaveform::Saw,
        3 => LfoWaveform::Square,
        4 => LfoWaveform::SampleAndHold,
        _ => LfoWaveform::Sine,
    }
}

#[derive(Clone, Copy)]
pub struct Lfo {
    lfo: FullLfo,
    /// Synced phase in f64: f32 drifts a few samples per pulse at slow rates.
    phase: f64,
    sample_rate: f32,
    clock_high: bool,
    reset_high: bool,
    /// A reset between pulses: the next edge jumps to `phase` and counts from 0.
    reset_armed: bool,
    seen_edge: bool,
    /// Samples since the last rising clock edge.
    since: u32,
    /// Accepted pulse period in samples; 0 = none.
    period: f32,
    cand: f32,
    /// Pulses since the last reset (or the first edge).
    count: u32,
    /// Phase correction in cycles per sample, applied until `since` reaches `period`.
    correction: f32,
    /// Phase error at the last edge, cycles.
    error: f32,
    status: LfoSync,
    /// Tempo path: beat ramp of the last sample, falls of it counted modulo 32 beats, and the
    /// 16th the cycle counts from.
    beat_last: f32,
    beat_seen: bool,
    beat_count: u32,
    origin: f64,
    /// PUMP: the envelope and the phase of the last sample, to see the cycle wrap.
    env: FullAdsr,
    env_last: f64,
}

impl Lfo {
    pub fn new() -> Self {
        Lfo {
            lfo: FullLfo::new(),
            phase: 0.0,
            sample_rate: 48000.0,
            clock_high: false,
            reset_high: false,
            reset_armed: false,
            seen_edge: false,
            since: 0,
            period: 0.0,
            cand: 0.0,
            count: 0,
            correction: 0.0,
            error: 0.0,
            status: LfoSync::Free,
            beat_last: 0.0,
            beat_seen: false,
            beat_count: 0,
            origin: 0.0,
            env: FullAdsr::new(1.0, 150.0, 0.0, 50.0, 48000.0),
            env_last: 0.0,
        }
    }

    pub fn status(&self) -> LfoSync {
        self.status
    }

    /// PUMP at the current phase (before the wave advances), for a cycle of `sixteenths` 16ths
    /// with the gate high for the first `gate` of them.
    #[inline]
    fn pump(&mut self, sixteenths: f64, gate: f64) -> f32 {
        if self.phase < self.env_last {
            // A new cycle retriggers even if the gate never fell.
            self.env.gate_was_high = false;
        }
        self.env_last = self.phase;
        self.env.next((self.phase * sixteenths < gate) as u8 as f32)
    }
}

impl Default for Lfo {
    fn default() -> Self {
        Self::new()
    }
}

impl Module for Lfo {
    module_sample_rate_basics!(LFO_INFO);

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let rate_hz = io.param(RATE_PARAM).at(0);
        let wf = io.param(WAVEFORM_PARAM).at(0);
        let waveform = waveform_from_param(wf);
        let sync = io.param(SYNC_PARAM).at(0).round() as usize;
        let ticks = SYNC_TICKS.get(sync.wrapping_sub(1)).copied();
        let offset = (io.param(PHASE_PARAM).at(0) / 360.0).rem_euclid(1.0);
        let n = io.block_len();
        let sr = self.sample_rate;
        // PUMP: the gate length in 16ths; the times are set once per block, as on `env.adsr`.
        let pump = (wf.round() as i32 == PUMP_WAVEFORM).then(|| {
            let p = |k: usize| {
                if io.param_count() > PUMP_PARAMS + k {
                    io.param(PUMP_PARAMS + k).at(0)
                } else {
                    PARAMS[PUMP_PARAMS + k].default
                }
            };
            self.env.set_params(p(0), p(1), p(2), p(3), sr);
            p(4) as f64
        });
        let sixteenths = ticks.unwrap_or(4) as f64;
        let (clock, reset) = (io.input(0), io.input(1));
        let beat = (io.input_count() > BEAT_IN)
            .then(|| io.input(BEAT_IN))
            .filter(|b| !b.is_scalar());
        if let (Some(t), Some(beat)) = (ticks, beat) {
            let out = &mut io.output(OUT)[..n];
            for (i, o) in out.iter_mut().enumerate() {
                let b = beat.at(i).clamp(0.0, 1.0);
                if self.beat_seen && b < self.beat_last - 0.5 {
                    self.beat_count = (self.beat_count + 1) % (WRAP_16THS as u32 / 4);
                }
                let inc = if self.beat_seen {
                    (b - self.beat_last).rem_euclid(1.0) as f64 * 4.0 / t as f64
                } else {
                    0.0
                };
                (self.beat_last, self.beat_seen) = (b, true);
                let q = 4.0 * (self.beat_count as f64 + b as f64);
                let r = reset.at(i) > 0.0;
                if r && !self.reset_high {
                    self.origin = q.round();
                }
                self.reset_high = r;
                self.phase = ((q - self.origin).rem_euclid(WRAP_16THS) / t as f64 + offset as f64)
                    .rem_euclid(1.0);
                self.lfo.phase = self.phase as f32;
                let p = pump.map(|g| self.pump(sixteenths, g));
                let v = self.lfo.next((inc * sr as f64) as f32, sr, waveform);
                *o = p.unwrap_or(v);
            }
            self.status = LfoSync::Synced;
            return;
        }
        let out = &mut io.output(OUT)[..n];
        for (i, o) in out.iter_mut().enumerate() {
            let c = clock.at(i) > 0.0;
            let r = reset.at(i) > 0.0;
            let edge = c && !self.clock_high;
            self.since = self.since.saturating_add(1);
            if r && !self.reset_high {
                if c || ticks.is_none() {
                    (self.lfo.phase, self.phase) = (offset, offset as f64);
                    self.count = 0;
                } else {
                    self.reset_armed = true;
                }
            }
            if edge {
                if self.seen_edge {
                    let interval = self.since as f32;
                    if self.period == 0.0 || (interval - self.cand).abs() <= 0.1 * self.cand {
                        self.period = interval;
                    }
                    self.cand = interval;
                }
                (self.seen_edge, self.since) = (true, 0);
                if self.reset_armed {
                    self.reset_armed = false;
                    (self.lfo.phase, self.phase) = (offset, offset as f64);
                    self.count = 0;
                } else if !r || self.reset_high {
                    self.count = self.count.wrapping_add(1);
                }
                if let Some(t) = ticks.filter(|_| self.period > 0.0) {
                    let target = ((self.count % t) as f32 / t as f32 + offset).fract();
                    let e = (target - self.phase as f32 + 1.5).rem_euclid(1.0) - 0.5;
                    let base = 1.0 / (t as f32 * self.period);
                    self.error = e;
                    self.correction = (e / self.period).clamp(-0.5 * base, 0.5 * base);
                }
            }
            (self.clock_high, self.reset_high) = (c, r);
            let p = pump.map(|g| self.pump(sixteenths, g));
            let v = match ticks {
                Some(t) if self.period > 0.0 => {
                    let corr = if (self.since as f32) < self.period {
                        self.correction as f64
                    } else {
                        0.0
                    };
                    let inc = 1.0 / (t as f64 * self.period as f64) + corr;
                    self.lfo.phase = self.phase as f32;
                    let v = self.lfo.next((inc * sr as f64) as f32, sr, waveform);
                    self.phase += inc;
                    if self.phase >= 1.0 {
                        self.phase -= 1.0;
                    }
                    v
                }
                _ => {
                    let v = self.lfo.next(rate_hz, sr, waveform);
                    self.phase = self.lfo.phase as f64;
                    v
                }
            };
            *o = p.unwrap_or(v);
        }
        self.status = match ticks {
            None => LfoSync::Free,
            Some(_) if self.period == 0.0 => LfoSync::Acquiring,
            Some(_) if self.since as f32 > 2.0 * self.period => LfoSync::Held,
            Some(_) if self.error.abs() > 0.01 => LfoSync::Acquiring,
            Some(_) => LfoSync::Synced,
        };
    }

    /// The phase, 0..1 through the cycle, for the face's moving dot.
    fn view(&self, out: &mut ModuleView) {
        out.valid = true;
        out.position = self.phase as f32;
    }

    fn reset(&mut self) {
        *self = Lfo {
            sample_rate: self.sample_rate,
            ..Lfo::new()
        };
    }

    /// The sync state (tempo, count, correction) rides along exactly.
    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<Lfo>() {
            *self = Lfo {
                sample_rate: self.sample_rate,
                ..*o
            };
        }
    }

    fn save_state(&self, out: &mut dyn StateWriter) {
        out.write_f32("phase", self.lfo.phase);
        out.write_f32("held_sample", self.lfo.held_sample());
    }

    fn load_state(&mut self, s: &dyn StateReader) {
        if let Some(phase) = s.read_f32("phase") {
            self.lfo.phase = phase;
        }
        if let Some(held) = s.read_f32("held_sample") {
            self.lfo.set_held_sample(held);
        }
    }
}
