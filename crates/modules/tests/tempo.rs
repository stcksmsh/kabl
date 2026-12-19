//! `tempo`: the read-only tempo input, and `lfo` / `delay` locked to it through their tempo
//! jacks, compared with today's clock-gate path.

use kabl_modules::builtins::{Clock, Delay, DelayLock, Lfo, LfoSync, Tempo, Transport};
use kabl_modules::info::{PortDirection, PortType};
use kabl_modules::module::{QualityConfig, QualityTier};
use kabl_modules::view::ModuleView;
use kabl_modules::{registry, Module, ProcessIo, Signal};

const SR: f32 = 48000.0;
const BLOCK: usize = 64;
const Q: QualityConfig = QualityConfig {
    tier: QualityTier::Live,
};
const SAW: f32 = 2.0;
const SINE: f32 = 0.0;

fn clock() -> Clock {
    let mut c = Clock::new();
    c.prepare(SR, BLOCK, &Q);
    c
}

fn tempo() -> Tempo {
    let mut t = Tempo::default();
    t.prepare(SR, BLOCK, &Q);
    t
}

/// One block of the clock: (gate, reset).
fn clock_block(c: &mut Clock, bpm: f32) -> ([f32; BLOCK], [f32; BLOCK]) {
    let (mut gate, mut reset) = ([0f32; BLOCK], [0f32; BLOCK]);
    let mut outs: [&mut [f32]; 2] = [&mut gate, &mut reset];
    c.process(&mut ProcessIo::new(
        &[],
        &mut outs,
        &[Signal::Scalar(bpm)],
        BLOCK,
    ));
    (gate, reset)
}

/// One block of the tempo module: (bpm, beat).
fn tempo_block(t: &mut Tempo) -> ([f32; BLOCK], [f32; BLOCK]) {
    let (mut bpm, mut beat) = ([0f32; BLOCK], [0f32; BLOCK]);
    let mut outs: [&mut [f32]; 2] = [&mut bpm, &mut beat];
    t.process(&mut ProcessIo::new(&[], &mut outs, &[], BLOCK));
    (bpm, beat)
}

/// What the engine hands the tempo module from a free-running patch clock (no swing).
fn from_clock(c: &Clock, bpm: f32) -> Option<(f64, f64, bool)> {
    Some((c.position() / 4.0, bpm as f64, c.running()))
}

#[test]
fn bpm_follows_the_patch_clock_the_host_or_defaults_to_120() {
    let mut t = tempo();
    let c = clock();
    t.follow(from_clock(&c, 97.0));
    assert!(tempo_block(&mut t).0.iter().all(|&v| v == 97.0));

    // Hosted: the host's tempo, and the beat ramp starts where the host is.
    t.follow(Some((3.25, 140.0, true)));
    let (bpm, beat) = tempo_block(&mut t);
    assert!(bpm.iter().all(|&v| v == 140.0));
    assert!((beat[0] - 0.25).abs() < 1e-6, "{}", beat[0]);

    // Neither.
    t.follow(None);
    assert!(tempo_block(&mut t).0.iter().all(|&v| v == 120.0));
    let mut fresh = tempo();
    assert!(tempo_block(&mut fresh).0.iter().all(|&v| v == 120.0));
}

/// The ramp, left to itself, against the clock's own pulses: every clock pulse starts on a
/// 16th of the ramp, for ten seconds, at two tempos.
#[test]
fn the_beat_ramp_stays_on_the_clock_over_ten_seconds() {
    for bpm in [120.0f32, 97.0] {
        let (mut c, mut t) = (clock(), tempo());
        // Stopped source: the ramp free-runs at its tempo from beat 0, as the clock does.
        t.follow(Some((0.0, bpm as f64, false)));
        let inc16 = bpm as f64 / 60.0 * 4.0 / SR as f64;
        let mut edges = 0;
        let (mut prev_gate, mut prev_beat) = (0.0, 0.0);
        for b in 0..(10 * SR as usize) / BLOCK {
            let (gate, _) = clock_block(&mut c, bpm);
            let (_, beat) = tempo_block(&mut t);
            for i in 0..BLOCK {
                // The ramp only rises, except where it falls back on the beat.
                assert!(beat[i] >= prev_beat || prev_beat - beat[i] > 0.99);
                if gate[i] > 0.0 && prev_gate == 0.0 {
                    let q = beat[i] as f64 * 4.0;
                    let off = (q - q.round()).abs();
                    assert!(off <= inc16 + 1e-5, "bpm {bpm} block {b} sample {i}: {q}");
                    edges += 1;
                }
                (prev_gate, prev_beat) = (gate[i], beat[i]);
            }
        }
        assert!(edges as f32 >= 10.0 * bpm / 60.0 * 4.0 - 1.0);
    }
}

/// Fed every block from a running clock's position, as the engine does: the ramp equals the
/// clock's phase at every block start, at two tempos.
#[test]
fn the_beat_ramp_follows_the_clock_position() {
    for bpm in [120.0f32, 133.0] {
        let (mut c, mut t) = (clock(), tempo());
        for b in 0..(5 * SR as usize) / BLOCK {
            t.follow(from_clock(&c, bpm));
            let want = (c.position() / 4.0).rem_euclid(1.0);
            clock_block(&mut c, bpm);
            let (_, beat) = tempo_block(&mut t);
            let d = (beat[0] as f64 - want).abs();
            assert!(
                d.min(1.0 - d) < 1e-5,
                "bpm {bpm} block {b}: {} vs {want}",
                beat[0]
            );
            // The last sample is one step short of where the clock is at the next block start,
            // so a ramp that drifts from the clock inside the block fails here.
            let last = beat[beat.len() - 1] as f64;
            let want_last = (c.position() / 4.0 - bpm as f64 / 60.0 / SR as f64).rem_euclid(1.0);
            let d = (last - want_last).abs();
            assert!(
                d.min(1.0 - d) < 1e-4,
                "bpm {bpm} block {b} end: {last} vs {want_last}"
            );
        }
    }
}

#[test]
fn a_stopped_host_keeps_the_tempo_and_the_ramp_runs_on() {
    let mut t = tempo();
    t.follow(Some((1.5, 120.0, true)));
    tempo_block(&mut t);
    let at = t.beats();
    // Stopped at another position: the ramp ignores it and keeps moving at 120 bpm.
    for _ in 0..100 {
        t.follow(Some((7.0, 120.0, false)));
        let (bpm, _) = tempo_block(&mut t);
        assert_eq!(bpm[0], 120.0);
    }
    let want = at + 100.0 * BLOCK as f64 * 2.0 / SR as f64;
    assert!((t.beats() - want).abs() < 1e-9, "{} vs {want}", t.beats());
    // Playing again: it lands on the host's position.
    t.follow(Some((9.75, 120.0, true)));
    let (_, beat) = tempo_block(&mut t);
    assert!((beat[0] - 0.75).abs() < 1e-6);
}

#[test]
fn it_has_no_gates_no_inputs_and_no_params() {
    let info = registry::info_for("tempo").expect("registered");
    assert!(registry::create("tempo").is_some());
    assert!(info.params.is_empty(), "a param could set the tempo");
    assert!(info
        .ports
        .iter()
        .all(|p| p.direction == PortDirection::Output && p.port_type != PortType::Gate));
    let names: Vec<_> = info.ports.iter().map(|p| p.name).collect();
    assert_eq!(names, ["bpm", "beat"]);
}

// --- lfo -------------------------------------------------------------------------------------

/// rate, waveform, sync, phase.
fn lfo_block(l: &mut Lfo, ins: &[Signal], params: [f32; 4]) -> [f32; BLOCK] {
    let params = params.map(Signal::Scalar);
    let mut o = [0f32; BLOCK];
    let mut outs: [&mut [f32]; 1] = [&mut o];
    l.process(&mut ProcessIo::new(ins, &mut outs, &params, BLOCK));
    o
}

fn lfo() -> Lfo {
    let mut l = Lfo::new();
    l.prepare(SR, BLOCK, &Q);
    l
}

fn lfo_phase(l: &Lfo) -> f32 {
    let mut v = ModuleView::default();
    l.view(&mut v);
    v.position
}

/// Locked from a clock (gate and reset, after a Restart) and from the tempo module's beat
/// ramp: the same wave at the same phase after the first beat.
#[test]
fn lfo_on_the_tempo_jack_matches_the_clock_path() {
    for bpm in [120.0f32, 100.0] {
        for (sync, ticks) in [(3.0, 4.0), (4.0, 8.0)] {
            for wf in [SAW, SINE] {
                // The synced rate, so the clock path has nothing to glide.
                let rate = bpm / 60.0 * 4.0 / ticks;
                let params = [rate, wf, sync, 0.0];
                let (mut c, mut t) = (clock(), tempo());
                let (mut a, mut b) = (lfo(), lfo());
                c.command(Transport::Restart);
                let beat_len = (60.0 / bpm * SR) as usize;
                for blk in 0..(6 * SR as usize) / BLOCK {
                    t.follow(from_clock(&c, bpm));
                    let (gate, reset) = clock_block(&mut c, bpm);
                    let (_, beat) = tempo_block(&mut t);
                    let oa = lfo_block(
                        &mut a,
                        &[Signal::Buffer(&gate), Signal::Buffer(&reset)],
                        params,
                    );
                    let ob = lfo_block(
                        &mut b,
                        &[
                            Signal::Scalar(0.0),
                            Signal::Scalar(0.0),
                            Signal::Buffer(&beat),
                        ],
                        params,
                    );
                    if blk * BLOCK < beat_len {
                        continue;
                    }
                    for i in 0..BLOCK {
                        let d = (oa[i] - ob[i]).abs();
                        let tol = if wf == SAW {
                            2e-4
                        } else {
                            2e-4 * std::f32::consts::TAU
                        };
                        assert!(
                            d <= tol || (wf == SAW && d > 1.99),
                            "bpm {bpm} sync {sync} wf {wf} block {blk} sample {i}: {} vs {}",
                            oa[i],
                            ob[i]
                        );
                    }
                    let d = (lfo_phase(&a) - lfo_phase(&b)).abs();
                    assert!(d.min(1.0 - d) <= 1e-4, "phase {d} at block {blk}");
                    assert_eq!(b.status(), LfoSync::Synced);
                }
            }
        }
    }
}

#[test]
fn lfo_reset_on_the_tempo_path_puts_the_cycle_on_the_nearest_16th() {
    let mut t = tempo();
    let mut l = lfo();
    t.follow(Some((0.0, 120.0, true)));
    // One bar per cycle; a reset at beat 1.5 (16th 6) starts the cycle there.
    let params = [1.0, SAW, 5.0, 0.0];
    let mut out = Vec::new();
    for blk in 0..(4 * SR as usize) / BLOCK {
        let (_, beat) = tempo_block(&mut t);
        let mut reset = [0f32; BLOCK];
        let at = 36000; // 1.5 beats at 120 bpm
        if (blk * BLOCK..(blk + 1) * BLOCK).contains(&at) {
            reset[at - blk * BLOCK..].fill(1.0);
        }
        let o = lfo_block(
            &mut l,
            &[
                Signal::Scalar(0.0),
                Signal::Buffer(&reset),
                Signal::Buffer(&beat),
            ],
            params,
        );
        out.extend_from_slice(&o);
    }
    assert!((out[35999] - (2.0 * 6.0 / 16.0 - 1.0)).abs() < 1e-3);
    assert!((out[36000] + 1.0).abs() < 1e-3, "{}", out[36000]);
    // A bar later (96000 samples) it wraps again.
    assert!(out[36000 + 96000 - 1] > 0.99 && (out[36000 + 96000] + 1.0).abs() < 1e-3);
}

// --- delay -----------------------------------------------------------------------------------

fn delay() -> Delay {
    let mut d = Delay::new();
    d.prepare(SR, BLOCK, &Q);
    d
}

/// time_ms, sync, feedback, mix, tone, mode.
fn delay_block(d: &mut Delay, ins: &[Signal], params: [f32; 6]) -> ([f32; BLOCK], [f32; BLOCK]) {
    let params = params.map(Signal::Scalar);
    let (mut l, mut r) = ([0f32; BLOCK], [0f32; BLOCK]);
    let mut outs: [&mut [f32]; 2] = [&mut l, &mut r];
    d.process(&mut ProcessIo::new(ins, &mut outs, &params, BLOCK));
    (l, r)
}

#[test]
fn delay_on_the_tempo_jack_matches_the_clock_path() {
    for bpm in [120.0f32, 100.0] {
        for sync in [1.0, 2.0, 3.0, 4.0] {
            let params = [375.0, sync, 40.0, 35.0, 5000.0, 0.0];
            let (mut c, mut t) = (clock(), tempo());
            let (mut a, mut b) = (delay(), delay());
            let silence = [0f32; BLOCK];
            for blk in 0..(3 * SR as usize) / BLOCK {
                t.follow(from_clock(&c, bpm));
                let (gate, _) = clock_block(&mut c, bpm);
                let (bpm_out, _) = tempo_block(&mut t);
                delay_block(
                    &mut a,
                    &[Signal::Buffer(&silence), Signal::Buffer(&gate)],
                    params,
                );
                delay_block(
                    &mut b,
                    &[
                        Signal::Buffer(&silence),
                        Signal::Scalar(0.0),
                        Signal::Buffer(&bpm_out),
                    ],
                    params,
                );
                assert_eq!(b.status().0, DelayLock::Locked);
                // The clock path locks on its third pulse.
                let pulse = (60.0 / bpm / 4.0 * SR) as usize;
                if blk * BLOCK > 3 * pulse {
                    assert_eq!(a.status(), b.status(), "bpm {bpm} sync {sync} block {blk}");
                }
            }
            let want = 60_000.0 / bpm / 4.0 * sync;
            assert!(
                (b.status().1 - want).abs() < 1e-3,
                "{:?} vs {want}",
                b.status()
            );
        }
    }
}

// --- uncabled: unchanged ---------------------------------------------------------------------

/// FNV-1a over the bits of every sample.
fn hash(h: &mut u64, xs: &[f32]) {
    for x in xs {
        for byte in x.to_bits().to_le_bytes() {
            *h = (*h ^ byte as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
}

fn noise(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed as f32 / u32::MAX as f32 * 2.0 - 1.0
}

/// Hashes of the outputs before the tempo jacks existed (origin/master at d4c54bfa), with the
/// new jack unpatched (a held zero, as the engine passes it).
const LFO_HASH: u64 = 0x78b3_c28b_4a29_3fcb;
const DELAY_HASH: u64 = 0x0fcf_0be6_f972_8b99;

#[test]
fn unpatched_tempo_jacks_leave_lfo_and_delay_bit_identical() {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for wf in [0.0, 1.0, 2.0, 3.0, 4.0] {
        for (sync, reset) in [(0.0, false), (3.0, false), (5.0, true), (1.0, true)] {
            let mut c = clock();
            let mut l = lfo();
            c.command(Transport::Restart);
            for blk in 0..(2 * SR as usize) / BLOCK {
                let (gate, r) = clock_block(&mut c, 120.0);
                let r = if reset { r } else { [0.0; BLOCK] };
                let o = lfo_block(
                    &mut l,
                    &[
                        Signal::Buffer(&gate),
                        Signal::Buffer(&r),
                        Signal::Scalar(0.0),
                    ],
                    [0.7 + blk as f32 * 0.001, wf, sync, 30.0],
                );
                hash(&mut h, &o);
            }
        }
    }
    let lfo = h;

    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut seed = 0x1234_5678u32;
    for (sync, mode) in [(0.0, 0.0), (2.0, 1.0), (3.0, 0.0)] {
        let mut c = clock();
        let mut d = delay();
        for blk in 0..SR as usize / BLOCK {
            let (gate, _) = clock_block(&mut c, 110.0);
            let mut x = [0f32; BLOCK];
            if blk % 50 < 3 {
                x.iter_mut().for_each(|v| *v = noise(&mut seed));
            }
            let (l, r) = delay_block(
                &mut d,
                &[
                    Signal::Buffer(&x),
                    Signal::Buffer(&gate),
                    Signal::Scalar(0.0),
                ],
                [300.0, sync, 60.0, 50.0, 4000.0, mode],
            );
            hash(&mut h, &l);
            hash(&mut h, &r);
        }
    }
    assert_eq!((lfo, h), (LFO_HASH, DELAY_HASH));
}
