//! Cable stubs on the rack, and widget-ID clashes on composite cards.

use egui::epaint::{ClippedShape, ColorMode, Shape};
use egui::{LayerId, Pos2, RawInput, Rect};
use kabl_ui::{show, PatchEditor, UiState};
use std::path::{Path, PathBuf};

fn presets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets")
}

fn load(name: &str) -> PatchEditor {
    PatchEditor::from_log(kabl_core::load(&presets().join(name)).expect("load patch"))
}

/// Runs a few passes of the rack at `size` and returns the shapes of the
/// last one on `layer`.
fn paint(
    editor: &mut PatchEditor,
    size: (f32, f32),
    ui: &mut UiState,
    layer: LayerId,
) -> Vec<ClippedShape> {
    let ctx = egui::Context::default();
    ctx.options_mut(|o| o.warn_on_id_clash = true);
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
        show(editor, ui, &mut root);
        shapes = ctx.graphics(|g| {
            g.get(layer)
                .map(|l| l.all_entries().cloned().collect())
                .unwrap_or_default()
        });
        drop(ctx.end_pass());
    }
    shapes
}

fn texts(s: &Shape, out: &mut Vec<String>) {
    match s {
        Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        Shape::Text(t) => out.push(t.galley.text().to_owned()),
        _ => {}
    }
}

/// The ID-clash warnings egui paints on the debug layer for one rack.
fn clashes(name: &str) -> Vec<String> {
    let mut editor = load(name);
    let mut ui = UiState::default();
    let shapes = paint(&mut editor, (1440.0, 900.0), &mut ui, LayerId::debug());
    let mut out = Vec::new();
    for s in &shapes {
        texts(&s.shape, &mut out);
    }
    out.retain(|t| t.contains("widget ID"));
    out
}

#[test]
fn no_widget_id_clash_on_any_factory_rack() {
    let mut names: Vec<String> = std::fs::read_dir(presets())
        .expect("presets")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join("meta.toml").exists())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert!(names.iter().any(|n| n == "gantry"));
    let bad: Vec<String> = names
        .iter()
        .flat_map(|n| clashes(n).into_iter().map(move |t| format!("{n}: {t}")))
        .collect();
    assert!(bad.is_empty(), "widget ID clashes:\n{}", bad.join("\n"));
}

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

const EDGE: f32 = 5.0;

/// One cable stroke as painted: its pieces (points, alpha), whole or cut by label_dim.
struct Stroke {
    pieces: Vec<(Vec<Pos2>, u8)>,
}

impl Stroke {
    fn ends(&self) -> [Pos2; 2] {
        [
            self.pieces[0].0[0],
            *self.pieces.last().unwrap().0.last().unwrap(),
        ]
    }
}

/// The open strokes among a cable shape (a cut stroke is one `Vec` of open paths).
fn strokes(s: &Shape, out: &mut Vec<Stroke>) {
    let piece = |s: &Shape| match s {
        Shape::Path(p) if !p.closed && p.points.len() > 1 => {
            solid(p).map(|c| (p.points.clone(), c.a()))
        }
        _ => None,
    };
    match s {
        Shape::Vec(v) if !v.is_empty() => match v.iter().map(piece).collect::<Option<Vec<_>>>() {
            Some(pieces) => out.push(Stroke { pieces }),
            None => v.iter().for_each(|s| strokes(s, out)),
        },
        s => out.extend(piece(s).map(|p| Stroke { pieces: vec![p] })),
    }
}

/// A painted rack: its cable strokes, card rects (key, screen rect), face text rects and canvas.
struct Rack {
    strokes: Vec<Stroke>,
    cards: Vec<(String, Rect)>,
    texts: Vec<(String, Rect)>,
    canvas: Rect,
}

fn rack(editor: &mut PatchEditor, size: (f32, f32)) -> Rack {
    let mut ui = UiState::default();
    let shapes = paint(editor, size, &mut ui, LayerId::background());
    let (_, _, start, end) = ui.cable_audit;
    assert!(
        start < end && end <= shapes.len(),
        "cables are painted on the rack layer"
    );
    let mut out = Vec::new();
    for cs in &shapes[start..end] {
        strokes(&cs.shape, &mut out);
    }
    let mut texts = Vec::new();
    for (_, range) in &ui.face_audit {
        for cs in &shapes[range.clone()] {
            if let Shape::Text(t) = &cs.shape {
                let r = t.galley.rect.translate(t.pos.to_vec2());
                if r.is_positive() && !t.galley.text().trim().is_empty() {
                    texts.push((t.galley.text().to_string(), r));
                }
            }
        }
    }
    let cards = ui
        .face_audit
        .iter()
        .map(|(key, _)| (key.clone(), ui.hits[key]))
        .collect();
    Rack {
        strokes: out,
        cards,
        texts,
        canvas: ui.rack_canvas(),
    }
}

/// How a point of a stroke sits against the cards: on a card it does not plug into, on its own
/// card away from text and other cards, clear of every card, or in a feather (unchecked).
#[derive(PartialEq)]
enum Spot {
    Crossed(usize),
    Clear,
    Edge,
}

fn spot(r: &Rack, ends: [Pos2; 2], q: Pos2) -> Spot {
    let own = |c: &Rect| ends.iter().any(|e| c.contains(*e));
    if let Some(i) = r
        .cards
        .iter()
        .position(|(_, c)| !own(c) && c.shrink(EDGE).contains(q))
    {
        return Spot::Crossed(i);
    }
    let near_text = r.texts.iter().any(|(_, t)| t.expand(EDGE).contains(q));
    let near_other = r
        .cards
        .iter()
        .any(|(_, c)| !own(c) && c.expand(EDGE).contains(q));
    if near_text || near_other {
        return Spot::Edge;
    }
    let own_rim = r
        .cards
        .iter()
        .any(|(_, c)| own(c) && c.contains(q) && !c.shrink(EDGE).contains(q));
    if own_rim {
        return Spot::Edge;
    }
    Spot::Clear
}

/// One cable as the eye sees it: the strokes a cable paints (shadow, edge, core, highlight) share
/// their ends within a few pixels, so they count once.
fn cables(strokes: &[Stroke]) -> Vec<Vec<Pos2>> {
    let mut out: Vec<([Pos2; 2], Vec<Pos2>)> = Vec::new();
    for s in strokes {
        let e = s.ends();
        let same = |o: &[Pos2; 2]| o[0].distance(e[0]) < 4.0 && o[1].distance(e[1]) < 4.0;
        if !out.iter().any(|(o, _)| same(o)) {
            let pts = s.pieces.iter().flat_map(|p| p.0.iter().copied()).collect();
            out.push((e, pts));
        }
    }
    out.into_iter().map(|(_, p)| p).collect()
}

fn cross(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> Option<Pos2> {
    let r = b - a;
    let s = d - c;
    let den = r.x * s.y - r.y * s.x;
    if den.abs() < 1e-6 {
        return None;
    }
    let t = ((c - a).x * s.y - (c - a).y * s.x) / den;
    let u = ((c - a).x * r.y - (c - a).y * r.x) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then(|| a + r * t)
}

/// What the eye trips on, measured on the painted rack.
#[derive(Debug, PartialEq)]
struct Metrics {
    cables: usize,
    /// Resting stub ends: short strokes out of a jack, not counted below.
    stubs: usize,
    /// Points where two different cables cross on screen (shared jacks excluded).
    crossings: usize,
    /// Total cable length inside the rack canvas, in points.
    length: f32,
    /// Cables that pass over a card they do not plug into.
    over_cards: usize,
    /// Cable length over cards they do not plug into, in points.
    over_len: f32,
}

fn measure(editor: &mut PatchEditor, size: (f32, f32)) -> Metrics {
    let r = rack(editor, size);
    let all = cables(&r.strokes);
    let stubs = all.iter().filter(|p| is_stub(p)).count();
    let cs: Vec<Vec<Pos2>> = all.into_iter().filter(|p| !is_stub(p)).collect();
    let ends: Vec<[Pos2; 2]> = cs.iter().map(|p| [p[0], *p.last().unwrap()]).collect();
    let near_end = |q: Pos2, e: &[Pos2; 2]| e.iter().any(|x| x.distance(q) < 8.0);
    let mut crossings = 0;
    for i in 0..cs.len() {
        // A cable is a polyline, so one visual crossing can hit two joined segments: count a point once.
        let mut seen: Vec<Pos2> = Vec::new();
        for j in i + 1..cs.len() {
            for a in cs[i].windows(2) {
                for b in cs[j].windows(2) {
                    if let Some(q) = cross(a[0], a[1], b[0], b[1]) {
                        if r.canvas.contains(q)
                            && !near_end(q, &ends[i])
                            && !near_end(q, &ends[j])
                            && !seen.iter().any(|s| s.distance(q) < 3.0)
                        {
                            seen.push(q);
                            crossings += 1;
                        }
                    }
                }
            }
        }
    }
    let mut length = 0.0;
    let mut over_cards = 0;
    let mut over_len = 0.0;
    for (pts, e) in cs.iter().zip(&ends) {
        let mut over = false;
        for q in pts.windows(2).flat_map(|w| along(w[0], w[1])) {
            if !r.canvas.contains(q) {
                continue;
            }
            // `along` samples about one point per point of length.
            length += 1.0;
            if matches!(spot(&r, *e, q), Spot::Crossed(_)) {
                over = true;
                over_len += 1.0;
            }
        }
        over_cards += usize::from(over);
    }
    Metrics {
        cables: cs.len(),
        stubs,
        crossings,
        length,
        over_cards,
        over_len,
    }
}

fn polyline_len(p: &[Pos2]) -> f32 {
    p.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// A resting stub end is one jack-width long at most (three jack radii at the zoom in use), so
/// anything under twice that is a stub, never a drawn cable.
fn is_stub(p: &[Pos2]) -> bool {
    polyline_len(p) < 2.0 * 13.0 * 3.0
}

/// Gantry at rest, at both capture sizes: clock, reset and macro cables rest as stubs, and the
/// drawn cables cross less and cover fewer cards than on master
/// (`cargo test -p kabl-ui --test cable_stubs -- --nocapture` prints the numbers).
#[test]
fn gantry_metrics_below_master() {
    // Master before stubs: (size, crossings, cables over cards).
    for (size, crossings, over_cards) in [((1440.0, 900.0), 163, 27), ((960.0, 1080.0), 162, 27)] {
        let m = measure(&mut load("gantry"), size);
        println!(
            "gantry {}x{} cables={} stubs={} crossings={} length={:.0} over_cards={} over_len={:.0}",
            size.0, size.1, m.cables, m.stubs, m.crossings, m.length, m.over_cards, m.over_len
        );
        assert!(m.cables > 0, "gantry draws cables");
        assert!(m.stubs > 0, "gantry rests some cables as stubs");
        assert!(
            m.crossings < crossings,
            "crossings {} not below master {crossings}",
            m.crossings
        );
        assert!(
            m.over_cards < over_cards,
            "cables over cards {} not below master {over_cards}",
            m.over_cards
        );
    }
}
