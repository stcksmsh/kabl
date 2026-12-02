//! The factory composite `kabl.tone-stage` v1 (docs/composites/BREADTH.md §2 row 3): drive into
//! a ladder tone filter into a trim, a colour insert for any source.
//!
//! One definition, with the drive: it is in 39 of the 48 hand-built instances, and at 0 dB it
//! passes its input sample for sample, so the card stands in for the drive-less ones too. The
//! 9 drive-less instances stay flat (no factory patch changes here). Defaults are a moderate
//! drive with its trim taking back the level it adds, and an open-ish tone. See
//! `docs/composites/TONE-STAGE.md`.
//!
//! `cargo run -p kabl-tools --example tone_stage_composite -- write composites` writes
//! `composites/tone-stage/v1.json`. Running it again writes the same bytes: the package holds
//! the patch state only, never the log's wall-clock timestamps.
//!
//! `cargo run --release -p kabl-tools --example tone_stage_composite -- wav DIR` renders eight
//! seconds of a 110 Hz saw through Tone Stage at its defaults into the output, offline, to
//! `DIR/tone-stage.wav`. It prints peak and RMS.
//!
//! The captures are scenes of `chrome_capture`: `tone-stage-rack`, `tone-stage-face`,
//! `tone-stage-design`.
//!
//! The test `composites_tone_stage` includes this file to compare `bytes()` with the committed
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
    let mut stage = |kind: &str, x: f32, y: f32, params: &[(&str, f32)]| {
        let id = e.add_module(kind, Vec2 { x, y });
        for &(name, v) in params {
            e.set_param(id, name, v);
        }
        id
    };
    // 6 dB of drive raises quiet parts by about 2.4 dB; the drive's trim takes most of it back,
    // so inserting the card colours a source without making it louder.
    let drive = stage("drive", 24.0, 20.0, &[("drive_db", 6.0), ("trim_db", -2.0)]);
    let tone = stage(
        "filter.ladder",
        214.0,
        20.0,
        &[("cutoff_hz", 3200.0), ("resonance", 0.2)],
    );
    let trim = stage("gain", 404.0, 20.0, &[("gain_db", 0.0)]);
    e.connect(jack(drive, "out"), jack(tone, "in"));
    e.connect(jack(tone, "out"), jack(trim, "in"));
    // Interface keys: ports 1..=4, then controls 5..=9, in the order listed.
    let ports = [
        expose("In", jack(drive, "in")),
        expose("Cutoff mod", param(tone, "cutoff_hz")),
        expose("Trim mod", param(trim, "gain_db")),
        expose("Out", jack(trim, "out")),
    ];
    let controls = [
        expose("Drive", param(drive, "drive_db")),
        expose("Drive trim", param(drive, "trim_db")),
        expose("Tone", param(tone, "cutoff_hz")),
        expose("Resonance", param(tone, "resonance")),
        expose("Trim", param(trim, "gain_db")),
    ];
    // The top row: In at the left, where a source beside the card patches in, the ladder's
    // display, the two mod inputs, Out at the right. The knobs in one row under it, Trim under
    // Trim mod: knobs, not sliders, because a face slider follows the player's orientation
    // setting. The display shares the top row because it tags its cutoff and resonance handle
    // below the handle, at the display's bottom edge at a low resonance: in a middle band the
    // tag would cover a knob's name, since a knob needs the rest of the face's height.
    let mut panel = Panel {
        width: 570.0,
        ..Panel::default()
    };
    // The mod jacks are wider, so their labels show whole.
    for (key, x, width) in [
        (1, 8.0, 78.0),
        (2, 246.0, 110.0),
        (3, 364.0, 110.0),
        (4, 482.0, 78.0),
    ] {
        panel
            .placements
            .insert(key, element(Kind::Jack, x, 64.0, width, 58.0));
    }
    for (key, x) in [(5, 8.0), (6, 80.0), (7, 168.0), (8, 240.0), (9, 384.0)] {
        panel
            .placements
            .insert(key, element(Kind::Knob, x, 150.0, 70.0, 110.0));
    }
    let mut log = e.log().clone();
    let id = composites::encapsulate_with(
        &mut log,
        "Tone Stage",
        Definition {
            id: "kabl.tone-stage".into(),
            version: 1,
        },
        BTreeSet::from([drive, tone, trim]),
        &ports,
        &controls,
        Some(panel),
    )
    .expect("Tone Stage wraps");
    // The display is a composite-level element: its key comes after the interface's.
    let mut e = PatchEditor::from_log(log);
    let mut c = e.state().composites[&id].clone();
    let face = c.panel.as_mut().expect("the face");
    let mut p = element(Kind::Display, 96.0, 64.0, 142.0, 60.0);
    p.source = Some(Source::Module {
        id: tone,
        action: None,
    });
    p.label = Some("Tone".into());
    face.placements.insert(c.next_interface, p);
    c.next_interface += 1;
    composites::set(&mut e, id, c).expect("Tone Stage face");
    composites::package(e.state(), id).expect("Tone Stage packages")
}

/// `composites/tone-stage/v1.json` exactly as committed.
pub(crate) fn bytes() -> Vec<u8> {
    serde_json::to_vec_pretty(&package()).expect("serialise")
}

#[cfg(not(test))]
mod tool {
    use super::*;
    use std::path::Path;

    fn write(root: &Path) {
        let dir = root.join("tone-stage");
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
            Some("wav") => composite_gen::wav(&dir, "tone-stage"),
            _ => eprintln!("usage: tone_stage_composite write|wav DIR"),
        }
    }
}

#[cfg(not(test))]
fn main() {
    tool::main();
}
