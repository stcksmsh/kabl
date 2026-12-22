//! The cymbal and the ride: their default hits inside the windows they were designed for, every
//! knob changes the hit, and their metal is their own. `-- --nocapture` prints the numbers.

mod common;

use common::{centroid, check_voice, fall_ms, rms, spectrum, Rig, SR};
use kabl_modules::builtins::{CYMBAL_HZ, RIDE_HZ};

const CYMBAL: &str = "drum.cymbal";
const RIDE: &str = "drum.ride";

/// Six seconds that start with one full-velocity hit.
fn hit(kind: &str, set: &[(&str, f32)]) -> Vec<f32> {
    Rig::new(kind, set, SR).render(6 * SR as usize, 0, |k, t| {
        f32::from(k == 2 || (k == 0 && t < 480))
    })
}

/// The hits at the least and the most of the param `name`.
fn ends(kind: &str, name: &str) -> [Vec<f32>; 2] {
    let info = kabl_modules::registry::info_for(kind).unwrap();
    let p = info.params.iter().find(|p| p.name == name).unwrap();
    [p.min, p.max].map(|v| hit(kind, &[(name, v)]))
}

/// The strongest single line of the ring (50 to 390 ms after the hit), as a share of its power.
/// A pure tone is 1: it spreads over the window's main lobe, 4 bins to each side.
fn loudest_line(x: &[f32]) -> f64 {
    let p = spectrum(&x[2400..2400 + 16384]);
    let lines = p.windows(9).map(|w| w.iter().sum::<f64>());
    lines.fold(0.0, f64::max) / p.iter().sum::<f64>()
}

/// The share of power within 100 Hz of the ping's two tones.
fn ping_share(x: &[f32]) -> f64 {
    let p = spectrum(&x[..4096]);
    let near = |k: usize| {
        let hz = k as f64 * f64::from(SR) / 4096.0;
        [3120.0, 4710.0].iter().any(|f| (hz - f).abs() <= 100.0)
    };
    let sum: f64 = (0..p.len()).filter(|&k| near(k)).map(|k| p[k]).sum();
    sum / p.iter().sum::<f64>()
}

#[test]
fn cymbal_measures() {
    check_voice(CYMBAL, 0.45..0.90, 450.0..950.0, 5000.0..11_000.0);
    let x = hit(CYMBAL, &[]);
    let (start, late) = (centroid(&x), centroid(&x[14400..]));
    let line = loudest_line(&x);
    println!("{CYMBAL}: centroid {start:.0} Hz, {late:.0} Hz from 300 ms, loudest line {line:.3}");
    assert!(late <= 0.9 * start, "centroid {start} Hz, then {late} Hz");
    assert!(line < 0.05, "one line holds {line} of the power");
}

#[test]
fn ride_measures() {
    check_voice(RIDE, 0.40..0.90, 300.0..750.0, 3500.0..9000.0);
    let line = loudest_line(&hit(RIDE, &[]));
    println!("{RIDE}: loudest line {line:.3}");
    assert!(line < 0.08, "one line holds {line} of the power");
}

#[test]
fn hits_vary_but_stay_as_loud() {
    let gap = SR as usize / 2;
    for kind in [CYMBAL, RIDE] {
        let x = Rig::new(kind, &[], SR).render(8 * gap, 0, |k, t| {
            f32::from(k == 2 || (k == 0 && t % gap < 480))
        });
        let hits: Vec<&[f32]> = x.chunks(gap).map(|h| &h[..4800]).collect();
        let first = rms(hits[0]);
        for h in &hits[1..] {
            let diff: Vec<f32> = h.iter().zip(hits[0]).map(|(a, b)| a - b).collect();
            let (level, d) = (rms(h) / first, rms(&diff) / first);
            println!("{kind}: level {level:.2} and RMS difference {d:.2} of the first hit");
            assert!((0.8..1.25).contains(&level), "{kind}: level {level}");
            assert!(d > 0.05, "{kind}: difference {d}");
        }
    }
}

#[test]
fn cymbal_and_ride_knobs_change_the_hit() {
    let mut bad = Vec::new();
    let mut check = |what: &str, got: f64, least: f64| {
        println!("{what}: {got:.2} (at least {least})");
        if got < least {
            bad.push(format!("{what}: {got:.2}, needs {least}"));
        }
    };
    for kind in [CYMBAL, RIDE] {
        let [lo, hi] = ends(kind, "decay_ms").map(|x| f64::from(fall_ms(&x, 40.0)));
        check(&format!("{kind} decay_ms fall40 ratio"), hi / lo, 2.0);
    }
    let [lo, hi] = ends(CYMBAL, "tone").map(|x| centroid(&x));
    check("drum.cymbal tone centroid ratio", hi / lo, 1.2);
    let [lo, hi] = ends(RIDE, "ping").map(|x| ping_share(&x));
    check("drum.ride ping share ratio", hi / lo, 2.0);
    for (kind, name) in [
        (CYMBAL, "wash"),
        (CYMBAL, "tune_st"),
        (RIDE, "tune_st"),
        (RIDE, "tone"),
    ] {
        let [lo, hi] = ends(kind, name);
        let diff: Vec<f32> = lo.iter().zip(&hi).map(|(a, b)| a - b).collect();
        let d = rms(&diff) / rms(&lo);
        check(&format!("{kind} {name} RMS difference"), f64::from(d), 0.05);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn metal_sets_are_our_own() {
    // The six frequencies of `drum.hat`, which come from a circuit.
    let hat = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];
    let apart = |a: &[f32], b: &[f32]| {
        for x in a {
            for y in b {
                assert!((x / y - 1.0).abs() > 0.01, "{x} Hz is within 1 % of {y} Hz");
            }
        }
    };
    apart(&CYMBAL_HZ, &hat);
    apart(&RIDE_HZ, &hat);
    apart(&CYMBAL_HZ, &RIDE_HZ);
}
