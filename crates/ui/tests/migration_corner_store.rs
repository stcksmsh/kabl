//! Corner Store's migration to factory composites (docs/composites/MIGRATION.md). The committed
//! patch must be the generator's flat build with composite instances added and nothing else
//! changed: the same modules, cables, labels and tables, the same bytes as the generator writes,
//! and the same clip. Includes the generator, so its flat build is the reference, not a copy of
//! an old file.

#[path = "../../../tools/examples/presets_groove.rs"]
mod generator;

use generator::migration::{clip, flat, log_jsonl, migrated};
use kabl_core::PatchState;
use std::path::Path;

fn dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/corner-store")
}

fn committed() -> PatchState {
    kabl_core::load(&dir())
        .expect("load corner-store")
        .state()
        .clone()
}

/// `state` with the stored position of each module outside `now`'s composites cleared.
fn unplaced(now: &PatchState, mut state: PatchState) -> PatchState {
    for (id, m) in &mut state.modules {
        if !now.composites.values().any(|c| c.members.contains(id)) {
            m.pos = Default::default();
        }
    }
    state
}

#[test]
fn replays_the_flat_build_with_only_composites_added() {
    let (flat, now) = (flat("corner-store").state().clone(), committed());
    assert!(flat.composites.is_empty());
    // The repack (`migrate::repack`) moves only the top level: modules outside every composite
    // and the cards. Their stored positions are left out of the comparison; the members keep
    // theirs.
    let (flat, now) = (unplaced(&now, flat), unplaced(&now, now.clone()));
    assert_eq!(now.modules, flat.modules);
    assert_eq!(now.cables, flat.cables);
    assert_eq!(now.labels, flat.labels);
    assert_eq!(now.tables, flat.tables);
    let defs: Vec<_> = now
        .composites
        .values()
        .map(|c| c.definition.id.as_str())
        .collect();
    assert_eq!(
        defs,
        [
            "kabl.sequenced-part-sub",
            "kabl.sequenced-part-sub",
            "kabl.amp-env",
            "kabl.space",
            "kabl.stereo-sum",
        ]
    );
    // Nothing but `composites` and the top level's positions differs: the whole state with them
    // removed is the flat build.
    let mut bare = now;
    bare.composites.clear();
    assert_eq!(bare, flat);
}

/// Every row of the rack, as `show` draws it at the captures' size and in a wide window, runs
/// edge to edge from the rack's left edge: a wrapped group's card leaves no empty slot where the
/// group's other modules sat, and no row stops short in the middle of the rack (issue #304).
#[test]
fn each_rack_row_is_packed_left() {
    use egui::{Pos2, RawInput, Rect};
    let state = committed();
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
        let mut editor = kabl_ui::PatchEditor::from_log(kabl_core::load(&dir()).expect("load"));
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
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_committed_log_is_what_the_generator_writes() {
    let text = std::fs::read_to_string(dir().join("log.jsonl")).expect("read log.jsonl");
    assert!(
        text == log_jsonl(&migrated("corner-store")),
        "regenerate Corner Store"
    );
}

/// Every macro at `v`: the routes they drive (swing and tempo, the wah's cutoff and resonance,
/// the bite's drive, the room's echo and reverb mix) all move.
fn macros_at(state: &PatchState, v: f32) -> PatchState {
    let mut s = state.clone();
    let knob = s
        .modules
        .values_mut()
        .find(|m| m.kind == "macro")
        .expect("a macro module");
    for k in 1..=4 {
        knob.params.insert(format!("m{k}"), v);
    }
    s
}

/// A host's saved state carries the patch as JSON (`SoundState.patch`); the recalled patch must
/// be the committed one and sound as the flat build does, sample for sample, with its stored
/// macros and with every macro moved. Corner Store has no cues, so the macros stand in for them.
#[test]
fn the_clip_after_a_recall_matches_the_flat_build() {
    let now = committed();
    let recalled: PatchState =
        serde_json::from_str(&serde_json::to_string(&now).expect("save")).expect("recall");
    assert_eq!(recalled, now);
    let flat = flat("corner-store").state().clone();
    let (a, b) = (clip("corner-store", &flat), clip("corner-store", &recalled));
    assert!(a.0.iter().any(|s| s.abs() > 0.1), "the clip plays");
    assert!(a == b, "the migrated clip differs from the flat build's");
    let (a, moved) = (
        clip("corner-store", &macros_at(&flat, 1.0)),
        clip("corner-store", &macros_at(&recalled, 1.0)),
    );
    assert!(
        a == moved,
        "the migrated clip with the macros moved differs"
    );
    // The macros are audible: moving them changes the clip.
    assert!(moved != b, "the macros change nothing");
}
