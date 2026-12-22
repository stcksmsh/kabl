//! The drum measurement helpers of `common`: right on a known signal, and the five voices inside
//! windows around their own numbers. `-- --nocapture` prints them.

mod common;

use common::{centroid, check_voice, fall_ms, SR};

#[test]
fn measures_agree_with_a_known_decaying_sine() {
    let x: Vec<f32> = (0..SR as usize)
        .map(|i| {
            let t = i as f32 / SR;
            // 60 dB down after 300 ms.
            (std::f32::consts::TAU * 1000.0 * t).sin() * 10f32.powf(-3.0 * t / 0.3)
        })
        .collect();
    let (c, f) = (centroid(&x), fall_ms(&x, 40.0));
    assert!((c - 1000.0).abs() < 20.0, "centroid {c} Hz");
    assert!((f - 200.0).abs() < 10.0, "fall40 {f} ms");
}

#[test]
fn the_five_voices_measure_as_they_did() {
    check_voice("drum.kick", 0.67..0.75, 320.0..360.0, 52.0..62.0);
    check_voice("drum.snare", 0.67..0.75, 165.0..195.0, 10_000.0..12_000.0);
    check_voice("drum.clap", 0.69..0.77, 155.0..185.0, 1900.0..2300.0);
    check_voice("drum.hat", 0.57..0.64, 30.0..50.0, 8800.0..10_500.0);
    check_voice("drum.tom", 0.67..0.74, 265.0..295.0, 137.0..161.0);
}
