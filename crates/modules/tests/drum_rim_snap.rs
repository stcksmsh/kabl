//! `drum.rim` and `drum.snap`: a default hit with the traits of recorded side sticks and finger
//! snaps, hits that vary but repeat exactly, and every knob does something.
//! `-- --nocapture` prints the numbers.

mod common;

use common::{centroid, check_voice, fall_ms, fft, rms, Rig, BLOCK, SR};
use kabl_modules::{registry, ProcessIo, Signal};
use std::ops::RangeInclusive;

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
    check_voice("drum.rim", 0.45..0.90, 150.0..220.0, 0.0..SR as f64);
    let c = centroid(&hit("drum.rim", &[]));
    println!("centroid on the hit {c:.0} Hz");
    assert!((900.0..2600.0).contains(&c), "centroid {c} Hz");
}

#[test]
fn snap_measures() {
    check_voice("drum.snap", 0.45..0.90, 26.0..188.0, 0.0..SR as f64);
    let c = centroid(&hit("drum.snap", &[]));
    println!("centroid on the hit {c:.0} Hz");
    assert!((1800.0..4500.0).contains(&c), "centroid {c} Hz");
}

/// The bands of `Traits`, in Hz.
const BANDS: [(f64, f64); 6] = [
    (200.0, 500.0),
    (500.0, 1000.0),
    (1000.0, 2000.0),
    (2000.0, 4000.0),
    (4000.0, 8000.0),
    (8000.0, 16000.0),
];

/// `x` between `lo` and `hi` Hz only.
fn band(x: &[f32], (lo, hi): (f64, f64)) -> Vec<f64> {
    const N: usize = 16384;
    let mut re: Vec<f64> = x[..N].iter().map(|v| f64::from(*v)).collect();
    let mut im = vec![0.0; N];
    fft(&mut re, &mut im);
    let bin = |hz: f64| (hz * N as f64 / f64::from(SR)).round() as usize;
    for k in 0..N {
        if !(bin(lo)..bin(hi)).contains(&k.min(N - k)) {
            (re[k], im[k]) = (0.0, 0.0);
        }
    }
    // The inverse transform is the forward one with the two parts swapped.
    fft(&mut im, &mut re);
    re.iter().map(|v| v / N as f64).collect()
}

/// What tells a recorded hit from a synthetic one. Times count from the onset, the first sample
/// over a tenth of the peak.
struct Traits {
    /// The time of the highest peak in the first 20 ms.
    attack_ms: f64,
    /// Energy of the first 5 ms, in dB of the first 150 ms.
    first_5ms: f64,
    /// Energy of each band, in dB of the whole.
    level: [f64; 6],
    /// Power of each band at 20 to 30 ms, in dB of its first 10 ms.
    decay: [f64; 6],
}

fn traits(kind: &str) -> Traits {
    let x = hit(kind, &[]);
    let whole = band(&x, (150.0, 24000.0));
    let top = |from: usize, len: usize| {
        (from..from + len)
            .max_by(|a, b| whole[*a].abs().total_cmp(&whole[*b].abs()))
            .unwrap()
    };
    let peak = top(HIT, 1920);
    let onset = (HIT..=peak)
        .find(|i| whole[*i].abs() > 0.1 * whole[peak].abs())
        .unwrap();
    let ms = |v: &[f64], from: usize, to: usize| -> f64 {
        v[onset + from * 48..onset + to * 48]
            .iter()
            .map(|v| v * v)
            .sum()
    };
    let ratio = |a: f64, b: f64| 10.0 * (a / b).log10();
    let all = ms(&whole, 0, 150);
    let bands = BANDS.map(|b| band(&x, b));
    let t = Traits {
        attack_ms: (top(onset, 960) - onset) as f64 / 48.0,
        first_5ms: ratio(ms(&whole, 0, 5), all),
        level: std::array::from_fn(|i| ratio(ms(&bands[i], 0, 150), all)),
        decay: std::array::from_fn(|i| ratio(ms(&bands[i], 20, 30), ms(&bands[i], 0, 10))),
    };
    println!(
        "{kind}: attack {:.2} ms, first 5 ms {:.1} dB\n  levels {:.1?} dB\n  decay {:.1?} dB",
        t.attack_ms, t.first_5ms, t.level, t.decay
    );
    t
}

/// Every band of `got` inside the range that the recordings have there.
fn check_bands(what: &str, got: [f64; 6], range: [RangeInclusive<f64>; 6]) {
    let wrong: Vec<_> = BANDS
        .iter()
        .zip(got)
        .zip(range)
        .filter(|((_, v), r)| !r.contains(v))
        .collect();
    assert!(
        wrong.is_empty(),
        "{what} outside the recordings: {wrong:.1?}"
    );
}

// The ranges are the lowest and highest value over 8 recorded side sticks and 18 finger snaps,
// measured in the same way. docs/drums/README.md lists the recordings.

#[test]
fn rim_has_the_traits_of_recorded_side_sticks() {
    let t = traits("drum.rim");
    // Before the redesign the rim was a hum that died at once: -17 -24 -31 -28 -36 -37 dB.
    check_bands(
        "decay of the rim",
        t.decay,
        [
            -16.6..=-2.1,
            -14.0..=-3.9,
            -15.0..=-0.6,
            -19.7..=-3.1,
            -26.1..=1.2,
            -23.8..=-3.4,
        ],
    );
    check_bands(
        "level of the rim",
        t.level,
        [
            -17.2..=-6.8,
            -13.9..=-7.7,
            -9.0..=-1.6,
            -10.2..=-5.2,
            -16.6..=-3.3,
            -29.4..=-15.3,
        ],
    );
    assert!((0.33..=11.33).contains(&t.attack_ms), "{}", t.attack_ms);
    assert!((-10.4..=-1.9).contains(&t.first_5ms), "{}", t.first_5ms);
}

#[test]
fn snap_has_the_traits_of_recorded_finger_snaps() {
    let t = traits("drum.snap");
    check_bands(
        "decay of the snap",
        t.decay,
        [
            -24.2..=-8.3,
            -27.3..=-0.7,
            -24.6..=-5.6,
            -28.7..=-7.8,
            -31.0..=-3.2,
            -32.7..=-3.7,
        ],
    );
    // Before the redesign the snap had a knock of -6.6 dB between 500 Hz and 1 kHz.
    check_bands(
        "level of the snap",
        t.level,
        [
            -33.7..=-15.1,
            -36.0..=-17.7,
            -21.4..=-2.9,
            -11.7..=-1.0,
            -16.4..=-3.0,
            -56.0..=-2.9,
        ],
    );
    assert!((0.10..=10.79).contains(&t.attack_ms), "{}", t.attack_ms);
    assert!((-7.8..=0.0).contains(&t.first_5ms), "{}", t.first_5ms);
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

#[test]
fn a_soft_hit_is_much_quieter() {
    let peak = |x: &[f32]| x.iter().fold(0f32, |m, v| m.max(v.abs()));
    for kind in ["drum.rim", "drum.snap"] {
        let full = peak(&hit(kind, &[]));
        let [soft, ghost] =
            [0.17, 0.25].map(|v| 20.0 * (peak(&hit_with(kind, &[], 0.0, v)) / full).log10());
        println!("{kind}: {soft:.1} dB at velocity 0.17, {ghost:.1} dB at 0.25");
        assert!((-14.0..=-11.0).contains(&soft), "{kind}: {soft} dB");
        assert!(ghost <= -9.0, "{kind}: {ghost} dB");
    }
}

#[test]
fn the_snaps_tune_moves_it_down_as_well_as_up() {
    let tune = registry::info_for("drum.snap").unwrap().params[0];
    assert_eq!(tune.name, "tune_hz");
    let [lo, mid, hi] =
        [tune.min, tune.default, tune.max].map(|v| centroid(&hit("drum.snap", &[("tune_hz", v)])));
    let (down, up) = ((mid / lo).log2(), (hi / mid).log2());
    println!("snap centroid {lo:.0}, {mid:.0}, {hi:.0} Hz: {down:.2} octaves down, {up:.2} up");
    assert!((0.4..=1.1).contains(&down), "{down} octaves down");
    assert!((0.4..=1.1).contains(&up), "{up} octaves up");
}

/// A full hit while the param `name` moves over its whole range, once per block: `wave` gives its
/// place, 0 to 1, from the number of the block and the time in s. Returns the peak from `tail` s
/// on, and the peak from 1.4 s on.
fn moved(
    kind: &str,
    set: &[(&str, f32)],
    sr: f32,
    name: &str,
    wave: &dyn Fn(usize, f32) -> f32,
    tail: f32,
) -> [f32; 2] {
    let info = registry::info_for(kind).unwrap();
    let knob = info.params.iter().find(|q| q.name == name).unwrap();
    let mut r = Rig::new(kind, set, sr);
    let gate = [1.0; BLOCK];
    let mut peaks = [0f32; 2];
    for k in 0..(1.5 * sr) as usize / BLOCK {
        let t = (k * BLOCK) as f32 / sr;
        let at = wave(k, t);
        r.set(
            name,
            if knob.min > 0.0 {
                knob.min * (knob.max / knob.min).powf(at)
            } else {
                knob.min + (knob.max - knob.min) * at
            },
        );
        for y in r.block(&[&gate, &[0.0; BLOCK], &gate])[0] {
            assert!(y.is_finite(), "{kind} at {sr} Hz, {set:?}: {y} at {t} s");
            for (peak, from) in peaks.iter_mut().zip([tail, 1.4]) {
                if t >= from {
                    *peak = peak.max(y.abs());
                }
            }
        }
    }
    peaks
}

/// A cable can move a knob far at every block. That must not feed the rings: the tail falls as it
/// does when the knob moves slowly. Three times the slow peak leaves room for the rings meeting in
/// other phases, and for the noise that a ring picks up at the rate of the moves; a ring that is
/// fed reaches twenty times.
fn fast_moves_do_not_feed_the_rings(name: &str, rates: &[f32]) {
    let sine = |hz: f32| move |_: usize, t: f32| 0.5 - 0.5 * (std::f32::consts::TAU * hz * t).cos();
    let square = |hz: f32| move |_: usize, t: f32| f32::from(u8::from((hz * t).fract() < 0.5));
    let alternate = |k: usize, _: f32| (k % 2) as f32;
    for kind in ["drum.rim", "drum.snap"] {
        let params = registry::info_for(kind).unwrap().params;
        let longest = params.iter().find(|q| q.name == "decay_ms").unwrap().max;
        for (set, tail) in [
            (&[][..], 0.1),
            (&[("decay_ms", longest), ("body", 1.0)][..], 0.25),
        ] {
            for &sr in rates {
                let run = |wave: &dyn Fn(usize, f32) -> f32| moved(kind, set, sr, name, wave, tail);
                let slow = [0.5, 1.0, 2.0].map(|hz| {
                    let up = sine(hz);
                    run(&up)[0].max(run(&|k, t| 1.0 - up(k, t))[0])
                });
                let slow = slow.into_iter().fold(0.0, f32::max);
                let mut fast = vec![run(&alternate)];
                for hz in [47.0, 94.0, 375.0] {
                    fast.extend([run(&sine(hz)), run(&square(hz))]);
                }
                println!("{kind} {name} {set:?} {sr} Hz: slow {slow:.6}, fast {fast:.6?}");
                for [tail, end] in fast {
                    assert!(tail <= 3.0 * slow, "{kind}: {tail}, slow {slow}");
                    assert!(end < 0.001, "{kind}: {end} at the end");
                }
            }
        }
    }
}

#[test]
fn a_fast_moving_tune_does_not_feed_the_rings() {
    fast_moves_do_not_feed_the_rings("tune_hz", &[44100.0, 48000.0, 96000.0, 192000.0]);
}

#[test]
fn other_fast_moving_knobs_do_not_feed_the_rings() {
    for name in ["decay_ms", "body", "tone"] {
        fast_moves_do_not_feed_the_rings(name, &[48000.0]);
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
fn a_carried_hit_goes_on() {
    for kind in ["drum.rim", "drum.snap"] {
        let x = hits(&mut Rig::new(kind, &[], SR), &[0], 4800);
        let mut old = Rig::new(kind, &[], SR);
        hits(&mut old, &[0], 128);
        let mut new = Rig::new(kind, &[], SR);
        new.m.carry_from(&*old.m);
        assert_eq!(hits(&mut new, &[], 4672), x[128..], "{kind}");
    }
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
