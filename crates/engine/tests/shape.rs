//! Tests of the `shape` module played by `PatchEngine` through an envelope, a VCA and a reverb:
//! pitch, clicks and live edits, the line its face tap reports, and a hand on it. Allocation is
//! forbidden in every block.

use std::collections::BTreeMap;

use assert_no_alloc::{assert_no_alloc, AllocDisabler};
use basedrop::Collector;
use kabl_core::{CableState, ModuleState, PatchState, PortRef, Vec2};
use kabl_engine::facetap::{FaceEntry, FaceTarget, FaceTargets};
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::KeyEvent;
use kabl_engine::patch_engine::{Command, PatchEngine};
use kabl_modules::builtins::Shape;
use kabl_modules::module::Push;

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

const SR: f32 = 48000.0;
const SHAPE: u64 = 2;
const REVERB: u64 = 5;
/// The furthest a reported point may be from the ring: half a step of its signed byte, and the
/// float error on top.
const ROUNDING: f32 = 0.5 / 127.0 + 1e-6;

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

/// The piece with an LFO beside it and a gain between the VCA and the reverb.
fn edited_piece(mix: f32) -> PatchState {
    let mut p = piece(mix);
    p.modules.insert(20, module("lfo", &[]));
    p.cables.remove(&6);
    p.modules.insert(21, module("gain", &[]));
    p.cables.insert(20, cable((4, "out"), (21, "in")));
    p.cables.insert(21, cable((21, "out"), (REVERB, "in")));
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

    /// Swaps `patch` in while the engine plays.
    fn edit(&mut self, patch: &PatchState) {
        let handle = self.collector.handle();
        let new = self.engine.build_swap(&handle, patch).expect("compiles");
        assert_no_alloc(|| self.engine.receive_swap(new));
        assert!(self.engine.is_swapping());
    }

    /// A hand on the line at `(place, height)`, or let go.
    fn push(&mut self, at: Option<(f32, f32)>) {
        let at = at.map(|(place, height)| Push { place, height });
        let push = Command::Push { module: SHAPE, at };
        assert_no_alloc(|| self.engine.command(&push));
    }

    /// Asks for reports of Shape's face.
    fn watch(&mut self) {
        let target = FaceTarget {
            module: SHAPE,
            port: 0,
            kind: "shape",
            view: true,
        };
        let faces = Command::Faces(Some(FaceTargets::new(1, &[target])));
        assert_no_alloc(|| self.engine.command(&faces));
    }

    /// Plays to the end of the window and returns what it reports.
    fn report(&mut self) -> FaceEntry {
        for _ in 0..100 {
            self.run(BLOCK as f32 / SR);
            if let Some(report) = self.engine.take_face_report() {
                assert!(report.entries[0].found);
                return report.entries[0];
            }
        }
        panic!("no face report in 100 blocks");
    }

    /// The voice, of the first `voices`, whose ring the next report shows.
    fn shown(&mut self, voices: usize) -> usize {
        let entry = self.report();
        assert!(entry.view_valid);
        let near: Vec<usize> = (0..voices)
            .filter(|&v| off(&entry, &self.ring(v)) < ROUNDING)
            .collect();
        assert_eq!(near.len(), 1, "voices whose ring this is: {near:?}");
        near[0]
    }
}

/// The largest distance of a reported point from the ring's.
fn off(entry: &FaceEntry, ring: &[f32; 128]) -> f32 {
    let points = entry.cycle_f32().into_iter().zip(ring);
    points.fold(0.0, |m, (a, b)| m.max((a - b).abs()))
}

/// The largest step from one sample to the next.
fn step(x: &[f32]) -> f32 {
    x.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

fn rms(x: impl ExactSizeIterator<Item = f32>) -> f32 {
    let n = x.len() as f32;
    (x.map(|v| v * v).sum::<f32>() / n).sqrt()
}

/// How far apart two rings, or two sounds, are.
fn apart(a: &[f32], b: &[f32]) -> f32 {
    rms(a.iter().zip(b).map(|(a, b)| a - b))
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
}

#[test]
fn a_note_on_a_released_voice_does_not_click() {
    // One voice, so the second note lands on the one the first note has played and let go. The
    // reference is the same note on a new voice. While the first note still rings out, a click
    // would be at the note itself: the pluck is all in after two steps of the ring, 128 samples,
    // and past them the sound is steeper only because it is louder. Once the envelope is down
    // and only the ring still moves, the whole start of the note is held to the reference.
    let mut fresh = Rig::with_voices(0.0, 1);
    fresh.on(57);
    let reference = fresh.step(0.3);
    for (pause, heard) in [(0.05, 0.003), (0.15, 0.003), (4.0, 0.3)] {
        let mut rig = Rig::with_voices(0.0, 1);
        rig.on(57);
        rig.run(0.5);
        rig.off(57);
        rig.run(pause);
        let before = rig.ring(0);
        let tail = rig.run(0.02);
        let after = rig.ring(0);
        let moved = (0..128).fold(0f32, |m, i| m.max((after[i] - before[i]).abs()));
        assert!(moved > 0.001, "{pause} s after its note the ring is still");
        let sounds = tail.iter().any(|y| y.abs() > 0.01);
        assert_eq!(sounds, pause < 1.0, "{pause} s after its note");
        rig.on(57);
        let again = rig.step(heard);
        println!("largest step: {pause} s after the release {again}, new voice {reference}");
        assert!(again < 1.3 * reference);
    }
}

#[test]
fn the_reported_line_is_the_ring() {
    let mut rig = Rig::new(24.0);
    rig.watch();
    let idle = rig.report();
    assert!(!idle.view_valid && idle.cycle == [0; 128], "{idle:?}");
    rig.on(57);
    // Held, through a live edit, and after the release.
    let mut last = None;
    for window in 0..60 {
        match window {
            20 => rig.edit(&edited_piece(24.0)),
            40 => rig.off(57),
            _ => {}
        }
        let entry = rig.report();
        assert!(entry.view_valid);
        let ring = rig.ring(0);
        let far = off(&entry, &ring);
        assert!(far < ROUNDING, "window {window}: {far}");
        // Any older ring would not do.
        if let Some(last) = last.replace(ring) {
            assert!(off(&entry, &last) > 2.0 * ROUNDING, "window {window}");
        }
    }
}

#[test]
fn the_reported_line_is_the_newest_notes() {
    // Three notes and out, then a fourth. Its voice: the free one of eight, or, of three, the one
    // released longest ago.
    for (voices, fourth) in [(8, 3), (3, 0)] {
        let mut rig = Rig::with_voices(24.0, voices);
        rig.watch();
        for note in [45, 52, 57] {
            rig.on(note);
            rig.run(0.2);
        }
        for note in [45, 52, 57] {
            rig.off(note);
            rig.run(0.05);
        }
        rig.run(0.5);
        while rig.engine.take_face_report().is_some() {}
        rig.on(64);
        rig.report();
        for window in 2..40 {
            assert_eq!(
                rig.shown(voices),
                fourth,
                "{voices} voices, window {window}"
            );
        }
    }
}

#[test]
fn the_reported_voice_stays_while_notes_are_held() {
    // Two notes one after the other, and two at once.
    for apart in [0.2, 0.0] {
        let mut rig = Rig::new(24.0);
        rig.watch();
        rig.on(45);
        if apart > 0.0 {
            rig.run(apart);
        }
        rig.on(52);
        rig.report();
        let first = rig.shown(2);
        for window in 2..120 {
            assert_eq!(rig.shown(2), first, "{apart} s apart, window {window}");
        }
        assert!(apart == 0.0 || first == 1, "the older note is shown");
    }
}

#[test]
fn an_edit_elsewhere_does_not_restart_the_ring() {
    let mut rigs = [Rig::new(24.0), Rig::new(24.0)];
    let [edited, untouched] = &mut rigs;
    for rig in [&mut *edited, &mut *untouched] {
        rig.on(57);
        rig.run(0.5);
    }
    edited.edit(&edited_piece(24.0));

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

/// Where the tests hold the line.
const HAND: Option<(f32, f32)> = Some((0.3, 1.0));

#[test]
fn a_push_bends_line_and_sound() {
    let mut rigs = [Rig::new(0.0), Rig::new(0.0)];
    for rig in &mut rigs {
        rig.on(45);
        rig.run(0.2);
    }
    assert_eq!(rigs[0].ring(0), rigs[1].ring(0));
    rigs[1].push(HAND);
    let [still, bent] = rigs.each_mut().map(|r| r.run(0.5));
    let tail = still.len() - 4800..;
    let bend = apart(&still[tail.clone()], &bent[tail.clone()]);
    let [a, b] = rigs.each_mut().map(|r| r.ring(0));
    let line = apart(&a, &b);
    // What the envelope and the VCA make of the line, from the voice no hand is on.
    let level = rms(still[tail].iter().copied()) / rms(a.iter().copied());
    println!("bend: line {line}, sound {bend}, level {level}");
    assert!(line > 0.1, "{line}");
    let ratio = bend / (line * level);
    assert!((ratio - 1.0).abs() < 0.1, "{ratio}");
}

#[test]
fn a_push_bends_every_voice() {
    let mut rigs = [Rig::new(0.0), Rig::new(0.0)];
    for rig in &mut rigs {
        for note in [45, 52, 57] {
            rig.on(note);
            rig.run(0.1);
        }
    }
    rigs[1].push(HAND);
    let [still, bent] = &mut rigs;
    still.run(0.5);
    bent.run(0.5);
    for voice in 0..3 {
        let bend = apart(&still.ring(voice), &bent.ring(voice));
        println!("voice {voice}: {bend}");
        assert!(bend > 0.1, "voice {voice}: {bend}");
    }
}

#[test]
fn a_note_under_a_held_push_starts_bent() {
    let mut rigs = [Rig::new(0.0), Rig::new(0.0)];
    rigs[1].push(HAND);
    // A first note, and another on a voice that has not played.
    for (voice, note) in [45, 52].into_iter().enumerate() {
        let [still, bent] = rigs.each_mut().map(|rig| {
            rig.on(note);
            rig.run(0.1);
            rig.ring(voice)
        });
        let bend = apart(&still, &bent);
        println!("voice {voice} after 0.1 s: {bend}");
        assert!(bend > 0.1, "voice {voice}: {bend}");
    }
}

#[test]
fn a_released_line_springs_back() {
    let mut rigs = [Rig::new(0.0), Rig::new(0.0)];
    for rig in &mut rigs {
        rig.on(45);
        rig.run(0.2);
    }
    let mut bend = |hand, secs| {
        rigs[1].push(hand);
        let [still, bent] = rigs.each_mut().map(|rig| {
            rig.run(secs);
            rig.ring(0)
        });
        apart(&still, &bent)
    };
    // What is left scales with the height: from 1.0 it is about 0.05 itself.
    let hand = Some((0.3, 0.8));
    let (held, back) = (bend(hand, 2.0), bend(None, 3.0));
    println!("held 2 s: {held}, let go for 3 s: {back}");
    assert!(held > 0.1, "{held}");
    assert!(back < 0.05, "{back}");
}

#[test]
fn no_push_breaks_the_line() {
    let mut rig = Rig::new(0.0);
    rig.on(45);
    rig.push(HAND);
    let block = BLOCK as f32 / SR;
    let check = |rig: &mut Rig| {
        let sound = rig.run(block);
        // A number that is not finite is not within a bound either.
        assert!(rig.ring(0).iter().all(|y| y.abs() < 1.5));
        assert!(sound.iter().all(|y| y.abs() < 1.6));
    };
    (0..(60.0 / block) as usize).for_each(|_| check(&mut rig));
    // From end to end as fast as commands can arrive, far beyond the limits.
    let far = [
        (0.3, 1e9),
        (0.3, -1e9),
        (1e9, 1e9),
        (-1e9, -1e9),
        (0.3, f32::NAN),
        (0.3, 1e9),
        (0.3, -1e9),
        (f32::NAN, 1.0),
    ];
    for k in 0..2000 {
        rig.push(Some(far[k % far.len()]));
        (0..3).for_each(|_| check(&mut rig));
    }
    // The last was not a number: the line is let go.
    rig.run(4.0);
    let mut still = Rig::new(0.0);
    still.on(45);
    still.run(70.0);
    let height = |ring: [f32; 128]| ring.iter().fold(0f32, |m, y| m.max(y.abs()));
    let (after, rest) = (height(rig.ring(0)), height(still.ring(0)));
    println!("highest point: let go {after}, never pushed {rest}");
    assert!(after < rest + 0.3, "still held: {after} {rest}");
}

#[test]
fn a_push_in_every_block_allocates_nothing() {
    // `Rig::push` and `Rig::run` forbid it. Eight voices, and a live edit under way.
    let mut rig = Rig::new(24.0);
    (0..8).for_each(|k| rig.on(45 + 2 * k));
    for k in 0..1500 {
        if k % 500 == 250 {
            rig.edit(&edited_piece(24.0 + k as f32 / 100.0));
        }
        let height = if k % 7 < 3 { 1.0 } else { -1.0 };
        rig.push((k % 11 > 0).then_some((k as f32 / 97.0, height)));
        rig.run(BLOCK as f32 / SR);
    }
}

#[test]
fn a_held_push_survives_an_edit_elsewhere() {
    let mut rigs = [Rig::new(24.0), Rig::new(24.0), Rig::new(24.0)];
    for (rig, hand) in rigs.iter_mut().zip([HAND, HAND, None]) {
        rig.on(57);
        rig.push(hand);
        rig.run(0.5);
    }
    let [edited, untouched, still] = &mut rigs;
    edited.edit(&edited_piece(24.0));

    let (mut sound, mut reference) = (vec![edited.last], vec![untouched.last]);
    for _ in 0..200 {
        sound.extend(edited.run(BLOCK as f32 / SR));
        reference.extend(untouched.run(BLOCK as f32 / SR));
        assert_eq!(edited.ring(0), untouched.ring(0));
    }
    assert!(!edited.engine.is_swapping());
    let [a, b] = [&sound, &reference].map(|x| step(x));
    println!("largest step: edited {a}, untouched {b}");
    assert!(a < 1.3 * b);
    // Long after the swap the hand is still there.
    for rig in [&mut *edited, &mut *still] {
        rig.run(2.0);
    }
    let bend = apart(&edited.ring(0), &still.ring(0));
    println!("bend after the swap: {bend}");
    assert!(bend > 0.1, "{bend}");
}

#[test]
fn a_hand_moves_and_lets_go_during_a_swap() {
    // One graph fading in and one behind it, at the push and again at the release: block by
    // block the ring of the engine that saw no edit.
    let mut rigs = [Rig::new(24.0), Rig::new(24.0)];
    let [edited, untouched] = &mut rigs;
    for rig in [&mut *edited, &mut *untouched] {
        rig.on(57);
    }
    for hand in [HAND, None] {
        for patch in [edited_piece(24.0), piece(24.0)] {
            edited.edit(&patch);
        }
        edited.push(hand);
        untouched.push(hand);
        for _ in 0..200 {
            for rig in [&mut *edited, &mut *untouched] {
                rig.run(BLOCK as f32 / SR);
            }
            assert_eq!(edited.ring(0), untouched.ring(0));
        }
        assert!(!edited.engine.is_swapping());
    }
}

#[test]
fn a_push_after_a_load_is_for_the_loaded_patch() {
    let mut rigs = [Rig::new(0.0), Rig::new(0.0), Rig::new(0.0)];
    for rig in &mut rigs {
        rig.on(57);
        rig.run(0.2);
    }
    for rig in &mut rigs[1..] {
        let handle = rig.collector.handle();
        let mut load = rig.engine.build_swap(&handle, &piece(0.0)).unwrap();
        load.fresh = true;
        assert_no_alloc(|| rig.engine.receive_swap(load));
    }
    rigs[2].push(HAND);
    // The patch fading out has no hand on it.
    for rig in &mut rigs {
        rig.run(0.01);
    }
    assert!(rigs[2].engine.is_swapping());
    assert_eq!(rigs[2].ring(0), rigs[0].ring(0));
    let [_, still, bent] = rigs.each_mut().map(|rig| {
        rig.run(0.1);
        rig.on(45);
        rig.run(0.2);
        rig.ring(0)
    });
    assert!(apart(&still, &bent) > 0.1);
}

#[test]
fn a_push_survives_an_edit_that_replaces_a_queued_load() {
    let mut rigs = [Rig::new(0.0), Rig::new(0.0)];
    for (rig, hand) in rigs.iter_mut().zip([None, HAND]) {
        // The load waits behind this fade.
        rig.edit(&edited_piece(0.0));
        let handle = rig.collector.handle();
        let mut load = rig.engine.build_swap(&handle, &piece(0.0)).unwrap();
        load.fresh = true;
        assert_no_alloc(|| rig.engine.receive_swap(load));
        rig.push(hand);
        rig.edit(&edited_piece(0.0));
        rig.run(0.2);
        assert!(!rig.engine.is_swapping());
        rig.on(45);
        rig.run(0.2);
    }
    let bend = |rigs: &mut [Rig; 2]| {
        let [still, bent] = rigs.each_mut().map(|rig| rig.ring(0));
        apart(&still, &bent)
    };
    let held = bend(&mut rigs);
    assert!(held > 0.1, "{held}");
    // One hand: the release reaches the edited graph too.
    rigs[1].push(None);
    for rig in &mut rigs {
        rig.run(4.0);
    }
    let back = bend(&mut rigs);
    println!("held {held}, let go {back}");
    assert!(back < 0.5 * held, "{back}");
}
