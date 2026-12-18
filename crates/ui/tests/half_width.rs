//! A half-screen window, 960 px wide, on Gantry: the top bar's search field keeps clear of the
//! "Sounds" tab, and the Perform view never breaks a label inside a word.

use egui::epaint::{ClippedShape, Shape, TextShape};
use egui::{Pos2, RawInput, Rect};
use kabl_ui::{show, PatchEditor, UiState};

const HALF: f32 = 960.0;

fn gantry() -> PatchEditor {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/gantry");
    PatchEditor::from_log(kabl_core::load(&dir).expect("gantry"))
}

/// Draws a few frames `w` by 1000; the state after them and the texts the last one painted.
fn frames(mut ui: UiState, w: f32) -> (UiState, Vec<TextShape>) {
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
        show(&mut editor, &mut ui, &mut root);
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
    let (ui, _) = frames(UiState::default(), HALF);
    let search = ui.hits["add-menu"];
    let sounds = ui.hits["browser"];
    assert!(
        !search.intersects(sounds),
        "search {search:?} overlaps Sounds {sounds:?}"
    );
}

#[test]
fn perform_labels_break_only_between_words() {
    let (_, texts) = frames(perform(), HALF);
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
