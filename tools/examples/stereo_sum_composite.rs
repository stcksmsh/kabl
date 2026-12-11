//! The factory composite `kabl.stereo-sum` (docs/composites/BREADTH.md §2 row 4): a stereo
//! return summed with a dry part, `split.left/right → mixer.in1 ×2 → join.left/right`.
//!
//! In is the stereo return (a reverb's output) into the split; each side goes into its own
//! mixer's first input. Dry In is the dry part, into both mixers' second input (fan-in), so it
//! sits in the middle. Return level and Dry level each drive both mixers through a presentation
//! mapping (CI5), so L and R stay equal, as in all 26 hand-built instances. Defaults are the
//! return at 1 and the dry part at 0.6. See `docs/composites/STEREO-SUM.md`.
//!
//! Version 2 is version 1 with a reset default on each level, at the value the card is built
//! at. Version 1 is kept as released, for patches that embed it.
//!
//! `cargo run -p kabl-tools --example stereo_sum_composite -- write composites` writes the
//! newest, `composites/stereo-sum/v2.json`. Running it again writes the same bytes: the package
//! holds the patch state only, never the log's wall-clock timestamps.
//!
//! `cargo run --release -p kabl-tools --example stereo_sum_composite -- wav DIR` renders eight
//! seconds of a 110 Hz saw on In through Stereo Sum at its defaults, nothing on Dry In, into the
//! output, offline, to `DIR/stereo-sum.wav`. It prints peak and RMS.
//!
//! The captures are scenes of `chrome_capture`: `stereo-sum-rack`, `stereo-sum-face`,
//! `stereo-sum-design`.
//!
//! The test `composites_stereo_sum` includes this file to compare `bytes(version)` with each
//! committed file, so only the generator is compiled there.
use kabl_core::composite::{Curve, Mapping, Scale};
use kabl_core::panel::{Kind, Panel, Placement};
use kabl_core::{Definition, Exposure, PortRef, Vec2};
use kabl_ui::{composites, PatchEditor};
use std::collections::BTreeSet;

#[path = "composite_gen/mod.rs"]
mod composite_gen;
use composite_gen::{expose, jack, param};

fn element(kind: Kind, x: f32, y: f32, width: f32, height: f32) -> Placement {
    Placement {
        kind,
        x,
        y,
        width,
        height,
        source: None,
        label: None,
        icons: Vec::new(),
    }
}

/// The newest version, the one `write` writes.
pub(crate) const NEWEST: u32 = 2;

/// A control on `targets`, each taking the mixer level's own 0..1, shown as 0..1. A reset
/// returns it to `reset`, when given.
fn both(label: &str, targets: [PortRef; 2], reset: Option<f32>) -> Exposure {
    let unit = Scale {
        lo: 0.0,
        hi: 1.0,
        curve: Curve::Linear,
    };
    let [first, second] = targets;
    let mut x = expose(label, first);
    x.also = vec![second];
    x.mapping = Some(Mapping {
        default: reset.map(|v| unit.position(v)),
        display: unit,
        unit: String::new(),
        scales: vec![unit; 2],
    });
    x
}

/// `kabl.stereo-sum` at `version`: 1 as released, 2 with the reset defaults.
pub(crate) fn package(version: u32) -> composites::Package {
    // Version 2 resets each level to the value the card is built at.
    let reset = |v: f32| (version >= 2).then_some(v);
    let mut e = PatchEditor::new();
    let split = e.add_module("split", Vec2 { x: 24.0, y: 20.0 });
    let mut mixer = |y: f32| {
        let id = e.add_module("mixer", Vec2 { x: 214.0, y });
        e.set_param(id, "level1", 1.0);
        e.set_param(id, "level2", 0.6);
        id
    };
    let (left, right) = (mixer(20.0), mixer(420.0));
    let join = e.add_module("join", Vec2 { x: 404.0, y: 20.0 });
    e.connect(jack(split, "left"), jack(left, "in1"));
    e.connect(jack(split, "right"), jack(right, "in1"));
    e.connect(jack(left, "out"), jack(join, "left"));
    e.connect(jack(right, "out"), jack(join, "right"));
    // Interface keys: ports 1..=3, then controls 4..=5, in the order listed.
    let mut dry = expose("Dry In", jack(left, "in2"));
    dry.also.push(jack(right, "in2"));
    let ports = [
        expose("In", jack(split, "in")),
        dry,
        expose("Out", jack(join, "out")),
    ];
    let controls = [
        both(
            "Return level",
            [param(left, "level1"), param(right, "level1")],
            reset(1.0),
        ),
        both(
            "Dry level",
            [param(left, "level2"), param(right, "level2")],
            reset(0.6),
        ),
    ];
    // The two knobs side by side at the top; the jacks along the face's bottom edge, In and Dry
    // In at the left and Out at the right, so the return, the dry part and the output patch in
    // from under the face and their cables do not cross the knobs. Knobs, not sliders: a face
    // slider follows the player's orientation setting. The default width, 300 points.
    let mut panel = Panel::default();
    for (key, x) in [(4, 45.0), (5, 175.0)] {
        panel
            .placements
            .insert(key, element(Kind::Knob, x, 64.0, 80.0, 110.0));
    }
    for (key, x, width) in [(1, 8.0, 78.0), (2, 92.0, 88.0), (3, 220.0, 72.0)] {
        panel
            .placements
            .insert(key, element(Kind::Jack, x, 248.0, width, 58.0));
    }
    // `encapsulate_with` takes one target per control and no mapping: wrap with each control's
    // first target, then set the full controls.
    let first: Vec<_> = controls
        .iter()
        .map(|x| expose(&x.label, x.target.clone()))
        .collect();
    let mut log = e.log().clone();
    let id = composites::encapsulate_with(
        &mut log,
        "Stereo Sum",
        Definition {
            id: "kabl.stereo-sum".into(),
            version,
        },
        BTreeSet::from([split, left, right, join]),
        &ports,
        &first,
        Some(panel),
    )
    .expect("Stereo Sum wraps");
    let mut e = PatchEditor::from_log(log);
    let mut c = e.state().composites[&id].clone();
    for (x, full) in c.controls.values_mut().zip(controls) {
        *x = full;
    }
    composites::set(&mut e, id, c).expect("Stereo Sum mappings");
    composites::package(e.state(), id).expect("Stereo Sum packages")
}

/// `composites/stereo-sum/v<version>.json` exactly as committed.
pub(crate) fn bytes(version: u32) -> Vec<u8> {
    serde_json::to_vec_pretty(&package(version)).expect("serialise")
}

#[cfg(not(test))]
mod tool {
    use super::*;
    use std::path::Path;

    fn write(root: &Path) {
        let dir = root.join("stereo-sum");
        std::fs::create_dir_all(&dir).expect("bank folder");
        let bytes = bytes(NEWEST);
        composites::decode(&bytes).expect("the package decodes");
        let path = dir.join(format!("v{NEWEST}.json"));
        std::fs::write(&path, bytes).expect("write");
        println!("wrote {}", path.display());
    }

    pub(super) fn main() {
        let a: Vec<String> = std::env::args().skip(1).collect();
        let dir = std::path::PathBuf::from(a.get(1).cloned().unwrap_or_else(|| ".".into()));
        match a.first().map(String::as_str) {
            Some("write") => write(&dir),
            Some("wav") => composite_gen::wav(&dir, "stereo-sum"),
            _ => eprintln!("usage: stereo_sum_composite write|wav DIR"),
        }
    }
}

#[cfg(not(test))]
fn main() {
    tool::main();
}
