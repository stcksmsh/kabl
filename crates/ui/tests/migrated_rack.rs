//! The rack of each patch migrated to factory composites (docs/composites/MIGRATION.md): no two
//! top-level cards or modules overlap where the rack draws them, and the repacked ones leave no
//! gap where a wrapped group's modules used to sit.
use egui::{Pos2, RawInput, Rect};
use kabl_ui::{show, PatchEditor, UiState};
use std::path::Path;

const MIGRATED: [&str; 5] = ["lichen", "laundromat", "balcony", "corner-store", "willow"];
/// The migrations whose top level `migrate::repack` packs left.
const REPACKED: [&str; 3] = ["laundromat", "balcony", "corner-store"];

/// Every top-level module's and composite card's drawn rect, by hit key, after a few frames.
fn drawn(name: &str, size: egui::Vec2) -> Vec<(String, Rect)> {
    drawn_with_view(name, size).0
}

/// `drawn`, and the right edge of the rack's view (the drawer's left edge when it is open).
fn drawn_with_view(name: &str, size: egui::Vec2) -> (Vec<(String, Rect)>, f32) {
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
    let view_right = ui.hits.get("drawer").map_or(size.x, |r| r.left());
    let items = keys
        .into_iter()
        .map(|k| {
            let r = *ui.hits.get(&k).unwrap_or_else(|| panic!("{name}: no {k}"));
            (k, r)
        })
        .collect();
    (items, view_right)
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

/// In each row of a repacked patch the items sit edge to edge from the rack's left edge, so a
/// wrapped group leaves no empty slot behind its card. At the captures' size every row between
/// the first (macros, cues, clock) and the last runs on to the view's right edge: none stops
/// short in the middle of the rack.
#[test]
fn the_repacked_patches_pack_each_row_left() {
    let mut bad = Vec::new();
    for (name, size) in REPACKED.iter().flat_map(|n| {
        [
            (n, egui::vec2(4000.0, 2400.0)),
            (n, egui::vec2(1440.0, 900.0)),
        ]
    }) {
        let (items, view_right) = drawn_with_view(name, size);
        let left = items
            .iter()
            .map(|(_, r)| r.left())
            .fold(f32::INFINITY, f32::min);
        let mut rows: Vec<Vec<(String, Rect)>> = Vec::new();
        for item in items {
            match rows
                .iter_mut()
                .find(|row| (row[0].1.top() - item.1.top()).abs() < 1.0)
            {
                Some(row) => row.push(item),
                None => rows.push(vec![item]),
            }
        }
        rows.sort_by(|a, b| a[0].1.top().total_cmp(&b[0].1.top()));
        let last = rows.len() - 1;
        for (i, row) in rows.iter_mut().enumerate() {
            row.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
            let mut edge = left;
            for (k, r) in row.iter() {
                if r.left() - edge > 1.0 {
                    bad.push(format!(
                        "{name} at {size:?}, row {i}: {:.0} px empty before {k}",
                        r.left() - edge
                    ));
                }
                edge = r.right();
            }
            if size.x < 2000.0 && i != 0 && i != last && edge < view_right - 1.0 {
                bad.push(format!(
                    "{name} at {size:?}, row {i} ends at {edge:.0}, short of the view's edge \
                     {view_right:.0}"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
