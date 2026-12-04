//! "Rename for DAW…" from a control's right-click menu: the name field, and the cap on what
//! it confirms.
use egui::{Event, Key, PointerButton, Pos2, RawInput, Rect};
use kabl_ui::{daw_name, show, PatchEditor, UiState};

/// The default patch's filter and its cutoff knob.
const FILTER: u64 = 3;
const KNOB: &str = "knob:3.cutoff_hz";
const SIZE: egui::Vec2 = egui::vec2(1440.0, 900.0);

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    t: f64,
    events: Vec<Event>,
}

impl H {
    fn new() -> Self {
        let mut h = H {
            ctx: egui::Context::default(),
            editor: PatchEditor::seed_from(&kabl_standalone::default_patch()),
            ui: UiState::default(),
            t: 0.0,
            events: Vec::new(),
        };
        h.frames(3);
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
            drop(self.ctx.end_pass());
        }
    }

    fn hit(&self, key: &str) -> Rect {
        *self
            .ui
            .hits
            .get(key)
            .unwrap_or_else(|| panic!("no hit rect {key}"))
    }

    fn press(&mut self, key: &str, button: PointerButton) {
        let p = self.hit(key).center();
        self.events.push(Event::PointerMoved(p));
        self.frames(1);
        for pressed in [true, false] {
            self.events.push(Event::PointerButton {
                pos: p,
                button,
                pressed,
                modifiers: Default::default(),
            });
            self.frames(1);
        }
        self.frames(2);
    }

    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Default::default(),
            });
        }
        self.frames(2);
    }

    /// Right-clicks the cutoff knob, picks "Rename for DAW…" and types `text` into the field.
    fn type_name(&mut self, text: &str) {
        self.ui.hits.remove("menu:daw-rename");
        self.press(KNOB, PointerButton::Secondary);
        self.press("menu:daw-rename", PointerButton::Primary);
        assert!(
            self.ui.hits.contains_key("menu:daw-name"),
            "the field opens"
        );
        self.events.push(Event::Text(text.into()));
        self.frames(2);
    }

    fn name(&self) -> Option<&str> {
        daw_name::name(self.editor.state(), FILTER, "cutoff_hz")
    }
}

#[test]
fn a_name_within_the_cap_is_confirmed_with_rename_or_enter() {
    let mut h = H::new();
    h.type_name("Bass cut");
    h.press("menu:daw-rename-ok", PointerButton::Primary);
    assert_eq!(h.name(), Some("Bass cut"));

    let mut h = H::new();
    h.type_name("Bass cut");
    h.key(Key::Enter);
    assert_eq!(h.name(), Some("Bass cut"));
    assert!(h.editor.can_undo());
    h.editor.undo();
    assert_eq!(h.name(), None, "the rename is one undo step");
}

#[test]
fn a_name_over_the_cap_cannot_be_confirmed() {
    let mut h = H::new();
    h.type_name(&"n".repeat(daw_name::MAX + 1));
    h.press("menu:daw-rename-ok", PointerButton::Primary);
    assert_eq!(h.name(), None);
    h.key(Key::Enter);
    assert_eq!(h.name(), None);
    assert!(
        h.ui.hits.contains_key("menu:daw-name"),
        "the field stays open"
    );
}

#[test]
fn a_stepped_control_offers_no_rename() {
    let mut h = H::new();
    h.ui.hits.remove("menu:daw-rename");
    h.press("knob:2.waveform", PointerButton::Secondary);
    assert!(!h.ui.hits.contains_key("menu:daw-rename"));
}
