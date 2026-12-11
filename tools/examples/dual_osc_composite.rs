//! The factory composite `kabl.dual-osc` (docs/composites/BREADTH.md §2 row 2): two `osc.va`
//! into a mixer, the two-oscillator source most voices start from.
//!
//! Pitch feeds both oscillators (fan-in), and Unison and Detune each drive both through a
//! presentation mapping (CI5), so the pair stays matched. Osc 2 is tuned against osc 1 in
//! semitones and cents. Defaults are two saws a few cents apart, osc 2 below osc 1. Extra In is
//! the mixer's third input at its full level. See `docs/composites/DUAL-OSC.md`.
//!
//! Version 2 is version 1 with a reset default on each mapped control, at the value the card
//! is built at. Version 1 is kept as released, for patches that embed it.
//!
//! `cargo run -p kabl-tools --example dual_osc_composite -- write composites` writes the newest,
//! `composites/dual-osc/v2.json`. Running it again writes the same bytes: the package holds the
//! patch state only, never the log's wall-clock timestamps.
//!
//! `cargo run --release -p kabl-tools --example dual_osc_composite -- wav DIR` renders eight
//! seconds of Dual Osc at its defaults, nothing on Pitch (C4), into the output, offline, to
//! `DIR/dual-osc.wav`. It prints peak and RMS.
//!
//! The captures are scenes of `chrome_capture`: `dual-osc-rack`, `dual-osc-face`,
//! `dual-osc-design`.
//!
//! The test `composites_dual_osc` includes this file to compare `bytes(version)` with each
//! committed file, so only the generator is compiled there.
use kabl_core::composite::{Curve, Mapping, Scale};
use kabl_core::panel::{Kind, Panel, Placement};
use kabl_core::{Definition, Exposure, PortRef, Vec2};
use kabl_ui::{composites, PatchEditor};
use std::collections::BTreeSet;

#[path = "composite_gen/mod.rs"]
mod composite_gen;
use composite_gen::{expose, jack, param};

/// Osc 1's pitch at 0 semitones on Pitch: the module default, C4.
const BASE_HZ: f32 = 261.63;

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

fn lin(lo: f32, hi: f32) -> Scale {
    Scale {
        lo,
        hi,
        curve: Curve::Linear,
    }
}

/// The newest version, the one `write` writes.
pub(crate) const NEWEST: u32 = 2;

/// A control on `targets`, shown as `lo`..`hi` in `unit`, each target taking `scale`. A reset
/// returns it to the shown value `reset`, when given.
fn mapped(
    label: &str,
    targets: &[PortRef],
    unit: &str,
    show: Scale,
    scale: Scale,
    reset: Option<f32>,
) -> Exposure {
    let mut x = expose(label, targets[0].clone());
    x.also = targets[1..].to_vec();
    x.mapping = Some(Mapping {
        default: reset.map(|v| show.position(v)),
        display: show,
        unit: unit.into(),
        scales: vec![scale; targets.len()],
    });
    x
}

/// `kabl.dual-osc` at `version`: 1 as released, 2 with the reset defaults.
pub(crate) fn package(version: u32) -> composites::Package {
    // Version 2 resets each mapped control to the shown value the card is built at.
    let reset = |v: f32| (version >= 2).then_some(v);
    let mut e = PatchEditor::new();
    let mut stage = |kind: &str, x: f32, y: f32, params: &[(&str, f32)]| {
        let id = e.add_module(kind, Vec2 { x, y });
        for (name, v) in params {
            e.set_param(id, name, *v);
        }
        id
    };
    let osc = [
        ("base_hz", BASE_HZ),
        ("waveform", 2.0),
        ("unison", 1.0),
        ("detune", 12.0),
    ];
    let osc1 = stage("osc.va", 24.0, 20.0, &osc);
    let osc2 = stage(
        "osc.va",
        24.0,
        420.0,
        &[osc.as_slice(), &[("fine", 7.0)]].concat(),
    );
    let mix = stage(
        "mixer",
        214.0,
        20.0,
        &[("level1", 0.6), ("level2", 0.4), ("level3", 1.0)],
    );
    e.connect(jack(osc1, "out"), jack(mix, "in1"));
    e.connect(jack(osc2, "out"), jack(mix, "in2"));
    let both = |name: &str| [param(osc1, name), param(osc2, name)];
    // Interface keys: ports 1..=5, then controls 6..=13, in the order listed.
    let mut pitch = expose("Pitch", jack(osc1, "pitch"));
    pitch.also.push(jack(osc2, "pitch"));
    let ports = [
        pitch,
        expose("Fine mod 1", param(osc1, "fine")),
        expose("Fine mod 2", param(osc2, "fine")),
        expose("Extra In", jack(mix, "in3")),
        expose("Out", jack(mix, "out")),
    ];
    let controls = [
        expose("Wave 1", param(osc1, "waveform")),
        expose("Wave 2", param(osc2, "waveform")),
        mapped(
            "Unison",
            &both("unison"),
            "",
            lin(1.0, 8.0),
            lin(1.0, 8.0),
            reset(1.0),
        ),
        mapped(
            "Detune",
            &both("detune"),
            "ct",
            lin(0.0, 40.0),
            lin(0.0, 40.0),
            reset(12.0),
        ),
        // Semitones from osc 1, three octaves down to one up: an exponential sweep of base_hz.
        mapped(
            "Osc 2 tune",
            &[param(osc2, "base_hz")],
            "st",
            lin(-36.0, 12.0),
            Scale {
                lo: BASE_HZ / 8.0,
                hi: BASE_HZ * 2.0,
                curve: Curve::Exponential,
            },
            reset(0.0),
        ),
        expose("Osc 2 fine", param(osc2, "fine")),
        expose("Level 1", param(mix, "level1")),
        expose("Level 2", param(mix, "level2")),
    ];
    // The top row: Wave 1 over Wave 2 as glyphs at the left, then the knobs Detune, Osc 2
    // tune, Osc 2 fine, Level 1, Level 2. Unison is off the face, under "More controls", as on
    // Analog Voice: a stepped parameter needs a selector, and its sixteen steps need 288 points.
    // The jacks along the face's bottom edge, the inputs at the left and Out at the right, so a
    // keyboard and the output patch in from under the face and their cables do not cross the
    // knobs. Knobs, not sliders: a face slider follows the player's orientation setting.
    let mut panel = Panel {
        width: 480.0,
        ..Panel::default()
    };
    panel
        .placements
        .insert(6, element(Kind::Icons, 8.0, 64.0, 72.0, 55.0));
    panel
        .placements
        .insert(7, element(Kind::Icons, 8.0, 121.0, 72.0, 55.0));
    for (i, key) in (9..=13).enumerate() {
        let x = 86.0 + 74.0 * i as f32;
        panel
            .placements
            .insert(key, element(Kind::Knob, x, 64.0, 70.0, 110.0));
    }
    for (key, x) in [(1, 8.0), (2, 100.0), (3, 192.0), (4, 284.0), (5, 384.0)] {
        panel
            .placements
            .insert(key, element(Kind::Jack, x, 248.0, 88.0, 58.0));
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
        "Dual Osc",
        Definition {
            id: "kabl.dual-osc".into(),
            version,
        },
        BTreeSet::from([osc1, osc2, mix]),
        &ports,
        &first,
        Some(panel),
    )
    .expect("Dual Osc wraps");
    let mut e = PatchEditor::from_log(log);
    let mut c = e.state().composites[&id].clone();
    for (x, full) in c.controls.values_mut().zip(controls) {
        *x = full;
    }
    composites::set(&mut e, id, c).expect("Dual Osc mappings");
    composites::package(e.state(), id).expect("Dual Osc packages")
}

/// `composites/dual-osc/v<version>.json` exactly as committed.
pub(crate) fn bytes(version: u32) -> Vec<u8> {
    serde_json::to_vec_pretty(&package(version)).expect("serialise")
}

#[cfg(not(test))]
mod tool {
    use super::*;
    use std::path::Path;

    fn write(root: &Path) {
        let dir = root.join("dual-osc");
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
            Some("wav") => composite_gen::wav(&dir, "dual-osc"),
            _ => eprintln!("usage: dual_osc_composite write|wav DIR"),
        }
    }
}

#[cfg(not(test))]
fn main() {
    tool::main();
}
