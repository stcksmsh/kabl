//! The factory composite `kabl.stereo-sum` (docs/composites/STEREO-SUM.md): each version is
//! what its generator writes, v2 is v1 with reset defaults that a fresh card already sits at, a
//! double-click on Dry level resets it to 0.6, and v1 still loads unchanged. The newest card
//! has the interface BREADTH.md lists, is in the composite library, Return level and Dry level
//! each move both mixers equally and both output channels, Dry In reaches both sides, with
//! nothing on In it is Dry In alone and with nothing on Dry In the return alone, a mono source
//! on In comes out on both sides, and two in one rack are independent.
use kabl_core::{CompositeId, Exposure, ModuleId, PatchState, PortRef, Vec2};
use kabl_ui::{composites, perform, PatchEditor};
use std::path::Path;

#[path = "support/face_reset.rs"]
mod face_reset;
#[path = "../../../tools/examples/stereo_sum_composite.rs"]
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

/// `kabl.stereo-sum` at `version`, as the bank reads it.
fn released(version: u32) -> composites::Package {
    let entry = composites::factory_entries(&bank())
        .into_iter()
        .find(|e| e.definition.id == "kabl.stereo-sum" && e.definition.version == version)
        .unwrap_or_else(|| panic!("kabl.stereo-sum v{version} is in the bank"));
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

/// The card's split, left mixer, right mixer and join, in insertion order.
fn leaves(e: &PatchEditor, id: CompositeId) -> [ModuleId; 4] {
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

/// Writes mapped control `label` to display value `v` as the face does.
fn turn(e: &mut PatchEditor, id: CompositeId, label: &str, v: f32) {
    let x = control(e, id, label);
    assert!(x.mapping.is_some(), "{label} is mapped");
    perform::move_mapped(e, &x, v, true);
}

/// A saw at `hz`, its own module.
fn saw(e: &mut PatchEditor, hz: f32, y: f32) -> ModuleId {
    let s = e.add_module("osc.va", Vec2 { x: 24.0, y });
    e.set_param(s, "waveform", 2.0);
    e.set_param(s, "base_hz", hz);
    s
}

/// A stereo source whose sides differ: a 110 Hz saw on the left, a 165 Hz saw on the right.
fn stereo(e: &mut PatchEditor) -> PortRef {
    let (l, r) = (saw(e, 110.0, 820.0), saw(e, 165.0, 1020.0));
    let j = e.add_module("join", Vec2 { x: 214.0, y: 820.0 });
    e.connect(jack(l, "out"), jack(j, "left"));
    e.connect(jack(r, "out"), jack(j, "right"));
    jack(j, "out")
}

/// What goes into the card in a test.
#[derive(Clone, Copy)]
enum Feed {
    Nothing,
    Mono,
    Stereo,
}

/// Stereo Sum inserted into an empty rack, its Out into the output, `ret` on In and, when `dry`,
/// a 220 Hz saw on Dry In.
fn card(e: &mut PatchEditor, ret: Feed, dry: bool) -> CompositeId {
    let out = e.add_module("out", Vec2 { x: 900.0, y: 20.0 });
    let id = composites::insert(e, &package()).unwrap();
    e.connect(port(e, id, "Out"), jack(out, "in"));
    let from = match ret {
        Feed::Nothing => None,
        Feed::Mono => Some(jack(saw(e, 110.0, 820.0), "out")),
        Feed::Stereo => Some(stereo(e)),
    };
    if let Some(from) = from {
        e.connect(from, port(e, id, "In"));
    }
    if dry {
        let s = saw(e, 220.0, 1220.0);
        composites::connect(
            e,
            &Default::default(),
            jack(s, "out"),
            port(e, id, "Dry In"),
        );
    }
    id
}

/// What `ret` alone (or the 220 Hz dry saw alone, when `dry`) sounds like straight into the
/// output, at full level.
fn reference(ret: Feed, dry: bool) -> (Vec<f32>, Vec<f32>) {
    let mut f = PatchEditor::seed_from(&PatchState::default());
    let out = f.add_module("out", Vec2 { x: 900.0, y: 20.0 });
    let from = if dry {
        jack(saw(&mut f, 220.0, 1220.0), "out")
    } else {
        match ret {
            Feed::Nothing => unreachable!(),
            Feed::Mono => jack(saw(&mut f, 110.0, 820.0), "out"),
            Feed::Stereo => stereo(&mut f),
        }
    };
    f.connect(from, jack(out, "in"));
    render(f.state())
}

/// Half a second of audio, left and right.
fn render(p: &PatchState) -> (Vec<f32>, Vec<f32>) {
    let mut engine = kabl_engine::compile::compile(p, SR, 8).unwrap();
    let (mut l, mut r) = (Vec::new(), Vec::new());
    while l.len() < SR as usize / 2 {
        engine.process_block();
        l.extend_from_slice(engine.left());
        r.extend_from_slice(engine.right());
    }
    (l, r)
}

fn rms(s: &[f32]) -> f32 {
    (s.iter().map(|v| v * v).sum::<f32>() / s.len().max(1) as f32).sqrt()
}

/// The largest difference between `a` and `b` times `k`.
fn off(a: &[f32], b: &[f32], k: f32) -> f32 {
    a.iter()
        .zip(b)
        .fold(0.0f32, |m, (x, y)| m.max((x - k * y).abs()))
}

/// Each committed version is what the generator writes for it, so they cannot drift apart.
#[test]
fn the_committed_stereo_sum_is_what_the_generator_writes() {
    assert_eq!(generator::NEWEST, 2);
    for v in 1..=generator::NEWEST {
        let committed = std::fs::read(bank().join(format!("stereo-sum/v{v}.json"))).unwrap();
        assert!(
            generator::bytes(v) == committed,
            "composites/stereo-sum/v{v}.json differs from the generator's version {v}"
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

/// v2 is v1 but for its version and the levels' reset defaults.
#[test]
fn v2_differs_from_v1_only_in_its_version_and_reset_defaults() {
    let (v1, v2) = (released(1), released(2));
    assert_eq!(v1.patch.composites[&v1.root].definition.version, 1);
    assert_eq!(v2.patch.composites[&v2.root].definition.version, 2);
    assert_eq!(v1.schema, v2.schema, "no schema change");
    assert_eq!(serde_json::to_value(&v1).unwrap(), without_defaults(v1));
    assert_eq!(without_defaults(released(1)), without_defaults(v2));
}

/// A fresh v2 card sits at its reset defaults: each level's default maps both mixers to the
/// value they are stored at. Return level 1 and Dry level 0.6.
#[test]
fn a_fresh_card_sits_at_its_reset_defaults() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let id = composites::insert(&mut e, &package()).unwrap();
    let mut defaults = Vec::new();
    for x in e.state().composites[&id].controls.values() {
        let m = x.mapping.as_ref().expect("mapped");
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
                (want - got).abs() < 1e-6,
                "{}: {param} of #{id} is stored at {got}, its default is {want}",
                x.label
            );
        }
    }
    let want = [("Return level", 1.0), ("Dry level", 0.6)];
    let want: Vec<_> = want.iter().map(|(l, t)| (l.to_string(), *t)).collect();
    assert_eq!(defaults, want);
}

/// Dry level turned away and double-clicked on the face, on the card at `version`. Returns
/// both mixers' dry level after the reset.
fn dry_after_reset(version: u32) -> (f32, f32) {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let id = composites::insert(&mut e, &released(version)).unwrap();
    turn(&mut e, id, "Dry level", 0.2);
    let [_, l, r, _] = leaves(&e, id);
    assert_eq!(
        (stored(&e, l, "level2"), stored(&e, r, "level2")),
        (0.2, 0.2)
    );
    face_reset::double_click(&mut e, id, "Dry level");
    (stored(&e, l, "level2"), stored(&e, r, "level2"))
}

/// A double-click on Dry level returns both mixers to the 0.6 the card is built at, not to the
/// mixer's own default.
#[test]
fn a_double_click_resets_dry_level_to_point_six() {
    let (l, r) = dry_after_reset(2);
    assert!((l - 0.6).abs() < 1e-6 && (r - 0.6).abs() < 1e-6, "{l}, {r}");
}

/// v1 still decodes and inserts with no reset defaults, so its Dry level resets to the mixer's
/// own default as before, and a patch that embeds v1 keeps v1 through a save and a load.
#[test]
fn v1_still_loads_without_reset_defaults_and_stays_v1() {
    let bytes = std::fs::read(bank().join("stereo-sum/v1.json")).unwrap();
    composites::decode(&bytes).expect("v1 decodes");
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let id = composites::insert(&mut e, &released(1)).unwrap();
    let c = &e.state().composites[&id];
    assert_eq!(c.definition.version, 1);
    assert!(c
        .controls
        .values()
        .all(|x| x.mapping.as_ref().expect("mapped").default.is_none()));
    let song = tempfile::tempdir().unwrap();
    kabl_core::save(song.path(), e.log()).unwrap();
    let reopened = PatchEditor::from_log(kabl_core::load(song.path()).unwrap());
    assert_eq!(reopened.state(), e.state());
    assert_eq!(reopened.state().composites[&id].definition.version, 1);
    let info = kabl_modules::registry::info_for("mixer").unwrap();
    let own = info
        .params
        .iter()
        .find(|q| q.name == "level2")
        .unwrap()
        .default;
    assert_ne!(own, 0.6, "v2's default is a change");
    let (l, r) = dry_after_reset(1);
    assert!((l - own).abs() < 1e-6 && (r - own).abs() < 1e-6, "{l}, {r}");
}

/// Inserted into an empty rack: the split, two mixers and the join, the four cables between
/// them and nothing else, the ports with their inner ends (Dry In into both mixers), and the
/// controls on both mixers with their mappings and stored defaults, as STEREO-SUM.md lists
/// them; everything on the face.
#[test]
fn stereo_sum_has_the_breadth_interface() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let id = composites::insert(&mut e, &package()).unwrap();
    let p = e.state();
    let c = &p.composites[&id];
    assert_eq!(c.name, "Stereo Sum");
    let kinds: Vec<_> = c
        .members
        .iter()
        .map(|m| p.modules[m].kind.as_str())
        .collect();
    assert_eq!(kinds, ["split", "mixer", "mixer", "join"]);
    let [split, l, r, join] = leaves(&e, id);
    let cables: Vec<_> = p
        .cables
        .values()
        .map(|x| (x.from.clone(), x.to.clone()))
        .collect();
    assert_eq!(
        cables,
        [
            (jack(split, "left"), jack(l, "in1")),
            (jack(split, "right"), jack(r, "in1")),
            (jack(l, "out"), jack(join, "left")),
            (jack(r, "out"), jack(join, "right")),
        ],
        "the internal cables, and nothing else"
    );
    let listed =
        |m: &std::collections::BTreeMap<u64, Exposure>| -> Vec<(u64, String, Vec<PortRef>)> {
            m.iter()
                .map(|(&k, x)| (k, x.label.clone(), x.targets().cloned().collect()))
                .collect()
        };
    let want = |v: Vec<(u64, &str, Vec<PortRef>)>| -> Vec<(u64, String, Vec<PortRef>)> {
        v.into_iter().map(|(k, l, t)| (k, l.into(), t)).collect()
    };
    assert_eq!(
        listed(&c.ports),
        want(vec![
            (1, "In", vec![jack(split, "in")]),
            (2, "Dry In", vec![jack(l, "in2"), jack(r, "in2")]),
            (3, "Out", vec![jack(join, "out")]),
        ])
    );
    assert_eq!(
        listed(&c.controls),
        want(vec![
            (
                4,
                "Return level",
                vec![param(l, "level1"), param(r, "level1")]
            ),
            (5, "Dry level", vec![param(l, "level2"), param(r, "level2")]),
        ])
    );
    for x in c.controls.values() {
        let m = x.mapping.as_ref().expect("mapped");
        assert_eq!(
            (m.display.lo, m.display.hi, m.unit.as_str()),
            (0.0, 1.0, "")
        );
        assert!(
            m.scales.iter().all(|s| (s.lo, s.hi) == (0.0, 1.0)),
            "{} takes each mixer's own range",
            x.label
        );
    }
    // (module, param, default).
    let defaults = [
        (l, "level1", 1.0),
        (l, "level2", 0.6),
        (l, "level3", 1.0),
        (r, "level1", 1.0),
        (r, "level2", 0.6),
        (r, "level3", 1.0),
    ];
    for (m, n, v) in defaults {
        assert_eq!(stored(&e, m, n), v, "{n} of #{m}");
    }
    assert_eq!(control(&e, id, "Return level").shown(1.0), Some(1.0));
    let face = c.panel.as_ref().expect("a face");
    for (key, x) in c.ports.iter().chain(&c.controls) {
        assert!(face.placements.contains_key(key), "{} on the face", x.label);
    }
}

/// The composite library (the Sounds browser's Composites section) lists it as a factory
/// definition.
#[test]
fn stereo_sum_is_in_the_composite_library() {
    let user = tempfile::tempdir().unwrap();
    let shelf = composites::shelf(Some(&bank()), user.path());
    let d = shelf
        .defs
        .iter()
        .find(|d| d.id == "kabl.stereo-sum")
        .expect("listed");
    assert!(d.factory);
    assert_eq!(d.name, "Stereo Sum");
    assert!(d.matches("stereo sum"));
}

/// Return level and Dry level each write the same value to both mixers, and the output on each
/// side follows: with a stereo return and a dry saw, Return 0.4 scales each side's return and
/// Dry 0.3 each side's dry part, so neither side lags the other.
#[test]
fn each_level_moves_both_sides_together() {
    let (ret_l, ret_r) = reference(Feed::Stereo, false);
    let (dry, dry_r) = reference(Feed::Nothing, true);
    assert_eq!(dry, dry_r, "the dry saw is mono");
    for (label, n, v) in [
        ("Return level", "level1", 0.4),
        ("Dry level", "level2", 0.3),
    ] {
        let mut e = PatchEditor::seed_from(&PatchState::default());
        let id = card(&mut e, Feed::Stereo, true);
        let (bl, br) = render(e.state());
        turn(&mut e, id, label, v);
        let [_, l, r, _] = leaves(&e, id);
        let (sl, sr) = (stored(&e, l, n), stored(&e, r, n));
        assert!(
            (sl - v).abs() < 1e-6 && sl == sr,
            "{label} writes both mixers: {sl}, {sr}"
        );
        let (al, ar) = render(e.state());
        assert!(off(&al, &bl, 1.0) > 1e-3, "{label} changes the left side");
        assert!(off(&ar, &br, 1.0) > 1e-3, "{label} changes the right side");
        let (gr, gd) = if n == "level1" { (v, 0.6) } else { (1.0, v) };
        for (side, got, ret) in [("left", &al, &ret_l), ("right", &ar, &ret_r)] {
            let want: Vec<f32> = ret.iter().zip(&dry).map(|(x, d)| gr * x + gd * d).collect();
            let d = off(got, &want, 1.0);
            assert!(d < 1e-5, "{label} {v}: {side} is off by {d}");
        }
    }
}

/// Nothing on In: each side is the dry saw at Dry level, finite. So Dry In reaches both sides.
#[test]
fn with_nothing_on_in_it_is_dry_in_alone_on_both_sides() {
    let (dry, _) = reference(Feed::Nothing, true);
    assert!(rms(&dry) > 0.1);
    let mut e = PatchEditor::seed_from(&PatchState::default());
    card(&mut e, Feed::Nothing, true);
    let (l, r) = render(e.state());
    assert!(l.iter().chain(&r).all(|s| s.is_finite()));
    for (side, got) in [("left", &l), ("right", &r)] {
        let d = off(got, &dry, 0.6);
        assert!(d < 1e-5, "{side} is the dry part at 0.6: off by {d}");
    }
}

/// Nothing on Dry In: the output is the stereo return alone, each side its own.
#[test]
fn with_nothing_on_dry_in_it_is_the_return_alone() {
    let (want_l, want_r) = reference(Feed::Stereo, false);
    assert!(
        off(&want_l, &want_r, 1.0) > 1e-3,
        "the return's sides differ"
    );
    let mut e = PatchEditor::seed_from(&PatchState::default());
    card(&mut e, Feed::Stereo, false);
    let (l, r) = render(e.state());
    assert!(off(&l, &want_l, 1.0) < 1e-5, "left");
    assert!(off(&r, &want_r, 1.0) < 1e-5, "right");
}

/// A mono source on In: split gives it on both sides, so the output is the saw on both.
#[test]
fn a_mono_return_comes_out_on_both_sides() {
    let (saw, _) = reference(Feed::Mono, false);
    assert!(rms(&saw) > 0.1);
    let mut e = PatchEditor::seed_from(&PatchState::default());
    card(&mut e, Feed::Mono, false);
    let (l, r) = render(e.state());
    assert!(off(&l, &saw, 1.0) < 1e-5, "left");
    assert!(off(&r, &saw, 1.0) < 1e-5, "right");
}

/// Two cards in one rack: moving one's levels leaves the other's params and output alone.
#[test]
fn two_stereo_sums_in_one_rack_are_independent() {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let a = card(&mut e, Feed::Stereo, true);
    let b = composites::insert(&mut e, &package()).unwrap();
    assert_ne!(a, b);
    let (la, lb) = (leaves(&e, a), leaves(&e, b));
    assert!(
        la.iter().all(|m| !lb.contains(m)),
        "each card has its own modules"
    );
    // Only a feeds the output: b's controls must not change it.
    let before = render(e.state());
    turn(&mut e, b, "Return level", 0.2);
    turn(&mut e, b, "Dry level", 0.9);
    for m in [la[1], la[2]] {
        assert_eq!(
            (stored(&e, m, "level1"), stored(&e, m, "level2")),
            (1.0, 0.6)
        );
    }
    assert!(
        before == render(e.state()),
        "b's controls leave a's output alone"
    );
    turn(&mut e, a, "Return level", 0.2);
    assert!(
        off(&before.0, &render(e.state()).0, 1.0) > 1e-3,
        "a's Return level moves a"
    );
}
