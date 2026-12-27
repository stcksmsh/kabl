//! With the cables hidden, the badge at a jack or knob names the module at the other end.

use std::collections::BTreeMap;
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
use kabl_ui::routing::BadgePlace;
use kabl_ui::{face_port_label, routing, show, CableView, PatchEditor, UiState};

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
    let (ctx, texts, _) = show_placed(p, BadgePlace::default(), 1.0, pointer);
    (ctx, texts)
}

/// [`show_hidden_at`] with the badges at `place` and the rack at `zoom`, and the rack's targets.
fn show_placed(
    p: &PatchState,
    place: BadgePlace,
    zoom: f32,
    pointer: Option<Pos2>,
) -> (egui::Context, Vec<(String, Rect)>, BTreeMap<String, Rect>) {
    let mut editor = PatchEditor::seed_from(p);
    let mut ui = UiState::default();
    ui.badge_place = place;
    ui.browser_open = false;
    ui.drawer_open = false;
    ui.cable_view = CableView::Hidden;
    let ctx = egui::Context::default();
    let width = 2400.0_f32.max(p.modules.len() as f32 * 600.0);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, 700.0));
    let mut shapes = Vec::new();
    // With a pointer, long enough for a tooltip to appear.
    for i in 0..if pointer.is_some() { 90 } else { 3 } {
        // The first frame frames the whole patch.
        ui.zoom = zoom;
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
    (ctx, out, ui.hits)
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

const PLACES: [BadgePlace; 3] = [BadgePlace::Under, BadgePlace::OnJack, BadgePlace::OnLabel];

/// A jack as drawn.
struct DrawnJack {
    face: &'static str,
    port: &'static str,
    at: Pos2,
    label: Option<Rect>,
    /// The outline, which is wider than the text in it.
    badge: Option<Rect>,
}

/// The jacks of `faces`, side by side, with a `source` in each input and a cable from each
/// output. Without a source nothing is patched.
fn jacks(
    faces: &[&'static str],
    source: Option<&str>,
    place: BadgePlace,
    zoom: f32,
) -> Vec<DrawnJack> {
    let ports = || {
        (1..).zip(faces).flat_map(|(id, &face)| {
            let ports = registry::info_for(face).unwrap().ports;
            ports.iter().map(move |p| (id, face, p))
        })
    };
    let n = faces.len() as u64;
    let mut kinds: Vec<&str> = faces.to_vec();
    let mut cables = Vec::new();
    if let Some(source) = source {
        kinds.extend([source, "out"]);
        cables.extend(ports().map(|(id, _, p)| match p.direction {
            PortDirection::Input => (jack(n + 1, "out"), jack(id, p.name)),
            PortDirection::Output => (jack(id, p.name), jack(n + 2, "in")),
        }));
    }
    let (_, texts, hits) = show_placed(&rack(&kinds, &cables), place, zoom, None);
    let drawn = ports().filter_map(|(id, face, p)| {
        let (dir, arrow) = match p.direction {
            PortDirection::Input => ("in", "< "),
            PortDirection::Output => ("out", "> "),
        };
        // Not every port is on the face.
        let at = hits.get(&format!("{dir}:{id}.{}", p.name))?.center();
        let near = |is: &dyn Fn(&str) -> bool| {
            let found = texts.iter().find(|(t, r)| {
                let d = (r.center() - at) / zoom;
                is(t) && d.x.abs() < 1.5 && (-28.0..25.0).contains(&d.y)
            });
            found.map(|t| t.1)
        };
        let label = face_port_label(face, p.name);
        let pill = |r: Rect| {
            Rect::from_center_size(r.center(), vec2(r.width() + 12.0 * zoom, 15.0 * zoom))
        };
        Some(DrawnJack {
            face,
            port: p.name,
            at,
            label: near(&|t| t == label),
            badge: near(&|t| t.starts_with(arrow)).map(pill),
        })
    });
    drawn.collect()
}

/// Whether another jack is right below `a`, a whole row down.
fn is_stacked(a: &DrawnJack, all: &[DrawnJack], zoom: f32) -> bool {
    all.iter().filter(|b| b.face == a.face).any(|b| {
        let d = (b.at - a.at) / zoom;
        d.x.abs() < 1.0 && (d.y - 44.0).abs() < 1.0
    })
}

#[test]
fn the_switch_selects_where_the_badges_go() {
    let config = std::env::temp_dir().join("kabl-no-config");
    std::env::set_var("KABL_CONFIG_DIR", config);
    for (value, place) in [
        ("A", BadgePlace::Under),
        ("B", BadgePlace::OnJack),
        ("C", BadgePlace::OnLabel),
        ("D", BadgePlace::Under),
    ] {
        std::env::set_var("KABL_BADGES", value);
        let mut ui = UiState::default();
        assert_eq!(ui.badge_place, BadgePlace::Under);
        ui.use_user_prefs();
        assert_eq!(ui.badge_place, place, "{value}");
    }
    std::env::remove_var("KABL_BADGES");
}

#[test]
fn only_the_badge_of_a_stacked_jack_moves() {
    for zoom in [0.65, 1.0, 1.5] {
        for place in PLACES {
            let all = jacks(&["filter.svf", "reverb", "lfo"], Some("clock"), place, zoom);
            assert!(!all.is_empty());
            for j in &all {
                let name = format!("{}.{} {place:?} {zoom}", j.face, j.port);
                let dy = (j.badge.expect(&name).center().y - j.at.y) / zoom;
                let stacked = is_stacked(j, &all, zoom);
                let expected = match place {
                    BadgePlace::OnJack if stacked => 0.0,
                    BadgePlace::OnLabel if stacked => -22.0,
                    _ => 23.0,
                };
                assert!((dy - expected).abs() < 1.5, "{name}: {dy}");
                // Only the badge in its place replaces a label.
                let replaced = place == BadgePlace::OnLabel && stacked;
                assert_eq!(j.label.is_none(), replaced, "{name}");
            }
        }
    }
}

/// The label a badge replaces is in the jack's tooltip.
#[test]
fn a_replaced_label_shows_on_hover() {
    let p = rack(&["reverb", "clock"], &[(jack(2, "gate"), jack(1, "in"))]);
    let shown = |place, pointer| {
        let (_, texts, hits) = show_placed(&p, place, 1.0, pointer);
        let n = texts.iter().filter(|t| t.0 == "In").count();
        (n, hits["in:1.in"].center())
    };
    let (n, at) = shown(BadgePlace::OnLabel, None);
    assert_eq!(n, 0);
    assert_eq!(shown(BadgePlace::OnLabel, Some(at)).0, 1);
    assert_eq!(shown(BadgePlace::Under, Some(at)).0, 1);
}

#[test]
fn a_moved_badge_leaves_the_labels_below_clear() {
    kabl_modules::code::host::register_examples().unwrap();
    // The rows of a kit's card have their own badges.
    let faces: Vec<_> = kinds().filter(|k| *k != "kit").collect();
    let all = jacks(&faces, None, BadgePlace::Under, 1.0);
    let two_rows = |f: &&str| {
        let mut on_face = all.iter().filter(|j| j.face == *f);
        on_face.any(|j| is_stacked(j, &all, 1.0))
    };
    let faces: Vec<_> = faces.into_iter().filter(two_rows).collect();
    assert!(faces.contains(&"reverb") && faces.contains(&"pan"));

    for zoom in [0.65, 1.0, 1.5] {
        // Without cables every label shows; "Formant" is the widest name.
        let labels = jacks(&faces, None, BadgePlace::Under, zoom);
        // The faces where a badge covers the label of a jack in the row below.
        let covered = |place| {
            let badges = jacks(&faces, Some("filter.formant"), place, zoom);
            assert_eq!(badges.len(), labels.len());
            let mut covered = Vec::new();
            for (a, bare) in badges.iter().zip(&labels) {
                let name = format!("{}.{}", a.face, a.port);
                let badge = a.badge.expect(&name).translate(bare.at - a.at);
                for b in labels.iter().filter(|b| b.face == a.face) {
                    let cut = badge.intersect(b.label.expect(&name));
                    // A letter ends a little inside its rect.
                    if b.at.y > bare.at.y + 1.0 && cut.width() > 0.5 && cut.height() > 0.0 {
                        covered.push((a.face, format!("{name} over {}: {cut:?}", b.port)));
                    }
                }
            }
            covered
        };
        for place in [BadgePlace::OnJack, BadgePlace::OnLabel] {
            assert_eq!(covered(place), [], "{place:?} {zoom}");
        }
        let under = covered(BadgePlace::Under);
        for face in &faces {
            assert!(under.iter().any(|c| c.0 == *face), "{face} {zoom}");
        }
    }
}
