//! The factory composite `kabl.tone-stage` v1 (docs/composites/TONE-STAGE.md): it is what its
//! generator writes, has the interface BREADTH.md lists, is in the composite library, passes a
//! signal and keeps silence silent, each control and mod port reaches its inner param, at 0 dB
//! drive it is the filter and trim alone, and two in one rack are independent.
use kabl_core::{CompositeId, ModuleId, ParamTarget, PatchState, PortRef, Vec2};
use kabl_ui::{composites, PatchEditor};
use std::collections::BTreeMap;
use std::path::Path;

#[path = "../../../tools/examples/tone_stage_composite.rs"]
mod generator;

const SR: f32 = 48000.0;

fn jack(id: ModuleId, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

fn bank() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../composites")
}

fn package() -> composites::Package {
    let entry = composites::factory_entries(&bank())
        .into_iter()
        .find(|e| e.definition.id == "kabl.tone-stage" && e.definition.version == 1)
        .expect("kabl.tone-stage v1 is in the bank");
    composites::read_factory(&entry).unwrap()
}

fn port(e: &PatchEditor, id: CompositeId, label: &str) -> PortRef {
    e.state().composites[&id]
        .ports
        .values()
        .find(|x| x.label == label)
        .unwrap_or_else(|| panic!("no port {label}"))
        .target
        .clone()
}

/// The leaf and param a control of composite `id` sets.
fn control(e: &PatchEditor, id: CompositeId, label: &str) -> (ModuleId, String) {
    match &e.state().composites[&id]
        .controls
        .values()
        .find(|x| x.label == label)
        .unwrap_or_else(|| panic!("no control {label}"))
        .target
    {
        PortRef::Param { id, param } => (*id, param.clone()),
        other => panic!("{label}: {other:?}"),
    }
}

fn saw(e: &mut PatchEditor, y: f32) -> ModuleId {
    let id = e.add_module("osc.va", Vec2 { x: 24.0, y });
    e.set_param(id, "waveform", 2.0);
    e.set_param(id, "base_hz", 110.0);
    id
}

/// A 110 Hz saw into In, Tone Stage into the output, inserted into an empty rack. Returns the
/// saw and the card.
fn stage(e: &mut PatchEditor) -> (ModuleId, CompositeId) {
    let src = saw(e, 20.0);
    let out = e.add_module("out", Vec2 { x: 700.0, y: 20.0 });
    let id = composites::insert(e, &package()).unwrap();
    e.connect(jack(src, "out"), port(e, id, "In"));
    e.connect(port(e, id, "Out"), jack(out, "in"));
    (src, id)
}

/// Half a second, interleaved stereo.
fn render(p: &PatchState) -> Vec<f32> {
    let mut engine = kabl_engine::compile::compile(p, SR, 8).unwrap();
    let mut audio = Vec::new();
    while audio.len() < 48000 {
        engine.process_block();
        audio.extend(
            engine
                .left()
                .iter()
                .zip(engine.right())
                .flat_map(|(l, r)| [*l, *r]),
        );
    }
    audio
}

fn rms(s: &[f32]) -> f32 {
    (s.iter().map(|v| v * v).sum::<f32>() / s.len().max(1) as f32).sqrt()
}

fn worst(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .fold(0.0f32, |m, (x, y)| m.max((x - y).abs()))
}

/// The committed definition is what the generator writes, so the two cannot drift apart.
#[test]
fn the_committed_tone_stage_is_what_the_generator_writes() {
    let committed = std::fs::read(bank().join("tone-stage/v1.json")).unwrap();
    assert!(
        generator::bytes() == committed,
        "composites/tone-stage/v1.json differs from `tone_stage_composite write composites`"
    );
}

/// Inserted into an empty rack: the three modules, their two cables, the ports and every
/// control's target with its range and stored default, as TONE-STAGE.md lists them; everything
/// on the face.
#[test]
fn tone_stage_has_the_breadth_interface() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let id = composites::insert(&mut e, &package()).unwrap();
    let p = e.state();
    let c = &p.composites[&id];
    assert_eq!(c.name, "Tone Stage");
    let kinds: Vec<_> = c
        .members
        .iter()
        .map(|m| p.modules[m].kind.as_str())
        .collect();
    assert_eq!(kinds, ["drive", "filter.ladder", "gain"]);
    let [drive, tone, trim]: [ModuleId; 3] = c.members.iter().copied().collect::<Vec<_>>()[..]
        .try_into()
        .unwrap();
    let mut cables: Vec<_> = p
        .cables
        .values()
        .map(|x| (x.from.clone(), x.to.clone()))
        .collect();
    cables.sort_by_key(|x| format!("{x:?}"));
    let mut want = vec![
        (jack(drive, "out"), jack(tone, "in")),
        (jack(tone, "out"), jack(trim, "in")),
    ];
    want.sort_by_key(|x| format!("{x:?}"));
    assert_eq!(cables, want, "the internal cables, and nothing else");
    let ends = |m: &BTreeMap<u64, kabl_core::Exposure>| {
        m.iter()
            .map(|(&key, x)| {
                assert!(x.also.is_empty(), "{}: one target", x.label);
                assert!(x.mapping.is_none(), "{}: no mapping", x.label);
                (key, x.label.clone(), x.target.clone())
            })
            .collect::<Vec<_>>()
    };
    let param = |id, name: &str| PortRef::Param {
        id,
        param: name.into(),
    };
    assert_eq!(
        ends(&c.ports),
        [
            (1, "In".into(), jack(drive, "in")),
            (2, "Cutoff mod".into(), param(tone, "cutoff_hz")),
            (3, "Trim mod".into(), param(trim, "gain_db")),
            (4, "Out".into(), jack(trim, "out")),
        ]
    );
    // (label, param, min, max, default).
    let controls: Vec<_> = c
        .controls
        .values()
        .map(|x| {
            let PortRef::Param { id, param } = &x.target else {
                panic!("{} is not a parameter", x.label);
            };
            let m = &p.modules[id];
            let info = kabl_modules::registry::info_for(&m.kind).unwrap();
            let q = info.params.iter().find(|q| q.name == param).unwrap();
            let stored = m.params.get(param).copied().unwrap_or(q.default);
            (x.label.clone(), *id, param.clone(), q.min, q.max, stored)
        })
        .collect();
    let expected: Vec<_> = [
        ("Drive", drive, "drive_db", 0.0, 36.0, 6.0),
        ("Drive trim", drive, "trim_db", -24.0, 12.0, -2.0),
        ("Tone", tone, "cutoff_hz", 20.0, 20000.0, 3200.0),
        ("Resonance", tone, "resonance", 0.0, 1.0, 0.2),
        ("Trim", trim, "gain_db", -60.0, 24.0, 0.0),
    ]
    .into_iter()
    .map(|(l, id, n, lo, hi, d)| (l.to_string(), id, n.to_string(), lo, hi, d))
    .collect();
    assert_eq!(controls, expected);
    let keys: Vec<_> = c.controls.keys().copied().collect();
    assert_eq!(keys, [5, 6, 7, 8, 9]);
    let face = c.panel.as_ref().expect("a face");
    for key in c.ports.keys().chain(c.controls.keys()) {
        assert!(face.placements.contains_key(key), "{key} on the face");
    }
}

/// The composite library (the Sounds browser's Composites section) lists it as a factory
/// definition.
#[test]
fn tone_stage_is_in_the_composite_library() {
    let user = tempfile::tempdir().unwrap();
    let shelf = composites::shelf(Some(&bank()), user.path());
    let d = shelf
        .defs
        .iter()
        .find(|d| d.id == "kabl.tone-stage")
        .expect("listed");
    assert!(d.factory);
    assert_eq!(d.name, "Tone Stage");
    assert!(d.matches("tone stage"));
}

/// A saw into In comes out; with nothing on In, the output is silent.
#[test]
fn tone_stage_passes_a_signal_and_keeps_silence_silent() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (src, _) = stage(&mut e);
    let audio = render(e.state());
    assert!(rms(&audio) > 0.01, "Out sounds: RMS {}", rms(&audio));
    e.remove_module(src);
    let silent = render(e.state());
    assert!(silent.iter().all(|s| s.is_finite()));
    assert!(rms(&silent) < 1e-6, "silence in: RMS {}", rms(&silent));
}

/// Each control writes its inner param, and the new value changes what comes out; a signal on
/// each mod port changes it too.
#[test]
fn each_control_and_mod_port_reaches_its_inner_param() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (_, id) = stage(&mut e);
    let before = render(e.state());
    for (label, v) in [
        ("Drive", 24.0),
        ("Drive trim", -9.0),
        ("Tone", 400.0),
        ("Resonance", 0.6),
        ("Trim", -8.0),
    ] {
        let mut m = PatchEditor::seed_from(e.state());
        let (leaf, param) = control(&m, id, label);
        m.set_param_gesture(
            ParamTarget::Module {
                id: leaf,
                param: param.clone(),
            },
            v,
            true,
        );
        assert_eq!(m.state().modules[&leaf].params[&param], v, "{label}");
        let moved = render(m.state());
        let d = worst(&before, &moved);
        assert!(d > 1e-3, "{label} changes the output: off by {d}");
    }
    for label in ["Cutoff mod", "Trim mod"] {
        let mut m = PatchEditor::seed_from(e.state());
        let lfo = m.add_module("osc.va", Vec2 { x: 24.0, y: 420.0 });
        m.set_param(lfo, "base_hz", 3.0);
        m.connect(jack(lfo, "out"), port(&m, id, label));
        let d = worst(&before, &render(m.state()));
        assert!(d > 1e-3, "{label} changes the output: off by {d}");
    }
}

/// At 0 dB drive and 0 dB drive trim the card is the ladder and the trim alone, sample for
/// sample within float tolerance.
#[test]
fn at_no_drive_it_is_the_filter_and_trim_alone() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (_, id) = stage(&mut e);
    let (drive, _) = control(&e, id, "Drive");
    e.set_param(drive, "drive_db", 0.0);
    e.set_param(drive, "trim_db", 0.0);
    let card = render(e.state());
    let mut f = PatchEditor::seed_from(&PatchState::default());
    let src = saw(&mut f, 20.0);
    let out = f.add_module("out", Vec2 { x: 700.0, y: 20.0 });
    let mut prev = src;
    for label in ["Tone", "Trim"] {
        let leaf = &e.state().modules[&control(&e, id, label).0];
        let m = f.add_module(&leaf.kind, Vec2 { x: 300.0, y: 20.0 });
        for (name, v) in &leaf.params {
            f.set_param(m, name, *v);
        }
        f.connect(jack(prev, "out"), jack(m, "in"));
        prev = m;
    }
    f.connect(jack(prev, "out"), jack(out, "in"));
    let flat = render(f.state());
    assert!(rms(&flat) > 0.01);
    let d = worst(&card, &flat);
    assert!(d < 1e-6, "no drive: off by {d}");
}

/// Two cards in one rack: moving one's Tone leaves the other's, and the other's output, alone.
#[test]
fn two_tone_stages_in_one_rack_are_independent() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (_, a) = stage(&mut e);
    let src = saw(&mut e, 820.0);
    let b = composites::insert(&mut e, &package()).unwrap();
    assert_ne!(a, b);
    let (ta, _) = control(&e, a, "Tone");
    let (tb, _) = control(&e, b, "Tone");
    assert_ne!(ta, tb, "each card has its own ladder");
    e.connect(jack(src, "out"), port(&e, b, "In"));
    // Only a feeds the output: b's Tone must not change it.
    let before = render(e.state());
    e.set_param(tb, "cutoff_hz", 300.0);
    assert_eq!(e.state().modules[&ta].params["cutoff_hz"], 3200.0);
    let after = render(e.state());
    assert!(before == after, "b's Tone leaves a's output alone");
    e.set_param(ta, "cutoff_hz", 300.0);
    assert!(
        worst(&before, &render(e.state())) > 1e-3,
        "a's Tone moves a"
    );
}
