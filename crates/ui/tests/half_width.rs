//! A half-screen window, 960 px wide, on Gantry: the top bar's search field keeps clear of the
//! "Sounds" tab, the Perform view never breaks a label inside a word, and the status bar's items
//! keep clear of each other in every view.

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
    let mut editor = gantry();
    ui.drawer_open = false;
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
        last = Some(ctx.end_pass());
    }
    fn walk(s: Shape, out: &mut Vec<TextShape>) {
        match s {
            Shape::Text(t) => out.push(t),
            Shape::Vec(v) => v.into_iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for ClippedShape { shape, .. } in last.expect("a frame").shapes {
        walk(shape, &mut texts);
    }
    (ui, texts)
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
