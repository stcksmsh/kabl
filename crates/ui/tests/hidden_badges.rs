//! With the cables hidden, the badge at a jack or knob names the module at the other end.

use egui::{vec2, Pos2, RawInput, Rect};
use kabl_core::{Op, PatchState, PortRef, Vec2};
use kabl_modules::registry;
use kabl_ui::rack::{RACK_X, UNIT};
use kabl_ui::{routing, show, CableView, PatchEditor, UiState};

/// Kinds `registry::info_for` knows that `registry::KNOWN_KINDS` does not list.
const EXTRA_KINDS: [&str; 9] = [
    "sound",
    "sound.pitch",
    "drum.pad",
    "kit",
    "kit.slot",
    "kit.strip",
    "kit.sum",
    "demo.logic",
    "demo.bitfilter",
];

fn kinds() -> impl Iterator<Item = &'static str> {
    registry::KNOWN_KINDS.iter().copied().chain(EXTRA_KINDS)
}

fn jack(id: u64, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

/// `kinds[i]` is module `i + 1`, side by side.
fn rack(kinds: &[&str], cables: &[(PortRef, PortRef)]) -> PatchState {
    let mut p = PatchState::new();
    for (i, kind) in kinds.iter().enumerate() {
        p.apply(&Op::AddModule {
            id: i as u64 + 1,
            kind: (*kind).into(),
            pos: Vec2 {
                x: RACK_X + i as f32 * 8.0 * UNIT,
                y: 0.0,
            },
        });
    }
    for (i, (from, to)) in cables.iter().enumerate() {
        p.apply(&Op::Connect {
            id: i as u64 + 1,
            from: from.clone(),
            to: to.clone(),
        });
    }
    p
}

/// Every text the rack draws at zoom 1 with its cables hidden, and where.
fn drawn(p: &PatchState) -> Vec<(String, Rect)> {
    let mut editor = PatchEditor::seed_from(p);
    let mut ui = UiState::default();
    ui.browser_open = false;
    ui.drawer_open = false;
    ui.cable_view = CableView::Hidden;
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(2400.0, 700.0));
    let mut shapes = Vec::new();
    for i in 0..5 {
        // The first frame frames the whole patch.
        ui.zoom = 1.0;
        ui.pan = vec2(12.0, 12.0);
        ctx.begin_pass(RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(i) / 60.0),
            ..Default::default()
        });
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        show(&mut editor, &mut ui, &mut root);
        shapes = ctx.end_pass().shapes;
    }
    fn texts(s: &egui::Shape, out: &mut Vec<(String, Rect)>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
            egui::Shape::Text(t) => out.push((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|s| texts(&s.shape, &mut out));
    out
}

fn badges(p: &PatchState) -> Vec<String> {
    let texts = drawn(p).into_iter().map(|t| t.0);
    let mut badges: Vec<String> = texts
        .filter(|t| t.starts_with("< ") || t.starts_with("> "))
        .collect();
    badges.sort();
    badges
}

#[test]
fn a_clock_and_what_it_drives_name_each_other() {
    let p = rack(&["clock", "seq"], &[(jack(1, "gate"), jack(2, "clock"))]);
    assert_eq!(badges(&p), ["< Clock", "> Seq"]);
}

#[test]
fn every_known_kind_has_a_name_and_an_unknown_one_does_not() {
    kabl_modules::code::host::register_examples().unwrap();
    for kind in kinds() {
        assert!(registry::info_for(kind).is_some(), "{kind}");
        assert_ne!(routing::short_name(kind), "?", "{kind}");
    }
    assert_eq!(routing::short_name("gone.plugin"), "?");
}

#[test]
fn a_missing_module_stays_unnamed() {
    let p = rack(&["gone.plugin", "out"], &[(jack(1, "out"), jack(2, "in"))]);
    assert!(badges(&p).contains(&"< ?".to_string()), "{:?}", badges(&p));
}

/// A badge covers part of the label of the jack below if its name is long: "Notch" under the
/// Filter's Band, "Xor" under Logic's Or.
#[test]
fn long_names_leave_the_next_jacks_label_clear() {
    for (face, port, below) in [("filter.svf", "bp", "Notch"), ("logic", "or", "Xor")] {
        for (kind, badge) in [
            ("seq", "> Seq"),
            ("arp", "> Arp"),
            ("drum.pad", "> Pad"),
            ("sound.pitch", "> Pitch"),
        ] {
            let texts = drawn(&rack(&[face, kind], &[(jack(1, port), jack(2, "in"))]));
            let find = |s: &str| texts.iter().find(|t| t.0 == s).map(|t| t.1);
            let (Some(b), Some(l)) = (find(badge), find(below)) else {
                panic!("{face} {kind}: {texts:?}");
            };
            // The pill is wider than its text.
            let cut = b.expand2(vec2(6.0, 1.0)).intersect(l);
            assert!(!cut.is_positive(), "{badge} covers {below}: {cut:?}");
        }
    }
}
