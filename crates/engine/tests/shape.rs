//! Tests of the `shape` module played by `PatchEngine` through an envelope, a VCA and a reverb:
//! pitch, clicks and live edits. Allocation is forbidden in every block.

use std::collections::BTreeMap;

use assert_no_alloc::{assert_no_alloc, AllocDisabler};
use basedrop::Collector;
use kabl_core::{CableState, ModuleState, PatchState, PortRef, Vec2};
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::KeyEvent;
use kabl_engine::patch_engine::PatchEngine;
use kabl_modules::builtins::Shape;

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

const SR: f32 = 48000.0;
const SHAPE: u64 = 2;
const REVERB: u64 = 5;

fn module(kind: &str, params: &[(&str, f32)]) -> ModuleState {
    ModuleState {
        kind: kind.to_string(),
        pos: Vec2 { x: 0.0, y: 0.0 },
        params: params.iter().map(|&(k, v)| (k.to_string(), v)).collect(),
    }
}

fn cable(from: (u64, &str), to: (u64, &str)) -> CableState {
    let port = |(id, port): (u64, &str)| PortRef::Module {
        id,
        port: port.into(),
    };
    CableState {
        from: port(from),
        to: port(to),
        params: BTreeMap::new(),
        steps: Vec::new(),
    }
}

/// `mix`: the reverb's, in percent. 0 leaves the voices alone in the sound.
fn piece(mix: f32) -> PatchState {
    let mut p = PatchState::new();
    p.modules.insert(1, module("midi.in", &[]));
    p.modules.insert(SHAPE, module("shape", &[]));
    let env = [("attack_ms", 10.0), ("sustain", 1.0), ("release_ms", 300.0)];
    p.modules.insert(3, module("env.adsr", &env));
    p.modules.insert(4, module("vca", &[("gain", 0.0)]));
    p.modules.insert(REVERB, module("reverb", &[("mix", mix)]));
    p.modules.insert(6, module("out", &[]));
    for (i, (from, to)) in [
        ((1, "pitch"), (SHAPE, "pitch")),
        ((1, "gate"), (SHAPE, "gate")),
        ((1, "gate"), (3, "gate")),
        ((SHAPE, "out"), (4, "in")),
        ((3, "out"), (4, "cv")),
        ((4, "out"), (REVERB, "in")),
        ((REVERB, "out"), (6, "in")),
    ]
    .into_iter()
    .enumerate()
    {
        p.cables.insert(i as u64 + 1, cable(from, to));
    }
    p
}

struct Rig {
    engine: PatchEngine,
    collector: Collector,
    /// The last sample of the left channel.
    last: f32,
}

impl Rig {
    fn new(mix: f32) -> Rig {
        Rig::with_voices(mix, 8)
    }

    fn with_voices(mix: f32, voices: usize) -> Rig {
        let collector = Collector::new();
        let engine = PatchEngine::new(&collector.handle(), &piece(mix), SR, voices);
        let engine = engine.expect("compiles");
        Rig {
            engine,
            collector,
            last: 0.0,
        }
    }

    fn on(&mut self, note: u8) {
        let velocity = 100;
        assert_no_alloc(|| self.engine.key(KeyEvent::On { note, velocity }));
    }

    fn off(&mut self, note: u8) {
        assert_no_alloc(|| self.engine.key(KeyEvent::Off { note }));
    }

    /// The left channel.
    fn run(&mut self, secs: f32) -> Vec<f32> {
        let [left, _] = self.run_stereo(secs);
        left
    }

    fn run_stereo(&mut self, secs: f32) -> [Vec<f32>; 2] {
        let mut sound = [Vec::new(), Vec::new()];
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        for _ in 0..(secs * SR) as usize / BLOCK {
            assert_no_alloc(|| self.engine.process_block(&mut l, &mut r));
            sound[0].extend(l);
            sound[1].extend(r);
        }
        self.last = *sound[0].last().unwrap();
        sound
    }

    /// The largest step over the next `secs`, counting the one from the sample before them: a
    /// click at a note event is that step.
    fn step(&mut self, secs: f32) -> f32 {
        let mut sound = vec![self.last];
        sound.extend(self.run(secs));
        step(&sound)
    }

    fn ring(&mut self, voice: usize) -> [f32; 128] {
        let m = self.engine.active_mut().module_mut(SHAPE, Some(voice));
        *m.unwrap().as_any().downcast_ref::<Shape>().unwrap().ring()
    }
}

/// The largest step from one sample to the next.
fn step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

fn hz(note: u8) -> f64 {
    440.0 * 2f64.powf((note as f64 - 69.0) / 12.0)
}

/// Amplitude of the partial at `f` under a Hann window.
fn partial(x: &[f32], f: f64) -> f64 {
    let turn = std::f64::consts::TAU;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, s) in x.iter().enumerate() {
        let w = 1.0 - (turn * i as f64 / x.len() as f64).cos();
        let (sin, cos) = (turn * f * i as f64 / SR as f64).sin_cos();
        re += *s as f64 * w * cos;
        im += *s as f64 * w * sin;
    }
    2.0 * re.hypot(im) / x.len() as f64
}

#[test]
fn notes_play_the_piece_in_tune() {
    for (note, want) in [(45, 110.0), (57, 220.0), (69, 440.0)] {
        let mut rig = Rig::new(24.0);
        assert!(rig.run(0.1).iter().all(|&y| y == 0.0), "silent at rest");
        rig.on(note);
        rig.run(0.3);
        // Both channels: the reverb returns some low notes in phase on one side and out of phase
        // on the other, whatever the oscillator, so one side alone can lose the fundamental.
        let [left, right] = rig.run_stereo(0.3);
        // 40 Hz to 5 kHz in steps of 0.25 %.
        let (f, a) = (0..1933)
            .map(|k| 40.0 * 1.0025f64.powi(k))
            .map(|f| (f, partial(&left, f).hypot(partial(&right, f))))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        println!("note {note}: strongest partial {f:.1} Hz at {a:.3}");
        assert!((f / want - 1.0).abs() < 0.01, "note {note}: {f} Hz");
        assert!(a > 0.01, "note {note} is silent: {a}");
    }
}

#[test]
fn a_takeover_does_not_click() {
    // As in the proof: the ninth note takes the oldest voice, or starts on the free one when the
    // oldest was never played. Then with one voice, where no other note can cover a click. At
    // eight moments, so the taken voice is at eight points of its wave.
    for voices in [8, 1] {
        let [taken, free] = [0, 1].map(|first| {
            let steps = (0..8).map(|moment| {
                let mut rig = Rig::with_voices(0.0, voices);
                (first..voices as u8).for_each(|k| rig.on(45 + 2 * k));
                rig.run(0.5 + moment as f32 * 2.0 * BLOCK as f32 / SR);
                rig.on(76);
                rig.step(0.05)
            });
            steps.fold(0.0, f32::max)
        });
        println!("largest step, {voices} voices: taken over {taken}, free voice {free}");
        assert!(taken < 1.3 * free);
    }
}

#[test]
fn a_takeover_at_envelope_zero_keeps_its_note_and_does_not_click() {
    // Nine notes in one block: the first voice is taken before its envelope has moved.
    let [taken, free] = [0, 1].map(|first| {
        let mut rig = Rig::new(0.0);
        (first..8).for_each(|k| rig.on(45 + 2 * k));
        rig.on(76);
        rig.run(0.5)
    });
    let [a, b] = [&taken, &free].map(|x| step(x));
    println!("largest step: nine at once {a}, eight at once {b}");
    assert!(a < 1.3 * b);
    let tail = &taken[taken.len() / 2..];
    let [ninth, first] = [76, 45].map(|n| partial(tail, hz(n)));
    println!("partials: ninth note {ninth}, note it took over {first}");
    assert!(ninth > 0.01 && ninth > 5.0 * first, "{ninth} {first}");
}

#[test]
fn a_note_off_does_not_click_and_the_ring_moves_on() {
    let mut rig = Rig::new(0.0);
    rig.on(57);
    rig.run(0.5);
    let held = rig.step(0.05);
    let before = rig.ring(0);
    rig.off(57);
    let release = rig.step(0.3);
    println!("largest step: held {held}, released {release}");
    assert!(release < 1.3 * held);
    let moved = rig
        .ring(0)
        .into_iter()
        .zip(before)
        .map(|(a, b)| (a - b).abs());
    assert!(moved.fold(0.0, f32::max) > 0.01, "the ring stopped");
    rig.run(4.0);
    assert!(rig.run(0.1).iter().all(|&y| y == 0.0), "silent again");
    // The same voice from envelope 0, on a ring that never stopped.
    let mut fresh = Rig::new(0.0);
    let [again, first] = [&mut rig, &mut fresh].map(|r| {
        r.on(57);
        r.step(0.3)
    });
    println!("largest step: played again {again}, first time {first}");
    assert!(again < 1.3 * first);
}

#[test]
fn an_edit_elsewhere_does_not_restart_the_ring() {
    let mut rigs = [Rig::new(24.0), Rig::new(24.0)];
    let [edited, untouched] = &mut rigs;
    for rig in [&mut *edited, &mut *untouched] {
        rig.on(57);
        rig.run(0.5);
    }
    let mut patch = piece(24.0);
    patch.modules.insert(20, module("lfo", &[]));
    patch.cables.remove(&6);
    patch.modules.insert(21, module("gain", &[]));
    patch.cables.insert(20, cable((4, "out"), (21, "in")));
    patch.cables.insert(21, cable((21, "out"), (REVERB, "in")));
    let handle = edited.collector.handle();
    let new = edited.engine.build_swap(&handle, &patch).expect("compiles");
    assert_no_alloc(|| edited.engine.receive_swap(new));
    assert!(edited.engine.is_swapping());

    let (mut sound, mut reference) = (vec![edited.last], vec![untouched.last]);
    for _ in 0..200 {
        sound.extend(edited.run(BLOCK as f32 / SR));
        reference.extend(untouched.run(BLOCK as f32 / SR));
        // Block by block the same ring as the one that saw no edit.
        assert_eq!(edited.ring(0), untouched.ring(0));
    }
    assert!(!edited.engine.is_swapping());
    let [a, b] = [&sound, &reference].map(|x| step(x));
    println!("largest step: edited {a}, untouched {b}");
    assert!(a < 1.3 * b);
}
