//! A composite face knob on a mapped control drags like every other knob: Escape restores
//! every target's start value with no undo step, the first pixels count, a double-click resets
//! it to its default, and a drag whose control is deleted lets go. The slider form still sets
//! the position it is pressed at.
use egui::{Event, Key, PointerButton, Pos2, RawInput, Rect};
use kabl_core::composite::{Curve, Mapping, Scale};
use kabl_core::{
    panel::{Kind, Panel, Placement},
    CompositeId, Exposure, ModuleId, PortRef,
};
use kabl_ui::{composites, routing, show, PatchEditor, UiState};

/// The default patch's filter.
const FILTER: ModuleId = 3;

fn lin(lo: f32, hi: f32) -> Scale {
    Scale {
        lo,
        hi,
        curve: Curve::Linear,
    }
}

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    t: f64,
    events: Vec<Event>,
    id: CompositeId,
    key: u64,
    env: ModuleId,
}

impl H {
    /// The envelope and filter as a composite with one control "Tone", 0-10, on cutoff
    /// 200-2000 Hz and decay 100-1000 ms, drawn as `kind` (`w` × `h` points) on its face, with
    /// stored default position `default`.
    fn new(kind: Kind, w: f32, h: f32, default: Option<f32>) -> Self {
        let mut e = PatchEditor::seed_from(&kabl_standalone::default_patch());
        let env = *e
            .state()
            .modules
            .iter()
            .find(|(_, m)| m.kind == "env.adsr")
            .unwrap()
            .0;
        let id = composites::encapsulate(&mut e, [env, FILTER].into(), Default::default(), "Voice")
            .unwrap();
        let mut c = e.state().composites[&id].clone();
        let key = c.next_interface;
        c.next_interface += 1;
        c.controls.insert(
            key,
            Exposure {
                label: "Tone".into(),
                target: PortRef::Param {
                    id: FILTER,
                    param: "cutoff_hz".into(),
                },
                also: vec![PortRef::Param {
                    id: env,
                    param: "decay_ms".into(),
                }],
                mapping: Some(Mapping {
                    display: lin(0.0, 10.0),
                    unit: String::new(),
                    scales: vec![lin(200.0, 2000.0), lin(100.0, 1000.0)],
                    default,
                }),
            },
        );
        let mut panel = Panel::default();
        panel.placements.insert(
            key,
            Placement {
                kind,
                x: 12.0,
                y: 72.0,
                width: w,
                height: h,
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
            id,
            key,
            env,
        };
        h.frames(3);
        h
    }

    fn knob() -> Self {
        H::new(Kind::Knob, 84.0, 110.0, None)
    }

    /// Drags the knob away, then double-clicks it. Returns (targets, undo steps) after the
    /// drag.
    fn drag_then_double_click(&mut self) -> ((f32, f32), usize) {
        self.set(0.9);
        let end = self.press_and_drag(40.0);
        self.button(end, false);
        self.frames(30);
        let dragged = (self.targets(), self.steps());
        let at = self.control().center();
        self.move_to(at);
        for _ in 0..2 {
            self.button(at, true);
            self.button(at, false);
        }
        self.frames(2);
        dragged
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
            // The frame's output is not inspected: the tests read the patch.
            drop(self.ctx.end_pass());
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

    /// Adds a second knob with the same first target, cutoff 1000-2000 Hz and decay 500-1000
    /// ms over 0-10, beside the first, and makes it the one the helpers press.
    fn twin(&mut self) {
        let mut c = self.editor.state().composites[&self.id].clone();
        let key = c.next_interface;
        c.next_interface += 1;
        let mut e = c.controls[&self.key].clone();
        e.label = "Twin".into();
        e.mapping.as_mut().unwrap().scales = vec![lin(1000.0, 2000.0), lin(500.0, 1000.0)];
        c.controls.insert(key, e);
        let panel = c.panel.as_mut().unwrap();
        let mut p = panel.placements[&self.key].clone();
        p.x += 100.0;
        panel.placements.insert(key, p);
        composites::set(&mut self.editor, self.id, c).unwrap();
        self.key = key;
        self.frames(3);
    }

    /// The control's whole placement on screen.
    fn control(&self) -> Rect {
        self.ui.hits[&format!("composite:{}:control:{}", self.id, self.key)]
    }

    fn value(&self, id: ModuleId, param: &str) -> f32 {
        let s = self.editor.state();
        let info = kabl_modules::registry::info_for(&s.modules[&id].kind).unwrap();
        let p = info.params.iter().find(|p| p.name == param).unwrap();
        routing::base_value(s, id, p)
    }

    /// (cutoff, decay).
    fn targets(&self) -> (f32, f32) {
        (
            self.value(FILTER, "cutoff_hz"),
            self.value(self.env, "decay_ms"),
        )
    }

    /// Moves the control to position `t` (0..1) as one undo step.
    fn set(&mut self, t: f32) {
        self.editor
            .set_param(FILTER, "cutoff_hz", 200.0 + 1800.0 * t);
        self.editor
            .set_param(self.env, "decay_ms", 100.0 + 900.0 * t);
        self.frames(2);
    }

    fn steps(&self) -> usize {
        self.editor.log().entries().len()
    }

    /// Presses the knob's centre and drags it down by `dy` points in 10-point moves.
    fn press_and_drag(&mut self, dy: f32) -> Pos2 {
        let at = self.control().center();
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
}

fn close(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05
}

#[test]
fn escape_mid_drag_restores_every_target_with_no_undo_step() {
    let mut h = H::knob();
    h.set(0.5);
    let (start, steps) = (h.targets(), h.steps());
    let end = h.press_and_drag(60.0);
    assert!(h.targets().0 < start.0 - 500.0, "the drag moved it");
    assert!(h.targets().1 < start.1 - 250.0, "both targets");
    h.escape();
    // Still held after Escape: further motion changes nothing.
    h.move_to(end + egui::vec2(0.0, 30.0));
    h.button(end + egui::vec2(0.0, 30.0), false);
    h.frames(2);
    assert_eq!(h.targets(), start);
    assert_eq!(h.steps(), steps, "a cancelled drag leaves no undo step");
}

#[test]
fn pixels_before_the_drag_threshold_count() {
    let mut h = H::knob();
    h.set(0.5);
    let steps = h.steps();
    let at = h.control().center();
    h.move_to(at);
    h.button(at, true);
    // Under egui's drag threshold: not yet a drag.
    h.move_to(at + egui::vec2(0.0, 3.0));
    h.move_to(at + egui::vec2(0.0, 30.0));
    h.move_to(at + egui::vec2(0.0, 60.0));
    h.button(at + egui::vec2(0.0, 60.0), false);
    h.frames(2);
    // 150 points sweep the whole mapping: 60 points down from 0.5 is 0.1.
    assert!(close(h.targets(), (380.0, 190.0)), "{:?}", h.targets());
    assert_eq!(h.steps(), steps + 1, "one undo step for the drag");
}

#[test]
fn a_press_without_motion_writes_nothing() {
    let mut h = H::knob();
    // Above the mapping: drawn pinned at the top, stored as it is.
    h.editor.set_param(FILTER, "cutoff_hz", 3000.0);
    h.frames(2);
    let (start, steps) = (h.targets(), h.steps());
    let at = h.control().center();
    h.move_to(at);
    h.button(at, true);
    // Past the drag threshold but sideways: the knob does not turn.
    h.move_to(at + egui::vec2(20.0, 0.0));
    h.button(at + egui::vec2(20.0, 0.0), false);
    h.frames(2);
    assert_eq!(h.targets(), start);
    assert_eq!(h.steps(), steps);
}

#[test]
fn a_knob_whose_control_is_deleted_mid_drag_ends_the_drag() {
    let mut h = H::knob();
    let end = h.press_and_drag(30.0);
    composites::remove_exposure(&mut h.editor, h.id, h.key, true).unwrap();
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
fn the_slider_sets_the_position_it_is_pressed_and_dragged_to() {
    let mut h = H::new(Kind::Slider, 60.0, 160.0, None);
    h.set(0.1);
    let steps = h.steps();
    let r = h.control();
    let z = r.height() / 160.0;
    // The track runs from 36 to 130 points below the placement's top, bottom up.
    let (top, bottom) = (r.top() + 36.0 * z, r.top() + 130.0 * z);
    let mid = Pos2::new(r.center().x, (top + bottom) / 2.0);
    h.move_to(mid);
    h.button(mid, true);
    h.button(mid, false);
    h.frames(2);
    assert!(close(h.targets(), (1100.0, 550.0)), "{:?}", h.targets());
    assert_eq!(h.steps(), steps + 1);
    // A drag follows the pointer, past the end pinned there: one more undo step.
    h.button(mid, true);
    for y in [mid.y - 20.0, mid.y - 40.0, top - 20.0] {
        h.move_to(Pos2::new(mid.x, y));
    }
    h.button(Pos2::new(mid.x, top - 20.0), false);
    h.frames(2);
    assert!(close(h.targets(), (2000.0, 1000.0)), "{:?}", h.targets());
    assert_eq!(h.steps(), steps + 2);
}

#[test]
fn a_double_click_resets_to_the_stored_default_in_one_undo_step() {
    let mut h = H::new(Kind::Knob, 84.0, 110.0, Some(0.25));
    let (dragged, steps) = h.drag_then_double_click();
    assert!(close(h.targets(), (650.0, 325.0)), "{:?}", h.targets());
    assert_eq!(h.steps(), steps + 1);
    h.editor.undo();
    assert_eq!(h.targets(), dragged);
}

#[test]
fn a_stored_default_outside_the_range_is_clamped() {
    let mut h = H::new(Kind::Knob, 84.0, 110.0, Some(2.0));
    h.drag_then_double_click();
    assert!(close(h.targets(), (2000.0, 1000.0)), "{:?}", h.targets());
}

#[test]
fn without_a_stored_default_a_double_click_maps_the_first_targets_default_back() {
    let mut h = H::knob();
    let kind = &h.editor.state().modules[&FILTER].kind;
    let info = kabl_modules::registry::info_for(kind).unwrap();
    let cutoff = info.params.iter().find(|p| p.name == "cutoff_hz").unwrap();
    let t = ((cutoff.default - 200.0) / 1800.0).clamp(0.0, 1.0);
    let (dragged, steps) = h.drag_then_double_click();
    let want = (200.0 + 1800.0 * t, 100.0 + 900.0 * t);
    assert!(!close(dragged, want), "the drag moved it away");
    assert!(close(h.targets(), want), "{:?} want {want:?}", h.targets());
    assert_eq!(h.steps(), steps + 1);
}

#[test]
fn a_drag_on_the_second_of_two_controls_on_one_target_writes_through_its_own_scales() {
    let mut h = H::knob();
    h.twin();
    // Cutoff 1500 Hz is the twin's middle (and the first control's 0.72).
    h.editor.set_param(FILTER, "cutoff_hz", 1500.0);
    h.editor.set_param(h.env, "decay_ms", 750.0);
    h.frames(2);
    let end = h.press_and_drag(30.0);
    h.button(end, false);
    h.frames(2);
    // 30 points down from 0.5 is 0.3 on the twin's scales.
    assert!(close(h.targets(), (1300.0, 650.0)), "{:?}", h.targets());
}

#[test]
fn deleting_the_dragged_one_of_two_controls_on_one_target_ends_the_drag() {
    let mut h = H::knob();
    h.twin();
    let end = h.press_and_drag(30.0);
    composites::remove_exposure(&mut h.editor, h.id, h.key, true).unwrap();
    let (state, steps) = (h.editor.state().clone(), h.steps());
    h.move_to(end + egui::vec2(0.0, 20.0));
    // The other control on the same target still exists: the grab must still let go.
    h.escape();
    h.button(end + egui::vec2(0.0, 20.0), false);
    h.frames(2);
    assert_eq!(h.editor.state(), &state);
    assert_eq!(h.steps(), steps);
}

#[test]
fn a_double_click_resets_when_only_a_later_target_is_off_its_default() {
    let mut h = H::new(Kind::Knob, 84.0, 110.0, Some(0.25));
    // The first target sits at the default position; decay does not.
    h.editor.set_param(FILTER, "cutoff_hz", 650.0);
    h.editor.set_param(h.env, "decay_ms", 900.0);
    h.frames(2);
    let steps = h.steps();
    let at = h.control().center();
    h.move_to(at);
    for _ in 0..2 {
        h.button(at, true);
        h.button(at, false);
    }
    h.frames(2);
    assert!(close(h.targets(), (650.0, 325.0)), "{:?}", h.targets());
    assert_eq!(h.steps(), steps + 1);
}
