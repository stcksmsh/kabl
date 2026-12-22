//! The shaker and the cowbell: their default hits inside the windows they were designed for, and
//! every knob changes the hit. `-- --nocapture` prints the numbers.

mod common;

use common::{centroid, check_voice, fall_ms, peak, rms, Rig, SR};
use kabl_modules::builtins::shaker_curve;

/// The gate's sample. `centroid` weighs the 4096 samples it is given under a window that peaks
/// in the middle, by which time a hit this short has mostly died: a slice that starts 2048
/// samples before the gate puts the middle on the hit.
const HIT: usize = 2048;

/// Two seconds of one full-velocity hit at `HIT`.
fn hit(kind: &str, set: &[(&str, f32)]) -> Vec<f32> {
    Rig::new(kind, set, SR).render(2 * SR as usize, 0, |k, t| {
        f32::from(k == 2 || (k == 0 && (HIT..HIT + 480).contains(&t)))
    })
}

/// The start (ms after the gate) of the loudest 5 ms frame.
fn loudest_ms(x: &[f32]) -> f32 {
    let frames: Vec<f32> = x[HIT..].chunks(240).map(rms).collect();
    let top = (0..frames.len()).max_by(|&a, &b| frames[a].total_cmp(&frames[b]));
    top.unwrap() as f32 * 5.0
}

#[test]
fn shaker_measures() {
    check_voice("drum.shaker", 0.40..0.90, 40.0..90.0, 5500.0..10_500.0);
    let x = hit("drum.shaker", &[]);
    let top = peak(&x);
    let at = x.iter().position(|v| v.abs() == top).unwrap() - HIT;
    let (ms, mean) = (at as f32 / SR * 1000.0, centroid(&x));
    println!("drum.shaker: peak at {ms:.1} ms, centroid on the hit {mean:.0} Hz");
    assert!((6.0..=25.0).contains(&ms), "peak at {ms} ms");
    assert!((5500.0..=10_500.0).contains(&mean), "centroid {mean} Hz");
}

#[test]
fn the_shaker_curve_rises_over_attack_and_falls_60_db_over_decay() {
    for (attack, decay) in [(1.0, 20.0), (12.0, 90.0), (60.0, 400.0)] {
        let at = |ms: f32| shaker_curve(attack, decay, ms * 0.001);
        assert!((at(0.0) - 0.05).abs() < 1e-3, "starts at {}", at(0.0));
        assert!((at(attack) - 1.0).abs() < 1e-3, "tops at {}", at(attack));
        let end = at(attack + decay);
        assert!((end - 1e-3).abs() < 1e-5, "{decay} ms: ends at {end}");
    }
}

#[test]
fn cowbell_measures() {
    check_voice("drum.cowbell", 0.45..0.90, 100.0..230.0, 800.0..3000.0);
    let mean = centroid(&hit("drum.cowbell", &[]));
    println!("drum.cowbell: centroid on the hit {mean:.0} Hz");
    assert!((800.0..=3000.0).contains(&mean), "centroid {mean} Hz");
}

#[test]
fn shaker_and_cowbell_knobs_change_the_hit() {
    let ends = |kind: &str, name: &str| {
        let info = kabl_modules::registry::info_for(kind).unwrap();
        let p = info.params.iter().find(|p| p.name == name).unwrap();
        [p.min, p.max].map(|v| hit(kind, &[(name, v)]))
    };
    let mut bad = Vec::new();
    let mut check = |what: &str, got: f64, least: f64| {
        println!("{what}: {got:.2} (at least {least})");
        if got < least {
            bad.push(format!("{what}: {got:.2}, needs {least}"));
        }
    };

    let [lo, hi] = ends("drum.cowbell", "tune_hz");
    check(
        "cowbell tune_hz centroid ratio",
        centroid(&hi) / centroid(&lo),
        1.5,
    );
    let [lo, hi] = ends("drum.shaker", "tone");
    check(
        "shaker tone centroid ratio",
        centroid(&hi) / centroid(&lo),
        1.25,
    );
    for kind in ["drum.shaker", "drum.cowbell"] {
        let [lo, hi] = ends(kind, "decay_ms").map(|x| f64::from(fall_ms(&x[HIT..], 40.0)));
        check(&format!("{kind} decay_ms fall40 ratio"), hi / lo, 2.0);
    }
    let [lo, hi] = ends("drum.shaker", "attack_ms").map(|x| f64::from(loudest_ms(&x)));
    check("shaker attack_ms loudest frame moves (ms)", hi - lo, 20.0);
    for (kind, name) in [
        ("drum.shaker", "grain"),
        ("drum.cowbell", "tone"),
        ("drum.cowbell", "drive_db"),
    ] {
        let [lo, hi] = ends(kind, name);
        let diff: Vec<f32> = lo.iter().zip(&hi).map(|(a, b)| a - b).collect();
        let d = rms(&diff) / rms(&lo);
        check(&format!("{kind} {name} RMS difference"), f64::from(d), 0.05);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
