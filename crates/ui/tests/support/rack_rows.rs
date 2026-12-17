//! The rack rows of a migrated patch as `show` draws them (docs/composites/MIGRATION.md, step 4).
use egui::{Pos2, RawInput, Rect};
use std::path::Path;

/// Where the rack, as `show` draws the patch in `dir` at the captures' size (1440x900) and in a
/// wide window, leaves an empty slot before a top-level item in a row (a wrapped group's card
/// leaving the group's other slots empty, issue #304), or, at 1440x900, a row between the first
/// (macros, cues, clock) and the last stops short of the view's right edge. Empty when every row
/// is packed left.
pub fn gaps(dir: &Path) -> Vec<String> {
    let state = kabl_core::load(dir).expect("load patch").state().clone();
    let members: Vec<_> = state
        .composites
        .values()
        .flat_map(|c| c.members.iter().copied())
        .collect();
    let keys: Vec<String> = state
        .modules
        .keys()
        .filter(|id| !members.contains(id))
        .map(|id| format!("module:{id}"))
        .chain(
            state
                .composites
                .iter()
                .filter(|(_, c)| c.parent.is_none())
                .map(|(id, _)| format!("composite:{id}:body")),
        )
        .collect();
    let mut bad = Vec::new();
    for size in [egui::vec2(1440.0, 900.0), egui::vec2(4000.0, 2400.0)] {
        let mut editor = kabl_ui::PatchEditor::from_log(kabl_core::load(dir).expect("load patch"));
        let mut ui = kabl_ui::UiState::default();
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        for i in 0..4 {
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
            kabl_ui::show(&mut editor, &mut ui, &mut root);
            // Nothing is painted: the test reads the hit rects.
            drop(ctx.end_pass());
        }
        let items: Vec<(&String, Rect)> = keys
            .iter()
            .map(|k| (k, *ui.hits.get(k).unwrap_or_else(|| panic!("no {k}"))))
            .collect();
        let left = items
            .iter()
            .map(|(_, r)| r.left())
            .fold(f32::INFINITY, f32::min);
        // The right edge of the rack's view: the drawer's left edge when it is open.
        let view_right = ui.hits.get("drawer").map_or(size.x, |r| r.left());
        let mut rows: Vec<Vec<(&String, Rect)>> = Vec::new();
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
                        "at {size:?}, row {i}: {:.0} px empty before {k}",
                        r.left() - edge
                    ));
                }
                edge = r.right();
            }
            // In the captures' window every row between the first (macros, cues, clock) and the
            // last runs on to the view's edge: none stops short in the middle of the rack.
            if size.x < 2000.0 && i != 0 && i != last && edge < view_right - 1.0 {
                bad.push(format!(
                    "at {size:?}, row {i} ends at {edge:.0}, short of the view's edge \
                     {view_right:.0}"
                ));
            }
        }
    }
    bad
}
