//! `drum.pad` on its own: which notes and gates fire which output, the mask chain, bad inputs,
//! a graph swap, block sizes and no allocation on the audio path. The engine's side (note and
//! wheel delivery, driving a voice) is in `crates/engine/tests/drum_pad.rs`.

#[cfg(debug_assertions)]
use assert_no_alloc::{assert_no_alloc, AllocDisabler};
#[cfg(not(debug_assertions))]
fn assert_no_alloc<T>(f: impl FnOnce() -> T) -> T {
    f()
}
use kabl_modules::builtins::DrumPad;
use kabl_modules::{
    registry, Module, PortDirection, ProcessIo, QualityConfig, QualityTier, Signal,
};

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

/// The 10 ms pulse at the 48 kHz a fresh module assumes.
const PULSE: usize = 480;

// Inputs, then outputs, in port order.
const GATE: usize = 0;
const PITCH: usize = 1;
const OPEN: usize = 2;
const VELOCITY: usize = 3;
const ACCENT: usize = 4;
const MASK: usize = 5;
const OUT_GATE: usize = 0;
const OUT_OPEN: usize = 1;
const OUT_VELOCITY: usize = 2;
const OUT_ACCENT: usize = 3;
const OUT_WHEEL: usize = 4;
const OUT_PITCH: usize = 5;
const OUT_MASK: usize = 6;

struct Pad {
    m: DrumPad,
    params: Vec<f32>,
}

impl Pad {
    fn new(set: &[(&str, f32)]) -> Pad {
        let m = DrumPad::new();
        let info = m.info().params;
        let mut params: Vec<f32> = info.iter().map(|p| p.default).collect();
        for &(name, v) in set {
            params[info.iter().position(|p| p.name == name).unwrap()] = v;
        }
        Pad { m, params }
    }

    /// Renders `len` samples in blocks of `block`; jacks not in `patched` are a held 0.
    fn run(&mut self, patched: &[(usize, &[f32])], len: usize, block: usize) -> Vec<Vec<f32>> {
        let mut out = vec![vec![0f32; len]; 7];
        let ps: Vec<Signal> = self.params.iter().map(|&v| Signal::Scalar(v)).collect();
        for t in (0..len).step_by(block) {
            let n = block.min(len - t);
            let mut ins = [Signal::Scalar(0.0); 6];
            for &(k, x) in patched {
                ins[k] = Signal::Buffer(&x[t..t + n]);
            }
            let mut refs: Vec<&mut [f32]> = out.iter_mut().map(|b| &mut b[t..t + n]).collect();
            self.m.process(&mut ProcessIo::new(&ins, &mut refs, &ps, n));
        }
        out
    }
}

/// Samples where `x` rises through 0.5.
fn edges(x: &[f32]) -> Vec<usize> {
    (0..x.len())
        .filter(|&i| x[i] > 0.5 && (i == 0 || x[i - 1] <= 0.5))
        .collect()
}

/// `len` samples at `level` from each of `at`, 20 long, 0 elsewhere.
fn gate(len: usize, at: &[usize], level: f32) -> Vec<f32> {
    let mut g = vec![0.0; len];
    for &a in at {
        g[a..(a + 20).min(len)].fill(level);
    }
    g
}

fn bits(out: &[Vec<f32>]) -> Vec<Vec<u32>> {
    out.iter()
        .map(|b| b.iter().map(|v| v.to_bits()).collect())
        .collect()
}

#[test]
fn the_registry_builds_a_pad_and_describes_its_ports() {
    let info = registry::info_for("drum.pad").unwrap();
    assert_eq!(registry::create("drum.pad").unwrap().info().kind, info.kind);
    let names = |d| -> Vec<&str> {
        let ports = info.ports.iter().filter(|p| p.direction == d);
        ports.map(|p| p.name).collect()
    };
    assert_eq!(
        names(PortDirection::Input),
        ["gate", "pitch", "open", "velocity", "accent", "mask"]
    );
    assert_eq!(
        names(PortDirection::Output),
        ["gate", "open", "velocity", "accent", "wheel", "pitch", "mask"]
    );
}

#[test]
fn the_note_picks_closed_pedal_or_open() {
    let hat = [("note", 42.0), ("pedal", 44.0), ("open", 46.0)];
    for note in 0..128u8 {
        let (closed, open) = (matches!(note, 42 | 44), note == 46);
        for warm in [false, true] {
            let mut p = Pad::new(&hat);
            if warm {
                p.run(&[], 64, 64);
            }
            p.m.note_on(5, note, 100);
            let o = p.run(&[], 64, 64);
            let at = |hit: bool| if hit { vec![5] } else { vec![] };
            assert_eq!(edges(&o[OUT_GATE]), at(closed), "note {note}");
            assert_eq!(edges(&o[OUT_OPEN]), at(open), "note {note}");
            let v = if closed || open { 100.0 / 127.0 } else { 0.0 };
            assert_eq!(o[OUT_VELOCITY][63], v, "note {note}");
        }
    }
}

#[test]
fn a_deaf_pad_ignores_midi_but_not_its_jacks() {
    let mut p = Pad::new(&[("listen", 0.0)]);
    p.m.note_on(5, 60, 100);
    let o = p.run(&[(GATE, &gate(64, &[30], 1.0))], 64, 64);
    assert_eq!(edges(&o[OUT_GATE]), [30]);
}

#[test]
fn a_patched_pitch_filters_the_gate() {
    let hat = [("note", 36.0), ("pedal", 38.0), ("open", 40.0)];
    let g = gate(64, &[5], 1.0);
    // Semitones from note 60, and the output that fires.
    let cases = [
        (-24.0, Some(OUT_GATE)),
        (-24.4, Some(OUT_GATE)),
        (-22.0, Some(OUT_GATE)),
        (-20.0, Some(OUT_OPEN)),
        (-23.0, None),
        (0.0, None),
        (f32::NAN, None),
        (f32::INFINITY, None),
    ];
    for (pitch, fires) in cases {
        let o = Pad::new(&hat).run(&[(GATE, &g), (PITCH, &[pitch; 64])], 64, 64);
        for k in [OUT_GATE, OUT_OPEN] {
            let want = if fires == Some(k) { vec![5] } else { vec![] };
            assert_eq!(edges(&o[k]), want, "pitch {pitch} output {k}");
        }
    }
    // Unpatched, every edge counts. A pad without a pedal or open note has no key -1.
    assert_eq!(
        edges(&Pad::new(&hat).run(&[(GATE, &g)], 64, 64)[OUT_GATE]),
        [5]
    );
    let below = Pad::new(&[("note", 36.0)]).run(&[(GATE, &g), (PITCH, &[-61.0; 64])], 64, 64);
    assert!(edges(&below[OUT_GATE]).is_empty() && edges(&below[OUT_OPEN]).is_empty());
}

#[test]
fn the_mask_marks_each_hit_on_its_sample() {
    const LEN: usize = 1024;
    // No note: the hits come in on the gate jack.
    let hits: [(f32, Option<u8>, &[usize]); 3] = [
        (0.0, Some(36), &[10, 200, 900]),
        // The second hit comes exactly as the first one's pulse ends.
        (5.0, None, &[10, 10 + PULSE, 600]),
        // The second hit lands on the high pulse: a dip there, the edge one sample later.
        (23.0, Some(40), &[10, 300]),
    ];
    for block in [1, 7, 64] {
        let mut mask = vec![0f32; LEN];
        let mut want = vec![0f32; LEN];
        for &(index, note, at) in &hits {
            let mut p = Pad::new(&[("index", index), ("note", note.map_or(-1.0, f32::from))]);
            let mut jack = vec![0f32; LEN];
            match note {
                Some(n) => at.iter().for_each(|&t| p.m.note_on(t, n, 100)),
                None => jack = gate(LEN, at, 1.0),
            }
            let o = p.run(&[(GATE, &jack), (MASK, &mask)], LEN, block);
            for (k, &t) in at.iter().enumerate() {
                // A jack hit also dips right after the pulse, a note only on it.
                let reach = PULSE + usize::from(note.is_none());
                let high = k > 0 && t - at[k - 1] < reach;
                want[t + usize::from(high)] += 2f32.powi(index as i32);
            }
            mask = o[OUT_MASK].clone();
        }
        assert_eq!(mask, want, "blocks of {block}");
        assert_eq!(mask[10], 1.0 + 32.0 + 8_388_608.0);
        assert_eq!((mask[200], mask[201]), (0.0, 1.0));
    }
}

#[test]
fn a_jack_hit_as_the_last_pulse_ends_still_makes_an_edge() {
    for (rate, pulse) in [(48000.0, 480), (44100.0, 441)] {
        // The second pulse is one sample longer for its dip, so the third hit is on its end too.
        let at = [10, 10 + pulse, 10 + 2 * pulse + 1];
        let g = gate(2048, &at, 1.0);
        for (jack, out) in [(GATE, OUT_GATE), (OPEN, OUT_OPEN)] {
            for block in [1, 7, 64] {
                let mut p = Pad::new(&[("index", 2.0)]);
                p.m.prepare(
                    rate,
                    64,
                    &QualityConfig {
                        tier: QualityTier::Live,
                    },
                );
                let o = p.run(&[(jack, &g)], 2048, block);
                let want = [at[0], at[1] + 1, at[2] + 1];
                assert_eq!(edges(&o[out]), want, "{rate} Hz, jack {jack}");
                assert_eq!(edges(&o[OUT_MASK]), want, "{rate} Hz, jack {jack}");
                // Only the dips are low, up to the end of the last pulse.
                let high = o[out].iter().filter(|&&v| v == 1.0).count();
                assert_eq!(high, 3 * pulse, "{rate} Hz, jack {jack}");
            }
        }
    }
}

#[test]
fn both_outputs_can_fire_on_one_sample() {
    let (closed, open) = (gate(64, &[9], 0.75), gate(64, &[9], 1.0));
    let o = Pad::new(&[("index", 3.0)]).run(&[(GATE, &closed), (OPEN, &open)], 64, 64);
    assert_eq!(edges(&o[OUT_GATE]), [9]);
    assert_eq!(edges(&o[OUT_OPEN]), [9]);
    assert_eq!(o[OUT_VELOCITY][9], 0.5);
    // One pad, one bit.
    assert_eq!(o[OUT_MASK][9], 8.0);
}

#[test]
fn a_hit_takes_velocity_and_accent_on_its_sample_and_holds_them() {
    let g = gate(64, &[4, 40], 0.8);
    let ramp: Vec<f32> = (0..64).map(|i| i as f32 / 64.0).collect();
    let jacks: [(usize, &[f32]); 3] = [(GATE, &g), (VELOCITY, &ramp), (ACCENT, &ramp)];
    let o = Pad::new(&[]).run(&jacks, 64, 64);
    for k in [OUT_VELOCITY, OUT_ACCENT] {
        assert!(o[k][..4].iter().all(|&v| v == 0.0));
        assert!(o[k][4..40].iter().all(|&v| v == ramp[4]));
        assert!(o[k][40..].iter().all(|&v| v == ramp[40]));
    }
    let fixed = Pad::new(&[("velocity", 0.0)]).run(&jacks, 64, 64);
    assert_eq!((fixed[OUT_VELOCITY][4], fixed[OUT_ACCENT][4]), (1.0, 0.0));
}

#[test]
fn wheel_and_tune_reach_their_outputs() {
    let run = |note| {
        let mut p = Pad::new(&[("note", note), ("tune", -7.5)]);
        p.m.set_wheel(127);
        let full = p.run(&[], 64, 64);
        p.m.set_wheel(0);
        assert_eq!(full[OUT_PITCH], [-7.5; 64]);
        (full[OUT_WHEEL][0], p.run(&[], 64, 64)[OUT_WHEEL][0])
    };
    assert_eq!(run(-1.0), (1.0, 0.0));
    assert_eq!(run(36.0), (1.0, 1.0));
}

#[test]
fn bad_inputs_fire_nothing_and_leave_the_outputs_finite() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let x = [bad; 64];
        let all: Vec<(usize, &[f32])> = (0..6).map(|k| (k, &x[..])).collect();
        let mut p = Pad::new(&[]);
        let o = p.run(&all, 64, 64);
        assert!(edges(&o[OUT_GATE]).is_empty() && edges(&o[OUT_OPEN]).is_empty());
        // Bad values beside a good gate still give a finite hit.
        let g = gate(64, &[5], 1.0);
        let around = [(GATE, &g[..]), (VELOCITY, &x), (ACCENT, &x), (MASK, &x)];
        let hit = p.run(&around, 64, 64);
        assert_eq!(edges(&hit[OUT_GATE]), [5]);
        assert!(o.iter().chain(&hit).flatten().all(|v| v.is_finite()));
        // A bad sample inside a held gate is not a new edge.
        let mut held = vec![1.0; 64];
        held[30] = bad;
        assert_eq!(
            edges(&Pad::new(&[]).run(&[(GATE, &held)], 64, 64)[OUT_GATE]),
            [0]
        );
    }
}

#[test]
fn a_graph_swap_does_not_fire_a_held_gate_again() {
    let held = [1.0; 1024];
    let mut p = Pad::new(&[]);
    p.m.set_wheel(127);
    let before = p.run(&[(GATE, &held), (ACCENT, &held)], 64, 64);
    let mut next = Pad::new(&[]);
    next.m.carry_from(&p.m);
    let after = next.run(&[(GATE, &held)], 1024, 64);
    // The pulse runs on to its full length, once.
    let high = |x: &[f32]| x.iter().filter(|&&v| v == 1.0).count();
    assert_eq!(high(&before[OUT_GATE]) + high(&after[OUT_GATE]), PULSE);
    assert_eq!(after[OUT_GATE][0], 1.0);
    assert_eq!(after[OUT_MASK], [0.0; 1024]);
    assert_eq!((after[OUT_VELOCITY][0], after[OUT_ACCENT][0]), (1.0, 1.0));
    assert_eq!(after[OUT_WHEEL][0], 1.0);
}

/// A pad with every jack patched and more notes than its queue holds.
fn busy(block: usize) -> Vec<Vec<f32>> {
    const LEN: usize = 4096;
    let mut p = Pad::new(&[("open", 46.0), ("tune", 3.0), ("index", 4.0)]);
    p.m.set_wheel(20);
    for k in 0..40 {
        p.m.note_on(k * 97, 40 + (k % 8) as u8, 60 + k as u8);
    }
    let g = gate(LEN, &[33, 64, 700, 1500, 3000], 0.9);
    let open = gate(LEN, &[128, 700, 2000], 0.7);
    let ramp: Vec<f32> = (0..LEN).map(|i| i as f32 / LEN as f32).collect();
    let pitch: Vec<f32> = ramp.iter().map(|x| -20.0 * x).collect();
    let jacks: [(usize, &[f32]); 6] = [
        (GATE, &g),
        (PITCH, &pitch),
        (OPEN, &open),
        (VELOCITY, &ramp),
        (ACCENT, &ramp),
        (MASK, &ramp),
    ];
    p.run(&jacks, LEN, block)
}

#[test]
fn block_size_does_not_change_a_pad() {
    let whole = busy(64);
    assert!(edges(&whole[OUT_GATE]).len() > 5 && edges(&whole[OUT_OPEN]).len() > 5);
    for block in [1, 7] {
        assert!(bits(&busy(block)) == bits(&whole), "blocks of {block}");
    }
}

#[test]
fn a_pad_allocates_nothing() {
    let mut p = Pad::new(&[]);
    let x = gate(64, &[3, 40], 1.0);
    let ins = [Signal::Buffer(&x); 6];
    let ps: Vec<Signal> = p.params.iter().map(|&v| Signal::Scalar(v)).collect();
    let mut bufs = vec![vec![0f32; 64]; 7];
    let mut refs: Vec<&mut [f32]> = bufs.iter_mut().map(|b| &mut b[..]).collect();
    let mut io = ProcessIo::new(&ins, &mut refs, &ps, 64);
    assert_no_alloc(|| {
        for k in 0..50 {
            p.m.set_wheel(k);
            p.m.note_on(usize::from(k) * 3, 30 + k, 100);
            p.m.process(&mut io);
        }
    });
    assert_eq!(bufs[OUT_WHEEL][0], 49.0 / 127.0);
}
