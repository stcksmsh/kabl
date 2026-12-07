//! A composite face knob on a route's amount drags like every other knob: Escape restores the
//! start value with no undo step, the first pixels count, a double-click resets the amount to
//! its default, and it pulses while a macro being turned drives the amount.
use egui::{Event, Key, PointerButton, Pos2, RawInput, Rect};
use kabl_core::{
    panel::{Kind, Panel, Placement},
    CableId, ModuleId, PortRef, Vec2,
};
use kabl_ui::{composites, show, PatchEditor, UiState};

/// The default patch's filter.
const FILTER: ModuleId = 3;

fn jack(id: ModuleId, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    t: f64,
    events: Vec<Event>,
    route: CableId,
    /// Circles painted by the last frame: centre, radius, stroke width.
    circles: Vec<(Pos2, f32, f32)>,
}

fn circles(shape: &egui::Shape, out: &mut Vec<(Pos2, f32, f32)>) {
    match shape {
        egui::Shape::Circle(c) => out.push((c.center, c.radius, c.stroke.width)),
        egui::Shape::Vec(v) => v.iter().for_each(|s| circles(s, out)),
        _ => {}
    }
}

impl H {
    /// The envelope and filter as a composite whose face has a knob on the envelope route's
    /// amount.
    fn new() -> Self {
        let mut e = PatchEditor::seed_from(&kabl_standalone::default_patch());
        let env = *e
            .state()
            .modules
            .iter()
            .find(|(_, m)| m.kind == "env.adsr")
            .unwrap()
            .0;
        let route = e.connect_route(jack(env, "out"), FILTER, "cutoff_hz");
        let id = composites::encapsulate(&mut e, [env, FILTER].into(), Default::default(), "Voice")
            .unwrap();
        let amount = PortRef::CableParam {
            cable: route,
            param: "amount".into(),
        };
        composites::add_exposure(&mut e, id, amount, true).unwrap();
        let mut c = e.state().composites[&id].clone();
        let key = *c.controls.keys().next().unwrap();
        let mut panel = Panel::default();
        panel.placements.insert(
            key,
            Placement {
                kind: Kind::Knob,
                x: 12.0,
                y: 72.0,
                width: 84.0,
                height: 110.0,
                source: None,
                label: None,
                icons: Vec::new(),
            },
        );
        c.panel = Some(Box::new(panel));
        composites::set(&mut e, id, c).unwrap();
        let mut h = H {
            ctx: egui::Context::default(),
            editor: e,
            ui: UiState::default(),
            t: 0.0,
            events: Vec::new(),
            route,
            circles: Vec::new(),
        };
        h.frames(3);
        h
    }

    fn frames(&mut self, n: usize) {
        let size = egui::vec2(1440.0, 900.0);
        for _ in 0..n {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(self.t),
                events: std::mem::take(&mut self.events),
                ..Default::default()
            };
            self.t += 1.0 / 60.0;
            self.ctx.begin_pass(raw);
            let mut root = egui::Ui::new(
                self.ctx.clone(),
                egui::Id::new("root"),
                egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
            );
            show(&mut self.editor, &mut self.ui, &mut root);
            self.circles.clear();
            for s in self.ctx.end_pass().shapes {
                circles(&s.shape, &mut self.circles);
            }
        }
    }

    fn button(&mut self, p: Pos2, pressed: bool) {
        self.events.push(Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        });
        self.frames(1);
    }

    fn move_to(&mut self, p: Pos2) {
        self.events.push(Event::PointerMoved(p));
        self.frames(1);
    }

    fn knob(&self) -> Rect {
        self.ui.hits[&format!("knob:cable{}.amount", self.route)]
    }

    /// The stored amount, the engine's default when unset.
    fn amount(&self) -> f32 {
        self.editor.state().cables[&self.route]
            .params
            .get("amount")
            .copied()
            .unwrap_or(kabl_engine::compile::DEFAULT_ROUTE_AMOUNT)
    }

    fn steps(&self) -> usize {
        self.editor.log().entries().len()
    }

    /// Presses the knob's centre and drags it down by `dy` points in 10-point moves.
    fn press_and_drag(&mut self, dy: f32) -> Pos2 {
        let at = self.knob().center();
        self.move_to(at);
        self.button(at, true);
        let n = (dy / 10.0).ceil() as usize;
        for i in 1..=n {
            self.move_to(at + egui::vec2(0.0, (dy * i as f32 / n as f32).round()));
        }
        at + egui::vec2(0.0, dy)
    }

    fn escape(&mut self) {
        self.events.push(Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        self.frames(1);
    }

    /// Whether the last frame drew a ring around the knob, outside its own body.
    fn ring(&self) -> bool {
        let k = self.knob();
        self.circles
            .iter()
            .any(|&(c, r, w)| c.distance(k.center()) < 0.5 && r > k.width() / 2.0 + 1.0 && w > 0.0)
    }
}

#[test]
fn escape_mid_drag_restores_the_start_value_with_no_undo_step() {
    let mut h = H::new();
    h.editor.set_route_amount(h.route, 0.1, true);
    h.frames(2);
    let (start, steps) = (h.amount(), h.steps());
    let end = h.press_and_drag(60.0);
    assert!(
        h.amount() < start - 0.3,
        "the drag moved it: {}",
        h.amount()
    );
    h.escape();
    // Still held after Escape: further motion changes nothing.
    h.move_to(end + egui::vec2(0.0, 30.0));
    h.button(end + egui::vec2(0.0, 30.0), false);
    h.frames(2);
    assert_eq!(h.amount(), start);
    assert_eq!(h.steps(), steps, "a cancelled drag leaves no undo step");
}

#[test]
fn pixels_before_the_drag_threshold_count() {
    let mut h = H::new();
    h.editor.set_route_amount(h.route, 0.1, true);
    h.frames(2);
    let start = h.amount();
    let at = h.knob().center();
    h.move_to(at);
    h.button(at, true);
    // Under egui's drag threshold: not yet a drag.
    h.move_to(at + egui::vec2(0.0, 3.0));
    h.move_to(at + egui::vec2(0.0, 30.0));
    h.move_to(at + egui::vec2(0.0, 60.0));
    h.button(at + egui::vec2(0.0, 60.0), false);
    // 150 points sweep the whole knob travel, -1..1: 60 points down is -0.8.
    let moved = h.amount() - start;
    assert!((moved + 0.8).abs() < 1e-4, "moved {moved}");
}

#[test]
fn a_double_click_resets_the_amount_to_its_default_in_one_undo_step() {
    let mut h = H::new();
    let default = h.amount();
    let end = h.press_and_drag(40.0);
    h.button(end, false);
    h.frames(30);
    let (dragged, steps) = (h.amount(), h.steps());
    assert_ne!(dragged, default);
    let at = h.knob().center();
    h.move_to(at);
    for _ in 0..2 {
        h.button(at, true);
        h.button(at, false);
    }
    h.frames(2);
    assert_eq!(h.amount(), default);
    assert_eq!(h.steps(), steps + 1);
    h.editor.undo();
    assert_eq!(h.amount(), dragged);
}

#[test]
fn a_knob_whose_route_is_deleted_mid_drag_ends_the_drag() {
    let mut h = H::new();
    let end = h.press_and_drag(30.0);
    h.editor.disconnect(h.route);
    let (state, steps) = (h.editor.state().clone(), h.steps());
    h.move_to(end + egui::vec2(0.0, 20.0));
    // Still pressed. A drag still held would take this Escape as its own and cancel the last
    // edit, the deletion; an ended one leaves it alone.
    h.escape();
    h.button(end + egui::vec2(0.0, 20.0), false);
    h.frames(2);
    assert_eq!(h.editor.state(), &state);
    assert_eq!(h.steps(), steps);
}

#[test]
fn the_knob_pulses_while_a_turned_macro_drives_its_amount() {
    let mut h = H::new();
    let mac = h.editor.add_module("macro", Vec2 { x: 24.0, y: 400.0 });
    h.editor
        .connect_cable_route(jack(mac, "m1"), h.route, "amount")
        .unwrap();
    h.frames(3);
    assert!(!h.ring(), "no pulse before the macro moves");
    let m1 = kabl_modules::builtins::MACRO_INFO.params[0].name;
    h.editor.set_param(mac, m1, 0.8);
    h.frames(2);
    assert_eq!(h.ui.macro_pulse_routes, vec![h.route]);
    assert!(h.ring(), "the face knob pulses");
}
