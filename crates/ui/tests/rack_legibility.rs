use egui::epaint::{ClippedShape, ColorMode, Shape};
use egui::{LayerId, Pos2, RawInput, Rect};
use kabl_ui::rack::variant::RackVariant;
use kabl_ui::{show, PatchEditor, UiState};
use std::path::Path;
fn load(name: &str) -> PatchEditor {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../patches/presets")
        .join(name);
    PatchEditor::from_log(kabl_core::load(&dir).expect("load patch"))
}

fn paint_with(
    editor: &mut PatchEditor,
    size: (f32, f32),
    mut ui: UiState,
) -> (Vec<ClippedShape>, UiState) {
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

fn rack(editor: &mut PatchEditor, size: (f32, f32), ui: UiState) -> Rack {
    let (shapes, ui) = paint_with(editor, size, ui);
    let (_, _, start, end) = ui.cable_audit;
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
    /// Points where two different cables cross on screen (shared jacks excluded).
    crossings: usize,
    /// Total cable length inside the rack canvas, in points.
    length: f32,
    /// Cables that pass over a card they do not plug into.
    over_cards: usize,
    /// Cable length over cards they do not plug into, in points.
    over_len: f32,
}

fn measure(editor: &mut PatchEditor, size: (f32, f32), ui: UiState) -> Metrics {
    let r = rack(editor, size, ui);
    let cs = cables(&r.strokes);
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
        crossings,
        length,
        over_cards,
        over_len,
    }
}

/// Prints Gantry's legibility numbers for every rack variant at the two capture sizes:
/// `cargo test -p kabl-ui --test rack_legibility -- --nocapture`.
#[test]
fn gantry_legibility_metrics() {
    for size in [(1440.0, 900.0), (960.0, 1080.0)] {
        for v in RackVariant::ALL {
            let mut ed = load("gantry");
            let mut ui = UiState::default();
            ui.rack_variant = v;
            let m = measure(&mut ed, size, ui);
            println!(
                "gantry {}x{} variant={} cables={} crossings={} length={:.0} over_cards={} over_len={:.0}",
                size.0, size.1, v.letter(), m.cables, m.crossings, m.length, m.over_cards, m.over_len
            );
            assert!(m.cables > 0, "gantry paints cables");
        }
    }
}

/// The default variant paints the rack exactly as before: same cards in the same places.
#[test]
fn default_variant_keeps_the_rack() {
    let size = (1440.0, 900.0);
    let mut today = UiState::default();
    today.rack_variant = RackVariant::Today;
    assert_eq!(UiState::default().rack_variant, RackVariant::Today);
    let a = rack(&mut load("gantry"), size, today);
    let b = rack(&mut load("gantry"), size, UiState::default());
    let rects = |r: &Rack| r.cards.iter().map(|(_, c)| *c).collect::<Vec<_>>();
    assert_eq!(rects(&a), rects(&b));
}
