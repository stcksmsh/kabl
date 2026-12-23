//! The five factory drum hits under `patches/presets/`: each links as a hit with its pins, is
//! what its generator writes, and sounds like the bare drum voice at its defaults.
use kabl_core::sound_ref::Linker;
use kabl_core::{Op, ParamTarget, PatchState, PortRef, Vec2};
use kabl_engine::{compile::compile, graph::BLOCK};
use std::collections::BTreeSet;
use std::path::PathBuf;

#[path = "../../../tools/examples/presets_drums.rs"]
mod generator;

fn patches() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../patches")
}

/// The committed hit without its output level, so that only the voice is compared.
fn committed(hit: &str) -> PatchState {
    let dir = patches().join("presets").join(hit);
    let mut state = kabl_core::load(&dir).unwrap().state().clone();
    state.modules.get_mut(&3).unwrap().params.remove("level_db");
    state
}

fn set(p: &mut PatchState, id: u64, param: &str, value: f32) {
    let param = param.into();
    let target = ParamTarget::Module { id, param };
    p.apply(&Op::SetParam { target, value });
}

/// The bare voice at its module defaults behind the hit's pad and out, without the routes.
/// `gates` are the pad-to-voice trigger cables.
fn bare(hit: &str, gates: &[(&str, &str)]) -> PatchState {
    let mut p = PatchState::new();
    let voice = format!("drum.{hit}");
    for (id, kind) in [(1, "drum.pad"), (2, voice.as_str()), (3, "out")] {
        p.apply(&Op::AddModule {
            id,
            kind: kind.into(),
            pos: Vec2 { x: 0.0, y: 0.0 },
        });
    }
    let jack = |id, port: &str| PortRef::Module {
        id,
        port: port.into(),
    };
    let cables = gates
        .iter()
        .map(|&(from, to)| (jack(1, from), jack(2, to)))
        .chain([
            (jack(1, "velocity"), jack(2, "velocity")),
            (jack(1, "accent"), jack(2, "accent")),
            (jack(2, "out"), jack(3, "in")),
        ]);
    for (id, (from, to)) in (1..).zip(cables) {
        p.apply(&Op::Connect { id, from, to });
    }
    p
}

fn gates(hit: &str) -> &'static [(&'static str, &'static str)] {
    if hit == "hat" {
        &[("gate", "closed"), ("open", "open")]
    } else {
        &[("gate", "gate")]
    }
}

/// Two seconds: a strike at velocity 127, one second later one at 60.
fn render(state: &PatchState, wheel: u8) -> Vec<f32> {
    let mut c = compile(state, 48000.0, 8).unwrap();
    let mut audio = Vec::new();
    for b in 0..2 * 48000 / BLOCK {
        if b == 0 || b == 48000 / BLOCK {
            let velocity = if b == 0 { 127 } else { 60 };
            c.for_each_drum_pad(|d| {
                d.set_wheel(wheel);
                d.note_on(0, 36, velocity);
            });
        }
        c.process_block();
        audio.extend_from_slice(c.left());
        audio.extend_from_slice(c.right());
    }
    audio
}

/// The largest difference relative to the reference's peak, in dB.
fn residual_db(a: &[f32], reference: &[f32]) -> f64 {
    let peak = |s: &mut dyn Iterator<Item = f32>| s.fold(0.0_f32, |m, v| m.max(v.abs()));
    let of = peak(&mut reference.iter().copied());
    assert!(of > 0.01, "the reference is silent");
    let diff = peak(&mut a.iter().zip(reference).map(|(x, y)| x - y));
    20.0 * f64::from(diff / of).max(1e-12).log10()
}

#[test]
fn every_factory_hit_is_a_hit() {
    let linker = Linker::new(Some(patches()), None);
    let pins: [&[&str]; 5] = [
        &["tune_hz", "decay_ms", "drive_db"],
        &["decay_ms"],
        &["level_db"],
        &["level_db"],
        &["tune_hz", "decay_ms"],
    ];
    for (hit, pins) in generator::HITS.into_iter().zip(pins) {
        let l = linker
            .link(&format!("factory:presets/{hit}"))
            .unwrap_or_else(|| panic!("{hit} does not link"));
        assert!(l.supported && l.hit, "{hit} is not a hit");
        let want: BTreeSet<_> = pins.iter().map(|p| (2, p.to_string())).collect();
        assert_eq!(l.pins, want, "{hit}");
        for (i, pin) in pins.iter().enumerate() {
            let order = l.state.modules[&2].params[&format!("pin.{pin}")];
            assert_eq!(order, i as f32, "{hit}: {pin} is out of order");
        }
    }
}

#[test]
fn the_committed_hits_are_what_the_generator_writes() {
    let dir = tempfile::tempdir().unwrap();
    generator::write(dir.path());
    for hit in generator::HITS {
        for file in ["checkpoint.json", "log.jsonl"] {
            let written = std::fs::read(dir.path().join(hit).join(file)).unwrap();
            let committed = std::fs::read(patches().join("presets").join(hit).join(file)).unwrap();
            assert!(
                written == committed,
                "patches/presets/{hit}/{file} differs from `presets_drums write patches/presets`"
            );
        }
    }
}

#[test]
fn every_hit_is_todays_voice() {
    for hit in generator::HITS {
        let ours = committed(hit);
        let routed: &[&str] = match hit {
            "kick" | "tom" => &["tune_hz"],
            "hat" => &["tune_st", "open_ms"],
            _ => &[],
        };
        let mut reference = bare(hit, gates(hit));
        for param in routed {
            let info = generator::info(&format!("drum.{hit}"), param);
            // A route takes its param through the knob's travel and back.
            let value = info.from_norm(info.to_norm(info.default));
            assert!(
                (value - info.default).abs() <= info.default.abs() * 1e-6,
                "{hit}: {param} {value}"
            );
            set(&mut reference, 2, param, value);
        }
        let wheels: &[u8] = if hit == "hat" { &[0, 127] } else { &[0] };
        for &wheel in wheels {
            let db = residual_db(&render(&ours, wheel), &render(&reference, wheel));
            println!("NULL {hit} wheel {wheel}: {db:.1} dB");
            assert!(db <= -120.0, "{hit} at wheel {wheel}: residual {db:.1} dB");
        }
    }
}

#[test]
fn tune_and_wheel_reach_the_voice() {
    for hit in ["kick", "tom"] {
        let mut ours = committed(hit);
        set(&mut ours, 1, "tune", 12.0);
        let mut reference = bare(hit, gates(hit));
        let default = generator::info(&format!("drum.{hit}"), "tune_hz").default;
        set(&mut reference, 2, "tune_hz", 2.0 * default);
        let db = residual_db(&render(&ours, 0), &render(&reference, 0));
        println!("TUNE {hit}: {db:.1} dB");
        assert!(db <= -80.0, "{hit} an octave up: residual {db:.1} dB");
    }
    let hat = committed("hat");
    let closed = render(&bare("hat", &[("gate", "closed")]), 0);
    // The pad fires `gate` at wheel 0, so this cable strikes the open hat without the wheel.
    let open = render(&bare("hat", &[("gate", "open")]), 0);
    assert!(residual_db(&closed, &open) > -40.0);
    assert!(residual_db(&render(&hat, 0), &closed) <= -120.0);
    assert!(residual_db(&render(&hat, 127), &open) <= -120.0);
}
