//! Cable stubs on the rack, and widget-ID clashes on composite cards.

use egui::epaint::{ClippedShape, ColorMode, Shape};
use egui::{LayerId, Pos2, RawInput, Rect};
use kabl_core::CableId;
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
    /// The app's own stub flag: each stub cable's id, click target, drawn-in-full flag,
    /// route flag and jack ends.
    stubs: Vec<(CableId, Rect, bool, bool, [Pos2; 2])>,
    /// Every stub pill and badge the rack drew.
    pills: Vec<Rect>,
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
        stubs: ui.stub_audit.clone(),
        pills: ui.pill_audit.clone(),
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
    // A polyline is a resting stub when one of its ends sits on the jack end of a stub
    // cable that the app did not draw in full.
    let resting: Vec<[Pos2; 2]> = r.stubs.iter().filter(|s| !s.2).map(|s| s.4).collect();
    let is_stub = |p: &Vec<Pos2>| {
        let (a, b) = (p[0], *p.last().unwrap());
        resting
            .iter()
            .any(|e| e.iter().any(|x| x.distance(a) < 4.0 || x.distance(b) < 4.0))
    };
    let stubs = resting.len();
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

/// The stub rule, read off every module the registry knows: audio never rests as a stub, a gate
/// out of anything but a clock is drawn in full, and every clock gate (clock, reset) and every
/// macro output rests as a stub.
#[test]
fn is_stub_rule_pinned() {
    use kabl_modules::{registry, PortDirection, PortType};
    let (mut audio, mut gate, mut clock_gate, mut macros) = (0, 0, 0, 0);
    for kind in registry::KNOWN_KINDS {
        let Some(info) = registry::info_for(kind) else {
            continue;
        };
        let mut ed = PatchEditor::new();
        let id = ed.add_module(kind, kabl_core::Vec2 { x: 0.0, y: 0.0 });
        let clock = *kind == "clock" || kind.starts_with("clock.");
        for p in info
            .ports
            .iter()
            .filter(|p| p.direction == PortDirection::Output)
        {
            let from = kabl_core::PortRef::Module {
                id,
                port: p.name.to_string(),
            };
            let got = kabl_ui::is_stub(&ed, &from);
            let want = if *kind == "macro" {
                macros += 1;
                true
            } else if p.port_type == PortType::Audio {
                audio += 1;
                false
            } else if p.port_type == PortType::Gate && clock {
                clock_gate += 1;
                true
            } else {
                if p.port_type == PortType::Gate {
                    gate += 1;
                }
                false
            };
            assert_eq!(got, want, "{kind}.{}", p.name);
        }
    }
    assert!(audio > 0 && gate > 0 && clock_gate > 0 && macros > 0);
}

fn factory() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(presets())
        .expect("presets")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join("meta.toml").exists())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// A resting rack draws bare stubs: no pill or badge on any factory rack at either capture size.
#[test]
fn resting_racks_draw_no_pills() {
    for name in factory() {
        for size in [(1440.0, 900.0), (960.0, 1080.0)] {
            let r = rack(&mut load(&name), size);
            assert!(
                r.pills.is_empty(),
                "{name} {size:?}: {} pills at rest",
                r.pills.len()
            );
        }
    }
}

/// Checks the pills a lit frame drew: each is readable (at least 9 px tall), inside the visible
/// rack, and clear of card text and of every other pill.
fn check_pills(what: &str, pills: &[Rect], texts: &[(String, Rect)], clip: Rect) {
    for (i, p) in pills.iter().enumerate() {
        assert!(p.height() >= 9.0, "{what}: pill {p:?} under 9 px");
        assert!(
            clip.contains_rect(*p),
            "{what}: pill {p:?} leaves the rack {clip:?}"
        );
        for q in &pills[i + 1..] {
            assert!(
                !p.shrink(0.5).intersects(q.shrink(0.5)),
                "{what}: pills {p:?} and {q:?} overlap"
            );
        }
        for (t, rect) in texts {
            assert!(
                !p.shrink(0.5).intersects(*rect),
                "{what}: pill {p:?} covers card text {t:?} at {rect:?}"
            );
        }
    }
}

/// Hovering a stub, or the module it leaves from, shows its pill; the pills stay readable,
/// inside the rack and clear of card text and each other, on every factory rack with stubs.
#[test]
fn pills_show_when_lit_and_stay_clear() {
    let mut racks = 0;
    for name in factory() {
        let stubs = stubs_at_rest(&mut load(&name));
        let r = rack(&mut load(&name), SIZE);
        // A stub whose input end runs off the visible rack is reached by its output end, so
        // take the first one whose hit spot the pointer can land on.
        let Some(stub) = stubs.iter().find(|s| r.canvas.contains(s.1.center())) else {
            continue;
        };
        racks += 1;
        let module = r
            .cards
            .iter()
            .map(|(_, c)| *c)
            .find(|c| c.contains(stub.4[0]))
            .unwrap_or_else(|| panic!("{name}: no card holds the stub's output jack"));
        for (what, at) in [("stub", stub.1.center()), ("module", module.center())] {
            let mut ui = UiState::default();
            drive(&mut load(&name), SIZE, &mut ui, &hover(at));
            let what = format!("{name}: hovering the {what}");
            let full = ui.stub_audit.iter().any(|s| s.0 == stub.0 && s.2);
            assert!(
                !ui.pill_audit.is_empty(),
                "{what} shows no pill (stub drawn in full: {full}, stub {stub:?}, rack {:?})",
                ui.cable_audit.0
            );
            check_pills(&what, &ui.pill_audit, &r.texts, ui.cable_audit.0);
        }
    }
    assert!(racks > 0, "no factory rack has stubs");
}

/// Runs the rack through idle passes, then one pass per frame of events, then idle passes with
/// the pointer left where it was, and returns everything the last pass painted on every layer.
fn drive(
    editor: &mut PatchEditor,
    size: (f32, f32),
    ui: &mut UiState,
    frames: &[Vec<egui::Event>],
) -> Vec<ClippedShape> {
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(size.0, size.1));
    let idle = vec![Vec::new(); 3];
    let mut shapes = Vec::new();
    for (i, events) in idle.iter().chain(frames).chain(&idle).enumerate() {
        let i = u32::try_from(i).expect("few passes");
        ctx.begin_pass(RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(i) / 60.0),
            events: events.clone(),
            ..Default::default()
        });
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        show(editor, ui, &mut root);
        shapes = ctx.end_pass().shapes;
    }
    shapes
}

fn hover(at: Pos2) -> Vec<Vec<egui::Event>> {
    vec![vec![egui::Event::PointerMoved(at)]; 3]
}

fn click(at: Pos2, button: egui::PointerButton) -> Vec<Vec<egui::Event>> {
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Default::default(),
    };
    let mut frames = hover(at);
    frames.push(vec![press(true)]);
    frames.push(vec![press(false)]);
    frames
}

const SIZE: (f32, f32) = (1440.0, 900.0);

/// The resting stubs of a rack, read the way the app draws them.
fn stubs_at_rest(editor: &mut PatchEditor) -> Vec<(CableId, Rect, bool, bool, [Pos2; 2])> {
    let mut ui = UiState::default();
    drive(editor, SIZE, &mut ui, &[]);
    let stubs = ui.stub_audit.clone();
    assert!(
        stubs.iter().all(|s| !s.2),
        "a stub is drawn in full at rest"
    );
    stubs
}

/// Whether the cable is drawn in full after the given frames.
fn lit(name: &str, id: CableId, setup: impl Fn(&mut UiState), frames: &[Vec<egui::Event>]) -> bool {
    let mut ed = load(name);
    let mut ui = UiState::default();
    setup(&mut ui);
    drive(&mut ed, SIZE, &mut ui, frames);
    ui.stub_audit.iter().any(|s| s.0 == id && s.2)
}

/// Right-clicking a stub opens the cable's menu, even though hovering it lights it in full.
#[test]
fn right_click_on_stub_opens_menu() {
    let mut ed = load("gantry");
    let stub = stubs_at_rest(&mut ed)[0];
    let mut ui = UiState::default();
    let shapes = drive(
        &mut ed,
        SIZE,
        &mut ui,
        &click(stub.1.center(), egui::PointerButton::Secondary),
    );
    let mut words = Vec::new();
    for s in &shapes {
        texts(&s.shape, &mut words);
    }
    assert!(
        words.iter().any(|w| w.contains("Remove")),
        "no cable menu after right-clicking stub {:?}",
        stub.0
    );
}

/// Clicking a route stub selects that route.
#[test]
fn click_on_route_stub_selects_it() {
    let mut found = false;
    for name in factory() {
        let mut ed = load(&name);
        let Some(stub) = stubs_at_rest(&mut ed).into_iter().find(|s| s.3) else {
            continue;
        };
        let mut ui = UiState::default();
        drive(
            &mut ed,
            SIZE,
            &mut ui,
            &click(stub.1.center(), egui::PointerButton::Primary),
        );
        assert_eq!(ui.selected_route, Some(stub.0), "{name}: route stub click");
        found = true;
        break;
    }
    assert!(found, "no factory rack has a route stub");
}

/// A stub lights in full on stub hover, on its jack's hover, and on hovering or selecting the
/// module it comes from.
#[test]
fn stub_lights_on_hover_and_select() {
    let mut ed = load("gantry");
    let stubs = stubs_at_rest(&mut ed);
    let mut ui = UiState::default();
    drive(&mut ed, SIZE, &mut ui, &[]);
    let hits = ui.hits.clone();
    let stub = stubs[0];
    let jack = stub.4[0];
    let (key, card) = hits
        .iter()
        .filter(|(k, r)| k.starts_with("module:") && r.contains(jack))
        .min_by(|a, b| a.1.area().total_cmp(&b.1.area()))
        .expect("source module under the stub's jack");
    let module: kabl_core::ModuleId = key["module:".len()..].parse().expect("module id");
    assert!(
        lit("gantry", stub.0, |_| {}, &hover(stub.1.center())),
        "stub hover"
    );
    assert!(lit("gantry", stub.0, |_| {}, &hover(jack)), "jack hover");
    assert!(
        lit("gantry", stub.0, |_| {}, &hover(card.center())),
        "module hover"
    );
    assert!(
        lit("gantry", stub.0, |u| u.selected_module = Some(module), &[]),
        "module select"
    );
}
