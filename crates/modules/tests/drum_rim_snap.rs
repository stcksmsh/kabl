//! `drum.rim` and `drum.snap`: a default hit inside its windows, and every knob does something.
//! `-- --nocapture` prints the numbers.

mod common;

use common::{centroid, check_voice, fall_ms, rms, Rig, SR};
use std::ops::Range;

/// Half the window of `centroid`.
const HIT: usize = 2048;

/// 1 s of a full-velocity hit at sample `HIT`.
fn hit(kind: &str, set: &[(&str, f32)]) -> Vec<f32> {
    Rig::new(kind, set, SR).render(SR as usize, 0, |k, t| {
        f32::from(u8::from(k == 0 && (HIT..HIT + 480).contains(&t)))
    })
}

/// `check_voice`, with the centroid measured here. These voices are mostly gone by the centre of
/// its window, so the slice starts 2048 samples before the gate and the centre falls on the hit.
fn measures(kind: &str, fall40_in: Range<f32>, centroid_in: Range<f64>) {
    check_voice(kind, 0.45..0.90, fall40_in, 0.0..SR as f64);
    let c = centroid(&hit(kind, &[]));
    println!("{kind}: centroid on the hit {c:.0} Hz");
    assert!(centroid_in.contains(&c), "{kind}: centroid {c} Hz");
}

#[test]
fn rim_measures() {
    measures("drum.rim", 20.0..50.0, 900.0..2600.0);
}

#[test]
fn snap_measures() {
    measures("drum.snap", 35.0..110.0, 1800.0..4500.0);
}

#[test]
fn rim_and_snap_knobs_change_the_hit() {
    for (kind, tune, decay, others) in [
        (
            "drum.rim",
            [300.0, 2500.0],
            [10.0, 300.0],
            &[("tick", 1.0), ("tone", 1.0), ("drive_db", 30.0)][..],
        ),
        (
            "drum.snap",
            [800.0, 4000.0],
            [30.0, 500.0],
            &[("body", 1.0), ("tone", 1.0)],
        ),
    ] {
        let [lo, hi] = tune.map(|v| centroid(&hit(kind, &[("tune_hz", v)])));
        println!("{kind} tune_hz: centroid {lo:.0} to {hi:.0} Hz");
        assert!(hi >= 1.5 * lo, "{kind} tune_hz: {lo} to {hi} Hz");
        let [lo, hi] = decay.map(|v| fall_ms(&hit(kind, &[("decay_ms", v)])[HIT..], 40.0));
        println!("{kind} decay_ms: fall40 {lo} to {hi} ms");
        assert!(hi >= 2.0 * lo, "{kind} decay_ms: {lo} to {hi} ms");
        for &(name, max) in others {
            let (a, b) = (hit(kind, &[(name, 0.0)]), hit(kind, &[(name, max)]));
            let d: Vec<f32> = a.iter().zip(&b).map(|(a, b)| a - b).collect();
            let change = rms(&d) / rms(&a);
            println!("{kind} {name}: {:.0} % RMS difference", 100.0 * change);
            assert!(change >= 0.05, "{kind} {name}: {change}");
        }
    }
}
