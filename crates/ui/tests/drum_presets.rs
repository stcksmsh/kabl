//! The five factory drum hits under `patches/presets/`: each links as a hit with its pins, is
//! what its generator writes, and sounds like the bare drum voice at its defaults. And the seven
//! factory kits made of those hits, against the drum voices of the presets they come from.
use kabl_core::sound_ref::Linker;
use kabl_core::{Op, ParamTarget, PatchState, PortRef, Vec2};
use kabl_engine::{compile::compile, graph::BLOCK, sound_ref::expand};
use std::collections::{BTreeMap, BTreeSet};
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

fn add(p: &mut PatchState, id: u64, kind: &str) {
    p.apply(&Op::AddModule {
        id,
        kind: kind.into(),
        pos: Vec2 { x: 0.0, y: 0.0 },
    });
}

fn wire(p: &mut PatchState, from: (u64, &str), to: (u64, &str)) {
    let id = p.cables.keys().last().map_or(1, |id| id + 1);
    let [from, to] = [from, to].map(|(id, port)| PortRef::Module {
        id,
        port: port.into(),
    });
    p.apply(&Op::Connect { id, from, to });
}

/// Adds the bare voice at its module defaults behind a pad and cables it to the jack `to`,
/// without the hit's routes. `gates` are the pad-to-voice trigger cables.
fn add_voice(
    p: &mut PatchState,
    hit: &str,
    gates: &[(&str, &str)],
    [pad, voice]: [u64; 2],
    to: (u64, &str),
) {
    add(p, pad, "drum.pad");
    add(p, voice, &format!("drum.{hit}"));
    for &(from, to) in gates {
        wire(p, (pad, from), (voice, to));
    }
    wire(p, (pad, "velocity"), (voice, "velocity"));
    wire(p, (pad, "accent"), (voice, "accent"));
    wire(p, (voice, "out"), to);
}

/// The bare voice behind the hit's pad and out.
fn bare(hit: &str, gates: &[(&str, &str)]) -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, 3, "out");
    add_voice(&mut p, hit, gates, [1, 2], (3, "in"));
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
    strike(state, wheel, &[36], 1)
}

/// `notes` together at velocity 127, and again at 60 after `secs`, for `secs` each. The sides
/// take turns sample by sample.
fn strike(state: &PatchState, wheel: u8, notes: &[u8], secs: usize) -> Vec<f32> {
    let mut c = compile(state, 48000.0, 8).unwrap();
    let mut audio = Vec::new();
    for b in 0..2 * secs * 48000 / BLOCK {
        if b == 0 || b == secs * 48000 / BLOCK {
            let velocity = if b == 0 { 127 } else { 60 };
            c.for_each_drum_pad(|d| {
                d.set_wheel(wheel);
                for &note in notes {
                    d.note_on(0, note, velocity);
                }
            });
        }
        c.process_block();
        audio.extend(c.left().iter().zip(c.right()).flat_map(|(l, r)| [l, r]));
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
    let mut ours = committed("hat");
    set(&mut ours, 1, "tune", 5.0);
    let mut reference = bare("hat", gates("hat"));
    set(&mut reference, 2, "tune_st", 5.0);
    let db = residual_db(&render(&ours, 0), &render(&reference, 0));
    println!("TUNE hat: {db:.1} dB");
    assert!(db <= -80.0, "hat five semitones up: residual {db:.1} dB");
    let hat = committed("hat");
    let closed = render(&bare("hat", &[("gate", "closed")]), 0);
    // The pad fires `gate` at wheel 0, so this cable strikes the open hat without the wheel.
    let open = render(&bare("hat", &[("gate", "open")]), 0);
    assert!(residual_db(&closed, &open) > -40.0);
    assert!(residual_db(&render(&hat, 0), &closed) <= -120.0);
    assert!(residual_db(&render(&hat, 127), &open) <= -120.0);
}

type Values = &'static [(&'static str, f32)];

/// A drum of a kit: the hit, its slot's level, the values it stores in the hit's voice, and what
/// the voice of the source preset stores.
type Drum = (&'static str, f32, Values, Values);

struct Kit {
    folder: &'static str,
    trim: f32,
    drums: &'static [Drum],
}

/// The kits of docs/presets/ORGANISATION.md 4.6, each with the voices of the preset it comes
/// from: corner-store, still-water, lichen, laundromat, gantry, dead-calm and loading-dock. The
/// kick's levels are 1 dB up for the -1 dB at the kick hit's `out`.
const KITS: [Kit; 7] = [
    Kit {
        folder: "groove-kit",
        trim: -8.0,
        drums: &[
            (
                "kick",
                1.0,
                &[("decay_ms", 160.0), ("drive_db", 3.0)],
                &[("decay_ms", 200.0), ("drive_db", 4.0), ("level_db", -3.0)],
            ),
            (
                "snare",
                -4.0,
                &[("decay_ms", 220.0)],
                &[("decay_ms", 220.0), ("level_db", -7.0)],
            ),
            ("clap", 0.0, &[("level_db", -9.0)], &[("level_db", -9.0)]),
            ("hat", 0.0, &[("level_db", -11.0)], &[("level_db", -11.0)]),
            ("tom", -3.0, &[], &[("level_db", -6.0)]),
        ],
    },
    Kit {
        folder: "still-kit",
        trim: -7.0,
        drums: &[
            (
                "kick",
                -2.0,
                &[("decay_ms", 500.0), ("drive_db", 0.0)],
                &[("decay_ms", 500.0), ("drive_db", 0.0), ("level_db", -6.0)],
            ),
            (
                "snare",
                -9.0,
                &[("decay_ms", 220.0)],
                &[("decay_ms", 220.0), ("level_db", -12.0)],
            ),
            ("clap", 0.0, &[("level_db", -14.0)], &[("level_db", -14.0)]),
            ("hat", 0.0, &[("level_db", -2.0)], &[("level_db", -2.0)]),
            ("tom", -5.0, &[], &[("level_db", -8.0)]),
        ],
    },
    Kit {
        folder: "soft-kit",
        trim: 0.0,
        drums: &[
            (
                "kick",
                -6.0,
                &[("tune_hz", 55.0), ("decay_ms", 260.0), ("drive_db", 8.0)],
                &[
                    ("tune_hz", 55.0),
                    ("decay_ms", 260.0),
                    ("drive_db", 8.0),
                    ("level_db", -10.0),
                ],
            ),
            (
                "snare",
                -17.0,
                &[("decay_ms", 180.0)],
                &[("decay_ms", 180.0), ("level_db", -20.0)],
            ),
            ("clap", 0.0, &[("level_db", -16.0)], &[("level_db", -16.0)]),
            ("hat", 0.0, &[("level_db", -22.0)], &[("level_db", -22.0)]),
            (
                "tom",
                -17.0,
                &[("tune_hz", 180.0), ("decay_ms", 170.0)],
                &[("tune_hz", 180.0), ("decay_ms", 170.0), ("level_db", -20.0)],
            ),
        ],
    },
    Kit {
        folder: "drum-kit",
        trim: 0.0,
        drums: &[
            (
                "kick",
                -4.0,
                &[("tune_hz", 45.0), ("decay_ms", 250.0), ("drive_db", 8.0)],
                &[
                    ("tune_hz", 55.0),
                    ("decay_ms", 250.0),
                    ("drive_db", 8.0),
                    ("level_db", -8.0),
                ],
            ),
            (
                "snare",
                -5.0,
                &[("decay_ms", 200.0)],
                &[("decay_ms", 200.0), ("level_db", -8.0)],
            ),
            ("clap", 0.0, &[("level_db", -10.0)], &[("level_db", -10.0)]),
            ("hat", 0.0, &[("level_db", -16.0)], &[("level_db", -16.0)]),
            (
                "tom",
                -7.0,
                &[("tune_hz", 120.0), ("decay_ms", 300.0)],
                &[("tune_hz", 120.0), ("decay_ms", 300.0), ("level_db", -10.0)],
            ),
        ],
    },
    Kit {
        folder: "gantry-kit",
        trim: -6.0,
        drums: &[
            (
                "kick",
                -3.0,
                &[("tune_hz", 52.0), ("decay_ms", 300.0), ("drive_db", 10.0)],
                &[
                    ("tune_hz", 52.0),
                    ("decay_ms", 300.0),
                    ("drive_db", 10.0),
                    ("level_db", -7.0),
                ],
            ),
            (
                "snare",
                -3.0,
                &[("decay_ms", 200.0)],
                &[("decay_ms", 200.0), ("level_db", -6.0)],
            ),
            ("clap", 0.0, &[("level_db", -9.0)], &[("level_db", -9.0)]),
            ("hat", 0.0, &[("level_db", -12.0)], &[("level_db", -12.0)]),
            (
                "tom",
                -5.0,
                &[("tune_hz", 120.0), ("decay_ms", 300.0)],
                &[("tune_hz", 120.0), ("decay_ms", 300.0), ("level_db", -8.0)],
            ),
        ],
    },
    Kit {
        folder: "impact-kit",
        trim: 0.0,
        drums: &[
            (
                "kick",
                -8.0,
                &[("tune_hz", 40.0), ("decay_ms", 1800.0), ("drive_db", 6.0)],
                &[
                    ("tune_hz", 40.0),
                    ("decay_ms", 1800.0),
                    ("drive_db", 6.0),
                    ("level_db", -12.0),
                ],
            ),
            (
                "tom",
                -7.0,
                &[("tune_hz", 90.0), ("decay_ms", 600.0)],
                &[("tune_hz", 90.0), ("decay_ms", 600.0), ("level_db", -10.0)],
            ),
        ],
    },
    Kit {
        folder: "dock-kit",
        trim: -4.0,
        drums: &[
            (
                "kick",
                1.0,
                &[("tune_hz", 50.0), ("decay_ms", 300.0), ("drive_db", 10.0)],
                &[("decay_ms", 300.0), ("drive_db", 10.0), ("level_db", -3.0)],
            ),
            ("clap", 0.0, &[("level_db", -9.0)], &[("level_db", -9.0)]),
            ("hat", 0.0, &[("level_db", -10.0)], &[("level_db", -10.0)]),
        ],
    },
];

/// The macros of a kit: name, where it rests, the slot or module and the param it moves, the
/// amount.
type Macro = (&'static str, f32, u64, &'static str, f32);

fn macros(folder: &str) -> &'static [Macro] {
    match folder {
        "groove-kit" => &[
            ("Decay", 0.308, 10, "k.2.decay_ms", 0.206),
            ("Drive", 0.2, 10, "k.2.drive_db", 1.0 / 6.0),
        ],
        "drum-kit" => &[
            ("Kick Tune", 0.546, 10, "k.2.tune_hz", 0.265),
            ("Bus Tone", 1.0, 4, "cutoff_hz", 0.375),
        ],
        _ => &[],
    }
}

/// The slot id of a hit, its name, the notes (closed, pedal, open), the pan and the choke group.
fn place(hit: &str) -> (u64, &'static str, [f32; 3], f32, f32) {
    match hit {
        "kick" => (10, "Kick", [36.0, -1.0, -1.0], 0.0, 0.0),
        "snare" => (11, "Snare", [38.0, -1.0, -1.0], -0.1, 0.0),
        "clap" => (12, "Clap", [39.0, -1.0, -1.0], 0.1, 0.0),
        "hat" => (13, "Hat", [42.0, 44.0, 46.0], 0.25, 1.0),
        "tom" => (14, "Tom", [45.0, -1.0, -1.0], -0.2, 0.0),
        _ => panic!("{hit}"),
    }
}

/// The committed kit, with the references to its hits.
fn kit(folder: &str) -> PatchState {
    let log = kabl_core::load(&patches().join("presets").join(folder)).unwrap();
    log.state().clone()
}

/// Two seconds at each velocity of `notes` in a kit, its hits in place of the references.
fn play_kit(kit: &PatchState, notes: &[u8]) -> Vec<f32> {
    let linker = Linker::new(Some(patches()), None);
    strike(&expand(kit, &linker), 0, notes, 2)
}

/// Today's voices of a kit, each behind its own pad, at the ids of the slots. A chain
/// of mixers sums them into `out`, for Drum Kit through the ladder of `kabl.drum-kit`. `changed` replaces values of the voices.
fn voices(k: &Kit, changed: &[(u64, &str, f32)]) -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, 2, "out");
    let mut to = 2;
    if k.folder == "drum-kit" {
        to = 4;
        add(&mut p, 4, "filter.ladder");
        set(&mut p, 4, "resonance", 0.2);
        set(&mut p, 4, "cutoff_hz", 20000.0);
        wire(&mut p, (4, "out"), (2, "in"));
    }
    let mut sum = None;
    for (hit, _, _, voice) in k.drums {
        let (id, _, notes, _, _) = place(hit);
        let (pad, mixer) = (100 + id, 200 + id);
        add(&mut p, mixer, "mixer");
        if let Some(before) = sum.replace(mixer) {
            wire(&mut p, (before, "out"), (mixer, "in1"));
        }
        add_voice(&mut p, hit, gates(hit), [pad, id], (mixer, "in2"));
        for (name, note) in ["note", "pedal", "open"].into_iter().zip(notes) {
            set(&mut p, pad, name, note);
        }
        for &(param, value) in *voice {
            set(&mut p, id, param, value);
        }
    }
    wire(&mut p, (sum.unwrap(), "out"), (to, "in"));
    for &(id, param, value) in changed {
        set(&mut p, id, param, value);
    }
    p
}

/// What a param of the kit comes to through the macros, by the rounding of a route: into the
/// knob's travel and back.
fn reached(kit: &PatchState, id: u64, key: &str, info: &kabl_modules::ParamInfo) -> f32 {
    let stored = kit.modules[&id].params.get(key).copied();
    let to = PortRef::Param {
        id,
        param: key.into(),
    };
    let mut travel = info.to_norm(stored.unwrap_or(info.default));
    for c in kit.cables.values().filter(|c| c.to == to) {
        let PortRef::Module { id, port } = &c.from else {
            panic!("a macro moves {key}")
        };
        travel += kit.modules[id].params[port] * c.params["amount"];
    }
    info.from_norm(travel)
}

#[test]
fn the_factory_kits_hold_the_documented_values() {
    let linker = Linker::new(Some(patches()), None);
    for k in &KITS {
        let name = k.folder;
        let l = linker
            .link(&format!("factory:presets/{name}"))
            .unwrap_or_else(|| panic!("{name} does not link"));
        assert!(l.supported, "{name}");
        assert_eq!(l.kit, Some(1), "{name}");
        let stored = |id: u64, param: &str| l.state.modules[&id].params.get(param).copied();
        assert_eq!(stored(1, "level_db").unwrap_or(0.0), k.trim, "{name}: trim");

        let mut kinds = BTreeMap::from([(1, "kit"), (2, "out")]);
        for &(hit, level, values, _) in k.drums {
            let (id, title, [note, pedal, open], pan, choke) = place(hit);
            kinds.insert(id, "kit.slot");
            let reference = &l.state.sounds[&id];
            assert_eq!(reference.preset, format!("factory:presets/{hit}"));
            assert_eq!(reference.name, title);
            assert_eq!(linker.link(&reference.preset).unwrap().name, title);
            let cable = |c: &&kabl_core::CableState| {
                let jack = |id, port: &str| PortRef::Module {
                    id,
                    port: port.into(),
                };
                c.from == jack(id, "out") && c.to == jack(1, "slots")
            };
            assert_eq!(
                l.state.cables.values().filter(cable).count(),
                1,
                "{name}: {hit}"
            );
            for (param, want) in [
                ("note", note),
                ("pedal_note", pedal),
                ("open_note", open),
                ("level_db", level),
                ("pan", pan),
                ("transpose", 0.0),
                ("choke", choke),
                ("mute", 0.0),
                ("solo", 0.0),
                ("velocity", 1.0),
            ] {
                let info = kabl_modules::builtins::SLOT_PARAMS;
                let info = info.iter().find(|p| p.name == param).unwrap();
                let got = stored(id, param).unwrap_or(info.default);
                assert_eq!(got, want, "{name}: {hit} {param}");
            }
            let of_hit: BTreeMap<_, _> = l.state.modules[&id]
                .params
                .iter()
                .filter_map(|(key, v)| Some((key.strip_prefix("k.2.")?, *v)))
                .collect();
            assert_eq!(of_hit, values.iter().copied().collect(), "{name}: {hit}");
        }

        let macros = macros(name);
        if !macros.is_empty() {
            kinds.insert(3, "macro");
        }
        for (m, &(label, rest, id, param, amount)) in (1..).zip(macros) {
            let m = format!("m{m}");
            assert_eq!(l.state.labels[&3][&format!("name.{m}")], label);
            assert!((stored(3, &m).unwrap() - rest).abs() < 0.001, "{label}");
            let from = PortRef::Module { id: 3, port: m };
            let to = PortRef::Param {
                id,
                param: param.into(),
            };
            let mut routes = l.state.cables.values().filter(|c| c.from == from);
            let route = routes.next().unwrap();
            assert_eq!(route.to, to, "{label}");
            assert!((route.params["amount"] - amount).abs() < 0.001, "{label}");
            assert!(routes.next().is_none(), "{label} moves one thing");
        }
        if name == "drum-kit" {
            kinds.insert(4, "filter.ladder");
            assert_eq!(stored(4, "cutoff_hz"), Some(1500.0));
            assert_eq!(stored(4, "resonance"), Some(0.2));
        }
        let modules = l.state.modules.iter();
        let modules: BTreeMap<_, _> = modules.map(|(&id, m)| (id, m.kind.as_str())).collect();
        assert_eq!(modules, kinds, "{name}: nothing else, so no master stage");
    }
}

#[test]
fn the_committed_kits_are_what_the_generator_writes() {
    let dir = tempfile::tempdir().unwrap();
    generator::write(dir.path());
    for (kit, _, _) in generator::KITS {
        for file in ["checkpoint.json", "log.jsonl"] {
            let written = std::fs::read(dir.path().join(kit).join(file)).unwrap();
            let committed = std::fs::read(patches().join("presets").join(kit).join(file)).unwrap();
            assert!(
                written == committed,
                "patches/presets/{kit}/{file} differs from `presets_drums write patches/presets`"
            );
        }
    }
}

#[test]
fn every_kit_is_todays_voices() {
    for k in &KITS {
        let mut ours = kit(k.folder);
        ours.modules.get_mut(&1).unwrap().params.remove("level_db");
        let mut changed = Vec::new();
        let mut round = |id, key: &str, info: &'static kabl_modules::ParamInfo, today: f32| {
            let value = reached(&ours, id, key, info);
            assert!(
                (value - today).abs() <= today.abs() * 1e-6,
                "{}: {} is {value}, today {today}",
                k.folder,
                info.name
            );
            changed.push((id, info.name, value));
        };
        let mut notes = Vec::new();
        for (hit, _, _, voice) in k.drums {
            let (id, _, own, _, _) = place(hit);
            notes.extend(own.into_iter().filter(|&n| n >= 0.0).map(|n| n as u8));
            // Behind a route: the hit's own from its pad, or a macro of the kit.
            let mut routed: BTreeSet<&str> = match *hit {
                "kick" | "tom" => ["tune_hz"].into(),
                "hat" => ["tune_st"].into(),
                _ => BTreeSet::new(),
            };
            let moved = macros(k.folder).iter().filter(|m| m.2 == id);
            routed.extend(moved.map(|m| m.3.strip_prefix("k.2.").unwrap()));
            for param in routed {
                let info = generator::info(&format!("drum.{hit}"), param);
                let today = voice.iter().find(|v| v.0 == param);
                let today = today.map_or(info.default, |v| v.1);
                round(id, &format!("k.2.{param}"), info, today);
            }
        }
        if k.folder == "drum-kit" {
            let info = generator::info("filter.ladder", "cutoff_hz");
            round(4, "cutoff_hz", info, 20000.0);
        }
        if k.drums.iter().any(|d| d.0 == "hat") {
            // Pads with a note hold the wheel at 1, which takes the hit's 150 ms to the default.
            let info = generator::info("drum.hat", "open_ms");
            let value = info.from_norm(info.to_norm(info.default));
            assert!((value - info.default).abs() <= info.default * 1e-6);
            changed.push((13, "open_ms", value));
        }
        let reference = voices(k, &changed);
        for (hit, ..) in k.drums {
            let slot = ours.modules.get_mut(&place(hit).0).unwrap();
            slot.params.remove("pan");
        }
        let mut worst = f64::MIN;
        for struck in notes.chunks(1).chain([&notes[..]]) {
            let db = residual_db(&play_kit(&ours, struck), &strike(&reference, 0, struck, 2));
            worst = worst.max(db);
            assert!(db <= -120.0, "{} {struck:?}: residual {db:.1} dB", k.folder);
        }
        println!("NULL {}: {worst:.1} dB", k.folder);
    }
}

/// The highest peak of all drums of `kit` struck together `strikes` times in one engine, `every`
/// frames apart, with the hat's `hat` note. The noise and the hat's oscillators run on between
/// strikes, so each strike has another peak.
fn together(kit: &PatchState, hat: u8, velocity: u8, strikes: usize, every: usize) -> f32 {
    let mut c = compile(kit, 48000.0, 8).unwrap();
    let mut peak = 0.0_f32;
    for _ in 0..strikes {
        c.for_each_drum_pad(|d| {
            for note in [36, 38, 39, hat, 45] {
                d.note_on(0, note, velocity);
            }
        });
        for _ in 0..every / BLOCK {
            c.process_block();
            let both = c.left().iter().chain(c.right());
            peak = both.fold(peak, |m, v| m.max(v.abs()));
        }
    }
    peak
}

/// The highest peak in dBFS of 200 strikes at full velocity in one engine, and of one strike in
/// a new engine at every velocity.
fn together_db(k: &Kit) -> [f64; 2] {
    let state = expand(&kit(k.folder), &Linker::new(Some(patches()), None));
    let seconds = if k.folder == "impact-kit" { 4 } else { 1 };
    let hats = [42, 46];
    let long = hats.map(|hat| together(&state, hat, 127, 200, seconds * 48000));
    let sweep = hats.map(|hat| {
        let peaks = (1..=127).map(|velocity| together(&state, hat, velocity, 1, 24000));
        peaks.fold(0.0, f32::max)
    });
    [long, sweep].map(|p| 20.0 * f64::from(p[0].max(p[1])).log10())
}

#[test]
fn no_kit_clips_with_all_its_drums_together() {
    let peaks = std::thread::scope(|s| {
        let jobs = KITS.each_ref().map(|k| s.spawn(move || together_db(k)));
        jobs.map(|j| j.join().unwrap())
    });
    let mut over = Vec::new();
    for (k, [long, sweep]) in KITS.iter().zip(peaks) {
        let line = format!("{}: long run {long:.2}, sweep {sweep:.2} dBFS", k.folder);
        println!("TOGETHER {line}");
        if long.max(sweep) > -0.3 {
            over.push(line);
        }
    }
    assert!(over.is_empty(), "above -0.3 dBFS: {over:#?}");
}

/// RMS of the left and the right side.
fn sides(audio: &[f32]) -> [f64; 2] {
    [0, 1].map(|side| {
        let of = audio.iter().skip(side).step_by(2);
        let sum: f64 = of.map(|v| f64::from(*v).powi(2)).sum();
        (sum / (audio.len() / 2) as f64).sqrt()
    })
}

#[test]
fn the_kits_are_panned() {
    let full: Vec<_> = KITS.iter().filter(|k| k.drums.len() == 5).collect();
    assert_eq!(full.len(), 5);
    for k in full {
        let state = kit(k.folder);
        let [kick, snare, hat, tom] = [36, 38, 42, 45].map(|n| sides(&play_kit(&state, &[n])));
        let name = k.folder;
        assert!(kick[0] > 0.0);
        assert_eq!(kick[0], kick[1], "{name}: the kick is in the middle");
        assert!(hat[1] > 1.1 * hat[0], "{name}: hat {hat:?}");
        assert!(snare[0] > 1.1 * snare[1], "{name}: snare {snare:?}");
        assert!(tom[0] > 1.1 * tom[1], "{name}: tom {tom:?}");
    }
}

/// The energy above about 5 kHz on the left: what two one-pole high-passes leave.
fn treble(audio: &[f32]) -> f64 {
    let pole = (-std::f64::consts::TAU * 5000.0 / 48000.0).exp();
    let mut low = [0.0_f64; 2];
    let mut sum = 0.0;
    for v in audio.iter().step_by(2) {
        let mut x = f64::from(*v);
        for low in &mut low {
            *low = x + (*low - x) * pole;
            x -= *low;
        }
        sum += x * x;
    }
    sum
}

#[test]
fn the_kit_macros_reach_their_drums() {
    let find = |folder| KITS.iter().find(|k| k.folder == folder).unwrap();
    for (folder, m, param, ends) in [
        ("groove-kit", "m1", "decay_ms", [160.0, 330.0]),
        ("groove-kit", "m2", "drive_db", [3.0, 8.0]),
        ("drum-kit", "m1", "tune_hz", [45.0, 65.0]),
    ] {
        let mut ours = kit(folder);
        ours.modules.get_mut(&1).unwrap().params.remove("level_db");
        for (at, value) in [0.0, 1.0].into_iter().zip(ends) {
            set(&mut ours, 3, m, at);
            let reference = voices(find(folder), &[(10, param, value)]);
            let db = residual_db(&play_kit(&ours, &[36]), &strike(&reference, 0, &[36], 2));
            println!("MACRO {folder} {param} {value}: {db:.1} dB");
            assert!(db <= -80.0, "{folder} {param} {value}: residual {db:.1} dB");
        }
    }
    let mut ours = kit("drum-kit");
    let open = treble(&play_kit(&ours, &[42]));
    set(&mut ours, 3, "m2", 0.0);
    let closed = treble(&play_kit(&ours, &[42]));
    println!(
        "BUS TONE hat treble: {:.1} dB",
        10.0 * (closed / open).log10()
    );
    assert!(closed < 0.1 * open, "Bus Tone at 0: {closed} of {open}");
}
