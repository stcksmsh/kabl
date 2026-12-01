//! The rack of each patch migrated to factory composites (docs/composites/MIGRATION.md): no two
//! top-level cards or modules overlap where the rack draws them.
use egui::{Pos2, RawInput, Rect};
use kabl_ui::{show, PatchEditor, UiState};
use std::path::Path;

const MIGRATED: [&str; 5] = ["lichen", "laundromat", "balcony", "corner-store", "willow"];

/// Every top-level module's and composite card's drawn rect, by hit key, after a few frames.
fn drawn(name: &str, size: egui::Vec2) -> Vec<(String, Rect)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../patches/presets")
        .join(name);
    let mut editor = PatchEditor::from_log(kabl_core::load(&dir).expect("load patch"));
    let state = editor.state().clone();
    let mut ui = UiState::default();
    let ctx = egui::Context::default();
    for i in 0..4 {
        let screen = Rect::from_min_size(Pos2::ZERO, size);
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
        // Nothing is painted: the test reads the hit rects.
        drop(ctx.end_pass());
    }
    let members: Vec<_> = state
        .composites
        .values()
        .flat_map(|c| c.members.iter().copied())
        .collect();
    let mut keys: Vec<String> = state
        .modules
        .keys()
        .filter(|id| !members.contains(id))
        .map(|id| format!("module:{id}"))
        .collect();
    keys.extend(
        state
            .composites
            .iter()
            .filter(|(_, c)| c.parent.is_none())
            .map(|(id, _)| format!("composite:{id}:body")),
    );
    keys.into_iter()
        .map(|k| {
            let r = *ui.hits.get(&k).unwrap_or_else(|| panic!("{name}: no {k}"));
            (k, r)
        })
        .collect()
}

#[test]
fn no_two_top_level_items_of_a_migrated_patch_overlap() {
    let mut bad = Vec::new();
    // A window wide enough that the fitted rack draws every item, and the captures' window.
    for (name, size) in MIGRATED.iter().flat_map(|n| {
        [
            (n, egui::vec2(4000.0, 2400.0)),
            (n, egui::vec2(1440.0, 900.0)),
        ]
    }) {
        let items = drawn(name, size);
        assert!(
            items.iter().any(|(k, _)| k.starts_with("composite:")),
            "{name} holds no composite"
        );
        for (i, (a, ra)) in items.iter().enumerate() {
            for (b, rb) in &items[i + 1..] {
                // Touching edges are fine; shared area is not.
                let o = ra.intersect(*rb);
                if o.width() > 0.5 && o.height() > 0.5 {
                    bad.push(format!(
                        "{name} at {size:?}: {a} {ra:?} overlaps {b} {rb:?}"
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
