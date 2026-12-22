//! A hand on Shape's line: the drag on its panel, through real pointer events and `show`, up to
//! the commands it asks for, and what the audio thread gets of them behind a compile and a full
//! queue.

use std::sync::Arc;

use assert_no_alloc::{assert_no_alloc, AllocDisabler};
use basedrop::Collector;
use egui::{pos2, vec2, Event, PointerButton, Pos2, RawInput, Rect, Vec2};
use kabl_core::ModuleId;
use kabl_engine::graph::BLOCK;
use kabl_engine::patch_engine::{Command, PatchEngine};
use kabl_engine::runtime::{Feedback, ToAudio};
use kabl_modules::module::Push;
use kabl_ui::control::{self, Delivery};
use kabl_ui::{show, PatchEditor, UiState};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

const SIZE: Vec2 = vec2(1440.0, 900.0);

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    shape: ModuleId,
    events: Vec<Event>,
    pointer: Pos2,
    t: f64,
}

impl H {
    /// A lone Shape in the middle of the rack, large enough to show its line in full.
    fn new() -> H {
        let mut editor = PatchEditor::seed_from(&Default::default());
        let shape = editor.add_module("shape", kabl_core::Vec2 { x: 300.0, y: 0.0 });
        editor.take_dirty();
        let mut h = H {
            ctx: egui::Context::default(),
            editor,
            ui: UiState::default(),
            shape,
            events: Vec::new(),
            pointer: Pos2::ZERO,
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
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
                time: Some(self.t),
                events: std::mem::take(&mut self.events),
                ..Default::default()
            };
            self.t += 1.0 / 60.0;
            self.ctx.begin_pass(raw);
            let mut root = egui::Ui::new(
                self.ctx.clone(),
                egui::Id::new("root"),
                egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, SIZE)),
            );
            show(&mut self.editor, &mut self.ui, &mut root);
            let _ = self.ctx.end_pass();
        }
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
            modifiers: Default::default(),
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

    /// Where the line is drawn, on screen.
    fn line(&self) -> Rect {
        self.ui.hits[&format!("shape-line:{}", self.shape)]
    }

    /// Where the line has its point `i` when that is at `y`.
    fn point(&self, i: usize, y: f32) -> Pos2 {
        let line = self.line();
        pos2(
            line.left() + line.width() * i as f32 / 128.0,
            line.center().y - line.height() * 0.5 * y,
        )
    }

    /// Every push asked for since the last call, all of them for the Shape.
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

    /// Presses on the middle of the line and pulls it up; the pushes so far are taken.
    fn hold(&mut self) {
        self.press(self.point(64, 0.0));
        self.move_to(self.point(64, 0.5));
        let sent = self.sent();
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert!(sent.iter().all(Option::is_some));
    }

    /// The held hand has let go, exactly once, and does not come back while the button is down.
    fn assert_let_go(&mut self) {
        assert_eq!(self.sent(), [None]);
        self.move_to(self.pointer + vec2(3.0, 3.0));
        self.move_to(self.pointer - vec2(5.0, 5.0));
        assert_eq!(self.sent(), []);
        self.release();
        assert_eq!(self.sent(), []);
    }

    fn place(&self) -> kabl_core::Vec2 {
        self.editor.state().modules[&self.shape].pos
    }
}

#[test]
fn a_drag_on_the_line_pushes_it_where_the_pointer_is() {
    let mut h = H::new();
    // The drag selects it, which must not move the line from under the hand.
    h.ui.selected_module = None;
    h.frames(20);
    let log = format!("{:?}", h.editor.log());
    let place = h.place();
    let path = [(20, 0.0), (20, 0.8), (64, -0.5), (127, 1.0), (0, -1.0)];
    h.press(h.point(path[0].0, path[0].1));
    for (i, y) in &path[1..] {
        h.move_to(h.point(*i, *y));
    }
    h.frames(5);
    // Outside the rectangle the hand stays at its edge.
    h.move_to(h.line().right_top() + vec2(200.0, -300.0));
    h.release();
    let sent = h.sent();
    let (last, held) = sent.split_last().unwrap();
    assert_eq!(*last, None);
    assert_eq!(held.len(), path.len() + 1, "one push per change: {sent:?}");
    for (push, (i, y)) in held.iter().zip(path.into_iter().chain([(128, 1.0)])) {
        let push = push.expect("held");
        assert!((push.place - i as f32 / 128.0).abs() < 1.0 / 128.0);
        assert!((push.height - y).abs() < 0.02, "{} at {y}", push.height);
    }
    let after = h.place();
    assert_eq!((after.x, after.y), (place.x, place.y));
    assert_eq!(format!("{:?}", h.editor.log()), log);
    assert!(!h.editor.is_dirty());
}

#[test]
fn a_drag_beside_the_line_moves_the_module() {
    let mut h = H::new();
    let place = h.place();
    let face = h.ui.hits[&format!("module:{}", h.shape)];
    let from = pos2(face.center().x, h.line().bottom() + 12.0);
    assert!(face.contains(from));
    h.press(from);
    for i in 1..=6 {
        h.move_to(from + vec2(50.0, 0.0) * i as f32);
    }
    h.release();
    h.frames(2);
    assert_ne!(h.place().x, place.x);
    assert_eq!(h.sent(), []);
}

#[test]
fn a_click_selects_and_a_right_click_does_not_push() {
    let mut h = H::new();
    h.ui.selected_module = None;
    h.press(h.point(64, 0.5));
    h.release();
    assert_eq!(h.ui.selected_module, Some(h.shape));
    assert_eq!(h.sent().last(), Some(&None));

    h.button(PointerButton::Secondary, true);
    h.button(PointerButton::Secondary, false);
    h.frames(2);
    assert_eq!(h.sent(), []);
    assert!(egui::Popup::is_any_open(&h.ctx), "the module's menu");
}

#[test]
fn deleting_the_module_lets_go() {
    let mut h = H::new();
    h.hold();
    h.editor.remove_module(h.shape);
    h.frames(1);
    h.assert_let_go();
}

/// The new patch has a Shape with the same id under the pointer; the hand does not jump to it.
#[test]
fn loading_a_patch_lets_go() {
    let mut h = H::new();
    h.hold();
    h.editor = PatchEditor::from_log(h.editor.log().clone());
    h.frames(1);
    h.assert_let_go();
}

#[test]
fn a_window_that_loses_the_focus_lets_go() {
    let mut h = H::new();
    h.hold();
    h.events.push(Event::WindowFocused(false));
    h.frames(1);
    h.assert_let_go();
}

/// X11 and others report the pointer gone when it leaves the window with the button down.
#[test]
fn a_pointer_that_leaves_the_window_still_holds() {
    let mut h = H::new();
    h.hold();
    h.move_to(pos2(h.point(64, 0.0).x, -1.0));
    let sent = h.sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].unwrap().height, 1.0);
    h.events.push(Event::PointerGone);
    h.frames(10);
    assert_eq!(h.sent(), [], "held where it was");

    // Back with the button still down.
    let place = h.place();
    h.move_to(h.point(20, -0.5));
    h.frames(2);
    let sent = h.sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    let push = sent[0].expect("held");
    assert!((push.place - 20.0 / 128.0).abs() < 1.0 / 128.0);
    assert!((push.height + 0.5).abs() < 0.02);

    // The button goes up outside.
    h.events.push(Event::PointerGone);
    h.frames(2);
    assert_eq!(h.sent(), []);
    h.pointer = pos2(-20.0, -20.0);
    h.release();
    assert_eq!(h.sent(), [None]);
    h.move_to(h.point(64, 0.5));
    assert_eq!(h.sent(), []);
    assert_eq!((h.place().x, h.place().y), (place.x, place.y));
}

#[test]
fn a_wheel_pan_lets_go() {
    let mut h = H::new();
    h.hold();
    let line = h.line();
    h.events.push(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -30.0),
        phase: egui::TouchPhase::Move,
        modifiers: Default::default(),
    });
    h.frames(20);
    assert_ne!(h.line(), line, "the rack moved");
    assert!(h.ui.rack_canvas().intersects(h.line()));
    h.assert_let_go();
    // A new press holds it where it is now.
    h.hold();
}

#[test]
fn a_line_that_is_no_longer_drawn_lets_go() {
    for gone in [
        (|h| h.ui.pan.y += 5000.0) as fn(&mut H),
        |h| h.ui.zoom = 0.6,
        |h| h.ui.zoom = 0.4,
    ] {
        let mut h = H::new();
        h.hold();
        gone(&mut h);
        h.frames(1);
        h.assert_let_go();
    }
}

#[test]
fn a_small_face_takes_no_push() {
    for zoom in [0.6, 0.4] {
        let mut h = H::new();
        h.ui.zoom = zoom;
        h.frames(2);
        assert!(!h.ui.hits.keys().any(|k| k.starts_with("shape-line:")));
        h.press(h.ui.hits[&format!("module:{}", h.shape)].center());
        h.move_to(h.pointer + vec2(0.0, 4.0));
        h.release();
        assert_eq!(h.sent(), []);
    }
}

/// The app's pieces with the audio callback run by hand: every message passes through `relay`,
/// which keeps the pushes.
struct Audio {
    d: Delivery,
    engine: PatchEngine,
    from_ui: rtrb::Consumer<ToAudio>,
    relay: rtrb::Producer<ToAudio>,
    rx: rtrb::Consumer<ToAudio>,
    fb: Arc<Feedback>,
    pushes: Vec<Option<Push>>,
    _collector: Collector,
}

impl Audio {
    fn new(h: &H) -> Audio {
        let collector = Collector::new();
        let state = h.editor.state();
        let mut engine = PatchEngine::new(&collector.handle(), state, 48000.0, 8).unwrap();
        engine.active_mut().rev = 1;
        engine.active_mut().generation = 1;
        let (tx, from_ui) = rtrb::RingBuffer::new(control::QUEUE);
        let (relay, rx) = rtrb::RingBuffer::new(control::QUEUE);
        let fb = Arc::new(Feedback::default());
        let mut d = Delivery::new(
            Some(tx),
            collector.handle(),
            fb.clone(),
            48000.0,
            8,
            Some(state),
        );
        d.async_compile = true;
        d.compile_delay_ms = 50;
        Audio {
            d,
            engine,
            from_ui,
            relay,
            rx,
            fb,
            pushes: Vec::new(),
            _collector: collector,
        }
    }

    fn callback(&mut self) {
        while let Ok(message) = self.from_ui.pop() {
            if let ToAudio::Command(Command::Push { at, .. }) = &message {
                self.pushes.push(*at);
            }
            assert!(self.relay.push(message).is_ok());
        }
        let (engine, rx, fb) = (&mut self.engine, &mut self.rx, &self.fb);
        assert_no_alloc(|| {
            engine.drain(rx, control::QUEUE, fb);
            let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
            engine.process_block(&mut l, &mut r);
        });
    }
}

#[test]
fn the_release_arrives_behind_a_compile_and_a_full_queue() {
    let mut h = H::new();
    let mut a = Audio::new(&h);
    h.hold();
    // The audio thread takes nothing: the queue fills, then the commands waiting for it.
    while a.d.command(Command::PreviewStop) {
        a.d.flush();
    }
    // A compile starts, so not even a free queue is written to.
    h.editor
        .add_module("lfo", kabl_core::Vec2 { x: 900.0, y: 0.0 });
    control::deliver(&mut h.editor, &mut h.ui, &mut a.d);
    assert_eq!(a.d.waiting(), control::MAX_HELD_ACTIONS + 1);
    for i in 0..250 {
        h.move_to(h.point(i % 128, (i as f32 * 0.1).sin()));
        control::deliver(&mut h.editor, &mut h.ui, &mut a.d);
    }
    h.release();
    control::deliver(&mut h.editor, &mut h.ui, &mut a.d);
    while a.d.waiting() > 0 {
        a.callback();
        std::thread::sleep(std::time::Duration::from_millis(1));
        a.d.flush();
    }
    a.callback();
    assert_eq!(a.pushes.last(), Some(&None), "{:?}", a.pushes);
}

/// Nothing is drawn any more, but the control thread still delivers.
#[test]
fn a_window_closed_during_a_drag_lets_go() {
    let mut h = H::new();
    let mut a = Audio::new(&h);
    h.hold();
    control::deliver(&mut h.editor, &mut h.ui, &mut a.d);
    a.callback();
    assert_eq!(a.pushes, [], "held");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    control::deliver(&mut h.editor, &mut h.ui, &mut a.d);
    a.callback();
    assert_eq!(a.pushes, [None]);
}
