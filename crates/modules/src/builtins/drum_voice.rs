//! The one-shot drum voice: `Voice` holds what the rim, snap, shaker and cowbell share, and each
//! of them is a `Synth` inside it. It follows the conventions of `drums`: velocity and accent
//! on the trigger sample, a click-free retrigger, and nothing to compute while silent.

use crate::info::ModuleInfo;
use crate::io::ProcessIo;
use crate::module::Module;
use crate::view::ModuleView;

use super::drums::{attack_len, db, hit_gain, p, Declick, Edge};

/// What one kind of voice adds to `Voice`: its sound before the hit gain and level.
pub trait Synth: Copy + Send + 'static {
    /// Its last three params are `LEVEL`, `VEL_SENS` and `ACCENT`.
    const INFO: &'static ModuleInfo;
    /// The params as read once per block.
    type Block;
    fn new() -> Self;
    fn block(io: &ProcessIo, sr: f32) -> Self::Block;
    /// A hit starts, perhaps while the last one still sounds.
    fn hit(&mut self);
    /// The sample `age` samples into the hit, and whether the hit goes on after it.
    fn next(&mut self, b: &Self::Block, age: u32) -> (f32, bool);
}

/// The trigger, hit gain, level, fade-in and playhead around a `Synth`.
#[derive(Debug, Clone, Copy)]
pub struct Voice<S> {
    synth: S,
    trig: Edge,
    declick: Declick,
    gain: f32,
    active: bool,
    age: u32,
    sample_rate: f32,
}

impl<S: Synth> Voice<S> {
    pub fn new() -> Self {
        Voice {
            synth: S::new(),
            trig: Edge(false),
            declick: Declick::default(),
            gain: 1.0,
            active: false,
            age: 0,
            sample_rate: 48000.0,
        }
    }
}

impl<S: Synth> Default for Voice<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Synth> Module for Voice<S> {
    module_sample_rate_basics!(*S::INFO);

    #[inline]
    fn process(&mut self, io: &mut ProcessIo) {
        let sr = self.sample_rate;
        let n = io.block_len();
        let (gate, accent, vel) = (io.input(0), io.input(1), io.input(2));
        let block = S::block(io, sr);
        let shared = S::INFO.params.len() - 3;
        let level = db(p(io, shared, -60.0, 12.0));
        let (sens, acc_db) = (p(io, shared + 1, 0.0, 1.0), p(io, shared + 2, 0.0, 24.0));
        let rn = attack_len(sr);
        for (i, o) in io.output(0)[..n].iter_mut().enumerate() {
            if self.trig.rising(gate.at(i)) {
                self.declick.hit();
                self.synth.hit();
                self.gain = hit_gain(vel, accent, gate.at(i), i, sens, acc_db);
                (self.active, self.age) = (true, 0);
            }
            let mut y = 0.0;
            if self.active {
                let (x, on) = self.synth.next(&block, self.age);
                y = x * self.gain * level;
                self.active = on;
                self.age = self.age.saturating_add(1);
            }
            *o = self.declick.apply(y, rn);
        }
    }

    fn view(&self, out: &mut ModuleView) {
        out.valid = self.active;
        out.position = self.age as f32 / self.sample_rate;
    }

    fn reset(&mut self) {
        *self = Voice {
            sample_rate: self.sample_rate,
            ..Voice::new()
        };
    }

    fn carry_from(&mut self, old: &dyn Module) {
        if let Some(o) = old.as_any().downcast_ref::<Self>() {
            *self = *o;
        }
    }
}

/// One step of an envelope that dies before the voice does: 0 below 1e-6, so it never reaches
/// subnormals.
#[inline]
pub(super) fn fall(env: f32, k: f32) -> f32 {
    let e = env * k;
    if e < 1e-6 {
        0.0
    } else {
        e
    }
}
