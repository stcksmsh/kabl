//! The two sides of a piece: the switch and `V`, the same Shape in the same column with the same
//! line under the same hand, and nothing of the rack reached through the Picture side.

use egui::{pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, Vec2};
use kabl_core::{ModuleId, PatchState, PortRef};
use kabl_engine::patch_engine::Command;
use kabl_modules::module::Push;
use kabl_modules::view::{ModuleView, VIEW_CYCLE};
use kabl_ui::displays::LiveTap;
use kabl_ui::planes::{has_picture_side, set_picture_side, PICTURE_SIDE};
use kabl_ui::{browser, composites, explain, perform, show, PatchEditor, UiState};

const MIN_ZOOM: f32 = kabl_ui::MIN_ZOOM;
const SIZE: Vec2 = vec2(1440.0, 900.0);
const EMPTY: &str = "This piece has a picture side, but no Shape stands on it yet.";

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    shape: ModuleId,
    out: ModuleId,
    events: Vec<Event>,
    pointer: Pos2,
    size: Vec2,
    painted: Vec<Shape>,
    t: f64,
}

fn at(x: f32, y: f32) -> kabl_core::Vec2 {
    kabl_core::Vec2 { x, y }
}

impl H {
    /// The app with a Shape, an ADSR and an Output, its picture side on, Sound in front.
    fn new() -> H {
        H::with(true)
    }

    fn with(picture_side: bool) -> H {
        let mut editor = PatchEditor::seed_from(&Default::default());
        let shape = editor.add_module("shape", at(200.0, 0.0));
        editor.add_module("env.adsr", at(500.0, 0.0));
        let out = editor.add_module("out", at(800.0, 0.0));
        if picture_side {
            set_picture_side(&mut editor, true);
        }
        editor.take_dirty();
        let mut ui = UiState::default();
        ui.keys.computer = true;
        let mut h = H {
            ctx: egui::Context::default(),
            editor,
            ui,
            shape,
            out,
            events: Vec::new(),
            pointer: Pos2::ZERO,
            size: SIZE,
            painted: Vec::new(),
            t: 0.0,
        };
        h.frames(3);
        (h.ui.zoom, h.ui.pan) = (1.0, vec2(0.0, 0.0));
        h.frames(2);
        h.sent();
        h
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            let screen = Rect::from_min_size(Pos2::ZERO, self.size);
            self.ctx.begin_pass(RawInput {
                screen_rect: Some(screen),
                time: Some(self.t),
                events: std::mem::take(&mut self.events),
                ..Default::default()
            });
            self.t += 1.0 / 60.0;
            let mut root = egui::Ui::new(
                self.ctx.clone(),
                egui::Id::new("root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            show(&mut self.editor, &mut self.ui, &mut root);
            self.painted.clear();
            for s in self.ctx.end_pass().shapes {
                flatten(s.shape, &mut self.painted);
            }
        }
    }

    /// Long enough for a turn to be over.
    fn rest(&mut self) {
        self.frames(20);
    }

    fn key(&mut self, key: Key, pressed: bool, repeat: bool) {
        self.events.push(Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat,
            modifiers: Modifiers::NONE,
        });
        self.frames(1);
    }

    fn tap(&mut self, key: Key) {
        self.key(key, true, false);
        self.key(key, false, false);
    }

    /// Taps `V` and waits for the turn to end.
    fn turn(&mut self) {
        self.tap(Key::V);
        self.rest();
    }

    fn show_picture(&mut self) {
        assert!(!self.picture());
        self.turn();
        assert!(self.picture());
    }

    /// Which side is in front, by what was drawn.
    fn picture(&self) -> bool {
        let drawn = self.ui.hits.contains_key("plane:picture");
        assert_eq!(self.ui.planes.picture(), drawn);
        let rack = self.ui.hits.keys().any(|k| k.starts_with("module:"));
        assert!(!(drawn && rack), "one side at a time");
        drawn
    }

    fn has_switch(&self) -> bool {
        let sides = ["side:sound", "side:picture"].map(|k| self.ui.hits.contains_key(k));
        assert_eq!(sides[0], sides[1]);
        sides[0]
    }

    fn move_to(&mut self, p: Pos2) {
        self.pointer = p;
        self.events.push(Event::PointerMoved(p));
        self.frames(1);
    }

    fn button(&mut self, button: PointerButton, pressed: bool) {
        self.events.push(Event::PointerButton {
            pos: self.pointer,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        });
        self.frames(1);
    }

    fn press(&mut self, p: Pos2) {
        self.move_to(p);
        self.button(PointerButton::Primary, true);
    }

    fn release(&mut self) {
        self.button(PointerButton::Primary, false);
    }

    fn click(&mut self, hit: &str) {
        self.press(self.hit(hit).center());
        self.release();
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.press(from);
        for i in 1..=6 {
            self.move_to(from + (to - from) * i as f32 / 6.0);
        }
        self.release();
        self.frames(2);
    }

    fn hit(&self, key: &str) -> Rect {
        *(self.ui.hits.get(key)).unwrap_or_else(|| panic!("no hit target {key}"))
    }

    /// Where Shape `id`'s line is drawn, on either side.
    fn line(&self, id: ModuleId) -> Rect {
        self.hit(&format!("shape-line:{id}"))
    }

    /// The report the engine sent for Shape `id`.
    fn report(&mut self, id: ModuleId, line: [f32; VIEW_CYCLE]) {
        let view = ModuleView {
            valid: true,
            position: 0.0,
            cycle: line,
        };
        let tap = LiveTap {
            last: 0.0,
            min: -1.0,
            max: 1.0,
            view,
            at: self.t,
        };
        self.ui.live.taps.insert((id, 0), tap);
    }

    /// The heights of every line drawn in the rectangle of Shape `id`'s line, read back through it.
    fn drawn(&self, id: ModuleId) -> Vec<Vec<f32>> {
        let r = self.line(id);
        let of_line = |s: &Shape| match s {
            Shape::Path(p) if p.points.len() == VIEW_CYCLE + 1 && !p.closed => {
                let ends = (p.points[0].x, p.points[VIEW_CYCLE].x);
                let inside = p.points.iter().all(|q| r.expand(0.5).contains(*q));
                let whole = (ends.0 - r.left()).abs() < 0.1 && (ends.1 - r.right()).abs() < 0.1;
                let height = |q: &Pos2| (r.center().y - q.y) / (r.height() * 0.5);
                (inside && whole).then(|| p.points.iter().map(height).collect())
            }
            _ => None,
        };
        self.painted.iter().filter_map(of_line).collect()
    }

    fn says(&self, text: &str) -> bool {
        self.text(text).is_some()
    }

    fn text(&self, text: &str) -> Option<Pos2> {
        self.painted.iter().find_map(|s| match s {
            Shape::Text(t) if t.galley.text() == text => Some(t.visual_bounding_rect().center()),
            _ => None,
        })
    }

    fn click_text(&mut self, text: &str) {
        self.press(self.text(text).expect(text));
        self.release();
        self.frames(3);
    }

    /// A spot on module `id`'s title.
    fn title(&self, id: ModuleId) -> Pos2 {
        self.hit(&format!("module:{id}")).left_top() + vec2(24.0, 22.0)
    }

    /// Opens the menu of what is at `p`.
    fn menu(&mut self, p: Pos2) {
        self.move_to(p);
        self.button(PointerButton::Secondary, true);
        self.button(PointerButton::Secondary, false);
        self.frames(3);
    }

    /// A new `kind` in view: the first of its hit targets that starts with `target`.
    fn added(&mut self, kind: &str, target: &str) -> Rect {
        let id = self.editor.add_module(kind, at(200.0, 370.0));
        self.frames(3);
        self.click("zoom:fit");
        self.frames(60);
        let target = target.replace("ID", &id.to_string());
        let mut hits: Vec<_> = self.ui.hits.iter().collect();
        hits.sort_by(|a, b| a.0.cmp(b.0));
        let hit = hits.into_iter().find(|(k, _)| k.starts_with(&target));
        *hit.unwrap_or_else(|| panic!("no {target}")).1
    }

    fn adsr(&self) -> ModuleId {
        let mut modules = self.editor.state().modules.iter();
        *modules.find(|(_, m)| m.kind == "env.adsr").unwrap().0
    }

    /// The cables as (from module, to module, to jack).
    fn cables(&self) -> Vec<(ModuleId, ModuleId, String)> {
        let cables = self.editor.state().cables.values();
        let ends = cables.map(|c| match (&c.from, &c.to) {
            (PortRef::Module { id: a, .. }, PortRef::Module { id: b, port }) => {
                (*a, *b, port.clone())
            }
            _ => panic!("a cable between jacks"),
        });
        ends.collect()
    }

    fn sent(&mut self) -> Vec<Option<Push>> {
        std::mem::take(&mut self.ui.launches)
            .into_iter()
            .filter_map(|c| match c {
                Command::Push { module, at } => {
                    assert_eq!(module, self.shape);
                    Some(at)
                }
                _ => None,
            })
            .collect()
    }

    fn log(&self) -> String {
        format!("{:?}", self.editor.log())
    }

    fn camera(&self) -> (f32, Vec2) {
        (self.ui.zoom, self.ui.pan)
    }

    /// A row as wide as the window with a last Shape at its end, and `more` in the row below, as
    /// the rack frames it: a view nobody has touched. The last Shape.
    fn wide(&mut self, more: usize) -> ModuleId {
        self.editor.add_module("env.adsr", at(1100.0, 0.0));
        for i in 0..more {
            let x = 200.0 + 600.0 * i as f32;
            self.editor.add_module("shape", at(x, 370.0));
        }
        let last = self.editor.add_module("shape", at(1400.0, 0.0));
        self.load(&self.editor.state().clone());
        last
    }

    fn in_view(&self, key: &str) -> bool {
        let r = self.ui.hits.get(key);
        r.is_some_and(|r| self.ui.rack_canvas().contains_rect(*r))
    }

    /// The posts are in view as far as the smallest zoom allows: all, or if they cannot be, the
    /// one that goes first.
    fn posts_in_view(&self, first: ModuleId) -> bool {
        assert!(self.ui.zoom >= MIN_ZOOM);
        let posts = self.ui.hits.iter().filter(|(k, _)| k.starts_with("post:"));
        let all = posts.fold(Rect::NOTHING, |all, (_, r)| all | *r).size();
        let room = self.ui.rack_canvas().shrink(12.0).size();
        let least = all * (MIN_ZOOM / self.ui.zoom);
        if least.x > room.x || least.y > room.y {
            return self.in_view(&format!("post:{first}"));
        }
        self.all_posts_in_view()
    }

    fn all_posts_in_view(&self) -> bool {
        let shapes = self.editor.state().modules.iter();
        let mut shapes = shapes.filter(|(_, m)| m.kind == "shape");
        shapes.all(|(id, _)| {
            let post = self.ui.hits.get(&format!("post:{id}"));
            post.is_some_and(|post| self.ui.rack_canvas().contains_rect(*post))
        })
    }

    fn load(&mut self, state: &PatchState) {
        let log = PatchEditor::seed_from(state).log().clone();
        browser::replace_patch(&mut self.editor, &mut self.ui, log);
        self.rest();
    }
}

fn flatten(s: Shape, out: &mut Vec<Shape>) {
    match s {
        Shape::Vec(v) => v.into_iter().for_each(|s| flatten(s, out)),
        s => out.push(s),
    }
}

/// A line no other module draws, different for each `n`.
fn wave(n: f32) -> [f32; VIEW_CYCLE] {
    std::array::from_fn(|i| {
        let x = i as f32 / VIEW_CYCLE as f32 * std::f32::consts::TAU;
        0.6 * x.sin() + 0.3 * (x * n).cos()
    })
}

fn assert_line(drawn: &[Vec<f32>], report: &[f32; VIEW_CYCLE]) {
    assert!(!drawn.is_empty(), "no line drawn");
    for line in drawn {
        for (i, y) in line.iter().enumerate() {
            let want = report[i % VIEW_CYCLE];
            assert!((y - want).abs() < 0.01, "point {i}: {y}, reported {want}");
        }
    }
}

#[test]
fn the_switch_follows_the_stored_value() {
    let mut h = H::new();
    assert!(h.has_switch());
    assert!(h.says("Sound") && h.says("Picture"));

    let mut off = H::with(false);
    let kinds = |h: &H| -> Vec<String> {
        let modules = h.editor.state().modules.values();
        modules.map(|m| m.kind.clone()).collect()
    };
    assert_eq!(kinds(&off), kinds(&h), "the same piece");
    assert!(!off.has_switch());
    assert!(!off.says("Picture"));
    off.turn();
    assert!(!off.picture());

    // Undoing the setting takes the switch, and Picture, away.
    h.show_picture();
    assert!(h.has_switch());
    h.editor.undo();
    h.rest();
    assert!(!h.has_switch());
    assert!(!h.picture());
}

#[test]
fn v_and_the_switch_turn_the_piece_over_and_back() {
    let mut h = H::new();
    h.show_picture();
    h.turn();
    assert!(!h.picture());

    h.click("side:picture");
    h.rest();
    assert!(h.picture());
    // The side that is in front already does not turn.
    h.click("side:picture");
    h.rest();
    assert!(h.picture());
    h.click("side:sound");
    h.rest();
    assert!(!h.picture());
}

#[test]
fn the_switch_keeps_clear_of_the_other_buttons() {
    for w in [960.0, 1100.0, 1150.0, 1280.0, 1440.0, 1920.0] {
        let mut h = H::new();
        h.size.x = w;
        h.rest();
        let (sound, picture) = (h.hit("side:sound"), h.hit("side:picture"));
        assert!(h.hit("browser").right() < sound.left(), "{w}");
        let buttons = [
            "add-menu",
            "view:Hidden",
            "view:All",
            "zoom:out",
            "zoom:fit",
        ];
        for b in buttons.into_iter().filter_map(|k| h.ui.hits.get(k)) {
            assert!(picture.right() < b.left(), "{w}: {picture:?} {b:?}");
        }
        // Wherever the app itself can be, the cable tools are there.
        assert!(w < 1280.0 || h.ui.hits.contains_key("view:All"), "{w}");
    }
}

#[test]
fn a_held_v_turns_once() {
    let mut h = H::new();
    h.key(Key::V, true, false);
    for _ in 0..7 {
        h.key(Key::V, true, true);
    }
    h.key(Key::V, false, false);
    h.rest();
    assert!(h.picture());
}

#[test]
fn a_v_typed_in_a_text_field_is_a_letter() {
    let mut h = H::new();
    h.click("add-menu");
    h.frames(3);
    assert!(h.ctx.text_edit_focused(), "the search has the keyboard");
    h.events.push(Event::Text("v".into()));
    h.turn();
    assert!(!h.picture());
    assert!(h.says("v"), "typed");

    // A field that is not in a popup.
    let mut h = H::new();
    let field = egui::Id::new("a field");
    let mut text = String::new();
    for i in 0..6 {
        let screen = Rect::from_min_size(Pos2::ZERO, h.size);
        let mut events = Vec::new();
        if i == 3 {
            events.push(Event::Text("v".into()));
            events.push(Event::Key {
                key: Key::V,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        h.ctx.begin_pass(RawInput {
            screen_rect: Some(screen),
            time: Some(h.t),
            events,
            ..Default::default()
        });
        h.t += 1.0 / 60.0;
        let id = egui::Id::new("root");
        let of = egui::UiBuilder::new().max_rect(screen);
        let mut root = egui::Ui::new(h.ctx.clone(), id, of);
        show(&mut h.editor, &mut h.ui, &mut root);
        egui::Area::new(egui::Id::new("over")).show(&h.ctx, |ui| {
            ui.add(egui::TextEdit::singleline(&mut text).id(field))
                .request_focus();
        });
        let _ = h.ctx.end_pass();
    }
    assert_eq!(text, "v");
    assert!(!h.picture());
}

#[test]
fn the_shape_stands_in_its_rack_column() {
    let mut h = H::new();
    let cameras = [
        (1.0, vec2(0.0, 0.0)),
        (0.62, vec2(0.0, 0.0)),
        (0.62, vec2(133.0, 41.0)),
        (1.0, vec2(-77.0, 12.0)),
    ];
    for (zoom, pan) in cameras {
        (h.ui.zoom, h.ui.pan) = (zoom, pan);
        h.frames(2);
        let face = h.hit(&format!("module:{}", h.shape));
        h.show_picture();
        assert_eq!((h.ui.zoom, h.ui.pan), (zoom, pan), "the same camera");
        let post = h.hit(&format!("post:{}", h.shape));
        let (a, b) = (post.left(), face.left());
        assert!((a - b).abs() < 0.5, "{a} and {b} at {zoom}, {pan:?}");
        h.turn();
        assert_eq!(h.hit(&format!("module:{}", h.shape)), face);
    }
    // Panned and zoomed on Picture: the rack follows.
    h.show_picture();
    let ground = h.hit("plane:picture").right_bottom() - vec2(60.0, 60.0);
    let pan = h.ui.pan;
    h.drag(ground, ground - vec2(90.0, 30.0));
    assert_ne!(h.ui.pan, pan);
    let post = h.hit(&format!("post:{}", h.shape));
    h.turn();
    let face = h.hit(&format!("module:{}", h.shape));
    assert!((post.left() - face.left()).abs() < 0.5);
}

/// The window changes size, or another piece is loaded, while Picture is in front.
#[test]
fn the_column_is_the_racks_after_a_resize_and_a_load() {
    let mut h = H::new();
    h.show_picture();
    h.size = vec2(1100.0, 700.0);
    h.rest();
    let post = h.hit(&format!("post:{}", h.shape));
    h.turn();
    let face = h.hit(&format!("module:{}", h.shape));
    assert!((post.left() - face.left()).abs() < 0.5);

    h.show_picture();
    let mut other = h.editor.state().clone();
    other.modules.get_mut(&h.shape).unwrap().pos = at(900.0, 370.0);
    h.load(&other);
    assert!(h.picture(), "it has a picture side too");
    let post = h.hit(&format!("post:{}", h.shape));
    h.turn();
    let face = h.hit(&format!("module:{}", h.shape));
    assert!((post.left() - face.left()).abs() < 0.5);
}

#[test]
fn picture_draws_the_line_the_rack_draws() {
    let mut h = H::new();
    let line = wave(3.0);
    h.report(h.shape, line);
    h.frames(1);
    assert_line(&h.drawn(h.shape), &line);
    let small = h.line(h.shape);
    h.show_picture();
    // The next report, not one kept from before the turn, and at once: nothing smooths it.
    let line = wave(5.0);
    h.report(h.shape, line);
    h.frames(1);
    assert_line(&h.drawn(h.shape), &line);
    let large = h.line(h.shape);
    assert!(large.width() > 1.5 * small.width() && large.height() > 1.5 * small.height());
}

#[test]
fn the_hand_holds_the_line_on_picture() {
    let mut h = H::new();
    h.show_picture();
    h.sent();
    let (log, state) = (h.log(), h.editor.state().clone());
    let r = h.line(h.shape);
    let point = |i: usize, y: f32| {
        let x = r.left() + r.width() * i as f32 / VIEW_CYCLE as f32;
        pos2(x, r.center().y - r.height() * 0.5 * y)
    };
    let path = [(20, 0.0), (20, 0.8), (64, -0.5), (127, 1.0), (0, -1.0)];
    h.press(point(path[0].0, path[0].1));
    for (i, y) in &path[1..] {
        h.move_to(point(*i, *y));
    }
    h.frames(5);
    h.release();
    h.rest();
    let sent = h.sent();
    let (last, held) = sent.split_last().unwrap();
    assert_eq!(*last, None, "let go");
    assert_eq!(held.len(), path.len(), "one push per change: {sent:?}");
    for (push, (i, y)) in held.iter().zip(path) {
        let push = push.expect("held");
        assert!((push.place - i as f32 / 128.0).abs() < 1.0 / 128.0);
        assert!((push.height - y).abs() < 0.02, "{} at {y}", push.height);
    }
    assert_eq!(h.line(h.shape), r, "the plane stayed");
    h.turn();
    assert_eq!(h.log(), log);
    assert_eq!(*h.editor.state(), state);
    assert!(!h.editor.is_dirty());
}

#[test]
fn turning_lets_go_of_the_line() {
    for from_picture in [false, true] {
        let mut h = H::new();
        if from_picture {
            h.show_picture();
        }
        h.sent();
        h.press(h.line(h.shape).center());
        h.move_to(h.pointer - vec2(0.0, 20.0));
        assert_eq!(h.sent().len(), 2);
        h.turn();
        assert_eq!(h.picture(), !from_picture);
        assert_eq!(h.sent(), [None], "one release");
        // The button is still down: the hand does not come back by itself.
        h.move_to(h.line(h.shape).center());
        h.move_to(h.pointer + vec2(4.0, 9.0));
        h.release();
        assert_eq!(h.sent(), []);
    }
}

/// Begins on Sound, with the button still down.
type Begin = fn(&mut H);

fn pull(h: &mut H, from: Pos2, by: Vec2) {
    h.press(from);
    for i in 1..=4 {
        h.move_to(from + by * i as f32 / 4.0);
    }
}

fn jack(id: ModuleId, port: &str) -> PortRef {
    let port = port.into();
    PortRef::Module { id, port }
}

const BEGUN: [(&str, Begin); 7] = [
    ("a new cable", |h| {
        let from = h.hit(&format!("out:{}.out", h.adsr())).center();
        let to = h.hit(&format!("in:{}.in", h.out)).center();
        pull(h, from, to - from);
    }),
    ("a pulled plug", |h| {
        h.editor.connect(jack(h.shape, "out"), jack(h.out, "in"));
        h.frames(2);
        let from = h.hit(&format!("in:{}.in", h.out)).center();
        pull(h, from, vec2(-40.0, 60.0));
    }),
    ("a module on the move", |h| {
        pull(h, h.title(h.adsr()), vec2(60.0, 380.0))
    }),
    ("a knob", |h| {
        let from = h.hit(&format!("knob:{}.attack_ms", h.adsr())).center();
        pull(h, from, vec2(0.0, -20.0));
    }),
    ("a step's velocity", |h| {
        let from = h.added("seq", "step:ID.v").center();
        pull(h, from, vec2(0.0, -4.0));
    }),
    ("the drum grid", |h| {
        let from = h.added("drum.grid", "grid:ID").center();
        pull(h, from, vec2(30.0, 0.0));
    }),
    ("an envelope's handle", |h| {
        let face = h.added("osc.fm6", "module:ID");
        let mut handles = h.painted.iter().filter_map(|s| match s {
            Shape::Circle(c) if (c.radius - 2.6 * h.ui.zoom.max(0.7)).abs() < 0.01 => {
                face.contains(c.center).then_some(c.center)
            }
            _ => None,
        });
        let from = handles.next_back().expect("an envelope");
        pull(h, from, vec2(-6.0, 0.0));
    }),
];

/// `V` while the button is down ends what the hand had begun: it does not go on behind Picture,
/// is not dropped there, and is not taken up again when the piece turns back.
#[test]
fn turning_ends_what_a_hand_had_begun() {
    for (name, begin) in BEGUN {
        for back in [false, true] {
            let mut h = H::new();
            begin(&mut h);
            h.show_picture();
            let (log, state) = (h.log(), h.editor.state().clone());
            if back {
                h.turn();
                assert!(!h.picture());
            }
            let from = h.pointer;
            for by in [vec2(3.0, -9.0), vec2(9.0, 9.0), vec2(0.0, 0.0)] {
                h.move_to(from + by);
            }
            h.release();
            h.rest();
            assert_eq!(h.log(), log, "{name}, turned back: {back}");
            assert_eq!(*h.editor.state(), state, "{name}, turned back: {back}");
        }
        // The same without a turn does something.
        let mut h = H::new();
        begin(&mut h);
        let log = h.log();
        let from = h.pointer;
        h.move_to(from + vec2(3.0, -9.0));
        h.move_to(from);
        h.release();
        h.rest();
        assert_ne!(h.log(), log, "{name}");
    }
}

/// Measured from before the hand began: a module goes back with no entry, a knob keeps what was
/// written as one step.
#[test]
fn a_drag_cut_by_the_turn_against_the_piece_before_it() {
    let begin = |name: &str| BEGUN.iter().find(|(n, _)| *n == name).unwrap().1;
    let mut h = H::new();
    let (log, state) = (h.log(), h.editor.state().clone());
    let place = h.hit(&format!("module:{}", h.adsr()));
    begin("a module on the move")(&mut h);
    h.show_picture();
    h.release();
    h.turn();
    assert_eq!(h.log(), log);
    assert_eq!(*h.editor.state(), state);
    assert_eq!(h.hit(&format!("module:{}", h.adsr())), place);

    let mut h = H::new();
    let (state, adsr) = (h.editor.state().clone(), h.adsr());
    begin("a knob")(&mut h);
    let dragged = h.editor.state().clone();
    let value = |s: &PatchState| s.modules[&adsr].params.get("attack_ms").copied();
    assert_ne!(value(&dragged), value(&state));
    h.show_picture();
    h.release();
    h.turn();
    assert_eq!(*h.editor.state(), dragged, "the value stays");
    h.editor.undo();
    assert_eq!(*h.editor.state(), state, "one step");
    h.editor.redo();
    assert_eq!(*h.editor.state(), dragged, "and no other");
}

/// The plug that was in the hand does not come along with the next cable.
#[test]
fn a_plug_pulled_before_the_turn_stays_in_its_jack() {
    let mut h = H::new();
    let adsr = h.adsr();
    h.editor.connect(jack(h.shape, "out"), jack(h.out, "in"));
    h.frames(2);
    let from = h.hit(&format!("in:{}.in", h.out)).center();
    pull(&mut h, from, vec2(-40.0, 60.0));
    h.show_picture();
    h.release();
    h.turn();
    let first = (h.shape, h.out, "in".to_string());
    assert_eq!(h.cables(), std::slice::from_ref(&first));

    let from = h.hit(&format!("out:{adsr}.out")).center();
    let to = h.hit(&format!("in:{}.gate", h.shape)).center();
    h.drag(from, to);
    let second = (adsr, h.shape, "gate".to_string());
    assert_eq!(h.cables(), [first, second]);
}

/// An output clicked before the turn waits for no input after it.
#[test]
fn a_clicked_output_does_not_wait_behind_picture() {
    for turned in [false, true] {
        let mut h = H::new();
        h.click(&format!("out:{}.out", h.adsr()));
        if turned {
            h.show_picture();
            h.turn();
        }
        h.click(&format!("in:{}.in", h.out));
        h.rest();
        assert_eq!(h.cables().is_empty(), turned);
    }
}

#[test]
fn turning_ends_a_midi_learn() {
    for turned in [false, true] {
        let mut h = H::new();
        h.ui.learn = Some((h.adsr(), "attack_ms".into()));
        h.rest();
        assert!(h.ui.learn.is_some());
        if turned {
            h.show_picture();
            assert_eq!(h.ui.learn, None);
        }
        let log = h.log();
        perform::apply_cc(&mut h.editor, &mut h.ui, &[(0, 21, 64)], h.t);
        h.rest();
        assert_eq!(h.log() == log, turned, "the controller moved");
    }
}

/// Menus and the rack's editors close with the turn, and do not come back with the rack.
#[test]
fn turning_closes_what_the_rack_had_open() {
    let mut h = H::new();
    h.menu(h.title(h.out));
    assert!(egui::Popup::is_any_open(&h.ctx));
    h.click("side:picture");
    h.rest();
    assert!(h.picture() && !egui::Popup::is_any_open(&h.ctx));
    h.turn();
    assert!(!egui::Popup::is_any_open(&h.ctx));

    h.menu(h.title(h.out));
    h.click_text("Edit face…");
    assert!(h.ui.hits.contains_key("face:apply"));
    h.show_picture();
    h.turn();
    assert!(!h.ui.hits.contains_key("face:apply"));
}

/// "Edit face…" and "Done" write the whole face again; the picture side is not part of it.
#[test]
fn editing_the_outputs_face_keeps_the_picture_side() {
    for restore in [false, true] {
        let mut h = H::new();
        h.menu(h.title(h.out));
        h.click_text("Edit face…");
        if restore {
            h.click("face:restore");
            h.frames(3);
        }
        h.click("face:apply");
        h.rest();
        assert!(!h.ui.hits.contains_key("face:apply"), "done");
        assert!(has_picture_side(h.editor.state()) && h.has_switch());
    }
}

/// Fit on Picture fits what stands there, in the small windows too, in the rack's columns.
#[test]
fn fit_on_picture_fits_the_posts() {
    let sizes = [vec2(1280.0, 720.0), vec2(1440.0, 900.0)];
    for (size, second) in sizes.into_iter().flat_map(|s| [(s, false), (s, true)]) {
        let mut h = H::new();
        h.size = size;
        if second {
            h.editor.add_module("shape", at(1100.0, 0.0));
        }
        h.rest();
        h.show_picture();
        h.click("zoom:fit");
        h.frames(90);
        let plane = h.hit("plane:picture");
        let ids: Vec<_> = (h.editor.state().modules.iter())
            .filter(|(_, m)| m.kind == "shape")
            .map(|(id, _)| *id)
            .collect();
        let posts: Vec<_> = ids.iter().map(|id| h.hit(&format!("post:{id}"))).collect();
        for post in &posts {
            assert!(plane.contains_rect(*post), "{size}: {post:?} in {plane:?}");
        }
        h.turn();
        for (id, post) in ids.iter().zip(posts) {
            let face = h.hit(&format!("module:{id}"));
            assert!((post.left() - face.left()).abs() < 0.5);
        }
    }
}

/// What gives the plane another size: a drawer, and the window.
const RESIZES: [fn(&mut H); 2] = [
    |h| h.ui.drawer_open ^= true,
    |h| h.size = vec2(1300.0, 760.0),
];

#[test]
fn fit_on_picture_outlasts_a_drawer_and_a_resize() {
    for resize in RESIZES {
        for zoomed in [false, true] {
            let mut h = H::new();
            h.wide(0);
            h.editor.remove_module(h.shape);
            h.rest();
            h.show_picture();
            if zoomed {
                h.click("zoom:in");
                h.frames(60);
            }
            h.click("zoom:fit");
            h.frames(90);
            let (fit, canvas) = (h.camera(), h.ui.rack_canvas());
            resize(&mut h);
            h.frames(60);
            assert_ne!(h.ui.rack_canvas(), canvas);
            assert!(h.all_posts_in_view());
            let kept = h.camera();
            h.click("zoom:fit");
            h.frames(90);
            assert_eq!(h.camera(), kept, "it still fits the posts");

            // Moved by hand after Fit, it stays where the hand left it.
            let ground = h.hit("plane:picture").right_bottom() - vec2(60.0, 60.0);
            h.drag(ground, ground - vec2(90.0, 30.0));
            let moved = h.camera();
            assert_ne!(moved, kept);
            resize(&mut h);
            h.size.y -= 20.0;
            h.frames(60);
            assert_eq!(h.camera(), moved);
            assert_ne!(h.camera(), fit);
        }
    }
}

#[test]
fn a_turn_never_hides_a_post() {
    for size in [vec2(1440.0, 900.0), vec2(1280.0, 720.0)] {
        for more in [0, 2] {
            let mut h = H::new();
            h.size = size;
            let last = h.wide(more);
            let rack = h.camera();
            let face = h.hit(&format!("module:{last}"));
            assert!(face.right() > 0.7 * h.ui.rack_canvas().right(), "{face:?}");
            for _ in 0..2 {
                h.show_picture();
                assert_ne!(h.camera(), rack, "the last post did not fit");
                assert!(h.all_posts_in_view(), "{size}, {more} more");
                h.turn();
                assert_eq!(h.camera(), rack);
                assert_eq!(h.hit(&format!("module:{last}")), face);
            }

            // A resize meanwhile: the posts are in view, and the rack is as if it had been resized.
            h.show_picture();
            h.size.y -= 60.0;
            h.ui.drawer_open ^= true;
            h.rest();
            assert!(h.posts_in_view(h.shape));
            h.turn();
            let resized = h.camera();
            h.load(&h.editor.state().clone());
            assert_eq!(h.camera(), resized);

            // Taking the picture side away turns the piece back too.
            h.show_picture();
            assert_ne!(h.camera(), resized);
            set_picture_side(&mut h.editor, false);
            h.rest();
            assert_eq!(h.camera(), resized);
        }
    }
}

/// Posts too far apart for the smallest zoom: the selected Shape's stands in view, or the first,
/// after a turn and after Fit.
#[test]
fn posts_that_cannot_all_be_seen_give_way_to_one() {
    for select in [false, true] {
        let mut h = H::new();
        for x in [1100.0, 1700.0, 2300.0] {
            h.editor.add_module("env.adsr", at(x, 0.0));
            h.editor.add_module("env.adsr", at(x + 300.0, 0.0));
        }
        let last = h.editor.add_module("shape", at(3200.0, 0.0));
        h.load(&h.editor.state().clone());
        h.ui.selected_module = select.then_some(last);
        let one = if select { last } else { h.shape };
        let rack = h.camera();
        h.show_picture();
        assert!(!h.all_posts_in_view());
        assert!(h.posts_in_view(one));
        h.turn();
        assert_eq!(h.camera(), rack);

        h.show_picture();
        h.click("zoom:fit");
        h.frames(90);
        assert!(h.posts_in_view(one));
    }
}

/// The turn never goes past the smallest zoom, so Zoom out never zooms in, and where it cannot
/// zoom out the rack still gets its own view back.
#[test]
fn zoom_out_after_a_turn_never_zooms_in() {
    for size in [
        vec2(1440.0, 900.0),
        vec2(1280.0, 720.0),
        vec2(1000.0, 640.0),
    ] {
        for more in [0, 2] {
            let mut h = H::new();
            h.size = size;
            h.wide(more);
            h.ui.drawer_open = true;
            h.rest();
            let rack = h.camera();
            h.show_picture();
            let turned = h.camera();
            h.click("zoom:out");
            h.frames(60);
            assert!(
                h.ui.zoom <= turned.0,
                "{size}: {} to {}",
                turned.0,
                h.ui.zoom
            );
            if turned.0 == MIN_ZOOM {
                assert_eq!(h.camera(), turned);
                h.turn();
                assert_eq!(h.camera(), rack);
            }
        }
    }
}

/// Back out of a composite gives the view and that nobody had touched it.
#[test]
fn a_composite_left_again_leaves_the_view_untouched() {
    let mut h = H::new();
    let last = h.wide(0);
    let adsr = h.adsr();
    let id = composites::encapsulate(&mut h.editor, [adsr].into(), [].into(), "Box").unwrap();
    h.rest();
    h.click("zoom:in");
    h.frames(60);
    h.click("zoom:fit");
    h.frames(90);
    let rack = h.camera();
    h.click(&format!("composite:{id}:open"));
    h.rest();
    assert_ne!(h.camera(), rack);
    h.click("subpatch:back");
    h.rest();
    assert_eq!(h.camera(), rack);
    h.show_picture();
    assert!(h.posts_in_view(last));
    h.turn();
    assert_eq!(h.camera(), rack);
}

/// Show in a lesson or an explanation goes to the rack, and Back to the view the rack had, on
/// either side.
#[test]
fn back_from_a_shown_module_gives_the_racks_view() {
    for on_picture in [false, true] {
        let mut h = H::new();
        h.wide(0);
        h.ui.drawer_open = true;
        h.rest();
        let rack = h.camera();
        h.show_picture();
        let turned = h.camera();
        assert_ne!(turned, rack);
        let target = explain::Target::Module(h.adsr());
        explain::go(&h.editor, &mut h.ui, target, h.t);
        h.rest();
        assert!(!h.picture());
        if on_picture {
            h.show_picture();
        }
        explain::back(&mut h.ui, h.t);
        h.rest();
        if on_picture {
            assert_eq!(h.camera(), turned);
            h.turn();
        }
        assert_eq!(h.camera(), rack);
        h.show_picture();
        assert_eq!(h.camera(), turned, "still a view nobody touched");
    }
}

/// A drawer that opens on Picture over the selected module: Picture stays, and the rack has the
/// module in view.
#[test]
fn the_selected_module_is_in_view_on_the_rack_after_a_resize() {
    for fit in [false, true] {
        let mut h = H::new();
        let last = h.wide(0);
        h.editor.remove_module(last);
        let end = h.editor.add_module("env.adsr", at(1400.0, 0.0));
        h.ui.drawer_open = false;
        h.ui.selected_module = Some(end);
        h.rest();
        h.show_picture();
        if fit {
            h.click("zoom:fit");
            h.frames(90);
        } else {
            let ground = h.hit("plane:picture").right_bottom() - vec2(60.0, 60.0);
            h.drag(ground, ground + vec2(40.0, 0.0));
        }
        let view = h.camera();
        h.ui.drawer_open = true;
        h.rest();
        if fit {
            assert!(h.all_posts_in_view());
        } else {
            assert_eq!(h.camera(), view);
        }
        h.turn();
        assert!(h.in_view(&format!("module:{end}")));
    }
}

/// `V` while the rack still glides to its fit: it comes back where it was heading.
#[test]
fn a_turn_during_a_glide_keeps_its_end() {
    let mut h = H::new();
    let last = h.wide(0);
    let there = |h: &mut H| {
        h.click("zoom:in");
        h.frames(60);
        h.click("zoom:fit");
    };
    there(&mut h);
    h.frames(90);
    let fit = h.camera();
    there(&mut h);
    h.show_picture();
    assert!(h.all_posts_in_view());
    let post = h.hit(&format!("post:{last}"));
    h.frames(60);
    assert_eq!(h.hit(&format!("post:{last}")), post);
    h.turn();
    h.frames(60);
    assert_eq!(h.camera(), fit);
}

/// A view the user moved is theirs: the turn leaves it, and one moved on Picture goes to the rack.
#[test]
fn a_view_moved_by_hand_stays() {
    let mut h = H::new();
    let last = h.wide(0);
    h.ui.pan.x -= 5.0;
    h.rest();
    let moved = h.camera();
    h.show_picture();
    assert_eq!(h.camera(), moved);
    assert!(!h.all_posts_in_view());
    for resize in RESIZES {
        resize(&mut h);
        h.rest();
        assert_eq!(h.camera(), moved);
    }
    h.turn();
    assert_eq!(h.camera(), moved);

    let mut h = H::new();
    assert_eq!(h.wide(0), last);
    let rack = h.camera();
    h.show_picture();
    let ground = h.hit("plane:picture").left_bottom() + vec2(200.0, -60.0);
    h.drag(ground, ground + vec2(-30.0, -10.0));
    let (moved, post) = (h.camera(), h.hit(&format!("post:{last}")));
    h.turn();
    assert_eq!(h.camera(), moved);
    assert_ne!(moved, rack);
    let face = h.hit(&format!("module:{last}"));
    assert!((post.left() - face.left()).abs() < 0.5);
}

/// Only another post limits a post's width, not the end of the rack.
#[test]
fn the_last_shape_has_a_wide_line_too() {
    let mut h = H::new();
    let last = h.editor.add_module("shape", at(1100.0, 0.0));
    h.frames(2);
    (h.ui.zoom, h.ui.pan) = (0.7, Vec2::ZERO);
    h.frames(2);
    let small = h.line(last);
    h.show_picture();
    assert!(h.line(last).width() > 2.5 * small.width());

    // One close to its right: it stops short of it.
    let next = h.editor.add_module("shape", at(1400.0, 0.0));
    h.rest();
    let posts = [last, next].map(|id| h.hit(&format!("post:{id}")));
    assert!(posts[0].right() < posts[1].left(), "{posts:?}");
    assert!(posts[0].width() < posts[1].width());
}

/// What a hand could do to the rack, at the places the rack has things.
type Gesture = fn(&mut H, &Rack);
const GESTURES: [(&str, Gesture); 4] = [
    ("delete from the module's menu", |h, at| {
        h.move_to(at.title);
        h.button(PointerButton::Secondary, true);
        h.button(PointerButton::Secondary, false);
        h.frames(2);
        h.tap(Key::Delete);
    }),
    ("move a module", |h, at| {
        h.drag(at.title, at.title + vec2(400.0, 380.0))
    }),
    ("pull a cable", |h, at| h.drag(at.jack_out, at.jack_in)),
    ("turn a knob", |h, at| {
        h.drag(at.knob, at.knob - vec2(0.0, 40.0))
    }),
];

struct Rack {
    title: Pos2,
    jack_out: Pos2,
    jack_in: Pos2,
    knob: Pos2,
}

#[test]
fn nothing_of_the_rack_is_reached_through_picture() {
    for (name, gesture) in GESTURES {
        for picture in [false, true] {
            let mut h = H::new();
            let adsr = h.adsr();
            let rack = Rack {
                title: h.title(adsr),
                jack_out: h.hit(&format!("out:{adsr}.out")).center(),
                jack_in: h.hit(&format!("in:{}.in", h.out)).center(),
                knob: h.hit(&format!("knob:{adsr}.attack_ms")).center(),
            };
            h.ui.selected_module = Some(adsr);
            if picture {
                h.show_picture();
            }
            let (log, state) = (h.log(), h.editor.state().clone());
            gesture(&mut h, &rack);
            h.tap(Key::Delete);
            h.tap(Key::Backspace);
            if picture {
                assert_eq!(h.log(), log, "{name}");
                assert_eq!(*h.editor.state(), state, "{name}");
            } else {
                assert_ne!(*h.editor.state(), state, "{name} works on Sound");
            }
        }
    }
    let mut h = H::new();
    h.show_picture();
    assert!(!h.ui.hits.contains_key("add-menu"));
}

/// A knob clicked before the turn has the arrow keys; behind Picture it loses them, and the wheel
/// over its place moves the plane alone.
#[test]
fn a_knob_left_behind_does_not_turn() {
    for picture in [false, true] {
        let mut h = H::new();
        let mut knobs = h.ui.hits.keys().filter(|k| k.starts_with("knob:"));
        let knob = knobs.next().expect("the ADSR has knobs").clone();
        h.click(&knob);
        if picture {
            h.show_picture();
        }
        let (log, state) = (h.log(), h.editor.state().clone());
        h.tap(Key::ArrowUp);
        assert_eq!(*h.editor.state() == state, picture, "arrow up");
        if picture {
            let pan = h.ui.pan;
            h.events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -30.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
            });
            h.rest();
            assert_ne!(h.ui.pan, pan);
            assert_eq!(h.log(), log);
        }
    }
}

/// The keys that are not the rack's work on both sides.
#[test]
fn the_keyboard_plays_on_picture() {
    let mut h = H::new();
    h.show_picture();
    h.ui.keys.out.clear();
    h.tap(Key::A);
    assert_eq!(h.ui.keys.out.len(), 2, "a note on and off");
}

#[test]
fn the_setting_is_saved_and_never_compiles() {
    let mut h = H::with(false);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("piece.kabl");
    for on in [true, false] {
        set_picture_side(&mut h.editor, on);
        assert_eq!(has_picture_side(h.editor.state()), on);
        assert!(!h.editor.is_dirty(), "no compile");
        h.rest();
        assert_eq!(h.has_switch(), on);
        assert!(!h.editor.is_dirty(), "no compile");

        kabl_core::format::save_kabl(&path, h.editor.log()).unwrap();
        let (log, _, _) = kabl_core::format::load_kabl_full(&path).unwrap();
        let loaded = PatchEditor::from_log(log);
        assert_eq!(has_picture_side(loaded.state()), on);
        assert_eq!(loaded.state(), h.editor.state());
    }
    // Setting what is set already adds nothing to undo.
    let log = h.log();
    set_picture_side(&mut h.editor, false);
    assert_eq!(h.log(), log);
}

/// Loaded as a document, turned over, played with and turned back: not modified.
#[test]
fn turning_does_not_modify_the_document() {
    let mut h = H::new();
    let (log, state) = (h.log(), h.editor.state().clone());
    for _ in 0..3 {
        h.turn();
    }
    assert!(h.picture());
    assert_eq!(h.log(), log);
    assert_eq!(*h.editor.state(), state);
    assert!(!h.editor.is_dirty());
}

/// The plugin's editor is this same `show` without the computer-key piano.
#[test]
fn the_plugin_has_one_side() {
    let mut h = H::new();
    h.ui = UiState::default();
    h.frames(3);
    assert!(has_picture_side(h.editor.state()));
    assert!(!h.has_switch());
    h.turn();
    assert!(!h.picture());
}

#[test]
fn every_shape_stands_with_its_own_line() {
    // In one row, and in one column.
    for place in [at(900.0, 0.0), at(200.0, 370.0)] {
        let mut h = H::new();
        let second = h.editor.add_module("shape", place);
        h.frames(2);
        h.ui.zoom = 0.7;
        h.ui.pan = Vec2::ZERO;
        h.frames(2);
        let faces = [h.shape, second].map(|id| h.hit(&format!("module:{id}")));
        h.show_picture();
        let posts = [h.shape, second].map(|id| h.hit(&format!("post:{id}")));
        for (post, face) in posts.iter().zip(faces) {
            assert!((post.left() - face.left()).abs() < 0.5);
        }
        assert!(!posts[0].intersects(posts[1]), "{posts:?}");
        let lines = [wave(3.0), wave(7.0)];
        h.report(h.shape, lines[0]);
        h.report(second, lines[1]);
        h.frames(1);
        assert_line(&h.drawn(h.shape), &lines[0]);
        assert_line(&h.drawn(second), &lines[1]);
    }
}

#[test]
fn the_plane_follows_the_piece() {
    let mut h = H::new();
    h.show_picture();
    assert!(!h.says(EMPTY));
    let post = format!("post:{}", h.shape);
    // Deleted under the hand.
    h.sent();
    h.press(h.line(h.shape).center());
    assert_eq!(h.sent().len(), 1);
    h.editor.remove_module(h.shape);
    h.frames(2);
    assert_eq!(h.sent(), [None]);
    assert!(!h.ui.hits.contains_key(&post));
    assert!(h.says(EMPTY));
    assert!(h.has_switch() && h.picture());
    h.release();
    h.editor.undo();
    h.frames(2);
    assert!(h.ui.hits.contains_key(&post) && !h.says(EMPTY));

    // A sound-only piece brings Sound back, with nothing left of the other side.
    let sound_only = H::with(false).editor.state().clone();
    h.load(&sound_only);
    assert!(!h.picture());
    assert!(!h.has_switch());
}

#[test]
fn a_shape_in_a_closed_composite_is_not_on_picture() {
    let mut h = H::new();
    composites::encapsulate(&mut h.editor, [h.shape].into(), [].into(), "Box").unwrap();
    h.rest();
    h.show_picture();
    assert!(!h.ui.hits.contains_key(&format!("post:{}", h.shape)));
    assert!(h.says(EMPTY));
}

#[test]
fn resetting_the_outputs_face_keeps_the_picture_side() {
    let mut h = H::new();
    let faced = vec![(h.out, "face.width".to_string(), Some(2.0))];
    h.editor.set_presentation(&faced);
    h.frames(2);
    h.menu(h.title(h.out));
    h.click_text("Reset face to default");
    let params = &h.editor.state().modules[&h.out].params;
    assert!(!params.contains_key("face.width"));
    assert_eq!(params.get(PICTURE_SIDE), Some(&1.0));
}

#[test]
fn any_window_and_zoom_draws() {
    for size in [
        vec2(1440.0, 900.0),
        vec2(960.0, 540.0),
        vec2(480.0, 320.0),
        vec2(120.0, 90.0),
    ] {
        for zoom in [0.05, 0.2, 0.44, 1.0, 3.0] {
            let mut h = H::new();
            h.size = size;
            h.rest();
            h.turn();
            h.ui.zoom = zoom;
            h.report(h.shape, wave(3.0));
            h.rest();
            assert!(h.ui.planes.picture());
            h.turn();
            assert!(!h.ui.planes.picture());
        }
    }
}
