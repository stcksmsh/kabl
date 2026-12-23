//! The factory drum hits: kick, snare, clap, hat and tom. Each is a `drum.pad` into one drum
//! voice into `out`, at the module ids 1, 2 and 3. A kit slot stores a hit's pinned values by
//! module id, so the ids are part of a hit's interface and must not change.
//!
//! `cargo run -p kabl-tools --example presets_drums -- write patches/presets` writes each hit's
//! patch folder. Running it again writes the same bytes. The `sound.toml` texts live in
//! `crates/ui/tests/library.rs`.
//!
//! The test `drum_presets` includes this file to compare what it writes with the committed
//! folders, so only the generator is compiled there.
use kabl_core::{ModuleId, Op, ParamTarget, PatchLog, PortRef, Source as Author, Vec2};
use kabl_modules::info::ParamInfo;
use std::path::Path;

const PAD: ModuleId = 1;
const VOICE: ModuleId = 2;
const OUT: ModuleId = 3;

pub(crate) const HITS: [&str; 5] = ["kick", "snare", "clap", "hat", "tom"];

pub(crate) fn info(kind: &str, name: &str) -> &'static ParamInfo {
    kabl_modules::registry::info_for(kind)
        .and_then(|m| m.params.iter().find(|p| p.name == name))
        .unwrap_or_else(|| panic!("{kind} has no {name}"))
}

/// The route amount from the pad's `pitch` that makes a tune of +12 semitones double `tune_hz`.
fn octave(kind: &str) -> f32 {
    let tune = info(kind, "tune_hz");
    // A pitch route's full scale is 60 semitones.
    60.0 / (12.0 * (tune.max / tune.min).log2())
}

fn log(hit: &str) -> PatchLog {
    let kind = format!("drum.{hit}");
    let pins: &[&str] = match hit {
        "kick" => &["tune_hz", "decay_ms", "drive_db"],
        "snare" => &["decay_ms"],
        // Their level acts inside a `tanh`, so turning it down after the voice sounds different.
        "clap" | "hat" => &["level_db"],
        "tom" => &["tune_hz", "decay_ms"],
        _ => panic!("no hit {hit}"),
    };
    let mut ops = Vec::new();
    for (id, kind, x) in [
        (PAD, "drum.pad", 24.0),
        (VOICE, kind.as_str(), 214.0),
        (OUT, "out", 404.0),
    ] {
        ops.push(Op::AddModule {
            id,
            kind: kind.into(),
            pos: Vec2 { x, y: 20.0 },
        });
    }
    let set = |target, value| Op::SetParam { target, value };
    let voice = |param: &str| ParamTarget::Module {
        id: VOICE,
        param: param.into(),
    };
    for (i, pin) in pins.iter().enumerate() {
        ops.push(set(voice(&format!("pin.{pin}")), i as f32));
    }
    let jack = |id, port: &str| PortRef::Module {
        id,
        port: port.into(),
    };
    let knob = |param: &str| PortRef::Param {
        id: VOICE,
        param: param.into(),
    };
    let gates: &[(&str, &str)] = if hit == "hat" {
        &[("gate", "closed"), ("open", "open")]
    } else {
        &[("gate", "gate")]
    };
    let mut cables: Vec<(PortRef, PortRef, Option<f32>)> = gates
        .iter()
        .copied()
        .chain([("velocity", "velocity"), ("accent", "accent")])
        .map(|(from, to)| (jack(PAD, from), jack(VOICE, to), None))
        .collect();
    cables.push((jack(VOICE, "out"), jack(OUT, "in"), None));
    let pitch = |to: &str, amount| (jack(PAD, "pitch"), knob(to), Some(amount));
    match hit {
        "kick" => cables.push(pitch("tune_hz", octave(&kind))),
        "tom" => cables.push(pitch("tune_hz", octave(&kind))),
        "hat" => {
            let st = info(&kind, "tune_st");
            cables.push(pitch("tune_st", 60.0 / (st.max - st.min)));
            // The wheel at 1, which is what a kit holds, gives the voice's default open time.
            let open = info(&kind, "open_ms");
            let stored = 150.0;
            ops.push(set(voice("open_ms"), stored));
            let amount = open.to_norm(open.default) - open.to_norm(stored);
            cables.push((jack(PAD, "wheel"), knob("open_ms"), Some(amount)));
        }
        _ => {}
    }
    // The voice at its default level is louder than the bank's loudness window allows.
    if hit == "kick" {
        let param = "level_db".into();
        ops.push(set(ParamTarget::Module { id: OUT, param }, -1.0));
    }
    for (id, (from, to, amount)) in (1..).zip(cables) {
        ops.push(Op::Connect { id, from, to });
        if let Some(value) = amount {
            let param = "amount".into();
            ops.push(set(ParamTarget::Cable { id, param }, value));
        }
    }
    // One group at time 0, so every run writes the same bytes.
    let mut log = PatchLog::new();
    log.append_new(Op::Group { ops }, 0, Author::User);
    log
}

/// Writes `<root>/<hit>/` for every hit.
pub(crate) fn write(root: &Path) {
    for hit in HITS {
        kabl_core::save(&root.join(hit), &log(hit)).expect("save");
    }
}

#[cfg(not(test))]
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match (a.first().map(String::as_str), a.get(1)) {
        (Some("write"), Some(dir)) => write(Path::new(dir)),
        _ => eprintln!("usage: presets_drums write DIR"),
    }
}
