//! Legibility of the migrated factory patches' racks (CP1): card titles and face labels read
//! through the cables, titles are whole where the card has room, and no face paints outside its
//! card. The checks read the shapes the rack painted, not the hit rects.
use egui::epaint::{ClippedShape, ColorMode, Shape};
use egui::{LayerId, Pos2, RawInput, Rect};
use kabl_core::Op;
use kabl_ui::{show, PatchEditor, UiState};
use std::path::Path;

const MIGRATED: [&str; 5] = ["lichen", "laundromat", "balcony", "corner-store", "willow"];
const SIZES: [(f32, f32); 2] = [(1440.0, 900.0), (4000.0, 2400.0)];
/// Over text a cable keeps at most this share of its own opacity.
const DIMMED: f32 = 0.25;

fn load(name: &str) -> PatchEditor {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../patches/presets")
        .join(name);
    PatchEditor::from_log(kabl_core::load(&dir).expect("load patch"))
}

/// The rack layer's shapes after a few frames, as painted (cables already dimmed).
fn paint(editor: &mut PatchEditor, size: (f32, f32)) -> (Vec<ClippedShape>, UiState) {
    let mut ui = UiState::default();
    let ctx = egui::Context::default();
    let mut shapes = Vec::new();
    for i in 0..4 {
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(size.0, size.1));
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
        show(editor, &mut ui, &mut root);
        shapes = ctx.graphics(|g| {
            g.get(LayerId::background())
                .map(|l| l.all_entries().cloned().collect())
                .unwrap_or_default()
        });
        drop(ctx.end_pass());
    }
    let (_, _, start, end) = ui.cable_audit;
    assert!(
        start < end && end <= shapes.len(),
        "cables are painted on the rack layer"
    );
    (shapes, ui)
}

/// The visible rect of a face's text shape.
fn text_rect(cs: &ClippedShape) -> Option<(String, Rect)> {
    let Shape::Text(t) = &cs.shape else {
        return None;
    };
    let r = t
        .galley
        .rect
        .translate(t.pos.to_vec2())
        .intersect(cs.clip_rect);
    r.is_positive().then(|| (t.galley.text().to_string(), r))
}

/// Points along `a..b`, one per px.
fn along(a: Pos2, b: Pos2) -> impl Iterator<Item = Pos2> {
    let n = (a.distance(b).ceil() as usize).max(1);
    (0..n).map(move |k| a + (b - a) * ((k as f32 + 0.5) / n as f32))
}

fn solid(p: &egui::epaint::PathShape) -> Option<egui::Color32> {
    match p.stroke.color {
        ColorMode::Solid(c) => Some(c),
        _ => None,
    }
}

/// Every cable stroke point that lies on face text: (its alpha, the alpha of the cable away from
/// text). A stroke label_dim cut into pieces is one `Vec` of open paths; a stroke it left whole
/// counts as its own reference, so a crossing it never dimmed shows as full strength.
fn over_text(s: &Shape, texts: &[Rect], out: &mut Vec<(Pos2, u8, u8)>) {
    let paths: Option<Vec<_>> = match s {
        Shape::Vec(v) if !v.is_empty() => v
            .iter()
            .map(|s| match s {
                Shape::Path(p) if !p.closed => Some(p),
                _ => None,
            })
            .collect(),
        Shape::Path(p) if !p.closed => Some(vec![p]),
        _ => None,
    };
    let Some(paths) = paths else {
        if let Shape::Vec(v) = s {
            v.iter().for_each(|s| over_text(s, texts, out));
        }
        return;
    };
    let full = paths
        .iter()
        .filter_map(|p| solid(p))
        .map(|c| c.a())
        .max()
        .unwrap_or(0);
    for p in &paths {
        let Some(c) = solid(p) else { continue };
        for w in p.points.windows(2) {
            for q in along(w[0], w[1]) {
                if texts.iter().any(|t| t.contains(q)) {
                    out.push((q, c.a(), full));
                }
            }
        }
    }
}

/// Done 1: where a cable crosses a card title or a face label, it is dimmed so the text reads.
#[test]
fn cables_dim_over_card_titles_and_face_labels() {
    let mut bad = Vec::new();
    let mut title_hits = 0;
    for name in MIGRATED {
        let mut editor = load(name);
        let titles: Vec<String> = editor
            .state()
            .composites
            .values()
            .map(|c| c.name.to_uppercase())
            .collect();
        for size in SIZES {
            let (shapes, ui) = paint(&mut editor, size);
            let canvas = ui.rack_canvas();
            let mut texts = Vec::new();
            let mut title_rects = Vec::new();
            for (key, range) in &ui.face_audit {
                for (s, r) in shapes[range.clone()].iter().filter_map(text_rect) {
                    if !canvas.intersects(r) {
                        continue;
                    }
                    if key.starts_with("composite:") && titles.contains(&s) {
                        title_rects.push(r);
                    }
                    texts.push(r);
                }
            }
            let (_, _, start, end) = ui.cable_audit;
            let mut hits = Vec::new();
            for cs in &shapes[start..end] {
                over_text(&cs.shape, &texts, &mut hits);
            }
            for (q, a, full) in hits {
                if title_rects.iter().any(|t| t.contains(q)) {
                    title_hits += 1;
                }
                if f32::from(a) > f32::from(full) * DIMMED + 2.0 {
                    bad.push(format!(
                        "{name} at {size:?}: cable at {q:?} over text with alpha {a} of {full}"
                    ));
                }
            }
        }
    }
    assert!(
        title_hits > 0,
        "no cable crosses a card title: the check checks nothing"
    );
    assert!(
        bad.is_empty(),
        "{} undimmed points, first: {}",
        bad.len(),
        bad[..bad.len().min(20)].join("\n")
    );
}

/// Each composite card's title as painted, the first text in its face: (name, shown, text rect,
/// card rect).
fn titles(editor: &mut PatchEditor) -> Vec<(String, String, Rect, Rect)> {
    let (shapes, ui) = paint(editor, SIZES[0]);
    let state = editor.state().clone();
    ui.face_audit
        .iter()
        .filter_map(|(key, range)| {
            let id: kabl_core::CompositeId = key
                .strip_prefix("composite:")?
                .strip_suffix(":body")?
                .parse()
                .ok()?;
            let t = shapes[range.clone()]
                .iter()
                .find_map(|cs| match &cs.shape {
                    Shape::Text(t) => Some(t.clone()),
                    _ => None,
                })?;
            let r = t.galley.rect.translate(t.pos.to_vec2());
            // What is drawn: an elided galley keeps its whole text but fewer glyphs.
            let shown = t
                .galley
                .rows
                .iter()
                .flat_map(|r| r.glyphs.iter().map(|g| g.chr));
            Some((
                state.composites[&id].name.to_uppercase(),
                shown.collect(),
                r,
                ui.hits[key],
            ))
        })
        .collect()
}

/// Done 2: a card wide enough for its title shows it whole; only a card too narrow cuts it.
#[test]
fn card_titles_are_whole_where_the_card_has_room() {
    let mut bad = Vec::new();
    for name in MIGRATED {
        for (want, got, _, _) in titles(&mut load(name)) {
            if got != want {
                bad.push(format!("{name}: title {got:?}, not {want:?}"));
            }
        }
    }
    // A long name on Corner Store's widest card fits in it; a very long one does not.
    for (long, whole) in [(40, true), (400, false)] {
        let mut editor = load("corner-store");
        let mut c = editor.state().composites[&1].clone();
        c.name = "Sequenced Part ".repeat(40)[..long].trim_end().to_string();
        editor.edit(vec![Op::SetComposite {
            id: 1,
            value: Some(c.clone()),
        }]);
        let (want, got, text, card) = titles(&mut editor)
            .into_iter()
            .find(|(w, ..)| *w == c.name.to_uppercase())
            .expect("the renamed card's title");
        if whole {
            assert!(text.width() < card.width());
            if got != want {
                bad.push(format!(
                    "{long} chars on a {} px card: {got:?}",
                    card.width()
                ));
            }
        } else {
            assert!(got.ends_with('…'), "{got:?} is cut with an ellipsis");
            assert!(
                text.right() <= card.right(),
                "{text:?} stays inside {card:?}"
            );
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Done 3: every widget a module or card face paints (text, plates, strokes) stays inside that face's
/// rect. Meshes are left out: they are the faces' drop shadows, which fall past the edge.
#[test]
fn no_face_paints_outside_its_card() {
    let mut bad = Vec::new();
    for name in MIGRATED {
        let mut editor = load(name);
        for size in SIZES {
            let (shapes, ui) = paint(&mut editor, size);
            for (key, range) in &ui.face_audit {
                let card = ui.hits[key].expand(1.0);
                for cs in &shapes[range.clone()] {
                    let (what, r) = match &cs.shape {
                        Shape::Mesh(_) => continue,
                        Shape::Text(t) if t.galley.text().trim().is_empty() => continue,
                        Shape::Text(_) => text_rect(cs).unwrap_or((String::new(), Rect::NOTHING)),
                        s => (
                            format!("{s:?}").chars().take(60).collect(),
                            s.visual_bounding_rect().intersect(cs.clip_rect),
                        ),
                    };
                    if r.is_positive() && !card.contains_rect(r) {
                        bad.push(format!(
                            "{name} at {size:?}: {key} {card:?} paints {r:?} {what}"
                        ));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
