//! A half-screen window, 960 px wide, on Gantry: the top bar's search field keeps clear of the
//! "Sounds" tab, the Perform view never breaks a label inside a word, and the status bar's items
//! keep clear of each other in every view. The narrow top bar's "Add module" is a plus, and the
//! empty rack's note lies on its plate.

use egui::epaint::{ClippedShape, Shape, TextShape};
use egui::{Pos2, RawInput, Rect};
use kabl_ui::{kit, show_with, PatchEditor, UiState};

const HALF: f32 = 960.0;

fn gantry() -> PatchEditor {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/gantry");
    PatchEditor::from_log(kabl_core::load(&dir).expect("gantry"))
}

type Host = fn(&mut egui::Ui, &mut UiState);

/// Draws a few frames `w` by 1000 with `host`'s controls at the status bar's right end; the
/// state after them and the texts the last one painted.
fn frames(mut ui: UiState, w: f32, host: Host) -> (UiState, Vec<TextShape>) {
    ui.drawer_open = false;
    let (ui, shapes) = shapes(gantry(), ui, w, host);
    let texts = shapes.into_iter().filter_map(|s| match s {
        Shape::Text(t) => Some(t),
        _ => None,
    });
    (ui, texts.collect())
}

/// [`frames`] of `editor`, the drawer as `ui` has it; every shape the last one painted, in order.
fn shapes(mut editor: PatchEditor, mut ui: UiState, w: f32, host: Host) -> (UiState, Vec<Shape>) {
    let drawer = ui.drawer_open;
    let ctx = egui::Context::default();
    let size = egui::vec2(w, 1000.0);
    let mut last = None;
    for i in 0..6 {
        ctx.begin_pass(RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(i as f64 / 60.0),
            ..Default::default()
        });
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
        );
        show_with(&mut editor, &mut ui, &mut root, host);
        // The first frame of a compact window shuts the drawer; the user opens it again.
        ui.drawer_open = drawer;
        last = Some(ctx.end_pass());
    }
    fn walk(s: Shape, out: &mut Vec<Shape>) {
        match s {
            Shape::Vec(v) => v.into_iter().for_each(|s| walk(s, out)),
            s => out.push(s),
        }
    }
    let mut all = Vec::new();
    for ClippedShape { shape, .. } in last.expect("a frame").shapes {
        walk(shape, &mut all);
    }
    (ui, all)
}

/// The centres of the plus icons in the top bar: two equal lines that cross in their middles.
fn pluses(shapes: &[Shape]) -> Vec<Pos2> {
    let lines: Vec<(Pos2, egui::Vec2)> = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Path(p) if p.points.len() == 2 && p.points[0].y < 48.0 => Some((
                p.points[0].lerp(p.points[1], 0.5),
                p.points[1] - p.points[0],
            )),
            _ => None,
        })
        .collect();
    lines
        .windows(2)
        .filter(|w| w[0].0.distance(w[1].0) < 0.1 && w[0].1.y == 0.0 && w[1].1.x == 0.0)
        .map(|w| w[0].0)
        .collect()
}

#[test]
fn add_module_is_a_plus_in_a_narrow_top_bar() {
    // The bar is 24 px narrower than the window, and the field gives way under 1300.
    for (w, narrow) in [
        (HALF, true),
        (1280.0, true),
        (1323.0, true),
        (1324.0, false),
    ] {
        let (ui, shapes) = shapes(gantry(), UiState::default(), w, |_, _| {});
        let plus = pluses(&shapes);
        let add = ui.hits["add-menu"];
        assert_eq!(
            plus.iter().any(|p| add.contains(*p)),
            narrow,
            "{w}: add {add:?}, pluses {plus:?}"
        );
        for (i, a) in plus.iter().enumerate() {
            for b in &plus[i + 1..] {
                assert!(
                    a.distance(*b) > 2.0 * add.height(),
                    "{w}: two pluses side by side at {a:?} and {b:?}"
                );
            }
        }
    }
}

#[test]
fn the_empty_rack_note_lies_on_a_plate_over_the_rails() {
    for (w, drawer) in [(HALF, false), (HALF, true), (1440.0, false), (1440.0, true)] {
        let mut ui = UiState::default();
        ui.drawer_open = drawer;
        let (ui, shapes) = shapes(PatchEditor::new(), ui, w, |_, _| {});
        let rack = ui.style.roles.rack;
        let add = ui.hits["empty-add"];
        let at = shapes
            .iter()
            .position(|s| match s {
                Shape::Rect(r) => {
                    r.fill == rack && r.corner_radius.nw > 0 && r.rect.contains_rect(add)
                }
                _ => false,
            })
            .unwrap_or_else(|| panic!("{w}, drawer {drawer}: no plate behind {add:?}"));
        let plate = shapes[at].visual_bounding_rect();
        assert!(plate.contains_rect(ui.hits["empty-browse"]));
        let mut seen = 0;
        for (i, s) in shapes.iter().enumerate() {
            let r = s.visual_bounding_rect();
            match s {
                Shape::Text(t)
                    if ["Empty rack", "Add a module, or", "Tip: right-click"]
                        .iter()
                        .any(|p| t.galley.text().starts_with(p)) =>
                {
                    seen += 1;
                    assert!(i > at && plate.contains_rect(r), "{w}: {r:?} off {plate:?}");
                }
                // The rails run the rack's full width; none is painted over the plate.
                Shape::Rect(_) if i > at && r.width() > plate.width() => {
                    assert!(
                        !r.intersects(plate),
                        "{w}: a rail crosses the plate at {r:?}"
                    );
                }
                _ => {}
            }
        }
        assert_eq!(seen, 3, "{w}, drawer {drawer}: the note's three lines");
    }
}

fn perform() -> UiState {
    let mut ui = UiState::default();
    ui.perform_open = true;
    ui.perform_tall = true;
    ui
}

#[test]
fn search_keeps_clear_of_the_sounds_tab() {
    let (ui, _) = frames(UiState::default(), HALF, |_, _| {});
    let search = ui.hits["add-menu"];
    let sounds = ui.hits["browser"];
    assert!(
        !search.intersects(sounds),
        "search {search:?} overlaps Sounds {sounds:?}"
    );
}

#[test]
fn perform_labels_break_only_between_words() {
    let (_, texts) = frames(perform(), HALF, |_, _| {});
    let mut bad = Vec::new();
    for t in &texts {
        let rows = &t.galley.rows;
        if t.galley.elided {
            continue;
        }
        for w in rows.windows(2) {
            let (a, b) = (w[0].text(), w[1].text());
            let at_space = w[0].ends_with_newline
                || a.ends_with(char::is_whitespace)
                || b.starts_with(char::is_whitespace);
            if !at_space {
                bad.push(format!("{a:?} | {b:?}"));
            }
        }
    }
    assert!(texts.len() > 20, "the Perform view painted no labels");
    assert!(bad.is_empty(), "labels split inside a word: {bad:?}");
}

/// The standalone's own controls at the status bar's right end (`app/frame.rs` `toolbar`), with
/// the same sizes and hit keys.
fn host_controls(ui: &mut egui::Ui, ui_state: &mut UiState) {
    let st = ui_state.style.clone();
    for (key, text, ghost) in [
        ("diagnostics", "Diagnostics", true),
        ("log-path", "Log", true),
        ("audio-retry", "Retry audio", false),
    ] {
        let b = kit::Button::new(&st, text).small();
        let r = ui.add(if ghost { b.ghost() } else { b });
        ui_state.record(key.into(), r.rect);
    }
    let r = kit::dropdown(ui, &st, "audio-output", "System default", 190.0, |_| {});
    ui_state.record("audio-output".into(), r.rect);
}

/// A playing standalone with a MIDI keyboard and an audio message, in Rack, Perform or Sounds.
fn busy(view: &str) -> UiState {
    let mut ui = match view {
        "Perform" => perform(),
        _ => UiState::default(),
    };
    ui.browser_open = view == "Sounds";
    ui.status_meter = true;
    ui.status_cpu = Some(12.0);
    ui.status_bpm = Some(112.0);
    ui.status_pos = Some("26 . 3 . 2".into());
    ui.midi_input = Some("Arturia KeyStep 37 MIDI 1".into());
    ui.status_audio = "audio running · current graph installed".into();
    ui
}

#[test]
fn status_bar_items_keep_clear_of_each_other() {
    for view in ["Rack", "Perform", "Sounds"] {
        let (ui, _) = frames(busy(view), HALF, host_controls);
        let hits: Vec<(&String, Rect)> = ui
            .hits
            .iter()
            .filter(|(k, _)| {
                k.starts_with("status:")
                    || matches!(
                        k.as_str(),
                        "keys:toggle" | "diagnostics" | "log-path" | "audio-retry" | "audio-output"
                    )
            })
            .map(|(k, r)| (k, *r))
            .collect();
        for want in [
            "status:meter",
            "keys:toggle",
            "status:diagnostics",
            "audio-output",
        ] {
            assert!(
                hits.iter().any(|(k, _)| k.as_str() == want),
                "{view}: {want} not drawn"
            );
        }
        for (i, (a, ra)) in hits.iter().enumerate() {
            for (b, rb) in &hits[i + 1..] {
                let both = ra.intersect(*rb);
                assert!(
                    both.width() <= 0.0 || both.height() <= 0.0,
                    "{view}: {a} {ra:?} overlaps {b} {rb:?}"
                );
            }
        }
    }
}
