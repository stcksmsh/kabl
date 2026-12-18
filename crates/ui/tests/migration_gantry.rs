//! Gantry's parts as song-local composites (docs/composites/MIGRATION.md, "Gantry"). The
//! committed patch must be the generator's flat build with composites added and its top-level
//! modules moved into the rack's rows, nothing else: the same modules (positions aside), cables,
//! labels and tables, the same bytes as the generator writes, and the same scripted song with
//! its sections, part-group cues and macro routes. Includes the generator, so its flat build is
//! the reference, not a copy of an old file.

#[path = "../../../tools/examples/presets_piece.rs"]
mod generator;

use generator::migration::{clip, flat, log_jsonl, migrated};
use kabl_core::PatchState;
use std::collections::BTreeSet;
use std::path::Path;

fn dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/gantry")
}

fn committed() -> PatchState {
    kabl_core::load(&dir())
        .expect("load gantry")
        .state()
        .clone()
}

/// The state with every module at the origin: what no sound depends on.
fn unplaced(p: &PatchState) -> PatchState {
    let mut p = p.clone();
    for m in p.modules.values_mut() {
        m.pos = kabl_core::Vec2 { x: 0.0, y: 0.0 };
    }
    p.composites.clear();
    p
}

#[test]
fn replays_the_flat_build_with_only_composites_added() {
    let (flat, now) = (flat("gantry").state().clone(), committed());
    assert!(flat.composites.is_empty());
    assert_eq!(now.cables, flat.cables);
    assert_eq!(now.labels, flat.labels);
    assert_eq!(now.tables, flat.tables);
    // Nothing but `composites` and module positions differs.
    assert_eq!(unplaced(&now), unplaced(&flat));
    let parts: Vec<(&str, &str, usize)> = now
        .composites
        .values()
        .map(|c| (c.name.as_str(), c.definition.id.as_str(), c.members.len()))
        .collect();
    assert_eq!(
        parts,
        [
            ("Drums", "gantry-drums", 10),
            ("Rumble", "gantry-rumble", 8),
            ("Stab", "gantry-stab", 29),
            ("Keys", "gantry-keys", 5),
            ("Pads", "gantry-pads", 14),
            ("Mix", "gantry-mix", 13),
            ("Riser", "gantry-riser", 2),
        ]
    );
    // The macros, cues, clock, MIDI input and output stay at the top level, where Perform and
    // the cues reach them; nothing else does.
    let owned: BTreeSet<_> = now.composites.values().flat_map(|c| &c.members).collect();
    let mut top: Vec<&str> = now
        .modules
        .iter()
        .filter(|(id, _)| !owned.contains(id))
        .map(|(_, m)| m.kind.as_str())
        .collect();
    top.sort();
    assert_eq!(top, ["clock", "cues", "macro", "macro", "midi.in", "out"]);
    // Only top-level modules moved.
    for (id, m) in &now.modules {
        if owned.contains(id) {
            assert_eq!(m.pos, flat.modules[id].pos, "#{id} moved");
        }
    }
    assert!(now.composites.values().all(|c| c.parent.is_none()));
}

/// Each part sits in the rack row its generator names, carries its own help and an authored face
/// that fits the card, with a jack for every port and a knob for every control.
#[test]
fn each_part_has_its_row_help_and_face() {
    let now = committed();
    let rows = [
        ("Drums", 1),
        ("Rumble", 1),
        ("Stab", 1),
        ("Keys", 2),
        ("Pads", 2),
        ("Riser", 3),
        ("Mix", 3),
    ];
    for (name, row) in rows {
        let c = now
            .composites
            .values()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no {name}"));
        assert_eq!(kabl_ui::rack::row_of(c.pos.y), row, "{name}'s row");
        assert!(
            !c.help.starts_with("Open internals"),
            "{name} has the generic help"
        );
        let face = c
            .panel
            .as_deref()
            .unwrap_or_else(|| panic!("{name}: no face"));
        face.validate(c)
            .unwrap_or_else(|e| panic!("{name}'s face: {e}"));
        let placed: BTreeSet<&u64> = face.placements.keys().collect();
        let exposed: BTreeSet<&u64> = c.ports.keys().chain(c.controls.keys()).collect();
        assert_eq!(
            placed, exposed,
            "{name}'s face shows every port and control"
        );
    }
    let drums = now.composites.values().find(|c| c.name == "Drums").unwrap();
    assert!(drums.help.starts_with("The drum grid and its kick"));
    let out = now.modules.values().find(|m| m.kind == "out").unwrap();
    assert_eq!(kabl_ui::rack::row_of(out.pos.y), 3, "the output's row");
    let midi = now.modules.values().find(|m| m.kind == "midi.in").unwrap();
    assert_eq!(kabl_ui::rack::row_of(midi.pos.y), 0, "the MIDI input's row");
}

/// At the lowest zoom, every jack's name strip (the box's top 22 px, drawn on a filled panel
/// colour) stays 8 screen px (16 design px at the lowest zoom) clear of its neighbours', in both
/// rows of a face.
#[test]
fn jack_labels_do_not_touch_at_the_lowest_zoom() {
    let gap = 8.0 / kabl_ui::MIN_ZOOM;
    for c in committed().composites.values() {
        let face = c.panel.as_ref().expect("a face");
        let strips: Vec<(u64, f32, f32, f32, f32)> = face
            .placements
            .iter()
            .filter(|(_, p)| p.kind == kabl_core::panel::Kind::Jack)
            .map(|(&k, p)| (k, p.x, p.y, p.x + p.width, p.y + 22.0))
            .collect();
        for (i, a) in strips.iter().enumerate() {
            for b in &strips[i + 1..] {
                let apart =
                    a.3 + gap <= b.1 || b.3 + gap <= a.1 || a.4 + gap <= b.2 || b.4 + gap <= a.2;
                assert!(apart, "{}: jack {} and {} labels touch", c.name, a.0, b.0);
            }
        }
    }
}

/// No two top-level rack objects in a row overlap at their stored places: a part is as wide as
/// its face, a module as the rack draws it.
#[test]
fn the_rack_objects_do_not_overlap() {
    let now = committed();
    let owned: BTreeSet<_> = now
        .composites
        .values()
        .flat_map(|c| c.members.iter().copied())
        .collect();
    let mut top = now.clone();
    top.modules.retain(|m, _| !owned.contains(m));
    let lay = kabl_ui::rack::layout(&top, &kabl_ui::rack::View::default());
    let mut spans: Vec<(usize, f32, f32, String)> = lay
        .mods
        .iter()
        .map(|m| {
            let pos = now.modules[&m.id].pos;
            let kind = now.modules[&m.id].kind.clone();
            (kabl_ui::rack::row_of(pos.y), pos.x, m.face.width(), kind)
        })
        .chain(now.composites.values().map(|c| {
            let width = c.panel.as_ref().expect("a face").width;
            (
                kabl_ui::rack::row_of(c.pos.y),
                c.pos.x,
                width,
                c.name.clone(),
            )
        }))
        .collect();
    assert_eq!(spans.len(), 13, "13 rack objects");
    spans.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap());
    for pair in spans.windows(2) {
        let [(row, x, width, name), (next_row, next_x, _, next)] = pair else {
            unreachable!()
        };
        if row == next_row {
            assert!(x + width <= *next_x, "{name} overlaps {next} in row {row}");
        }
    }
}

#[test]
fn the_committed_log_is_what_the_generator_writes() {
    let text = std::fs::read_to_string(dir().join("log.jsonl")).expect("read log.jsonl");
    assert!(text == log_jsonl(&migrated("gantry")), "regenerate Gantry");
}

/// The scripted clip launches Gantry's sections and part-group cues on their bars, so the
/// macro morphs, the routes they move (the Acid knob among them) and the bank picks all play. A
/// host's saved state carries the patch as JSON (`SoundState.patch`); the recalled patch must
/// be the committed one and sound as the flat build does, sample for sample.
#[test]
fn the_cued_song_after_a_recall_matches_the_flat_build() {
    let now = committed();
    let recalled: PatchState =
        serde_json::from_str(&serde_json::to_string(&now).expect("save")).expect("recall");
    assert_eq!(recalled, now);
    let (a, b) = (
        clip("gantry", flat("gantry").state(), true),
        clip("gantry", &recalled, true),
    );
    assert!(a.0.iter().any(|s| s.abs() > 0.1), "the song plays");
    assert!(a == b, "the grouped song differs from the flat build's");
    assert!(
        clip("gantry", &recalled, false) != b,
        "the cues change nothing"
    );
}

/// Every cable segment the rack paints at `size` and the face texts named `label`.
fn cable_points_and_labels(
    size: (f32, f32),
    zoom: f32,
    selected: Option<u64>,
    label: &str,
) -> (Vec<(egui::Pos2, egui::Pos2)>, Vec<egui::Rect>) {
    use egui::epaint::Shape;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/gantry");
    let mut editor = kabl_ui::PatchEditor::from_log(kabl_core::load(&dir).expect("load gantry"));
    let mut ui = kabl_ui::UiState::default();
    ui.selected_module = selected;
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size.0, size.1));
    let mut shapes = Vec::new();
    for i in 0..4 {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(i) / 60.0),
            ..Default::default()
        });
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        ui.zoom = zoom;
        ui.pan = egui::vec2(12.0, 12.0);
        kabl_ui::show(&mut editor, &mut ui, &mut root);
        shapes = ctx.graphics(|g| {
            g.get(egui::LayerId::background())
                .map(|l| l.all_entries().cloned().collect::<Vec<_>>())
                .unwrap_or_default()
        });
        drop(ctx.end_pass());
    }
    fn paths(s: &Shape, out: &mut Vec<(egui::Pos2, egui::Pos2)>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| paths(s, out)),
            Shape::Path(p) if !p.closed => out.extend(p.points.windows(2).map(|w| (w[0], w[1]))),
            _ => {}
        }
    }
    let (_, _, start, end) = ui.cable_audit;
    assert!(start < end, "cables are painted");
    let mut segs = Vec::new();
    for cs in shapes.get(start..end).expect("cable shapes") {
        paths(&cs.shape, &mut segs);
    }
    let labels = ui
        .face_audit
        .iter()
        .flat_map(|(_, range)| &shapes[range.clone()])
        .filter_map(|cs| match &cs.shape {
            Shape::Text(t) if t.galley.text() == label => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .collect();
    (segs, labels)
}

/// At a half-screen window (the rack at 71 %, as the video shows it) and at full width, no cable
/// runs across the "Hat tone" knob's label, resting or with a macro or the clock selected (their
/// cables draw in full only then).
#[test]
fn no_cable_crosses_the_hat_tone_label() {
    let now = committed();
    let owned: BTreeSet<_> = now.composites.values().flat_map(|c| &c.members).collect();
    let lit: Vec<Option<u64>> = std::iter::once(None)
        .chain(
            now.modules
                .iter()
                .filter(|(id, m)| {
                    !owned.contains(id) && ["macro", "clock", "cues"].contains(&m.kind.as_str())
                })
                .map(|(&id, _)| Some(id)),
        )
        .collect();
    for (size, zoom) in [((960.0, 1080.0), 0.71), ((1920.0, 1080.0), 1.0)] {
        for sel in &lit {
            let (segs, labels) = cable_points_and_labels(size, zoom, *sel, "Hat tone");
            assert!(!labels.is_empty(), "{size:?} at {zoom}: Hat tone is drawn");
            for l in &labels {
                let hit = segs.iter().find(|(a, b)| seg_hits(*l, *a, *b));
                assert!(
                    hit.is_none(),
                    "{size:?} at {zoom}, {sel:?} selected: a cable crosses Hat tone {l:?}: {hit:?}"
                );
            }
        }
    }
}

/// Whether the segment `a..b` passes through `r` (sampled one point per px).
fn seg_hits(r: egui::Rect, a: egui::Pos2, b: egui::Pos2) -> bool {
    let n = (a.distance(b).ceil() as usize).max(1);
    (0..=n).any(|k| r.contains(a + (b - a) * (k as f32 / n as f32)))
}
