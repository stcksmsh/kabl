//! The factory composite `kabl.amp-env` v1 (docs/composites/AMP-ENV.md): it is what its
//! generator writes, has the interface BREADTH.md lists, is in the composite library, stays
//! silent with no gate and settles at the sustain level with the gate held, each control reaches
//! its inner param, Env Out carries the envelope, it is the flat envelope and VCA sample for
//! sample even at sustain 0 and the shortest release, and two in one rack are independent.
use kabl_core::{CompositeId, ModuleId, ParamTarget, PatchState, PortRef, Vec2};
use kabl_ui::{composites, PatchEditor};
use std::collections::BTreeMap;
use std::path::Path;

#[path = "../../../tools/examples/amp_env_composite.rs"]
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
        .find(|e| e.definition.id == "kabl.amp-env" && e.definition.version == 1)
        .expect("kabl.amp-env v1 is in the bank");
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

/// A clock at 120 BPM: a 62.5 ms gate every 125 ms.
fn clock(e: &mut PatchEditor, y: f32) -> ModuleId {
    let id = e.add_module("clock", Vec2 { x: 24.0, y });
    e.set_param(id, "bpm", 120.0);
    id
}

/// A 110 Hz saw into In, Amp Env's Out into the output, inserted into an empty rack. Returns the
/// saw, the output and the card. Gate is left open.
fn amp(e: &mut PatchEditor) -> (ModuleId, ModuleId, CompositeId) {
    let src = saw(e, 20.0);
    let out = e.add_module("out", Vec2 { x: 700.0, y: 20.0 });
    let id = composites::insert(e, &package()).unwrap();
    e.connect(jack(src, "out"), port(e, id, "In"));
    e.connect(port(e, id, "Out"), jack(out, "in"));
    (src, out, id)
}

/// `amp`, with the clock's gate on Gate.
fn gated(e: &mut PatchEditor) -> (ModuleId, CompositeId) {
    let (_, out, id) = amp(e);
    let c = clock(e, 420.0);
    e.connect(jack(c, "gate"), port(e, id, "Gate"));
    (out, id)
}

/// `seconds` of audio, interleaved stereo.
fn render_for(p: &PatchState, seconds: f32) -> Vec<f32> {
    let mut engine = kabl_engine::compile::compile(p, SR, 8).unwrap();
    let mut audio = Vec::new();
    while audio.len() < (2.0 * seconds * SR) as usize {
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

/// Half a second.
fn render(p: &PatchState) -> Vec<f32> {
    render_for(p, 0.5)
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
fn the_committed_amp_env_is_what_the_generator_writes() {
    let committed = std::fs::read(bank().join("amp-env/v1.json")).unwrap();
    assert!(
        generator::bytes() == committed,
        "composites/amp-env/v1.json differs from `amp_env_composite write composites`"
    );
}

/// Inserted into an empty rack: the envelope and the VCA, the one cable between them, the ports
/// and every control's target with its range and stored default, as AMP-ENV.md lists them;
/// everything on the face.
#[test]
fn amp_env_has_the_breadth_interface() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let id = composites::insert(&mut e, &package()).unwrap();
    let p = e.state();
    let c = &p.composites[&id];
    assert_eq!(c.name, "Amp Env");
    let kinds: Vec<_> = c
        .members
        .iter()
        .map(|m| p.modules[m].kind.as_str())
        .collect();
    assert_eq!(kinds, ["env.adsr", "vca"]);
    let [env, vca]: [ModuleId; 2] = c.members.iter().copied().collect::<Vec<_>>()[..]
        .try_into()
        .unwrap();
    assert_eq!(p.modules[&vca].params.get("gain"), Some(&0.0), "VCA gain 0");
    let cables: Vec<_> = p
        .cables
        .values()
        .map(|x| (x.from.clone(), x.to.clone()))
        .collect();
    assert_eq!(
        cables,
        [(jack(env, "out"), jack(vca, "cv"))],
        "the internal cable, and nothing else"
    );
    let ends = |m: &BTreeMap<u64, kabl_core::Exposure>| {
        m.iter()
            .map(|(&key, x)| {
                assert!(x.also.is_empty(), "{}: one target", x.label);
                assert!(x.mapping.is_none(), "{}: no mapping", x.label);
                (key, x.label.clone(), x.target.clone())
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ends(&c.ports),
        [
            (1, "In".into(), jack(vca, "in")),
            (2, "Gate".into(), jack(env, "gate")),
            (3, "Out".into(), jack(vca, "out")),
            (4, "Env Out".into(), jack(env, "out")),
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
        ("Attack", env, "attack_ms", 0.1, 10000.0, 5.0),
        ("Decay", env, "decay_ms", 0.1, 10000.0, 400.0),
        ("Sustain", env, "sustain", 0.0, 1.0, 0.6),
        ("Release", env, "release_ms", 0.1, 10000.0, 300.0),
    ]
    .into_iter()
    .map(|(l, id, n, lo, hi, d)| (l.to_string(), id, n.to_string(), lo, hi, d))
    .collect();
    assert_eq!(controls, expected);
    let keys: Vec<_> = c.controls.keys().copied().collect();
    assert_eq!(keys, [5, 6, 7, 8]);
    let face = c.panel.as_ref().expect("a face");
    for key in c.ports.keys().chain(c.controls.keys()) {
        assert!(face.placements.contains_key(key), "{key} on the face");
    }
}

/// The composite library (the Sounds browser's Composites section) lists it as a factory
/// definition.
#[test]
fn amp_env_is_in_the_composite_library() {
    let user = tempfile::tempdir().unwrap();
    let shelf = composites::shelf(Some(&bank()), user.path());
    let d = shelf
        .defs
        .iter()
        .find(|d| d.id == "kabl.amp-env")
        .expect("listed");
    assert!(d.factory);
    assert_eq!(d.name, "Amp Env");
    assert!(d.matches("amp env"));
}

/// A saw on In with nothing on Gate: the VCA stays closed, silent and finite. A gate opens it.
#[test]
fn with_no_gate_the_amp_stays_closed() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    amp(&mut e);
    let silent = render(e.state());
    assert!(silent.iter().all(|s| s.is_finite()));
    assert!(rms(&silent) < 1e-6, "no gate: RMS {}", rms(&silent));
    let mut e = PatchEditor::seed_from(&PatchState::default());
    gated(&mut e);
    let audio = render(e.state());
    assert!(rms(&audio) > 0.01, "gated: RMS {}", rms(&audio));
}

/// With the gate held high, Env Out settles at the sustain level and Out at the saw scaled by
/// it.
#[test]
fn with_the_gate_held_it_settles_at_sustain() {
    // The last 100 ms of three seconds, long after the 400 ms decay.
    let tail = |a: Vec<f32>| a[a.len() - 9600..].to_vec();
    // `tap` is the card's port patched to the output.
    let held = |tap: &str| {
        let mut e = PatchEditor::seed_from(&PatchState::default());
        let src = saw(&mut e, 20.0);
        let out = e.add_module("out", Vec2 { x: 700.0, y: 20.0 });
        let id = composites::insert(&mut e, &package()).unwrap();
        e.connect(jack(src, "out"), port(&e, id, "In"));
        let hold = e.add_module("macro", Vec2 { x: 24.0, y: 420.0 });
        e.set_param(hold, "m1", 1.0);
        e.connect(jack(hold, "m1"), port(&e, id, "Gate"));
        e.connect(port(&e, id, tap), jack(out, "in"));
        tail(render_for(e.state(), 3.0))
    };
    let dry = {
        let mut f = PatchEditor::seed_from(&PatchState::default());
        let s = saw(&mut f, 20.0);
        let o = f.add_module("out", Vec2 { x: 700.0, y: 20.0 });
        f.connect(jack(s, "out"), jack(o, "in"));
        tail(render_for(f.state(), 3.0))
    };
    assert!(rms(&dry) > 0.1);
    let scaled: Vec<f32> = dry.iter().map(|s| s * 0.6).collect();
    let off = worst(&held("Out"), &scaled);
    assert!(off < 1e-3, "Out is the saw at sustain 0.6: off by {off}");
    let env = held("Env Out");
    assert!(
        env.iter().all(|v| (v - 0.6).abs() < 1e-3),
        "Env Out settles at 0.6: {:?}",
        &env[..4]
    );
}

/// Each control writes its inner param, and the new value changes what comes out.
#[test]
fn each_control_reaches_its_inner_param() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (_, id) = gated(&mut e);
    let before = render(e.state());
    for (label, v) in [
        ("Attack", 40.0),
        ("Decay", 20.0),
        ("Sustain", 0.1),
        ("Release", 20.0),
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
}

/// A flat `env.adsr` into a flat `vca` with `env`'s params and gain 0, the saw on the VCA and
/// the clock on the envelope; `tap` picks which output feeds the output module.
fn flat(env: &BTreeMap<String, f32>, tap: &str) -> Vec<f32> {
    let mut f = PatchEditor::seed_from(&PatchState::default());
    let s = saw(&mut f, 20.0);
    let c = clock(&mut f, 420.0);
    let out = f.add_module("out", Vec2 { x: 700.0, y: 20.0 });
    let a = f.add_module("env.adsr", Vec2 { x: 214.0, y: 20.0 });
    for (name, v) in env {
        f.set_param(a, name, *v);
    }
    let v = f.add_module("vca", Vec2 { x: 404.0, y: 20.0 });
    f.set_param(v, "gain", 0.0);
    f.connect(jack(s, "out"), jack(v, "in"));
    f.connect(jack(c, "gate"), jack(a, "gate"));
    f.connect(jack(a, "out"), jack(v, "cv"));
    let from = if tap == "env" {
        jack(a, "out")
    } else {
        jack(v, "out")
    };
    f.connect(from, jack(out, "in"));
    render(f.state())
}

/// Env Out carries the envelope: patched to the output, it is the flat envelope under the same
/// gate, sample for sample.
#[test]
fn env_out_carries_the_envelope() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (out, id) = gated(&mut e);
    e.connect(port(&e, id, "Env Out"), jack(out, "in"));
    let card = render(e.state());
    let (leaf, _) = control(&e, id, "Attack");
    let want = flat(&e.state().modules[&leaf].params, "env");
    assert!(rms(&want) > 0.1, "the envelope moves");
    let d = worst(&card, &want);
    assert!(d < 1e-6, "Env Out is the envelope: off by {d}");
}

/// At sustain 0 and the shortest release, Out is finite and is the flat envelope and VCA
/// sample for sample, so the card adds no clicks of its own.
#[test]
fn at_sustain_zero_and_shortest_release_it_is_the_flat_pair() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (_, id) = gated(&mut e);
    let (leaf, _) = control(&e, id, "Sustain");
    e.set_param(leaf, "sustain", 0.0);
    e.set_param(leaf, "release_ms", 0.1);
    let card = render(e.state());
    assert!(card.iter().all(|s| s.is_finite()));
    assert!(rms(&card) > 0.01, "it still plays");
    let want = flat(&e.state().modules[&leaf].params, "vca");
    let d = worst(&card, &want);
    assert!(d < 1e-6, "sustain 0, release 0.1 ms: off by {d}");
}

/// Two cards in one rack: moving one's Attack leaves the other's, and the other's output, alone.
#[test]
fn two_amp_envs_in_one_rack_are_independent() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (_, a) = gated(&mut e);
    let src = saw(&mut e, 820.0);
    let b = composites::insert(&mut e, &package()).unwrap();
    assert_ne!(a, b);
    let (ea, _) = control(&e, a, "Attack");
    let (eb, _) = control(&e, b, "Attack");
    assert_ne!(ea, eb, "each card has its own envelope");
    e.connect(jack(src, "out"), port(&e, b, "In"));
    let c = clock(&mut e, 1220.0);
    e.connect(jack(c, "gate"), port(&e, b, "Gate"));
    // Only a feeds the output: b's Attack must not change it.
    let before = render(e.state());
    e.set_param(eb, "attack_ms", 40.0);
    assert_eq!(e.state().modules[&ea].params["attack_ms"], 5.0);
    let after = render(e.state());
    assert!(before == after, "b's Attack leaves a's output alone");
    e.set_param(ea, "attack_ms", 40.0);
    assert!(
        worst(&before, &render(e.state())) > 1e-3,
        "a's Attack moves a"
    );
}
