//! Dropdown selectors on module faces keep readable text when the rack is zoomed out.
use egui::epaint::Shape;
use egui::{LayerId, Pos2, RawInput, Rect};
use kabl_ui::{show, PatchEditor, UiState};
use std::path::Path;

/// Painted `ALG n` selectors (the FM voice's algorithm dropdown) of the willow patch in a
/// window of `size`: (rack zoom, text size, text rect, face rect).
fn selectors(size: (f32, f32), zoom: Option<f32>) -> Vec<(f32, f32, Rect, Rect)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/willow");
    let mut editor = PatchEditor::from_log(kabl_core::load(&dir).expect("load patch"));
    let mut ui = UiState::default();
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(size.0, size.1));
    let mut shapes = Vec::new();
    for i in 0..6 {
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
        if let (Some(z), true) = (zoom, i >= 2) {
            ui.zoom = z;
        }
        show(&mut editor, &mut ui, &mut root);
        shapes = ctx.graphics(|g| {
            g.get(LayerId::background())
                .map(|l| l.all_entries().cloned().collect::<Vec<_>>())
                .unwrap_or_default()
        });
        drop(ctx.end_pass());
    }
    let mut out = Vec::new();
    for (key, range) in &ui.face_audit {
        for cs in &shapes[range.clone()] {
            let Shape::Text(t) = &cs.shape else { continue };
            if !t.galley.text().starts_with("ALG ") {
                continue;
            }
            let Some(sec) = t.galley.job.sections.first() else {
                continue;
            };
            let r = t
                .galley
                .rect
                .translate(t.pos.to_vec2())
                .intersect(cs.clip_rect);
            out.push((ui.zoom, sec.format.font_id.size, r, ui.hits[key]));
        }
    }
    out
}

#[test]
fn zoomed_out_selector_text_is_at_least_10_px_and_inside_its_face() {
    let found = selectors((4000.0, 2400.0), Some(0.5));
    assert!(!found.is_empty(), "the willow rack paints an ALG selector");
    for (zoom, size, r, face) in found {
        assert_eq!(zoom, 0.5, "the camera stays at the test zoom");
        assert!(size >= 10.0, "selector text is {size} px at zoom {zoom}");
        assert!(face.contains_rect(r), "{r:?} spills out of {face:?}");
    }
}

/// The text size and rect master painted at zoom 1.
#[test]
fn selector_at_full_zoom_is_unchanged() {
    let found = selectors((4000.0, 2400.0), Some(1.0));
    assert!(!found.is_empty(), "the willow rack paints an ALG selector");
    let master = Rect::from_min_max(Pos2::new(688.0, 118.0), Pos2::new(727.0, 135.0));
    for (zoom, size, r, _) in found {
        assert_eq!((zoom, size, r), (1.0, 13.0, master));
    }
}
