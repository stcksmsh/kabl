//! `drum.rim` and `drum.snap`: a default hit inside its windows, and every knob does something.
//! `-- --nocapture` prints the numbers.

mod common;

use common::{centroid, check_voice, fall_ms, rms, Rig, SR};

/// Half the window of `centroid`.
const HIT: usize = 2048;

/// 1 s of a hit at sample `HIT`, at velocity 0.
fn hit(kind: &str, set: &[(&str, f32)]) -> Vec<f32> {
    Rig::new(kind, set, SR).render(SR as usize, 0, |k, t| {
        f32::from(u8::from(k == 0 && (HIT..HIT + 480).contains(&t)))
    })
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
    check_voice("drum.snap", 0.45..0.90, 35.0..110.0, 0.0..SR as f64);
    let c = centroid(&hit("drum.snap", &[]));
    println!("centroid on the hit {c:.0} Hz");
    assert!((1800.0..4500.0).contains(&c), "centroid {c} Hz");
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
    // hit of a pair comes 5 ms after the first, inside the 9 ms wait.
    let pairs: Vec<usize> = (0..20).map(|i| i * 4800).collect();
    let at: Vec<usize> = pairs.iter().flat_map(|&p| [p, p + 240]).collect();
    let mut r = Rig::new("drum.snap", &[("body", 0.0), ("decay_ms", 30.0)], SR);
    let x = hits(&mut r, &at, 20 * 4800);
    // 9.5 to 13.5 ms after each hit: only the second one has a burst there.
    let [cancelled, played] = [456, 240 + 456].map(|from| {
        let parts: Vec<f32> = pairs
            .iter()
            .flat_map(|p| x[p + from..p + from + 192].to_vec())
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
    // Four blocks, 5.3 ms: the second burst is still to come.
    hits(&mut old, &[0], 256);
    let mut new = Rig::new("drum.snap", &[], SR);
    new.m.carry_from(&*old.m);
    assert_eq!(hits(&mut new, &[], 4544), x[256..]);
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
