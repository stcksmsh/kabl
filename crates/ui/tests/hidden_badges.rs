//! With the cables hidden, the badge at a jack or knob names the module at the other end.

use std::time::Duration;

use egui::{vec2, Pos2, RawInput, Rect};
use kabl_core::{Op, PatchState, PortRef, Vec2};
use kabl_modules::code::engine::{InstanceConfig, WasmEngine};
use kabl_modules::code::fake::{Behavior, FakeEngine};
use kabl_modules::code::{CodeGroup, CodeScope};
use kabl_modules::registry;
use kabl_modules::PortDirection;
use kabl_standalone::code_load::stand_in_missing_in;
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
    show_hidden(p).1
}

/// [`drawn`], with the context that drew it: its fonts are the app's.
fn show_hidden(p: &PatchState) -> (egui::Context, Vec<(String, Rect)>) {
    show_hidden_at(p, None)
}

/// [`show_hidden`] with the pointer resting at `pointer`.
fn show_hidden_at(p: &PatchState, pointer: Option<Pos2>) -> (egui::Context, Vec<(String, Rect)>) {
    let mut editor = PatchEditor::seed_from(p);
    let mut ui = UiState::default();
    ui.browser_open = false;
    ui.drawer_open = false;
    ui.cable_view = CableView::Hidden;
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(2400.0, 700.0));
    let mut shapes = Vec::new();
    // With a pointer, long enough for a tooltip to appear.
    for i in 0..if pointer.is_some() { 90 } else { 5 } {
        // The first frame frames the whole patch.
        ui.zoom = 1.0;
        ui.pan = vec2(12.0, 12.0);
        ctx.begin_pass(RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(i) / 60.0),
            events: match pointer {
                Some(p) if i == 5 => vec![egui::Event::PointerMoved(p)],
                _ => Vec::new(),
            },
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
    (ctx, out)
}

/// Registers stand-ins for the kinds nothing provides, as opening a song does.
fn load_missing(p: &PatchState) {
    stand_in_missing_in(p, &CodeScope::new());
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
fn a_kind_never_registered_reads_unknown() {
    let p = rack(&["gone.plugin", "out"], &[(jack(1, "out"), jack(2, "in"))]);
    assert!(badges(&p).contains(&"< ?".to_string()), "{:?}", badges(&p));
}

/// Without its plug-in a module goes by its kind id, the name its stand-in has.
#[test]
fn a_missing_plugin_is_named_by_its_id() {
    let p = rack(&["x.gizmo", "out"], &[(jack(1, "out"), jack(2, "in"))]);
    load_missing(&p);
    assert!(
        badges(&p).contains(&"< x.gizmo".to_string()),
        "{:?}",
        badges(&p)
    );
}

#[test]
fn a_long_plugin_name_is_cut_and_a_built_in_one_is_not() {
    let (ctx, _) = show_hidden(&PatchState::new());
    kabl_modules::code::host::register_examples().unwrap();
    for kind in kinds() {
        let name = routing::badge_name(&ctx, kind);
        assert!(!name.ends_with(".."), "{kind}: {name}");
    }
    for long in [
        "acme.granular-shimmer",
        "\u{e4}rger.\u{fc}berl\u{e4}nge-\u{e9}cho",
    ] {
        load_missing(&rack(&[long], &[]));
        let name = routing::badge_name(&ctx, long);
        let kept = name.strip_suffix("..").unwrap_or_else(|| panic!("{name}"));
        assert!(!kept.is_empty() && long.starts_with(kept), "{name}");
    }
}

/// A badge covers part of the label of the jack below if its name is wide: "Notch" under the
/// Filter's inputs, "Xor" under Logic's.
#[test]
fn long_names_leave_the_next_jacks_label_clear() {
    for (face, below) in [("filter.svf", "Notch"), ("logic", "Xor")] {
        let ports = registry::info_for(face).unwrap().ports;
        let inputs: Vec<_> = ports
            .iter()
            .filter(|p| p.direction == PortDirection::Input)
            .map(|p| (jack(2, "out"), jack(1, p.name)))
            .collect();
        for (kind, badge) in [
            ("seq", "< Seq"),
            ("arp", "< Arp"),
            ("drum.pad", "< Pad"),
            ("sound.pitch", "< Pitch"),
            // Plug-ins nothing provides, with wide letters.
            ("WWWWWWWWWWWW", "< W"),
            (
                "\u{dc}\u{dc}\u{dc}\u{dc}\u{dc}\u{dc}\u{dc}\u{dc}\u{dc}",
                "< \u{dc}",
            ),
        ] {
            let p = rack(&[face, kind], &inputs);
            load_missing(&p);
            let texts = drawn(&p);
            let l = texts.iter().find(|t| t.0 == below).expect(below).1;
            let found: Vec<_> = texts.iter().filter(|t| t.0.starts_with(badge)).collect();
            assert_eq!(found.len(), inputs.len(), "{face} {kind}: {texts:?}");
            for (b, rect) in found {
                // The pill is wider than its text.
                let cut = rect.expand2(vec2(6.0, 1.0)).intersect(l);
                assert!(!cut.is_positive(), "{b} covers {below}: {cut:?}");
            }
        }
    }
}

/// Registers a plug-in `kind` called `name`, with one audio input and output.
fn plugin(kind: &str, name: &str) {
    let mut engine = FakeEngine::new(kind, vec![Behavior::Gain]);
    engine.meta.name = name.into();
    let compiled = engine.compile(&[0; 8]).unwrap();
    let cfg = InstanceConfig::new(48000.0, 64);
    let group = CodeGroup::new(compiled, cfg, 1_000_000, Duration::from_secs(1)).unwrap();
    kabl_modules::code::register(group).unwrap();
}

#[test]
fn a_plugin_without_a_name_goes_by_its_id() {
    for (kind, name) in [("t.a", ""), ("t.b", "  ")] {
        plugin(kind, name);
        let p = rack(&[kind, "out"], &[(jack(1, "out"), jack(2, "in"))]);
        let expected = format!("< {kind}");
        assert!(badges(&p).contains(&expected), "{:?}", badges(&p));
    }
    // An id too wide for the badge is cut like a name.
    let kind = "t.nameless-granular-shimmer";
    plugin(kind, "");
    let found = badges(&rack(&[kind, "out"], &[(jack(1, "out"), jack(2, "in"))]));
    let kept = found
        .iter()
        .find_map(|b| b.strip_prefix("< ")?.strip_suffix(".."));
    assert!(
        kept.is_some_and(|k| !k.is_empty() && kind.starts_with(k)),
        "{found:?}"
    );
}

#[test]
fn a_kit_rows_badge_shows_a_cut_name_whole_on_hover() {
    const NAME: &str = "Granular shimmer deluxe";
    plugin("t.long", NAME);
    let mut p = rack(&["kit", "t.long"], &[]);
    p.apply(&Op::AddModule {
        id: 3,
        kind: "kit.slot".into(),
        pos: Vec2 { x: 3000.0, y: 0.0 },
    });
    for (id, from, to) in [
        (1, jack(3, "out"), jack(1, "slots")),
        (2, jack(3, "out"), jack(2, "in")),
    ] {
        p.apply(&Op::Connect { id, from, to });
    }
    let (_, texts) = show_hidden(&p);
    let badge = texts
        .iter()
        .find(|t| t.0.starts_with("Gr") && t.0.ends_with('\u{2026}'))
        .unwrap_or_else(|| panic!("no cut badge: {texts:?}"));
    // The jack is 20 points above its badge.
    let (_, hovered) = show_hidden_at(&p, Some(badge.1.center() - vec2(0.0, 20.0)));
    let full = format!("> {NAME}");
    assert!(hovered.iter().any(|t| t.0 == full), "{hovered:?}");
}
