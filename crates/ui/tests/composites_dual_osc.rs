//! The factory composite `kabl.dual-osc` (docs/composites/DUAL-OSC.md): each version is what
//! its generator writes, v2 is v1 with reset defaults that a fresh card already sits at, a
//! double-click on Detune resets it to 12 ct, and v1 still loads unchanged. The newest card has
//! the interface BREADTH.md lists, is in the composite library, each control reaches its inner
//! param or params, Pitch reaches both oscillators and each Fine mod only its own, it is the
//! flat oscillators and mixer sample for sample with nothing on Pitch and at Unison 1 with
//! Detune up, Level 2 at 0 leaves osc 1 alone, Extra In sums at full level, and two in one rack
//! are independent.
use kabl_core::composite::Curve;
use kabl_core::{CompositeId, Exposure, ModuleId, ParamTarget, PatchState, PortRef, Vec2};
use kabl_ui::{composites, perform, PatchEditor};
use std::path::Path;

#[path = "support/face_reset.rs"]
mod face_reset;
#[path = "../../../tools/examples/dual_osc_composite.rs"]
mod generator;

const SR: f32 = 48000.0;

fn jack(id: ModuleId, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

fn param(id: ModuleId, name: &str) -> PortRef {
    PortRef::Param {
        id,
        param: name.into(),
    }
}

fn bank() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../composites")
}

/// `kabl.dual-osc` at `version`, as the bank reads it.
fn released(version: u32) -> composites::Package {
    let entry = composites::factory_entries(&bank())
        .into_iter()
        .find(|e| e.definition.id == "kabl.dual-osc" && e.definition.version == version)
        .unwrap_or_else(|| panic!("kabl.dual-osc v{version} is in the bank"));
    composites::read_factory(&entry).unwrap()
}

/// The newest version, the card the library offers.
fn package() -> composites::Package {
    released(generator::NEWEST)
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

fn control(e: &PatchEditor, id: CompositeId, label: &str) -> Exposure {
    e.state().composites[&id]
        .controls
        .values()
        .find(|x| x.label == label)
        .unwrap_or_else(|| panic!("no control {label}"))
        .clone()
}

/// The card's oscillators and mixer, in insertion order.
fn leaves(e: &PatchEditor, id: CompositeId) -> [ModuleId; 3] {
    e.state().composites[&id]
        .members
        .iter()
        .copied()
        .collect::<Vec<_>>()[..]
        .try_into()
        .unwrap()
}

fn stored(e: &PatchEditor, id: ModuleId, name: &str) -> f32 {
    let m = &e.state().modules[&id];
    let info = kabl_modules::registry::info_for(&m.kind).unwrap();
    let q = info.params.iter().find(|q| q.name == name).unwrap();
    m.params.get(name).copied().unwrap_or(q.default)
}

/// Dual Osc inserted into an empty rack, its Out into the output. Returns the output and the
/// card. Nothing on Pitch.
fn card(e: &mut PatchEditor) -> (ModuleId, CompositeId) {
    let out = e.add_module("out", Vec2 { x: 700.0, y: 20.0 });
    let id = composites::insert(e, &package()).unwrap();
    e.connect(port(e, id, "Out"), jack(out, "in"));
    (out, id)
}

/// Writes control `label` to `v` (its display value when mapped) as the face does.
fn turn(e: &mut PatchEditor, id: CompositeId, label: &str, v: f32) {
    let x = control(e, id, label);
    if x.mapping.is_some() {
        perform::move_mapped(e, &x, v, true);
    } else {
        let PortRef::Param { id, param } = x.target else {
            panic!("{label} is not a parameter");
        };
        e.set_param_gesture(ParamTarget::Module { id, param }, v, true);
    }
}

/// Half a second of audio, interleaved stereo.
fn render(p: &PatchState) -> Vec<f32> {
    let mut engine = kabl_engine::compile::compile(p, SR, 8).unwrap();
    let mut audio = Vec::new();
    while audio.len() < SR as usize {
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

/// Flat `osc.va` modules with the params of the card's oscillators `oscs` (in that order into
/// `in1`, `in2`) into a flat mixer with the card's mixer params, into the output.
fn flat(e: &PatchEditor, id: CompositeId, oscs: &[usize]) -> Vec<f32> {
    let src = leaves(e, id);
    let mut f = PatchEditor::seed_from(&PatchState::default());
    let out = f.add_module("out", Vec2 { x: 700.0, y: 20.0 });
    let mix = f.add_module("mixer", Vec2 { x: 404.0, y: 20.0 });
    for (name, v) in &e.state().modules[&src[2]].params {
        f.set_param(mix, name, *v);
    }
    for (n, &i) in oscs.iter().enumerate() {
        let o = f.add_module("osc.va", Vec2 { x: 24.0, y: 20.0 });
        for (name, v) in &e.state().modules[&src[i]].params {
            f.set_param(o, name, *v);
        }
        f.connect(jack(o, "out"), jack(mix, &format!("in{}", n + 1)));
    }
    f.connect(jack(mix, "out"), jack(out, "in"));
    render(f.state())
}

/// Each committed version is what the generator writes for it, so they cannot drift apart.
#[test]
fn the_committed_dual_osc_is_what_the_generator_writes() {
    assert_eq!(generator::NEWEST, 2);
    for v in 1..=generator::NEWEST {
        let committed = std::fs::read(bank().join(format!("dual-osc/v{v}.json"))).unwrap();
        assert!(
            generator::bytes(v) == committed,
            "composites/dual-osc/v{v}.json differs from the generator's version {v}"
        );
    }
}

/// `pkg` as JSON with the root's version set to 1 and every mapping's default removed.
fn without_defaults(mut pkg: composites::Package) -> serde_json::Value {
    let root = pkg.patch.composites.get_mut(&pkg.root).unwrap();
    root.definition.version = 1;
    for x in root.controls.values_mut() {
        if let Some(m) = &mut x.mapping {
            m.default = None;
        }
    }
    serde_json::to_value(&pkg).unwrap()
}

/// v2 is v1 but for its version and the mapped controls' reset defaults.
#[test]
fn v2_differs_from_v1_only_in_its_version_and_reset_defaults() {
    let (v1, v2) = (released(1), released(2));
    assert_eq!(v1.patch.composites[&v1.root].definition.version, 1);
    assert_eq!(v2.patch.composites[&v2.root].definition.version, 2);
    assert_eq!(v1.schema, v2.schema, "no schema change");
    assert_eq!(serde_json::to_value(&v1).unwrap(), without_defaults(v1));
    assert_eq!(without_defaults(released(1)), without_defaults(v2));
}

/// A fresh v2 card sits at its reset defaults: each mapped control's default maps every target
/// to the value it is stored at. Unison 1, Detune 12 ct and Osc 2 tune 0 st.
#[test]
fn a_fresh_card_sits_at_its_reset_defaults() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let id = composites::insert(&mut e, &package()).unwrap();
    let mut defaults = Vec::new();
    for x in e.state().composites[&id].controls.values() {
        let Some(m) = &x.mapping else { continue };
        let t = m
            .default
            .unwrap_or_else(|| panic!("{} has a default", x.label));
        defaults.push((x.label.clone(), t));
        for (target, scale) in x.targets().zip(&m.scales) {
            let PortRef::Param { id, param } = target else {
                panic!("{} targets a parameter", x.label);
            };
            let (want, got) = (scale.at(t), stored(&e, *id, param));
            assert!(
                (want - got).abs() <= 1e-4 * got.abs().max(1.0),
                "{}: {param} of #{id} is stored at {got}, its default is {want}",
                x.label
            );
        }
    }
    let want = [("Unison", 0.0), ("Detune", 0.3), ("Osc 2 tune", 0.75)];
    let want: Vec<_> = want.iter().map(|(l, t)| (l.to_string(), *t)).collect();
    assert_eq!(defaults, want);
}

/// Detune turned away and double-clicked on the face, on the card at `version`. Returns both
/// oscillators' detune after the reset.
fn detune_after_reset(version: u32) -> (f32, f32) {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let id = composites::insert(&mut e, &released(version)).unwrap();
    turn(&mut e, id, "Detune", 30.0);
    let [o1, o2, _] = leaves(&e, id);
    assert_eq!(
        (stored(&e, o1, "detune"), stored(&e, o2, "detune")),
        (30.0, 30.0)
    );
    face_reset::double_click(&mut e, id, "Detune");
    (stored(&e, o1, "detune"), stored(&e, o2, "detune"))
}

/// A double-click on Detune returns both oscillators to the 12 ct the card is built at, not
/// to the oscillator's own default.
#[test]
fn a_double_click_resets_detune_to_twelve_cents() {
    let (a, b) = detune_after_reset(2);
    assert!(
        (a - 12.0).abs() < 1e-3 && (b - 12.0).abs() < 1e-3,
        "{a}, {b}"
    );
}

/// v1 still decodes and inserts with no reset defaults, so its Detune resets to the
/// oscillator's own default as before, and a patch that embeds v1 keeps v1 through a save and
/// a load.
#[test]
fn v1_still_loads_without_reset_defaults_and_stays_v1() {
    let bytes = std::fs::read(bank().join("dual-osc/v1.json")).unwrap();
    composites::decode(&bytes).expect("v1 decodes");
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let id = composites::insert(&mut e, &released(1)).unwrap();
    let c = &e.state().composites[&id];
    assert_eq!(c.definition.version, 1);
    let mapped: Vec<_> = c
        .controls
        .values()
        .filter_map(|x| x.mapping.as_ref())
        .collect();
    assert_eq!(mapped.len(), 3);
    assert!(mapped.iter().all(|m| m.default.is_none()));
    let song = tempfile::tempdir().unwrap();
    kabl_core::save(song.path(), e.log()).unwrap();
    let reopened = PatchEditor::from_log(kabl_core::load(song.path()).unwrap());
    assert_eq!(reopened.state(), e.state());
    assert_eq!(reopened.state().composites[&id].definition.version, 1);
    let info = kabl_modules::registry::info_for("osc.va").unwrap();
    let own = info
        .params
        .iter()
        .find(|q| q.name == "detune")
        .unwrap()
        .default;
    assert_ne!(own, 12.0, "v2's default is a change");
    let (a, b) = detune_after_reset(1);
    assert!((a - own).abs() < 1e-3 && (b - own).abs() < 1e-3, "{a}, {b}");
}

/// Inserted into an empty rack: two oscillators and the mixer, the two cables into the mixer
/// and nothing else, the ports with their inner ends (Pitch into both oscillators), and the
/// controls with their targets, mappings and stored defaults, as DUAL-OSC.md lists them;
/// everything but Unison on the face.
#[test]
fn dual_osc_has_the_breadth_interface() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let id = composites::insert(&mut e, &package()).unwrap();
    let p = e.state();
    let c = &p.composites[&id];
    assert_eq!(c.name, "Dual Osc");
    let kinds: Vec<_> = c
        .members
        .iter()
        .map(|m| p.modules[m].kind.as_str())
        .collect();
    assert_eq!(kinds, ["osc.va", "osc.va", "mixer"]);
    let [o1, o2, mix] = leaves(&e, id);
    let cables: Vec<_> = p
        .cables
        .values()
        .map(|x| (x.from.clone(), x.to.clone()))
        .collect();
    assert_eq!(
        cables,
        [
            (jack(o1, "out"), jack(mix, "in1")),
            (jack(o2, "out"), jack(mix, "in2")),
        ],
        "the internal cables, and nothing else"
    );
    let ports: Vec<_> = c
        .ports
        .iter()
        .map(|(&k, x)| (k, x.label.clone(), x.targets().cloned().collect::<Vec<_>>()))
        .collect();
    let want = |v: Vec<(u64, &str, Vec<PortRef>)>| -> Vec<(u64, String, Vec<PortRef>)> {
        v.into_iter().map(|(k, l, t)| (k, l.into(), t)).collect()
    };
    assert_eq!(
        ports,
        want(vec![
            (1, "Pitch", vec![jack(o1, "pitch"), jack(o2, "pitch")]),
            (2, "Fine mod 1", vec![param(o1, "fine")]),
            (3, "Fine mod 2", vec![param(o2, "fine")]),
            (4, "Extra In", vec![jack(mix, "in3")]),
            (5, "Out", vec![jack(mix, "out")]),
        ])
    );
    let controls: Vec<_> = c
        .controls
        .iter()
        .map(|(&k, x)| (k, x.label.clone(), x.targets().cloned().collect::<Vec<_>>()))
        .collect();
    let both = |n: &str| vec![param(o1, n), param(o2, n)];
    assert_eq!(
        controls,
        want(vec![
            (6, "Wave 1", vec![param(o1, "waveform")]),
            (7, "Wave 2", vec![param(o2, "waveform")]),
            (8, "Unison", both("unison")),
            (9, "Detune", both("detune")),
            (10, "Osc 2 tune", vec![param(o2, "base_hz")]),
            (11, "Osc 2 fine", vec![param(o2, "fine")]),
            (12, "Level 1", vec![param(mix, "level1")]),
            (13, "Level 2", vec![param(mix, "level2")]),
        ])
    );
    // (label, display lo, hi, unit) of the mapped controls.
    let mapped: Vec<_> = c
        .controls
        .values()
        .filter_map(|x| {
            let m = x.mapping.as_ref()?;
            Some((
                x.label.as_str(),
                m.display.lo,
                m.display.hi,
                m.unit.as_str(),
            ))
        })
        .collect();
    assert_eq!(
        mapped,
        [
            ("Unison", 1.0, 8.0, ""),
            ("Detune", 0.0, 40.0, "ct"),
            ("Osc 2 tune", -36.0, 12.0, "st"),
        ]
    );
    let tune = control(&e, id, "Osc 2 tune");
    assert_eq!(
        tune.mapping.as_ref().unwrap().scales[0].curve,
        Curve::Exponential
    );
    let shown = tune.shown(stored(&e, o2, "base_hz")).unwrap();
    assert!(
        shown.abs() < 1e-3,
        "osc 2 starts in unison with osc 1: {shown} st"
    );
    // (module, param, default).
    let defaults = [
        (o1, "base_hz", 261.63),
        (o1, "waveform", 2.0),
        (o1, "unison", 1.0),
        (o1, "detune", 12.0),
        (o1, "fine", 0.0),
        (o2, "base_hz", 261.63),
        (o2, "waveform", 2.0),
        (o2, "unison", 1.0),
        (o2, "detune", 12.0),
        (o2, "fine", 7.0),
        (mix, "level1", 0.6),
        (mix, "level2", 0.4),
        (mix, "level3", 1.0),
    ];
    for (m, n, v) in defaults {
        assert_eq!(stored(&e, m, n), v, "{n} of #{m}");
    }
    let face = c.panel.as_ref().expect("a face");
    for (key, x) in c.ports.iter().chain(&c.controls) {
        assert_eq!(
            face.placements.contains_key(key),
            x.label != "Unison",
            "{} on the face",
            x.label
        );
    }
}

/// The composite library (the Sounds browser's Composites section) lists it as a factory
/// definition.
#[test]
fn dual_osc_is_in_the_composite_library() {
    let user = tempfile::tempdir().unwrap();
    let shelf = composites::shelf(Some(&bank()), user.path());
    let d = shelf
        .defs
        .iter()
        .find(|d| d.id == "kabl.dual-osc")
        .expect("listed");
    assert!(d.factory);
    assert_eq!(d.name, "Dual Osc");
    assert!(d.matches("dual osc"));
}

/// Each control writes its inner param, both oscillators' where it drives two, and the new
/// value changes what comes out. Unison starts at 3 so Detune has voices to spread.
#[test]
fn each_control_reaches_its_inner_params() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (_, id) = card(&mut e);
    turn(&mut e, id, "Unison", 3.0);
    let [o1, o2, mix] = leaves(&e, id);
    assert_eq!(
        (stored(&e, o1, "unison"), stored(&e, o2, "unison")),
        (3.0, 3.0)
    );
    let before = render(e.state());
    // (label, value turned to, [(module, param, value written)]).
    let cases = [
        ("Wave 1", 0.0, vec![(o1, "waveform", 0.0)]),
        ("Wave 2", 3.0, vec![(o2, "waveform", 3.0)]),
        (
            "Unison",
            6.0,
            vec![(o1, "unison", 6.0), (o2, "unison", 6.0)],
        ),
        (
            "Detune",
            30.0,
            vec![(o1, "detune", 30.0), (o2, "detune", 30.0)],
        ),
        ("Osc 2 tune", -12.0, vec![(o2, "base_hz", 261.63 / 2.0)]),
        ("Osc 2 fine", -20.0, vec![(o2, "fine", -20.0)]),
        ("Level 1", 0.2, vec![(mix, "level1", 0.2)]),
        ("Level 2", 0.0, vec![(mix, "level2", 0.0)]),
    ];
    for (label, v, writes) in cases {
        let mut m = PatchEditor::seed_from(e.state());
        turn(&mut m, id, label, v);
        for (leaf, n, want) in writes {
            let got = stored(&m, leaf, n);
            assert!(
                (got - want).abs() < 1e-3,
                "{label}: {n} of #{leaf} is {got}, not {want}"
            );
        }
        let d = worst(&before, &render(m.state()));
        assert!(d > 1e-3, "{label} changes the output: off by {d}");
    }
}

/// A constant pitch on Pitch moves each oscillator heard alone, so it reaches both. An LFO on
/// Fine mod 1 moves osc 1 heard alone and leaves osc 2 heard alone untouched; Fine mod 2 the
/// other way round.
#[test]
fn pitch_reaches_both_oscillators_and_each_fine_mod_its_own() {
    // `solo` is the level label left up; `patch` is the port and its source kind.
    let heard = |solo: &str, patch: Option<(&str, &str)>| {
        let mut e = PatchEditor::seed_from(&PatchState::default());
        let (_, id) = card(&mut e);
        let mute = if solo == "Level 1" {
            "Level 2"
        } else {
            "Level 1"
        };
        turn(&mut e, id, mute, 0.0);
        if let Some((label, kind)) = patch {
            let src = e.add_module(kind, Vec2 { x: 24.0, y: 820.0 });
            let from = if kind == "macro" {
                // One semitone up.
                e.set_param(src, "m1", 1.0);
                jack(src, "m1")
            } else {
                jack(src, "out")
            };
            let to = port(&e, id, label);
            composites::connect(&mut e, &Default::default(), from, to);
        }
        render(e.state())
    };
    for solo in ["Level 1", "Level 2"] {
        let d = worst(&heard(solo, None), &heard(solo, Some(("Pitch", "macro"))));
        assert!(
            d > 1e-3,
            "Pitch moves the oscillator under {solo}: off by {d}"
        );
    }
    for (mod_, own, other) in [
        ("Fine mod 1", "Level 1", "Level 2"),
        ("Fine mod 2", "Level 2", "Level 1"),
    ] {
        let d = worst(&heard(own, None), &heard(own, Some((mod_, "lfo"))));
        assert!(d > 1e-3, "{mod_} moves its oscillator: off by {d}");
        let d = worst(&heard(other, None), &heard(other, Some((mod_, "lfo"))));
        assert!(
            d < 1e-6,
            "{mod_} leaves the other oscillator alone: off by {d}"
        );
    }
}

/// With nothing on Pitch the card plays at its base pitch, finite, and is the flat pair into
/// the mixer sample for sample; so it is at Unison 1 with Detune at its top.
#[test]
fn it_is_the_flat_pair_unpatched_and_at_unison_one_with_detune_up() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (_, id) = card(&mut e);
    let audio = render(e.state());
    assert!(audio.iter().all(|s| s.is_finite()));
    assert!(rms(&audio) > 0.1, "it plays: RMS {}", rms(&audio));
    let d = worst(&audio, &flat(&e, id, &[0, 1]));
    assert!(d < 1e-6, "defaults: off by {d}");
    turn(&mut e, id, "Detune", 40.0);
    let detuned = render(e.state());
    assert!(detuned.iter().all(|s| s.is_finite()));
    let d = worst(&detuned, &flat(&e, id, &[0, 1]));
    assert!(d < 1e-6, "Unison 1, Detune 40: off by {d}");
    let d = worst(&audio, &detuned);
    assert!(d < 1e-6, "Detune does nothing at Unison 1: off by {d}");
}

/// Level 2 at 0: the output is osc 1 alone through the mixer.
#[test]
fn at_level_two_zero_it_is_osc_one_alone() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (_, id) = card(&mut e);
    turn(&mut e, id, "Level 2", 0.0);
    let d = worst(&render(e.state()), &flat(&e, id, &[0]));
    assert!(d < 1e-6, "off by {d}");
}

/// A saw on Extra In adds itself at the mixer's level 3, 1: the card with it minus the card
/// without is the saw.
#[test]
fn extra_in_sums_at_full_level() {
    let saw = |e: &mut PatchEditor| {
        let s = e.add_module("osc.va", Vec2 { x: 24.0, y: 820.0 });
        e.set_param(s, "base_hz", 110.0);
        s
    };
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (_, id) = card(&mut e);
    let alone = render(e.state());
    let s = saw(&mut e);
    e.connect(jack(s, "out"), port(&e, id, "Extra In"));
    let with = render(e.state());
    let mut f = PatchEditor::seed_from(&PatchState::default());
    let out = f.add_module("out", Vec2 { x: 700.0, y: 20.0 });
    let s = saw(&mut f);
    f.connect(jack(s, "out"), jack(out, "in"));
    let dry = render(f.state());
    assert!(rms(&dry) > 0.1);
    let added: Vec<f32> = with.iter().zip(&alone).map(|(a, b)| a - b).collect();
    let d = worst(&added, &dry);
    assert!(d < 1e-5, "Extra In is summed at 1: off by {d}");
}

/// Two cards in one rack: moving one's Detune and Level 1 leaves the other's params and output
/// alone.
#[test]
fn two_dual_oscs_in_one_rack_are_independent() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let (_, a) = card(&mut e);
    let b = composites::insert(&mut e, &package()).unwrap();
    assert_ne!(a, b);
    let (la, lb) = (leaves(&e, a), leaves(&e, b));
    assert!(
        la.iter().all(|m| !lb.contains(m)),
        "each card has its own modules"
    );
    turn(&mut e, a, "Unison", 3.0);
    // Only a feeds the output: b's controls must not change it.
    let before = render(e.state());
    turn(&mut e, b, "Detune", 30.0);
    turn(&mut e, b, "Level 1", 0.1);
    assert_eq!(stored(&e, la[0], "detune"), 12.0);
    assert_eq!(stored(&e, la[1], "detune"), 12.0);
    assert_eq!(stored(&e, la[2], "level1"), 0.6);
    assert!(
        before == render(e.state()),
        "b's controls leave a's output alone"
    );
    turn(&mut e, a, "Detune", 30.0);
    assert!(
        worst(&before, &render(e.state())) > 1e-3,
        "a's Detune moves a"
    );
}
