//! `shape`: the sound is the line, high notes stay band-limited, the line moves the same at any
//! sample rate and block size, and a new note plucks it where it is.

mod common;

use kabl_modules::builtins::Shape;
use kabl_modules::code::fake::{Behavior, FakeEngine};
use kabl_modules::code::{CodeGroup, InstanceConfig, WasmEngine};
use kabl_modules::module::Push;
use kabl_modules::{registry, Module, ProcessIo, Signal};

const SR: f32 = 48000.0;
const RING: usize = 128;

fn hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

fn shape(sr: f32, block: usize) -> Shape {
    let mut m = Shape::new();
    m.prepare(sr, block, &common::quality());
    m
}

/// `len` samples in blocks of `block`: `note` as a MIDI number, gate from `gate`.
fn play(m: &mut Shape, note: f32, gate: bool, len: usize, block: usize) -> Vec<f32> {
    let mut out = vec![0.0; len];
    let gate = [if gate { 1.0 } else { 0.0 }; 512];
    for out in out.chunks_mut(block) {
        let n = out.len();
        let ins = [Signal::Scalar(note - 69.0), Signal::Buffer(&gate[..n])];
        let params = [Signal::Scalar(440.0)];
        m.process(&mut ProcessIo::new(&ins, &mut [out], &params, n));
    }
    out
}

fn rms(x: impl Iterator<Item = f32>) -> f32 {
    let (sum, n) = x.fold((0.0, 0), |(s, n), v| (s + v * v, n + 1));
    (sum / n as f32).sqrt()
}

#[test]
fn a_period_of_the_sound_is_the_line() {
    // A2: every harmonic of the ring is inside the band.
    let note = 45.0;
    let mut m = shape(SR, 1);
    let mut other = shape(SR, 1);
    play(&mut other, 52.0, true, SR as usize, 64);

    let period = SR / hz(note);
    let start = (SR / period) as usize; // Periods in a second.
    let from = (start as f32 * period) as usize;
    play(&mut m, note, true, from - 4800, 1);
    let late = *m.ring();
    play(&mut m, note, true, 4800, 1);

    // The period, sample by sample, with the ring as it was at each.
    let (mut sound, mut rings) = (Vec::new(), Vec::new());
    for _ in 0..period as usize + 3 {
        sound.push(play(&mut m, note, true, 1, 1)[0]);
        rings.push(*m.ring());
    }
    // Resampled to the ring's points: point `i` is heard at phase `i / RING`.
    let (mut heard, mut line) = ([0.0; RING], [0.0; RING]);
    for i in 0..RING {
        let at = (start as f32 + i as f32 / RING as f32) * period - from as f32;
        let at = at.max(0.0);
        let (k, t) = (at as usize, at.fract());
        heard[i] = sound[k] + (sound[k + 1] - sound[k]) * t;
        line[i] = rings[k][i];
    }
    let off = |line: &[f32; RING]| {
        rms(heard.iter().zip(line).map(|(a, b)| a - b)) / rms(heard.iter().copied())
    };
    let (own, late, other) = (off(&line), off(&late), off(other.ring()));
    println!("mismatch: own {own}, 100 ms late {late}, another voice {other}");
    // The proof's tolerance: 1 % of the sound.
    assert!(own < 0.01, "{own}");
    assert!(late > 0.03, "a late line passes for the sound: {late}");
    assert!(other > 0.1, "another voice's line passes: {other}");
}

/// Energy away from the note's harmonics or above the 20 kHz band limit, in dB against the total.
fn stray_db(x: &[f32], f: f32, sr: f32) -> f64 {
    let (mut stray, mut total) = (0.0, 0.0);
    for (bin, p) in common::spectrum(x).into_iter().enumerate().skip(1) {
        total += p;
        let at = bin as f32 * sr / x.len() as f32;
        // Within 60 Hz of a harmonic: the window's own width and the ring's slow motion.
        let harmonic = at / f > 0.5 && ((at / f) - (at / f).round()).abs() * f < 60.0;
        if !harmonic || at > 20060.0 {
            stray += p;
        }
    }
    10.0 * (stray / total).log10()
}

/// No hand on the line, and one that bends it hard.
const HANDS: [Option<Push>; 2] = [
    None,
    Some(Push {
        place: 0.6,
        height: 1.0,
    }),
];

#[test]
fn high_notes_stay_clean() {
    for sr in [44100.0, SR] {
        for (note, hand) in [96.0, 101.0, 108.0]
            .into_iter()
            .flat_map(|n| HANDS.map(|h| (n, h)))
        {
            let mut m = shape(sr, 64);
            m.push(hand);
            play(&mut m, note, true, (0.5 * sr) as usize, 64);
            // The raw ring at this pitch: what the module would sound like without its band limit.
            let raw: Vec<f32> = (0..4096)
                .map(|n| {
                    let p = (n as f64 * hz(note) as f64 / sr as f64).fract() * RING as f64;
                    let (i, t) = (p as usize, p.fract() as f32);
                    m.ring()[i] * (1.0 - t) + m.ring()[(i + 1) % RING] * t
                })
                .collect();
            let sound = play(&mut m, note, true, 4096, 64);
            let (db, raw) = (stray_db(&sound, hz(note), sr), stray_db(&raw, hz(note), sr));
            println!("note {note} at {sr} Hz, {hand:?}: stray {db:.1} dB, raw ring {raw:.1} dB");
            assert!(rms(sound.iter().copied()) > 0.05);
            assert!(db < -50.0, "note {note} at {sr} Hz, {hand:?}: {db} dB");
            assert!(raw > -50.0, "the raw ring passes too: {raw} dB");
        }
    }
}

#[test]
fn a_high_note_after_a_low_one_is_clean_from_its_first_sample() {
    // `stray_db` hardly hears the start of what it measures: its window fades in there. So the
    // note is also held against a second voice, already at the high pitch when the first one
    // jumps. Only a pluck listens to the pitch, so both have the same line, and at this sample
    // rate the same phase: what differs is what the low note leaves in the high one.
    const LEN: usize = 24000;
    for (from, note) in [(45.0, 96.0), (45.0, 108.0), (96.0, 108.0)] {
        for (legato, hand) in [true, false]
            .into_iter()
            .flat_map(|l| HANDS.map(|h| (l, h)))
        {
            let apart = (hz(note) - hz(from)) * LEN as f32;
            let sr = apart / (apart / SR).round();
            let sound_after = |before: f32| {
                let mut m = shape(sr, 64);
                m.push(hand);
                play(&mut m, 45.0, true, 64, 64);
                play(&mut m, before, true, LEN - 64, 64);
                play(&mut m, before, legato, 64, 64);
                play(&mut m, note, true, 4096, 64)
            };
            let (sound, clean) = (sound_after(from), sound_after(note));
            let db = stray_db(&sound, hz(note), sr);
            let left = rms(sound.iter().zip(&clean).map(|(a, b)| a - b));
            let left = 20.0 * (left / rms(sound.iter().copied())).log10();
            println!(
                "{from} to {note}, legato {legato}, {hand:?}: stray {db:.1} dB, left {left:.1} dB"
            );
            assert!(rms(sound.iter().copied()) > 0.05);
            assert!(db < -50.0, "{from} to {note}, {hand:?}: {db} dB");
            assert!(
                left < -50.0,
                "{from} to {note}, {hand:?}: {left} dB of the low note"
            );
        }
    }
}

#[test]
fn the_line_moves_the_same_at_any_rate_and_block_size() {
    let after_a_second = |sr: f32, block: usize| {
        let mut m = shape(sr, block);
        // Two notes, so the second pluck is on a moving ring.
        let half = (0.5 * sr) as usize;
        play(&mut m, 57.0, true, half - 10, block);
        play(&mut m, 57.0, false, 10, block);
        play(&mut m, 60.0, true, half, block);
        *m.ring()
    };
    let reference = after_a_second(SR, 64);
    let mut still = shape(SR, 64);
    play(&mut still, 57.0, true, SR as usize, 64);
    let far =
        |ring: &[f32; RING]| (0..RING).fold(0f32, |m, i| m.max((ring[i] - reference[i]).abs()));
    for sr in [44100.0, 48000.0, 96000.0] {
        for block in [32, 64, 512] {
            let off = far(&after_a_second(sr, block));
            println!("{sr} Hz, blocks of {block}: {off}");
            assert!(off < 1e-3, "{sr} Hz, blocks of {block}: {off}");
        }
    }
    assert!(far(still.ring()) > 0.05, "any ring would pass");
}

#[test]
fn a_new_note_plucks_the_ring_where_it_is() {
    let mut m = shape(SR, 64);
    play(&mut m, 45.0, true, 9600, 64);
    play(&mut m, 45.0, false, 64, 64);
    let before = *m.ring();
    // One step: 64 samples at 48 kHz.
    play(&mut m, 50.0, true, 64, 64);
    let after = *m.ring();
    let moved = |i: usize| (after[i] - before[i]).abs();
    let place = ((50.0 * 0.29f32).fract() * RING as f32) as usize;
    assert!(moved(place) > 0.2, "the pluck: {}", moved(place));
    let (far, fresh) = (0..RING)
        .filter(|i| {
            let d = i.abs_diff(place);
            d.min(RING - d) > 16
        })
        .fold((0f32, 0f32), |(a, b), i| {
            (a.max(moved(i)), b.max(before[i].abs()))
        });
    println!("away from the pluck the ring moved {far} of {fresh}");
    assert!(far < 0.1, "the ring was reset: {far}");

    // Notes in a row do not pile up.
    for k in 0..400 {
        play(&mut m, 45.0, true, 640, 64);
        play(&mut m, 45.0 + (k % 3) as f32, false, 64, 64);
    }
    assert!(m.ring().iter().all(|y| y.abs() < 0.99), "{:?}", m.ring());
}

#[test]
fn silent_until_the_first_note_and_deaf_to_a_broken_pitch() {
    let mut m = shape(SR, 64);
    assert!(play(&mut m, 57.0, false, 4800, 64)
        .iter()
        .all(|&y| y == 0.0));
    for note in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        play(&mut m, note, true, 640, 64);
        play(&mut m, note, false, 640, 64);
    }
    let sound = play(&mut m, 57.0, true, 4800, 64);
    assert!(sound.iter().all(|y| y.is_finite()));
    assert!(rms(sound.into_iter()) > 0.05);
}

#[test]
fn it_can_be_built_and_stands_last_in_the_catalog() {
    assert_eq!(registry::create("shape").unwrap().info().name, "Shape");
    assert!(registry::info_for("shape").is_some());
    assert_eq!(registry::all_infos().last().unwrap().kind, "shape");
    assert_eq!(registry::KNOWN_KINDS.last(), Some(&"shape"));
}

#[test]
fn a_code_module_may_not_take_shape_or_a_picture_name() {
    let register = |kind: &str| {
        let compiled = FakeEngine::new(kind, vec![Behavior::Gain]).compile(&[0; 8]);
        let cfg = InstanceConfig::new(SR, 64);
        let wall = std::time::Duration::from_secs(1);
        let group = CodeGroup::new(compiled.unwrap(), cfg, 1_000_000, wall).unwrap();
        kabl_modules::code::register(group).map_err(|e| e.to_string())
    };
    let e = register("shape").unwrap_err();
    assert!(e.contains("built-in module"), "{e}");
    for kind in ["picture.field", "picture.", "picture.my.own"] {
        let e = register(kind).unwrap_err();
        assert!(e.contains("belong to kabl's picture"), "{e}");
        assert!(registry::info_for(kind).is_none(), "{kind}");
    }
    for kind in ["t.shape", "pictures.mine"] {
        register(kind).unwrap();
        kabl_modules::code::unregister(kind);
    }
}
