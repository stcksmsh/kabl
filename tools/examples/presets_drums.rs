//! The factory drum hits: kick, snare, clap, hat and tom. Each is a `drum.pad` into one drum
//! voice into `out`, at the module ids 1, 2 and 3. A kit slot stores a hit's pinned values by
//! module id, so the ids are part of a hit's interface and must not change.
//!
//! And the factory kits made of those hits. A piece cables to a kit's slots by module id, so a
//! drum has the same id in every kit.
//!
//! `cargo run -p kabl-tools --example presets_drums -- write patches/presets` writes the patch
//! folder of each hit and kit. Running it again writes the same bytes. The `sound.toml` texts live in
//! `crates/ui/tests/library.rs`.
//!
//! The test `drum_presets` includes this file to compare what it writes with the committed
//! folders, so only the generator is compiled there.
use kabl_core::sound_ref::{content_hash, SoundRef};
use kabl_core::{ModuleId, Op, ParamTarget, PatchLog, PortRef, Source as Author, Vec2};
use kabl_modules::info::ParamInfo;
use std::path::Path;

const PAD: ModuleId = 1;
const VOICE: ModuleId = 2;
const OUT: ModuleId = 3;

pub(crate) const HITS: [&str; 5] = ["kick", "snare", "clap", "hat", "tom"];

const KIT: ModuleId = 1;
const KIT_OUT: ModuleId = 2;
const MACRO: ModuleId = 3;
const LADDER: ModuleId = 4;
const KICK: ModuleId = 10;

/// A drum of a kit: the hit, its level in the kit and the values it changes in the voice.
type Drum = (&'static str, f32, &'static [(&'static str, f32)]);

/// Folder, trim and drums of every kit. The sounds are the drum voices of the presets that had
/// their own before the kits. A hit leaves its voice at -3 dB, so a level is that voice's plus 3.
/// Clap and hat set theirs in the voice, where it acts inside a `tanh`. What a macro moves is in
/// [`macros`].
pub(crate) const KITS: [(&str, f32, &[Drum]); 7] = [
    (
        "groove-kit",
        -8.0,
        &[
            ("kick", 0.0, &[]),
            ("snare", -4.0, &[("decay_ms", 220.0)]),
            ("clap", 0.0, &[("level_db", -9.0)]),
            ("hat", 0.0, &[("level_db", -11.0)]),
            ("tom", -3.0, &[]),
        ],
    ),
    (
        "still-kit",
        -7.0,
        &[
            ("kick", -3.0, &[("decay_ms", 500.0), ("drive_db", 0.0)]),
            ("snare", -9.0, &[("decay_ms", 220.0)]),
            ("clap", 0.0, &[("level_db", -14.0)]),
            ("hat", 0.0, &[("level_db", -2.0)]),
            ("tom", -5.0, &[]),
        ],
    ),
    (
        "soft-kit",
        0.0,
        &[
            (
                "kick",
                -7.0,
                &[("tune_hz", 55.0), ("decay_ms", 260.0), ("drive_db", 8.0)],
            ),
            ("snare", -17.0, &[("decay_ms", 180.0)]),
            ("clap", 0.0, &[("level_db", -16.0)]),
            ("hat", 0.0, &[("level_db", -22.0)]),
            ("tom", -17.0, &[("tune_hz", 180.0), ("decay_ms", 170.0)]),
        ],
    ),
    (
        "drum-kit",
        0.0,
        &[
            ("kick", -5.0, &[("decay_ms", 250.0), ("drive_db", 8.0)]),
            ("snare", -5.0, &[("decay_ms", 200.0)]),
            ("clap", 0.0, &[("level_db", -10.0)]),
            ("hat", 0.0, &[("level_db", -16.0)]),
            ("tom", -7.0, &[("tune_hz", 120.0), ("decay_ms", 300.0)]),
        ],
    ),
    (
        "gantry-kit",
        -6.0,
        &[
            (
                "kick",
                -4.0,
                &[("tune_hz", 52.0), ("decay_ms", 300.0), ("drive_db", 10.0)],
            ),
            ("snare", -3.0, &[("decay_ms", 200.0)]),
            ("clap", 0.0, &[("level_db", -9.0)]),
            ("hat", 0.0, &[("level_db", -12.0)]),
            ("tom", -5.0, &[("tune_hz", 120.0), ("decay_ms", 300.0)]),
        ],
    ),
    (
        "impact-kit",
        0.0,
        &[
            (
                "kick",
                -9.0,
                &[("tune_hz", 40.0), ("decay_ms", 1800.0), ("drive_db", 6.0)],
            ),
            ("tom", -7.0, &[("tune_hz", 90.0), ("decay_ms", 600.0)]),
        ],
    ),
    (
        "dock-kit",
        -4.0,
        &[
            (
                "kick",
                0.0,
                &[("tune_hz", 50.0), ("decay_ms", 300.0), ("drive_db", 10.0)],
            ),
            ("clap", 0.0, &[("level_db", -9.0)]),
            ("hat", 0.0, &[("level_db", -10.0)]),
        ],
    ),
];

/// A macro of a kit: name, module and param it moves, the value at 0 and at 1, and where it rests.
type Macro = (&'static str, ModuleId, &'static str, [f32; 2], f32);

fn macros(kit: &str) -> &'static [Macro] {
    match kit {
        "groove-kit" => &[
            ("Decay", KICK, "decay_ms", [160.0, 330.0], 200.0),
            ("Drive", KICK, "drive_db", [3.0, 8.0], 4.0),
        ],
        "drum-kit" => &[
            ("Kick Tune", KICK, "tune_hz", [45.0, 65.0], 55.0),
            ("Bus Tone", LADDER, "cutoff_hz", [1500.0, 20000.0], 20000.0),
        ],
        _ => &[],
    }
}

/// Module id and name of a hit's slot, and its place in the kit: note, pan and the rest.
fn slot(hit: &str) -> (ModuleId, &'static str, &'static [(&'static str, f32)]) {
    match hit {
        "kick" => (KICK, "Kick", &[("note", 36.0)]),
        "snare" => (11, "Snare", &[("note", 38.0), ("pan", -0.1)]),
        "clap" => (12, "Clap", &[("note", 39.0), ("pan", 0.1)]),
        "hat" => (
            13,
            "Hat",
            &[
                ("note", 42.0),
                ("pedal_note", 44.0),
                ("open_note", 46.0),
                ("pan", 0.25),
                ("choke", 1.0),
            ],
        ),
        "tom" => (14, "Tom", &[("note", 45.0), ("pan", -0.2)]),
        _ => panic!("no hit {hit}"),
    }
}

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

fn add(id: ModuleId, kind: &str, x: f32) -> Op {
    Op::AddModule {
        id,
        kind: kind.into(),
        pos: Vec2 { x, y: 20.0 },
    }
}

fn set(target: ParamTarget, value: f32) -> Op {
    Op::SetParam { target, value }
}

fn set_on(id: ModuleId, param: &str, value: f32) -> Op {
    let param = param.into();
    set(ParamTarget::Module { id, param }, value)
}

fn jack(id: ModuleId, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

fn knob(id: ModuleId, param: &str) -> PortRef {
    PortRef::Param {
        id,
        param: param.into(),
    }
}

/// `ops` and the cables, with ids from 1 and the amount of those that are routes, as one group at
/// time 0, so every run writes the same bytes.
fn finish(mut ops: Vec<Op>, cables: Vec<(PortRef, PortRef, Option<f32>)>) -> PatchLog {
    for (id, (from, to, amount)) in (1..).zip(cables) {
        ops.push(Op::Connect { id, from, to });
        if let Some(value) = amount {
            let param = "amount".into();
            ops.push(set(ParamTarget::Cable { id, param }, value));
        }
    }
    let mut log = PatchLog::new();
    log.append_new(Op::Group { ops }, 0, Author::User);
    log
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
        ops.push(add(id, kind, x));
    }
    for (i, pin) in pins.iter().enumerate() {
        ops.push(set_on(VOICE, &format!("pin.{pin}"), i as f32));
    }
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
    let pitch = |to: &str, amount| (jack(PAD, "pitch"), knob(VOICE, to), Some(amount));
    match hit {
        "kick" => cables.push(pitch("tune_hz", octave(&kind))),
        "tom" => cables.push(pitch("tune_hz", octave(&kind))),
        "hat" => {
            let st = info(&kind, "tune_st");
            cables.push(pitch("tune_st", 60.0 / (st.max - st.min)));
            // The wheel at 1, which is what a kit holds, gives the voice's default open time.
            let open = info(&kind, "open_ms");
            let stored = 150.0;
            ops.push(set_on(VOICE, "open_ms", stored));
            let amount = open.to_norm(open.default) - open.to_norm(stored);
            cables.push((jack(PAD, "wheel"), knob(VOICE, "open_ms"), Some(amount)));
        }
        _ => {}
    }
    // The voice at its default level is louder than the bank's loudness window allows.
    if hit == "kick" {
        ops.push(set_on(OUT, "level_db", -1.0));
    }
    finish(ops, cables)
}

fn kit_log(kit: &str, trim: f32, drums: &[Drum]) -> PatchLog {
    let macros = macros(kit);
    let filtered = macros.iter().any(|m| m.1 == LADDER);
    let mut ops = Vec::new();
    let mut cables = Vec::new();
    if !macros.is_empty() {
        ops.push(add(MACRO, "macro", 24.0));
    }
    ops.push(add(
        KIT,
        "kit",
        if macros.is_empty() { 24.0 } else { 204.0 },
    ));
    if trim != 0.0 {
        ops.push(set_on(KIT, "level_db", trim));
    }
    for &(hit, level, values) in drums {
        let (id, name, place) = slot(hit);
        // The rack draws a slot inside its kit's card, so its place there does not matter.
        ops.push(add(id, "kit.slot", 24.0));
        let hit_log = log(hit);
        ops.push(Op::SetSound {
            id,
            value: Some(SoundRef {
                preset: format!("factory:presets/{hit}"),
                hash: content_hash(hit_log.state()),
                name: name.into(),
            }),
        });
        for &(param, value) in place {
            ops.push(set_on(id, param, value));
        }
        // A slot's level adds to its hit's own.
        let own = hit_log.state().modules[&OUT].params.get("level_db");
        ops.push(set_on(id, "level_db", level - own.unwrap_or(&0.0)));
        for (param, value) in values {
            ops.push(set_on(id, &format!("k.{VOICE}.{param}"), *value));
        }
        cables.push((jack(id, "out"), jack(KIT, "slots"), None));
    }
    let mut end = KIT;
    if filtered {
        ops.push(add(LADDER, "filter.ladder", 594.0));
        ops.push(set_on(LADDER, "resonance", 0.2));
        cables.push((jack(KIT, "out"), jack(LADDER, "in"), None));
        end = LADDER;
    }
    ops.push(add(KIT_OUT, "out", if filtered { 804.0 } else { 594.0 }));
    cables.push((jack(end, "out"), jack(KIT_OUT, "in"), None));
    for (i, &(name, id, param, [from, to], rest)) in macros.iter().enumerate() {
        let (kind, key) = match id {
            LADDER => ("filter.ladder", param.to_string()),
            _ => ("drum.kick", format!("k.{VOICE}.{param}")),
        };
        let travel = |v| info(kind, param).to_norm(v);
        let amount = travel(to) - travel(from);
        let m = format!("m{}", i + 1);
        ops.push(set_on(id, &key, from));
        ops.push(set_on(MACRO, &m, (travel(rest) - travel(from)) / amount));
        ops.push(set_on(MACRO, &format!("cc.{m}"), 20.0 + i as f32));
        ops.push(set_on(MACRO, &format!("pin.{m}"), (i + 1) as f32));
        ops.push(Op::SetLabel {
            id: MACRO,
            key: format!("name.{m}"),
            text: Some(name.into()),
        });
        cables.push((jack(MACRO, &m), knob(id, &key), Some(amount)));
    }
    finish(ops, cables)
}

/// Writes `<root>/<folder>/` for every hit and kit.
pub(crate) fn write(root: &Path) {
    for hit in HITS {
        kabl_core::save(&root.join(hit), &log(hit)).expect("save");
    }
    for (kit, trim, drums) in KITS {
        kabl_core::save(&root.join(kit), &kit_log(kit, trim, drums)).expect("save");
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
