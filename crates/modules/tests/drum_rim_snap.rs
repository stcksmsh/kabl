//! `drum.rim` and `drum.snap`: a default hit inside its windows and without a ringing pitch, hits
//! that vary but repeat exactly, and every knob does something.
//! `-- --nocapture` prints the numbers.

mod common;

use common::{centroid, check_voice, fall_ms, fft, rms, Rig, SR};
use kabl_modules::{registry, ProcessIo, Signal};

/// Half the window of `centroid`.
const HIT: usize = 2048;

/// 1 s of a hit at sample `HIT`, with `accent` and `velocity`.
fn hit_with(kind: &str, set: &[(&str, f32)], accent: f32, velocity: f32) -> Vec<f32> {
    Rig::new(kind, set, SR).render(SR as usize, 0, |k, t| match k {
        0 => f32::from(u8::from((HIT..HIT + 480).contains(&t))),
        1 => accent,
        _ => velocity,
    })
}

/// 1 s of a hit at sample `HIT`, at full velocity.
fn hit(kind: &str, set: &[(&str, f32)]) -> Vec<f32> {
    hit_with(kind, set, 0.0, 1.0)
}

/// RMS of `a - b` over the RMS of `a`.
fn difference(a: &[f32], b: &[f32]) -> f32 {
    let d: Vec<f32> = a.iter().zip(b).map(|(a, b)| a - b).collect();
    rms(&d) / rms(a)
}

// `check_voice` starts its centroid slice at the gate, and these voices are mostly gone by the
// centre of that window. So its centroid is left open, and checked on a slice that starts 2048
// samples before the gate, where the centre falls on the hit.

#[test]
fn rim_measures() {
    check_voice("drum.rim", 0.45..0.90, 20.0..50.0, 0.0..SR as f64);
    let c = centroid(&hit("drum.rim", &[]));
    println!("centroid on the hit {c:.0} Hz");
    assert!((900.0..2600.0).contains(&c), "centroid {c} Hz");
}

#[test]
fn snap_measures() {
    check_voice("drum.snap", 0.45..0.90, 20.0..60.0, 0.0..SR as f64);
    let c = centroid(&hit("drum.snap", &[]));
    println!("centroid on the hit {c:.0} Hz");
    assert!((1800.0..4500.0).contains(&c), "centroid {c} Hz");
}

/// The largest share of the energy from 300 Hz to 8 kHz that sits inside one third of an octave,
/// over the first 60 ms of the hit, and the middle of that third.
fn strongest_third(x: &[f32]) -> (f64, f64) {
    const N: usize = 16384;
    let mut re = vec![0.0; N];
    for (r, v) in re.iter_mut().zip(&x[HIT..HIT + (0.06 * SR) as usize]) {
        *r = f64::from(*v);
    }
    let mut im = vec![0.0; N];
    fft(&mut re, &mut im);
    let bin = |hz: f64| (hz * N as f64 / f64::from(SR)).round() as usize;
    let energy = |lo: f64, hi: f64| -> f64 {
        (bin(lo)..bin(hi))
            .map(|k| re[k] * re[k] + im[k] * im[k])
            .sum()
    };
    let half = 2f64.powf(1.0 / 6.0);
    let top = (0..)
        .map(|i| 300.0 * half * 1.01f64.powi(i))
        .take_while(|hz| hz * half <= 8000.0)
        .map(|hz| (energy(hz / half, hz * half), hz))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    (top.0 / energy(300.0, 8000.0), top.1)
}

#[test]
fn rim_has_no_single_pitch() {
    let (share, hz) = strongest_third(&hit("drum.rim", &[]));
    println!(
        "strongest third of an octave: {:.0} % at {hz:.0} Hz",
        100.0 * share
    );
    assert!(share <= 0.35, "{share} at {hz} Hz");
}

/// `len` samples of a default `kind`, run in blocks of `block`, with 1 ms gates. A hit is the
/// sample it starts on and its velocity.
fn sequence(kind: &str, hits: &[(usize, f32)], len: usize, block: usize) -> Vec<f32> {
    let (mut gate, mut velocity) = (vec![0f32; len], vec![0f32; len]);
    for &(at, v) in hits {
        gate[at..at + 48].fill(1.0);
        velocity[at..].fill(v);
    }
    let mut r = Rig::new(kind, &[], SR);
    let params: Vec<Signal> = r.params.iter().map(|&v| Signal::Scalar(v)).collect();
    let mut x = vec![0f32; len];
    for (i, out) in x.chunks_mut(block).enumerate() {
        let part = i * block..i * block + out.len();
        let n = out.len();
        let inputs = [
            Signal::Buffer(&gate[part.clone()]),
            Signal::Scalar(0.0),
            Signal::Buffer(&velocity[part]),
        ];
        r.m.process(&mut ProcessIo::new(&inputs, &mut [out], &params, n));
    }
    x
}

#[test]
fn hits_vary_and_repeat_exactly() {
    for kind in ["drum.rim", "drum.snap"] {
        let gap = SR as usize / 2;
        let x = sequence(kind, &[(0, 1.0), (gap, 1.0)], 2 * gap, 64);
        let d = difference(&x[..gap], &x[gap..]);
        println!("{kind}: the next hit differs by {:.0} %", 100.0 * d);
        assert!((0.03..=0.30).contains(&d), "{kind}: {d}");

        // Hits of different velocity, two of them inside one block of 256 and one that starts it.
        let hits = [
            (10, 1.0),
            (4800, 0.3),
            (5120, 0.9),
            (5220, 0.2),
            (9000, 0.6),
        ];
        let one = sequence(kind, &hits, 14400, 1);
        assert_eq!(one, sequence(kind, &hits, 14400, 1), "{kind}");
        assert_eq!(one, sequence(kind, &hits, 14400, 256), "{kind}");
    }
}

#[test]
fn a_harder_hit_is_brighter() {
    for kind in ["drum.rim", "drum.snap"] {
        let [soft, hard] = [0.2, 1.0].map(|v| centroid(&hit_with(kind, &[], 0.0, v)));
        println!("{kind}: centroid {soft:.0} Hz soft, {hard:.0} Hz hard");
        assert!(hard >= 1.1 * soft, "{kind}: {soft} to {hard} Hz");
        // One instrument: less than an octave apart.
        assert!(hard <= 2.0 * soft, "{kind}: {soft} to {hard} Hz");
    }
}

/// `len` samples of `r` with a rising edge at each of `at`.
fn hits(r: &mut Rig, at: &[usize], len: usize) -> Vec<f32> {
    r.render(len, 0, |k, t| {
        f32::from(u8::from(
            k == 0 && at.iter().any(|a| (*a..a + 48).contains(&t)),
        ))
    })
}

#[test]
fn a_retrigger_cancels_the_pending_second_snap_burst() {
    // Twenty pairs of hits, as one short stretch of noise is loud or soft by chance. The second
    // hit of a pair comes 2.5 ms after the first, inside the 4.5 ms wait.
    let pairs: Vec<usize> = (0..20).map(|i| i * 4800).collect();
    let at: Vec<usize> = pairs.iter().flat_map(|&p| [p, p + 120]).collect();
    let mut r = Rig::new("drum.snap", &[("body", 0.0), ("decay_ms", 30.0)], SR);
    let x = hits(&mut r, &at, 20 * 4800);
    // 4.6 to 6.6 ms after each hit: only the second one has a burst there.
    let [cancelled, played] = [221, 120 + 221].map(|from| {
        let parts: Vec<f32> = pairs
            .iter()
            .flat_map(|p| x[p + from..p + from + 96].to_vec())
            .collect();
        rms(&parts)
    });
    println!("cancelled {cancelled:.3}, played {played:.3}");
    assert!(played > 1.2 * cancelled, "{cancelled} then {played}");
}

#[test]
fn a_carried_snap_still_plays_its_second_burst() {
    let mut whole = Rig::new("drum.snap", &[], SR);
    let x = hits(&mut whole, &[0], 4800);
    let mut old = Rig::new("drum.snap", &[], SR);
    // Two blocks, 2.7 ms: the second burst is still to come.
    hits(&mut old, &[0], 128);
    let mut new = Rig::new("drum.snap", &[], SR);
    new.m.carry_from(&*old.m);
    assert_eq!(hits(&mut new, &[], 4672), x[128..]);
}

#[test]
fn rim_and_snap_knobs_change_the_hit() {
    for kind in ["drum.rim", "drum.snap"] {
        for param in registry::info_for(kind).unwrap().params {
            // Half accent and velocity, or their knobs would have nothing to scale.
            let [a, b] =
                [param.min, param.max].map(|v| hit_with(kind, &[(param.name, v)], 0.5, 0.5));
            let change = difference(&a, &b);
            println!(
                "{kind} {}: {:.0} % RMS difference",
                param.name,
                100.0 * change
            );
            assert!(change >= 0.05, "{kind} {}: {change}", param.name);
            match param.name {
                "tune_hz" => {
                    let (lo, hi) = (centroid(&a), centroid(&b));
                    println!("{kind} tune_hz: centroid {lo:.0} to {hi:.0} Hz");
                    assert!(hi >= 1.5 * lo, "{kind} tune_hz: {lo} to {hi} Hz");
                }
                "decay_ms" => {
                    let (lo, hi) = (fall_ms(&a[HIT..], 40.0), fall_ms(&b[HIT..], 40.0));
                    println!("{kind} decay_ms: fall40 {lo} to {hi} ms");
                    assert!(hi >= 2.0 * lo, "{kind} decay_ms: {lo} to {hi} ms");
                }
                _ => {}
            }
        }
    }
}
