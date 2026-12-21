//! Factory Sounds that used to run on a `clock` (docs/presets/ORGANISATION.md, D1: a Sound has
//! no clock, sequencer or cues). Each now reads the host's tempo through a `tempo` module: the
//! delay's `bpm` and an LFO's `beat`, in place of a clock pulse into the delay, into the LFO's
//! `clock`, and into a pump `env.adsr` (through a `clock.div` for a pump every 8th or beat),
//! which a PUMP LFO replaces.
//!
//! The null test rebuilds the clocked patch from the new one ([`clocked`]) and renders both with
//! the same chord at the host tempo the clock ran at (124 bpm, Turnstile 123, Parquet Loop 122).
//! After the first
//! beat they must match bit for bit, with the part that cannot null muted in both renders where
//! there is one (below); the full residual is printed. On Linux the rebuilt patch must also render bit for
//! bit as the preset did before the move (`BEFORE`, hashed from the files on master before it),
//! so a pump, LFO or delay wired to the wrong place fails even though the rebuild follows the
//! new wiring.
//!
//! Pump House's synced echo cannot null: on a clock the delay played its free time until three
//! pulses had locked it, then a 16th measured in whole samples (5806 at 124 bpm), where `bpm`
//! gives the exact 5806.45 from the first sample. Its null runs with the echo muted; the echo's
//! wiring is still pinned by `BEFORE`.
//!
//! The sample-and-hold vowel hop of Vox Chop, Sock Puppet and Loud Mouth cannot null either. On
//! a clock the LFO ran free at `rate_hz` until three pulses had locked it, then steered its phase
//! onto pulses a whole number of samples apart, now and then wrapping twice a sample apart (one
//! held value skipped); an 8th (`sync` 1/8) also started a 16th after the beat. On `tempo.beat`
//! every hop lands on the 16th or 8th itself. Their null runs with the hop's cables removed; the
//! hop's wiring is still pinned by `BEFORE`.
//!
//! Parquet Loop's filter loop, a saw LFO at 1/4 on a clock swung 25 % that also reset it on Run,
//! cannot null either. Its swung 16ths never agree within 10 %, so the LFO kept the first
//! interval it measured as its period and steered its phase back at every pulse; on
//! `tempo.beat` the saw falls exactly on each beat. Its null runs with the loop's cables removed,
//! and the full residual is printed. Tempo has no reset: unpatched, the LFO counts from the
//! start, where the clock's reset put it.
//!
//! A swung clock's pulse into a `clock.div` of 4 lands on the beat, high for half of the swung
//! 16th: the PUMP LFO's `pump_gate` is `0.5 * (1 + swing / 200)`. A swung clock's 16ths differ
//! by more than the delay's 10 % lock window, so the echoes of Rail Yard, Steel Toe and
//! Turnstile never locked and played their free time; they are now FREE echoes with no tempo.
//! The echoes of Vox Chop and Loud Mouth had `sync` FREE on their clock, so they stay free too;
//! Parquet Loop's echo sat on its swung clock and never locked, so it is now FREE as well.
//!
//! `KABL_CLOCK_SOUNDS_WAVS=<dir>` also writes each before/after render as a float WAV file.

use std::path::{Path, PathBuf};

use kabl_core::{CableState, ModuleState, PatchState, PortRef};
use kabl_engine::compile::{compile, CompiledPatch};
use kabl_engine::golden::chord_render;
use kabl_engine::graph::BLOCK;
use kabl_ui::library::{Meta, META_FILE};

const SR: f32 = 48000.0;
const BLOCKS: usize = 4 * 48000 / BLOCK;
const RELEASE: usize = 3 * 48000 / BLOCK;

/// (preset, the macro its pump depth (or tempo-synced LFO depth) sits on, what its bit-exact
/// null mutes in both renders ("" for the full mix), its clock's bpm and swing).
const PRESETS: [(&str, &str, &str, f32, f32); 10] = [
    ("afterglow", "m5", "", 124.0, 0.0),
    ("waiting-room", "m4", "", 124.0, 0.0),
    ("pump-house", "m1", "echo", 124.0, 0.0),
    ("rail-yard", "m1", "", 124.0, 20.0),
    ("steel-toe", "m4", "", 124.0, 25.0),
    ("turnstile", "m1", "", 123.0, 25.0),
    ("vox-chop", "m1", "lfo", 124.0, 0.0),
    ("sock-puppet", "m2", "lfo", 124.0, 0.0),
    ("loud-mouth", "m2", "lfo", 124.0, 0.0),
    ("parquet-loop", "m1", "lfo", 122.0, 25.0),
];

/// Presets whose clock also reset their synced LFO (`clock.reset -> lfo.reset`).
const LFO_RESET: [&str; 1] = ["parquet-loop"];

/// Render hashes of the presets on master before the move, at the stored macros and with the
/// pump macro at 1, in `PRESETS` order (Linux reference).
const BEFORE: [[&str; 2]; 10] = [
    ["d89741540dec3939", "a1252daa92c1e628"],
    ["ba2c6c960575f721", "93d2cf378940458b"],
    ["a37fc64f0414daa2", "84bc2faf0f691dbc"],
    ["ce3bd4356ad03313", "04619cdaa2ea0788"],
    ["f0bda3768943b8f3", "fc8824ff693df08f"],
    ["09af05b7d9f2e869", "4bdc7bc6a9483e76"],
    ["92fa9bbb7c74936a", "20472c6e5ad2652a"],
    ["c65fe8c0d3bb57fa", "eb569bce00d67182"],
    ["72b634a2bea3ce35", "1c347219d387d52b"],
    ["99e3a5f0a8f3fe74", "adb85605a41a1ac0"],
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

/// `state` as it was on a clock at `bpm` with `swing`: the `tempo` becomes the clock, `tempo.bpm ->
/// delay.bpm` becomes `clock.gate -> delay.clock`, `tempo.beat` into any other LFO becomes
/// `clock.gate -> lfo.clock` (and `clock.reset -> lfo.reset` with `lfo_reset`), and each PUMP LFO on `tempo.beat` becomes an `env.adsr` with its
/// times, gated by the clock (1/16) or by a `clock.div` of 2 (1/8) or 4 (1/4).
fn clocked(state: &PatchState, bpm: f32, swing: f32, lfo_reset: bool) -> PatchState {
    let mut s = state.clone();
    let tempos: Vec<u64> = s
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "tempo")
        .map(|(&id, _)| id)
        .collect();
    assert_eq!(tempos.len(), 1, "one tempo module");
    let clock = tempos[0];
    s.modules
        .insert(clock, module("clock", &[("bpm", bpm), ("swing", swing)]));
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
            ("beat", "beat") if s.modules[&to].params["waveform"] != 5.0 => {
                assert_eq!(s.modules[&to].kind, "lfo");
                if lfo_reset {
                    cables.push(cable(port(clock, "reset"), port(to, "reset")));
                }
                cable(port(clock, "gate"), port(to, "clock"))
            }
            ("beat", "beat") => {
                let lfo = &s.modules[&to];
                assert_eq!(lfo.kind, "lfo");
                assert_eq!(
                    lfo.params["pump_gate"],
                    0.5 * (1.0 + swing / 200.0),
                    "the gate of a clock pulse"
                );
                let sync = lfo.params["sync"];
                let env =
                    ["attack_ms", "decay_ms", "sustain", "release_ms"].map(|k| (k, lfo.params[k]));
                s.modules.insert(to, module("env.adsr", &env));
                if sync == 1.0 {
                    cable(port(clock, "gate"), port(to, "gate"))
                } else {
                    assert!(sync == 2.0 || sync == 3.0, "a pump every 16th, 8th or beat");
                    let n = if sync == 2.0 { 2.0 } else { 4.0 };
                    let div = next + modules.len() as u64;
                    modules.push((div, module("clock.div", &[("div", n)])));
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

/// The golden chord held for 3 s of a 4 s render, the host playing at `bpm` from beat 0: its
/// hash and its samples, left and right interleaved.
fn render(state: &PatchState, bpm: f32) -> (String, Vec<f32>) {
    let bpm = bpm as f64;
    let _ftz = kabl_engine::ftz::FtzGuard::new();
    let mut c = compile(state, SR, 8).expect("compiles");
    let mut out = Vec::with_capacity(2 * BLOCKS * BLOCK);
    let mut take = |c: &CompiledPatch| {
        for (l, r) in c.left().iter().zip(c.right()) {
            out.extend([*l, *r]);
        }
    };
    let h = chord_render(&mut c, BLOCKS, RELEASE, |c, b| {
        // The hook runs before each block, so it collects the block before it.
        if b > 0 {
            take(c);
        }
        let beats = (b * BLOCK) as f64 / SR as f64 * bpm / 60.0;
        c.host_clock(Some((beats, bpm, true)));
    });
    take(&c);
    (h.hex(), out)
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
    for (slug, ..) in PRESETS {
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
fn the_former_clock_sounds_render_as_on_their_clock() {
    let wavs = std::env::var_os("KABL_CLOCK_SOUNDS_WAVS").map(PathBuf::from);
    for (i, (slug, key, mute, bpm, swing)) in PRESETS.into_iter().enumerate() {
        let first_beat = 2 * (60.0 * SR / bpm).ceil() as usize;
        let reset = LFO_RESET.contains(&slug);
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
            let before = clocked(&after, bpm, swing, reset);
            let ((_, a), (hash, b)) = (render(&after, bpm), render(&before, bpm));
            eprintln!("{slug} {label}: before {hash} (master {})", BEFORE[i][j]);
            #[cfg(target_os = "linux")]
            assert_eq!(
                hash, BEFORE[i][j],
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
            let db = match mute {
                "" => full,
                _ => {
                    let mut dry = after.clone();
                    if mute == "echo" {
                        for m in dry.modules.values_mut().filter(|m| m.kind == "delay") {
                            m.params.insert("mix".into(), 0.0);
                        }
                    } else {
                        assert_eq!(mute, "lfo");
                        let lfos: Vec<u64> = dry
                            .modules
                            .iter()
                            .filter(|(_, m)| m.kind == "lfo" && m.params["waveform"] != 5.0)
                            .map(|(&id, _)| id)
                            .collect();
                        assert_eq!(lfos.len(), 1, "{slug}: one synced LFO besides a pump");
                        let out: Vec<u64> = dry
                            .cables
                            .iter()
                            .filter(|(_, c)| c.from.module_id() == Some(lfos[0]))
                            .map(|(&id, _)| id)
                            .collect();
                        // The LFO's cables, and the macro routes into their amounts.
                        dry.cables.retain(|id, c| {
                            !out.contains(id)
                                && !matches!(&c.to, PortRef::CableParam { cable, .. } if out.contains(cable))
                        });
                    }
                    let ((_, a), (_, b)) = (
                        render(&dry, bpm),
                        render(&clocked(&dry, bpm, swing, reset), bpm),
                    );
                    let db = residual_db(&a[first_beat..], &b[first_beat..]);
                    eprintln!("{slug} {label}: {mute} muted, residual {db:.1} dBFS");
                    db
                }
            };
            assert_eq!(db, -240.0, "{slug} {label}: not bit for bit");
        }
    }
}
