//! Shape in the Add list: picked by name and wired with the pointer, it stands in the patch, plays
//! and is saved under the number that V1 refuses.

use basedrop::Collector;
use egui::{Event, PointerButton, Pos2, RawInput, Rect, Vec2};
use kabl_core::{ModuleId, PortRef};
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::KeyEvent;
use kabl_engine::patch_engine::PatchEngine;
use kabl_ui::{library, show, PatchEditor, UiState};

const SIZE: Vec2 = Vec2::new(1440.0, 900.0);

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    events: Vec<Event>,
    pointer: Pos2,
    t: f64,
}

impl H {
    fn new(editor: PatchEditor) -> H {
        let mut h = H {
            ctx: egui::Context::default(),
            editor,
            ui: UiState::default(),
            events: Vec::new(),
            pointer: Pos2::ZERO,
            t: 0.0,
        };
        h.frames(3);
        h
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            let screen = Rect::from_min_size(Pos2::ZERO, SIZE);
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
            let _ = self.ctx.end_pass();
        }
    }

    fn at(&self, key: &str) -> Pos2 {
        let hit = self.ui.hits.get(key);
        hit.unwrap_or_else(|| panic!("no hit target {key}"))
            .center()
    }

    fn move_to(&mut self, p: Pos2) {
        self.pointer = p;
        self.events.push(Event::PointerMoved(p));
        self.frames(1);
    }

    fn button(&mut self, pressed: bool) {
        self.events.push(Event::PointerButton {
            pos: self.pointer,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        });
        self.frames(1);
    }

    fn click(&mut self, key: &str) {
        self.move_to(self.at(key));
        self.button(true);
        self.button(false);
        self.frames(3);
    }

    /// Drags a cable from one jack to another.
    fn wire(&mut self, from: (ModuleId, &str), to: (ModuleId, &str)) {
        let a = self.at(&format!("out:{}.{}", from.0, from.1));
        let b = self.at(&format!("in:{}.{}", to.0, to.1));
        self.move_to(a);
        self.button(true);
        for i in 1..=6 {
            self.move_to(a + (b - a) * i as f32 / 6.0);
        }
        self.button(false);
        self.frames(2);
    }
}

/// How loud a held note is, once its attack is over.
fn loudness(editor: &PatchEditor) -> f32 {
    let collector = Collector::new();
    let mut engine =
        PatchEngine::new(&collector.handle(), editor.state(), 48_000.0, 4).expect("compiles");
    engine.key(KeyEvent::On {
        note: 57,
        velocity: 100,
    });
    let (mut l, mut r, mut sum) = ([0.0; BLOCK], [0.0; BLOCK], 0.0);
    for block in 0..400 {
        engine.process_block(&mut l, &mut r);
        if block >= 200 {
            sum += l.iter().map(|x| x * x).sum::<f32>();
        }
    }
    (sum / (200 * BLOCK) as f32).sqrt()
}

#[test]
fn shape_is_picked_by_name_wired_and_heard() {
    // A voice that lacks its oscillator.
    let mut editor = PatchEditor::seed_from(&Default::default());
    let [midi, env, vca, out] = [
        ("midi.in", 0.0),
        ("env.adsr", 240.0),
        ("vca", 480.0),
        ("out", 720.0),
    ]
    .map(|(kind, x)| editor.add_module(kind, kabl_core::Vec2 { x, y: 0.0 }));
    let port = |id, port: &str| PortRef::Module {
        id,
        port: port.into(),
    };
    editor.connect(port(midi, "gate"), port(env, "gate"));
    editor.connect(port(env, "out"), port(vca, "cv"));
    editor.connect(port(vca, "out"), port(out, "in"));
    assert_eq!(loudness(&editor), 0.0, "nothing to hear yet");

    let mut h = H::new(editor);
    h.click("add-menu");
    h.events.push(Event::Text("Shape".into()));
    h.frames(2);
    h.click("add:shape");
    let shapes = |h: &H| -> Vec<ModuleId> {
        let modules = h.editor.state().modules.iter();
        modules
            .filter(|(_, m)| m.kind == "shape")
            .map(|(&id, _)| id)
            .collect()
    };
    let [shape] = shapes(&h)[..] else {
        panic!("one Shape, not {:?}", shapes(&h));
    };

    h.click("zoom:fit");
    h.frames(30);
    h.wire((midi, "pitch"), (shape, "pitch"));
    h.wire((midi, "gate"), (shape, "gate"));
    h.wire((shape, "out"), (vca, "in"));
    for (from, to) in [
        (port(midi, "pitch"), port(shape, "pitch")),
        (port(midi, "gate"), port(shape, "gate")),
        (port(shape, "out"), port(vca, "in")),
    ] {
        let mut cables = h.editor.state().cables.values();
        assert!(
            cables.any(|c| c.from == from && c.to == to),
            "{from:?} to {to:?}"
        );
    }
    let level = loudness(&h.editor);
    assert!(level > 0.01, "a held note is heard: {level}");

    // Save, open, save again: the number stands in the header after "KABL" and the container's.
    let dir = tempfile::tempdir().unwrap();
    let path = library::save_patch(&dir.path().join("mine"), h.editor.log()).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes[14..16], [100, 0]);
    let back = kabl_core::format::load_kabl(&path).unwrap();
    assert_eq!(back.state(), h.editor.state());
}

#[test]
fn both_crates_name_the_picture_the_same() {
    assert_eq!(
        kabl_core::planes::PICTURE_PREFIX,
        kabl_modules::code::PICTURE_PREFIX
    );
}
