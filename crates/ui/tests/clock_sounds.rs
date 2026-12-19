//! Factory Sounds that used to run on a `clock` (docs/presets/ORGANISATION.md, D1: a Sound has
//! no clock, sequencer or cues). Each now reads the host's tempo through a `tempo` module: the
//! delay's `bpm` and a PUMP LFO's `beat`, in place of a clock pulse into the delay and into a
//! pump `env.adsr` (through a `clock.div` for a pump on every beat).
//!
//! The null test rebuilds the clocked patch from the new one ([`clocked`]), renders both with
//! the same chord at a host tempo of 124 bpm, and requires them to match within -60 dBFS after
//! the first beat. On Linux the rebuilt patch must also render bit for bit as the preset did
//! before the move (`BEFORE`, hashed from the files on master before it), so a pump or delay
//! wired to the wrong place fails even though the rebuild follows the new wiring.
//!
//! Pump House's synced echo cannot null: on a clock the delay played its free time until three
//! pulses had locked it, then a 16th measured in whole samples (5806 at 124 bpm), where `bpm`
//! gives the exact 5806.45 from the first sample. Its null runs with the echo muted in both
//! renders; the echo's wiring is still pinned by `BEFORE`, and the full residual is printed.
//!
//! `KABL_CLOCK_SOUNDS_WAVS=<dir>` also writes each before/after render as a float WAV file.

use std::path::{Path, PathBuf};

use kabl_core::{CableState, ModuleState, PatchState, PortRef};
use kabl_engine::compile::compile;
use kabl_engine::golden::SampleHash;
use kabl_engine::graph::BLOCK;
use kabl_ui::library::{Meta, META_FILE};

const SR: f32 = 48000.0;
const BPM: f64 = 124.0;
const BLOCKS: usize = 4 * 48000 / BLOCK;
const RELEASE: usize = 3 * 48000 / BLOCK;

/// (preset, the macro its pump depth sits on, whether its echo nulls).
const PRESETS: [(&str, &str, bool); 3] = [
    ("afterglow", "m5", true),
    ("waiting-room", "m4", true),
    ("pump-house", "m1", false),
];

/// Render hashes of the presets on master before the move, at the stored macros and with the
/// pump macro at 1, in `PRESETS` order (Linux reference).
const BEFORE: [[&str; 2]; 3] = [
    ["b0778bc832ba05a1", "323197efae7b3c44"],
    ["090cfcab3c094911", "26f697d863e47c1b"],
    ["16e75a71628040c2", "27b0fd5838a89cc4"],
];

fn dir(slug: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../patches/presets")
        .join(slug)
}

fn module(kind: &str, params: &[(&str, f32)]) -> ModuleState {
    ModuleState {
        kind: kind.into(),
        pos: Default::default(),
        params: params.iter().map(|&(k, v)| (k.into(), v)).collect(),
    }
}

fn port(id: u64, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

fn cable(from: PortRef, to: PortRef) -> CableState {
    CableState {
        from,
        to,
        params: Default::default(),
        steps: Vec::new(),
    }
}

/// `state` as it was on a clock at 124 bpm: the `tempo` becomes the clock, `tempo.bpm ->
/// delay.bpm` becomes `clock.gate -> delay.clock`, and each PUMP LFO on `tempo.beat` becomes an
/// `env.adsr` with its times, gated by the clock (1/16) or by a `clock.div` of 4 (1/4).
fn clocked(state: &PatchState) -> PatchState {
    let mut s = state.clone();
    let tempos: Vec<u64> = s
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "tempo")
        .map(|(&id, _)| id)
        .collect();
    assert_eq!(tempos.len(), 1, "one tempo module");
    let clock = tempos[0];
    s.modules.insert(
        clock,
        module("clock", &[("bpm", BPM as f32), ("swing", 0.0)]),
    );
    let mut modules = Vec::new();
    let mut cables = Vec::new();
    let next = s.modules.keys().max().unwrap() + 1;
    let ids: Vec<u64> = s.cables.keys().copied().collect();
    for cid in ids {
        let c = &s.cables[&cid];
        let (
            PortRef::Module { id, port: out },
            PortRef::Module {
                id: to,
                port: input,
            },
        ) = (&c.from, &c.to)
        else {
            continue;
        };
        if *id != clock {
            continue;
        }
        let (out, to, input) = (out.clone(), *to, input.clone());
        let replaced = match (out.as_str(), input.as_str()) {
            ("bpm", "bpm") => {
                assert_eq!(s.modules[&to].kind, "delay");
                cable(port(clock, "gate"), port(to, "clock"))
            }
            ("beat", "beat") => {
                let lfo = &s.modules[&to];
                assert_eq!(lfo.kind, "lfo");
                assert_eq!(lfo.params["waveform"], 5.0, "a PUMP LFO");
                assert_eq!(lfo.params["pump_gate"], 0.5, "the gate of a clock pulse");
                let sync = lfo.params["sync"];
                let env =
                    ["attack_ms", "decay_ms", "sustain", "release_ms"].map(|k| (k, lfo.params[k]));
                s.modules.insert(to, module("env.adsr", &env));
                if sync == 1.0 {
                    cable(port(clock, "gate"), port(to, "gate"))
                } else {
                    assert_eq!(sync, 3.0, "a pump every 16th or every beat");
                    let div = next + modules.len() as u64;
                    modules.push((div, module("clock.div", &[("div", 4.0)])));
                    cables.push(cable(port(clock, "reset"), port(div, "reset")));
                    cables.push(cable(port(div, "gate"), port(to, "gate")));
                    cable(port(clock, "gate"), port(div, "clock"))
                }
            }
            other => panic!("unexpected tempo cable {other:?}"),
        };
        s.cables.insert(cid, replaced);
    }
    s.modules.extend(modules);
    let next = s.cables.keys().max().unwrap() + 1;
    s.cables.extend((next..).zip(cables));
    s
}

/// The id of the `macro` module that holds `key`.
fn knob(state: &PatchState, key: &str) -> u64 {
    let ids: Vec<u64> = state
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "macro" && m.params.contains_key(key))
        .map(|(&id, _)| id)
        .collect();
    assert_eq!(ids.len(), 1, "one macro module with {key}");
    ids[0]
}

/// A three-note chord (0, 4, 7 semitones, velocity 0.8) held for 3 s of a 4 s render, the host
/// playing at 124 bpm from beat 0. Left and right, interleaved.
fn render(state: &PatchState) -> Vec<f32> {
    let _ftz = kabl_engine::ftz::FtzGuard::new();
    let mut c = compile(state, SR, 8).expect("compiles");
    let mut out = Vec::with_capacity(2 * BLOCKS * BLOCK);
    for b in 0..BLOCKS {
        if b == 0 {
            for (v, n) in [(0usize, 0.0f32), (1, 4.0), (2, 7.0)] {
                c.note_on(v, n, 0.8);
            }
        }
        if b == RELEASE {
            for v in 0..3 {
                c.note_off(v);
            }
        }
        let beats = (b * BLOCK) as f64 / SR as f64 * BPM / 60.0;
        c.host_clock(Some((beats, BPM, true)));
        c.process_block();
        for (l, r) in c.left().iter().zip(c.right()) {
            out.extend([*l, *r]);
        }
    }
    out
}

/// Peak of `a - b` in dBFS.
fn residual_db(a: &[f32], b: &[f32]) -> f32 {
    let r = a
        .iter()
        .zip(b)
        .fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
    20.0 * r.max(1e-12).log10()
}

fn write_wav(path: &Path, samples: &[f32]) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: SR as u32,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for s in samples {
        w.write_sample(*s).unwrap();
    }
    w.finalize().unwrap();
}

#[test]
fn the_former_clock_sounds_have_no_clock_sequencer_or_cues() {
    for (slug, _, _) in PRESETS {
        let log = kabl_core::load(&dir(slug)).expect("loads");
        for m in log.state().modules.values() {
            assert!(
                !["clock", "clock.div", "seq", "drum.grid", "cues"].contains(&m.kind.as_str()),
                "{slug} has a {}",
                m.kind
            );
        }
        let meta: Meta =
            toml::from_str(&std::fs::read_to_string(dir(slug).join(META_FILE)).unwrap()).unwrap();
        assert!(!meta.sequence, "{slug} is marked as a sequence");
        assert!(meta.keys, "{slug} plays from the keys");
    }
}

#[test]
fn the_former_clock_sounds_render_as_on_the_clock_at_124_bpm() {
    let wavs = std::env::var_os("KABL_CLOCK_SOUNDS_WAVS").map(PathBuf::from);
    let first_beat = 2 * (60.0 * SR as f64 / BPM).ceil() as usize;
    for (i, (slug, key, echo_nulls)) in PRESETS.into_iter().enumerate() {
        let log = kabl_core::load(&dir(slug)).expect("loads");
        let stored = log.state().clone();
        let mut full = stored.clone();
        let k = knob(&full, key);
        full.modules
            .get_mut(&k)
            .unwrap()
            .params
            .insert(key.into(), 1.0);
        for (j, (label, after)) in [("stored", stored), ("pump", full)].into_iter().enumerate() {
            let before = clocked(&after);
            let (a, b) = (render(&after), render(&before));
            let mut h = SampleHash::default();
            h.feed(&b);
            eprintln!(
                "{slug} {label}: before {} (master {})",
                h.hex(),
                BEFORE[i][j]
            );
            #[cfg(target_os = "linux")]
            assert_eq!(
                h.hex(),
                BEFORE[i][j],
                "{slug} {label}: the rebuilt clock patch"
            );
            let full = residual_db(&a[first_beat..], &b[first_beat..]);
            let peak = b.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            eprintln!("{slug} {label}: peak {peak:.3}, residual {full:.1} dBFS");
            assert!(peak > 0.05, "{slug} {label}: near silent");
            if let Some(d) = &wavs {
                write_wav(&d.join(format!("{slug}-{label}-before.wav")), &b);
                write_wav(&d.join(format!("{slug}-{label}-after.wav")), &a);
            }
            let db = if echo_nulls {
                full
            } else {
                let mut dry = after.clone();
                for m in dry.modules.values_mut().filter(|m| m.kind == "delay") {
                    m.params.insert("mix".into(), 0.0);
                }
                let (a, b) = (render(&dry), render(&clocked(&dry)));
                let db = residual_db(&a[first_beat..], &b[first_beat..]);
                eprintln!("{slug} {label}: echo muted, residual {db:.1} dBFS");
                db
            };
            assert!(db <= -60.0, "{slug} {label}: residual {db:.1} dBFS");
        }
    }
}
