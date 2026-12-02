//! The factory composite `kabl.amp-env` v1 (docs/composites/BREADTH.md §2 row 1): an ADSR
//! envelope into a VCA's CV, the envelope-shaped amplifier every voice needs.
//!
//! The VCA's own gain stays at 0, as in all 188 hand-built instances, so the envelope alone
//! opens it: with no gate the card is silent. Defaults are a keys-like envelope (a fast attack,
//! a medium decay to a sustain a little over half, a short release). Env Out carries the
//! envelope out too, for the 19 instances where it also drives something outside. See
//! `docs/composites/AMP-ENV.md`.
//!
//! `cargo run -p kabl-tools --example amp_env_composite -- write composites` writes
//! `composites/amp-env/v1.json`. Running it again writes the same bytes: the package holds the
//! patch state only, never the log's wall-clock timestamps.
//!
//! `cargo run --release -p kabl-tools --example amp_env_composite -- wav DIR` renders eight
//! seconds of a 110 Hz saw through Amp Env at its defaults, gated by a clock at 120 BPM, into
//! the output, offline, to `DIR/amp-env.wav`. It prints peak and RMS.
//!
//! The captures are scenes of `chrome_capture`: `amp-env-rack`, `amp-env-face`,
//! `amp-env-design`.
//!
//! The test `composites_amp_env` includes this file to compare `bytes()` with the committed
//! file, so only the generator is compiled there.
use kabl_core::panel::{Kind, Panel, Placement, Source};
use kabl_core::{Definition, Vec2};
use kabl_ui::{composites, PatchEditor};
use std::collections::BTreeSet;

#[path = "composite_gen/mod.rs"]
mod composite_gen;
use composite_gen::{expose, jack, param};

/// A face element with no source, label or icons.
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

fn package() -> composites::Package {
    let mut e = PatchEditor::new();
    let env = e.add_module("env.adsr", Vec2 { x: 24.0, y: 20.0 });
    for (name, v) in [
        ("attack_ms", 5.0),
        ("decay_ms", 400.0),
        ("sustain", 0.6),
        ("release_ms", 300.0),
    ] {
        e.set_param(env, name, v);
    }
    let vca = e.add_module("vca", Vec2 { x: 214.0, y: 20.0 });
    e.set_param(vca, "gain", 0.0);
    e.connect(jack(env, "out"), jack(vca, "cv"));
    // Interface keys: ports 1..=4, then controls 5..=8, in the order listed.
    let ports = [
        expose("In", jack(vca, "in")),
        expose("Gate", jack(env, "gate")),
        expose("Out", jack(vca, "out")),
        expose("Env Out", jack(env, "out")),
    ];
    let controls = [
        expose("Attack", param(env, "attack_ms")),
        expose("Decay", param(env, "decay_ms")),
        expose("Sustain", param(env, "sustain")),
        expose("Release", param(env, "release_ms")),
    ];
    // The top row: the envelope's display, then the four knobs in ADSR order. The display sits
    // at the left with nothing under it, so the tag it draws below its handle covers no knob's
    // name. The jacks along the face's bottom edge, In and Gate at the left and Env Out and Out
    // at the right: a source, a gate and the output patch in from under the face, so their
    // cables do not cross the knobs. Knobs, not sliders: a face slider follows the player's
    // orientation setting.
    let mut panel = Panel {
        width: 510.0,
        ..Panel::default()
    };
    for (key, x) in [(5, 170.0), (6, 252.0), (7, 334.0), (8, 416.0)] {
        panel
            .placements
            .insert(key, element(Kind::Knob, x, 64.0, 80.0, 110.0));
    }
    for (key, x, width) in [
        (1, 8.0, 78.0),
        (2, 92.0, 78.0),
        (4, 336.0, 88.0),
        (3, 430.0, 72.0),
    ] {
        panel
            .placements
            .insert(key, element(Kind::Jack, x, 248.0, width, 58.0));
    }
    let mut log = e.log().clone();
    let id = composites::encapsulate_with(
        &mut log,
        "Amp Env",
        Definition {
            id: "kabl.amp-env".into(),
            version: 1,
        },
        BTreeSet::from([env, vca]),
        &ports,
        &controls,
        Some(panel),
    )
    .expect("Amp Env wraps");
    // The display is a composite-level element: its key comes after the interface's.
    let mut e = PatchEditor::from_log(log);
    let mut c = e.state().composites[&id].clone();
    let face = c.panel.as_mut().expect("the face");
    let mut p = element(Kind::Display, 8.0, 64.0, 154.0, 100.0);
    p.source = Some(Source::Module {
        id: env,
        action: None,
    });
    p.label = Some("Envelope".into());
    face.placements.insert(c.next_interface, p);
    c.next_interface += 1;
    composites::set(&mut e, id, c).expect("Amp Env face");
    composites::package(e.state(), id).expect("Amp Env packages")
}

/// `composites/amp-env/v1.json` exactly as committed.
pub(crate) fn bytes() -> Vec<u8> {
    serde_json::to_vec_pretty(&package()).expect("serialise")
}

#[cfg(not(test))]
mod tool {
    use super::*;
    use std::path::Path;

    fn write(root: &Path) {
        let dir = root.join("amp-env");
        std::fs::create_dir_all(&dir).expect("bank folder");
        let bytes = bytes();
        composites::decode(&bytes).expect("the package decodes");
        let path = dir.join("v1.json");
        std::fs::write(&path, bytes).expect("write");
        println!("wrote {}", path.display());
    }

    pub(super) fn main() {
        let a: Vec<String> = std::env::args().skip(1).collect();
        let dir = std::path::PathBuf::from(a.get(1).cloned().unwrap_or_else(|| ".".into()));
        match a.first().map(String::as_str) {
            Some("write") => write(&dir),
            Some("wav") => composite_gen::wav(&dir, "amp-env"),
            _ => eprintln!("usage: amp_env_composite write|wav DIR"),
        }
    }
}

#[cfg(not(test))]
fn main() {
    tool::main();
}
