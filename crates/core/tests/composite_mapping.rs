//! Presentation mapping on composite controls (schema 11): one control drives several params,
//! each through its own scale; a stored value outside the mapping is never rewritten by load,
//! save or display; an invalid mapping is refused at load. Files without a mapping keep their
//! schema and bytes.
use kabl_core::composite::{self, Curve, Mapping, Scale, Snapshot};
use kabl_core::format::{self, schema_for};
use kabl_core::{
    Composite, Definition, Exposure, ModuleId, Op, ParamTarget, PatchLog, PortRef, Source, Vec2,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const COMP: ModuleId = 1;
const VERB: ModuleId = 2;
const CLOCK: ModuleId = 3;

fn param(id: ModuleId, name: &str) -> PortRef {
    PortRef::Param {
        id,
        param: name.into(),
    }
}

fn lin(lo: f32, hi: f32) -> Scale {
    Scale {
        lo,
        hi,
        curve: Curve::Linear,
    }
}

/// "Amount", 0-100 %: compressor makeup 0-12 dB and reverb decay 0.5-8 s (exponential).
fn amount() -> Exposure {
    Exposure {
        label: "Amount".into(),
        target: param(COMP, "makeup_db"),
        also: vec![param(VERB, "decay_s")],
        mapping: Some(Mapping {
            default: None,
            display: lin(0.0, 100.0),
            unit: "%".into(),
            scales: vec![
                lin(0.0, 12.0),
                Scale {
                    lo: 0.5,
                    hi: 8.0,
                    curve: Curve::Exponential,
                },
            ],
        }),
    }
}

fn composite(controls: Vec<Exposure>) -> Composite {
    Composite {
        name: "Stage".into(),
        help: String::new(),
        definition: Definition {
            id: "test.stage".into(),
            version: 1,
        },
        parent: None,
        members: BTreeSet::from([COMP, VERB]),
        pos: Vec2::default(),
        ports: BTreeMap::new(),
        next_interface: controls.len() as u64 + 1,
        controls: (1..).zip(controls).collect(),
        panel: None,
        snapshots: Vec::new(),
    }
}

/// The compressor's makeup and the reverb's decay stored outside the mapping (-2 dB, 0.25 s).
fn log_with(c: Composite) -> PatchLog {
    let mut log = PatchLog::new();
    for (id, kind) in [(COMP, "compressor"), (VERB, "reverb"), (CLOCK, "clock")] {
        log.append(
            Op::AddModule {
                id,
                kind: kind.into(),
                pos: Vec2::default(),
            },
            0,
            Source::User,
        );
    }
    for (id, name, value) in [(COMP, "makeup_db", -2.0), (VERB, "decay_s", 0.25)] {
        log.append(
            Op::SetParam {
                target: ParamTarget::Module {
                    id,
                    param: name.into(),
                },
                value,
            },
            0,
            Source::User,
        );
    }
    log.append(
        Op::SetComposite {
            id: 1,
            value: Some(c),
        },
        0,
        Source::User,
    );
    log
}

fn stored(log: &PatchLog, id: ModuleId, name: &str) -> f32 {
    log.state().modules[&id].params[name]
}

fn save(log: &PatchLog) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    format::save(dir.path(), log).unwrap();
    let text = ["meta.toml", "log.jsonl"]
        .map(|f| std::fs::read_to_string(dir.path().join(f)).unwrap())
        .concat();
    (dir, text)
}

#[test]
fn one_move_writes_every_target_through_its_own_scale() {
    let mut log = log_with(composite(vec![amount()]));
    composite::validate(log.state()).unwrap();
    let e = &log.state().composites[&1].controls[&1];
    let writes = e.moved_to(50.0).unwrap();
    assert_eq!(writes.len(), 2, "every target is written");
    for (target, value) in writes {
        log.append(Op::SetParam { target, value }, 0, Source::User);
    }
    assert_eq!(stored(&log, COMP, "makeup_db"), 6.0);
    assert!((stored(&log, VERB, "decay_s") - 2.0).abs() < 1e-5);
    // The display value round-trips through the first target.
    let e = &log.state().composites[&1].controls[&1];
    assert!((e.shown(6.0).unwrap() - 50.0).abs() < 1e-4);
    let ends = e.moved_to(100.0).unwrap();
    assert_eq!(ends[0].1, 12.0);
    assert!((ends[1].1 - 8.0).abs() < 1e-5);
}

#[test]
fn a_mapping_saves_as_schema_11_and_round_trips() {
    let log = log_with(composite(vec![amount()]));
    assert_eq!(schema_for(&log), 11);
    let (dir, text) = save(&log);
    assert!(text.contains("schema_version = 11"), "{text}");
    assert!(text.contains("\"mapping\""), "{text}");
    let back = format::load(dir.path()).unwrap();
    assert_eq!(back.state(), log.state());

    let mut bytes = Vec::new();
    format::write_kabl(&mut bytes, &log).unwrap();
    assert_eq!(bytes[14], 11);
    assert_eq!(format::read_kabl(&bytes[..]).unwrap().state(), log.state());
}

#[test]
fn stored_values_outside_the_mapping_survive_load_save_and_display() {
    let log = log_with(composite(vec![amount()]));
    let (dir, _) = save(&log);
    let back = format::load(dir.path()).unwrap();
    assert_eq!(stored(&back, COMP, "makeup_db"), -2.0);
    assert_eq!(stored(&back, VERB, "decay_s"), 0.25);
    let (dir, _) = save(&back);
    let again = format::load(dir.path()).unwrap();
    assert_eq!(stored(&again, COMP, "makeup_db"), -2.0);
    assert_eq!(stored(&again, VERB, "decay_s"), 0.25);
    // Shown as it is: -2 dB on a 0-12 dB scale reads below 0 %, not pinned to it.
    let e = &again.state().composites[&1].controls[&1];
    let shown = e.shown(-2.0).unwrap();
    assert!((shown + 100.0 / 6.0).abs() < 1e-3, "{shown}");
}

/// A schema 10 file (faces: a snapshot) written before mappings existed.
const SCHEMA_10: &str = "tests/fixtures/mapping/schema10";

#[test]
fn a_schema_10_file_loads_and_resaves_byte_identical() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(SCHEMA_10);
    let log = format::load(&dir).unwrap();
    assert_eq!(schema_for(&log), 10);
    let c = &log.state().composites[&1];
    assert!(c.controls.values().all(|e| e.mapping.is_none()));
    let out = tempfile::tempdir().unwrap();
    format::save(out.path(), &log).unwrap();
    for file in ["meta.toml", "log.jsonl", "checkpoint.json"] {
        assert_eq!(
            std::fs::read(dir.join(file)).unwrap(),
            std::fs::read(out.path().join(file)).unwrap(),
            "{file}"
        );
    }
    assert_eq!(format::load(out.path()).unwrap().state(), log.state());
}

/// The fixture's content: an unmapped control and a snapshot (schema 10).
fn schema_10_log() -> PatchLog {
    let mut e = amount();
    e.also.clear();
    e.mapping = None;
    let mut c = composite(vec![e]);
    c.snapshots.push(Snapshot {
        id: 2,
        name: "Loud".into(),
        values: BTreeMap::from([(1, 6.0)]),
        morph_beats: 0.0,
        clock: Some(CLOCK),
    });
    c.next_interface = 3;
    log_with(c)
}

#[test]
fn the_schema_10_fixture_is_what_the_writer_makes_without_a_mapping() {
    let log = schema_10_log();
    let (dir, text) = save(&log);
    assert!(!text.contains("mapping"), "{text}");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(SCHEMA_10);
    for file in ["meta.toml", "log.jsonl"] {
        assert_eq!(
            std::fs::read(fixture.join(file)).unwrap(),
            std::fs::read(dir.path().join(file)).unwrap(),
            "{file}"
        );
    }
}

/// Saves `log`, applies `edit` to its log text, and loads it back.
fn load_edited(log: &PatchLog, edit: impl Fn(&str) -> String) -> Result<PatchLog, String> {
    let (dir, _) = save(log);
    let path = dir.path().join("log.jsonl");
    let text = edit(&std::fs::read_to_string(&path).unwrap());
    std::fs::write(&path, text).unwrap();
    format::load(dir.path()).map_err(|e| format!("{e:?}"))
}

#[test]
fn an_invalid_mapping_is_refused_at_load() {
    let log = log_with(composite(vec![amount()]));
    let display = r#""display":{"lo":0.0,"hi":100.0,"curve":"linear"}"#;
    assert!(load_edited(&log, |t| t.to_string()).is_ok());
    let cases = [
        r#""display":{"lo":5.0,"hi":5.0,"curve":"linear"}"#,
        r#""display":{"lo":null,"hi":100.0,"curve":"linear"}"#,
        r#""display":{"lo":0.0,"hi":100.0,"curve":"cubic"}"#,
        r#""display":{"lo":0.0,"hi":100.0,"curve":"exponential"}"#,
    ];
    for case in cases {
        let err = load_edited(&log, |t| {
            assert!(t.contains(display), "{t}");
            t.replace(display, case)
        })
        .unwrap_err();
        assert!(
            err.contains("mapping") || err.contains("Json"),
            "{case}: {err}"
        );
    }
    // NaN built in memory (JSON cannot carry it) is refused by validation.
    let mut c = composite(vec![amount()]);
    c.controls
        .get_mut(&1)
        .unwrap()
        .mapping
        .as_mut()
        .unwrap()
        .display
        .hi = f32::NAN;
    let err = composite::validate(log_with(c).state()).unwrap_err();
    assert!(err.contains("mapping"), "{err}");
}

#[test]
fn a_mapping_needs_one_scale_per_param_target() {
    let mut c = composite(vec![amount()]);
    let e = c.controls.get_mut(&1).unwrap();
    e.mapping.as_mut().unwrap().scales.pop();
    let err = composite::validate(log_with(c).state()).unwrap_err();
    assert!(err.contains("one scale per target"), "{err}");

    // Several targets without a mapping stay refused.
    let mut c = composite(vec![amount()]);
    c.controls.get_mut(&1).unwrap().mapping = None;
    let err = composite::validate(log_with(c).state()).unwrap_err();
    assert!(err.contains("control must bind a parameter"), "{err}");

    let mut c = composite(vec![amount()]);
    c.controls
        .get_mut(&1)
        .unwrap()
        .mapping
        .as_mut()
        .unwrap()
        .unit = "much too long".into();
    let err = composite::validate(log_with(c).state()).unwrap_err();
    assert!(err.contains("at most"), "{err}");

    let mut c = composite(vec![amount()]);
    c.controls
        .get_mut(&1)
        .unwrap()
        .mapping
        .as_mut()
        .unwrap()
        .unit = "d\nB".into();
    let err = composite::validate(log_with(c).state()).unwrap_err();
    assert!(err.contains("control characters"), "{err}");
}

#[test]
fn a_mapping_on_a_route_amount_is_refused() {
    let mut log = log_with(composite(vec![]));
    log.append(
        Op::Connect {
            id: 20,
            from: PortRef::Module {
                id: CLOCK,
                port: "out".into(),
            },
            to: param(COMP, "makeup_db"),
        },
        0,
        Source::User,
    );
    let mut c = composite(vec![Exposure {
        label: "Depth".into(),
        target: PortRef::CableParam {
            cable: 20,
            param: "amount".into(),
        },
        also: Vec::new(),
        mapping: Some(Mapping {
            default: None,
            display: lin(0.0, 100.0),
            unit: "%".into(),
            scales: vec![lin(-1.0, 1.0)],
        }),
    }]);
    c.members.insert(CLOCK);
    log.append(
        Op::SetComposite {
            id: 1,
            value: Some(c),
        },
        0,
        Source::User,
    );
    let err = composite::validate(log.state()).unwrap_err();
    assert!(err.contains("module parameters only"), "{err}");
}

#[test]
fn removing_a_target_keeps_the_mapping_for_the_rest() {
    let mut log = log_with(composite(vec![amount()]));
    let before = log.state().clone();
    log.append(Op::RemoveModule { id: COMP }, 0, Source::User);
    let e = &log.state().composites[&1].controls[&1];
    assert_eq!(e.target, param(VERB, "decay_s"));
    assert!(e.also.is_empty());
    let m = e.mapping.as_ref().unwrap();
    assert_eq!(m.scales.len(), 1);
    assert_eq!(m.scales[0].curve, Curve::Exponential);
    composite::validate(log.state()).unwrap();
    assert!(log.undo());
    assert_eq!(log.state(), &before);
}

/// A snapshot holds the first target's value; when that target goes, the value is carried to
/// the new first target at the same position, and undo puts it back.
#[test]
fn removing_the_first_target_carries_snapshot_values_to_the_next() {
    let mut c = composite(vec![amount()]);
    c.snapshots.push(Snapshot {
        id: 2,
        name: "Half".into(),
        values: BTreeMap::from([(1, 6.0)]),
        morph_beats: 0.0,
        clock: None,
    });
    c.next_interface = 3;
    let mut log = log_with(c);
    let before = log.state().clone();
    log.append(Op::RemoveModule { id: COMP }, 0, Source::User);
    // 6 dB is 50 % of 0-12 dB; 50 % of 0.5-8 s exponential is 2 s.
    let v = log.state().composites[&1].snapshots[0].values[&1];
    assert!((v - 2.0).abs() < 1e-5, "{v}");
    assert!(log.undo());
    assert_eq!(log.state(), &before);
    assert_eq!(log.state().composites[&1].snapshots[0].values[&1], 6.0);
}

/// The stored default position is optional: a mapping written before it existed loads with
/// none, and a mapping without one writes exactly the bytes it did before.
#[test]
fn a_mapping_without_a_default_loads_and_writes_as_before() {
    let before = r#"{"display":{"lo":0.0,"hi":100.0,"curve":"linear"},"unit":"%","scales":[{"lo":0.0,"hi":12.0,"curve":"linear"},{"lo":0.5,"hi":8.0,"curve":"exponential"}]}"#;
    let m: Mapping = serde_json::from_str(before).unwrap();
    assert_eq!(m.default, None);
    assert_eq!(Some(&m), amount().mapping.as_ref());
    assert_eq!(serde_json::to_string(&m).unwrap(), before);
}

/// A default too large for f32 reads as infinity: refused at load, as no position could use it.
#[test]
fn a_non_finite_default_is_refused_at_load() {
    let log = log_with(composite(vec![amount()]));
    let unit = r#""unit":"%""#;
    let err = load_edited(&log, |t| {
        assert!(t.contains(unit), "{t}");
        t.replace(unit, &format!(r#"{unit},"default":1e39"#))
    })
    .unwrap_err();
    assert!(err.contains("mapping default"), "{err}");
    let ok = load_edited(&log, |t| {
        t.replace(unit, &format!(r#"{unit},"default":0.5"#))
    });
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn a_stored_default_round_trips() {
    let mut e = amount();
    e.mapping.as_mut().unwrap().default = Some(0.25);
    let json = serde_json::to_string(&e).unwrap();
    assert!(json.contains(r#""default":0.25"#), "{json}");
    assert_eq!(serde_json::from_str::<Exposure>(&json).unwrap(), e);
}
