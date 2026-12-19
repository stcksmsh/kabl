//! `lfo`'s PUMP shape on the tempo jack against the clock-retriggered `env.adsr` pumps of the
//! factory presets it replaces: the same curve, sample for sample, after the first beat.

use kabl_modules::builtins::{Clock, ClockDiv, EnvAdsr, Lfo, Tempo, Transport};
use kabl_modules::module::{QualityConfig, QualityTier};
use kabl_modules::{Module, ProcessIo, Signal};

const SR: f32 = 48000.0;
const BLOCK: usize = 64;
const Q: QualityConfig = QualityConfig {
    tier: QualityTier::Live,
};
const PUMP: f32 = 5.0;

/// A preset's pump: its env.adsr (attack ms, decay ms, sustain, release ms), the clock.div
/// division feeding it (1 = the clock's gate direct), and the clock's swing in %.
struct Pump {
    preset: &'static str,
    adsr: [f32; 4],
    div: u32,
    swing: f32,
}

/// From `patches/presets/<preset>/checkpoint.json`.
const PUMPS: [Pump; 7] = [
    Pump {
        preset: "afterglow",
        adsr: [3.0, 100.0, 1.0, 12.0],
        div: 1,
        swing: 0.0,
    },
    Pump {
        preset: "waiting-room",
        adsr: [3.0, 100.0, 1.0, 12.0],
        div: 1,
        swing: 0.0,
    },
    Pump {
        preset: "pump-house",
        adsr: [1.0, 159.09491, 0.0, 50.0],
        div: 4,
        swing: 0.0,
    },
    Pump {
        preset: "rail-yard",
        adsr: [3.0, 200.0, 0.0, 37.075348],
        div: 4,
        swing: 20.0,
    },
    Pump {
        preset: "steel-toe",
        adsr: [3.0, 200.0, 0.0, 29.593302],
        div: 4,
        swing: 25.0,
    },
    Pump {
        preset: "turnstile",
        adsr: [1.0, 140.0, 0.0, 50.0],
        div: 4,
        swing: 25.0,
    },
    Pump {
        preset: "vox-chop",
        adsr: [2.0, 110.0, 0.0, 30.0],
        div: 2,
        swing: 0.0,
    },
];

fn prepared<M: Module>(mut m: M) -> M {
    m.prepare(SR, BLOCK, &Q);
    m
}

/// The engine's tempo source for a swung patch clock: its position with the swing taken out.
fn unswung_beats(position: f64, swing_pct: f64) -> f64 {
    let s = (swing_pct / 200.0).clamp(0.0, 0.5);
    let pair = (position / 2.0).floor() * 2.0;
    let w = position - pair;
    let t = if w < 1.0 {
        w * (1.0 + s)
    } else {
        1.0 + s + (w - 1.0) * (1.0 - s)
    };
    (pair + t) / 4.0
}

/// The largest |env - pump| after the first beat, over four beats, and the envelope's peak.
fn max_diff(p: &Pump, bpm: f32) -> (f32, f32) {
    let (mut clock, mut div, mut env) = (
        prepared(Clock::new()),
        prepared(ClockDiv::new()),
        prepared(EnvAdsr::new()),
    );
    let (mut tempo, mut lfo) = (prepared(Tempo::default()), prepared(Lfo::new()));
    clock.command(Transport::Restart);
    // The cycle is `div` 16ths; a swung clock's first pulse of a pair, the one a divider by
    // an even number passes, is high for half of its stretched length.
    let sync = match p.div {
        1 => 1.0,
        2 => 2.0,
        _ => 3.0,
    };
    let gate = 0.5 * (1.0 + p.swing / 200.0);
    let [a, d, s, r] = p.adsr;
    let lfo_params = [1.0, PUMP, sync, 0.0, a, d, s, r, gate].map(Signal::Scalar);
    let env_params = [a, d, s, r, 0.0].map(Signal::Scalar);
    let beat_len = (60.0 / bpm * SR) as usize;
    let (mut worst, mut peak) = (0.0f32, 0.0f32);
    for blk in 0..5 * beat_len / BLOCK {
        tempo.follow(Some((
            unswung_beats(clock.position(), p.swing as f64),
            bpm as f64,
            clock.running(),
        )));
        let (mut g, mut rst) = ([0f32; BLOCK], [0f32; BLOCK]);
        let mut outs: [&mut [f32]; 2] = [&mut g, &mut rst];
        let clock_params = [Signal::Scalar(bpm), Signal::Scalar(p.swing)];
        clock.process(&mut ProcessIo::new(&[], &mut outs, &clock_params, BLOCK));
        let mut divided = [0f32; BLOCK];
        let mut outs: [&mut [f32]; 1] = [&mut divided];
        div.process(&mut ProcessIo::new(
            &[Signal::Buffer(&g), Signal::Buffer(&rst)],
            &mut outs,
            &[Signal::Scalar(p.div as f32)],
            BLOCK,
        ));
        let env_gate = if p.div == 1 { &g } else { &divided };
        let mut e = [0f32; BLOCK];
        let mut outs: [&mut [f32]; 1] = [&mut e];
        env.process(&mut ProcessIo::new(
            &[Signal::Buffer(env_gate)],
            &mut outs,
            &env_params,
            BLOCK,
        ));

        let (mut bpm_out, mut beat) = ([0f32; BLOCK], [0f32; BLOCK]);
        let mut outs: [&mut [f32]; 2] = [&mut bpm_out, &mut beat];
        tempo.process(&mut ProcessIo::new(&[], &mut outs, &[], BLOCK));
        let mut l = [0f32; BLOCK];
        let mut outs: [&mut [f32]; 1] = [&mut l];
        lfo.process(&mut ProcessIo::new(
            &[
                Signal::Scalar(0.0),
                Signal::Scalar(0.0),
                Signal::Buffer(&beat),
            ],
            &mut outs,
            &lfo_params,
            BLOCK,
        ));
        if blk * BLOCK < beat_len {
            continue;
        }
        for i in 0..BLOCK {
            worst = worst.max((e[i] - l[i]).abs());
            peak = peak.max(e[i]);
        }
    }
    (worst, peak)
}

#[test]
fn the_pump_shape_on_the_tempo_jack_matches_each_preset_pump() {
    for p in &PUMPS {
        for bpm in [120.0f32, 93.0] {
            let (d, peak) = max_diff(p, bpm);
            assert!(
                peak > 0.9,
                "{} at {bpm} bpm: the envelope never pumped",
                p.preset
            );
            println!("{} at {bpm} bpm: max |env - lfo| = {d:.2e}", p.preset);
            assert!(d <= 1e-3, "{} at {bpm} bpm: {d}", p.preset);
        }
    }
}

/// A gate as long as the cycle never falls, yet every cycle start still retriggers the pump.
#[test]
fn a_gate_spanning_the_whole_cycle_still_retriggers() {
    let (mut tempo, mut lfo) = (prepared(Tempo::default()), prepared(Lfo::new()));
    tempo.follow(Some((0.0, 120.0, false)));
    // 1/16 cycles, gate 16 16ths, decaying to 0 within the cycle.
    let params = [1.0, PUMP, 1.0, 0.0, 1.0, 20.0, 0.0, 50.0, 16.0].map(Signal::Scalar);
    let mut rises = 0;
    let mut prev = 0.0f32;
    // Two beats: eight 16ths.
    for _ in 0..SR as usize / BLOCK {
        let (mut bpm_out, mut beat) = ([0f32; BLOCK], [0f32; BLOCK]);
        let mut outs: [&mut [f32]; 2] = [&mut bpm_out, &mut beat];
        tempo.process(&mut ProcessIo::new(&[], &mut outs, &[], BLOCK));
        let mut l = [0f32; BLOCK];
        let mut outs: [&mut [f32]; 1] = [&mut l];
        lfo.process(&mut ProcessIo::new(
            &[
                Signal::Scalar(0.0),
                Signal::Scalar(0.0),
                Signal::Buffer(&beat),
            ],
            &mut outs,
            &params,
            BLOCK,
        ));
        for &v in &l {
            assert!((0.0..=1.0).contains(&v), "unipolar: {v}");
            if v > 0.5 && prev <= 0.5 {
                rises += 1;
            }
            prev = v;
        }
    }
    assert_eq!(rises, 8);
}
