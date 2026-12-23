//! The rack `show` draws lays out part cards and macro jacks from the whole document, as
//! `rack::layout` does: a part's card is as wide as its knobs need, and a cabled macro output
//! that is off the face has its jack.

use std::collections::BTreeSet;

use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::sound_ref::{SoundRef, SOUND_KIND};
use kabl_core::{CableId, ModuleId, Op, PortRef, Vec2};
use kabl_ui::{composites, rack, show, PatchEditor, UiState};

const AFTERGLOW: &str = "factory:presets/afterglow";
const NARROW: f32 = 6.0 * rack::UNIT;

struct Rack {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    events: Vec<Event>,
    t: f64,
}

impl Rack {
    fn new(editor: PatchEditor) -> Self {
        let mut r = Rack {
            ctx: egui::Context::default(),
            editor,
            ui: UiState::default(),
            events: Vec::new(),
            t: 0.0,
        };
        r.settle();
        r
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame();
        }
    }

    fn frame(&mut self) {
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(4000.0, 2400.0));
        self.t += 1.0 / 60.0;
        self.ctx.begin_pass(RawInput {
            screen_rect: Some(screen),
            time: Some(self.t),
            events: std::mem::take(&mut self.events),
            ..Default::default()
        });
        let mut root = egui::Ui::new(
            self.ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        show(&mut self.editor, &mut self.ui, &mut root);
        drop(self.ctx.end_pass());
    }

    fn has(&self, key: &str) -> bool {
        self.ui.hits.contains_key(key)
    }

    fn click(&mut self, key: &str) {
        let pos = self.ui.hits[key].center();
        for pressed in [true, false] {
            self.events = vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ];
            self.frame();
        }
        self.settle();
    }

    /// The drawn face of module `id`, in screen px.
    fn face(&self, id: ModuleId) -> Rect {
        self.ui.hits[&format!("module:{id}")]
    }

    /// The drawn width of module `id`'s face, in world units.
    fn width(&self, id: ModuleId) -> f32 {
        self.face(id).width() / self.ui.zoom
    }

    /// The width `rack::layout` gives module `id` for the full document.
    fn full_width(&self, id: ModuleId) -> f32 {
        let lay = rack::layout(self.editor.state(), &rack::View::default());
        lay.get(id).unwrap().face.width()
    }

    fn assert_full_width(&self, id: ModuleId) {
        let (drawn, full) = (self.width(id), self.full_width(id));
        assert!(
            (drawn - full).abs() < 0.1,
            "module {id} is {drawn} wide, not {full}"
        );
    }
}

fn jack(id: ModuleId, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

fn at(x: f32) -> Vec2 {
    Vec2 { x, y: rack::ROW_Y0 }
}

/// Adds a part that refers to `preset` at `x` in the first row.
fn add_part(e: &mut PatchEditor, preset: &str, x: f32) -> ModuleId {
    let id = e.add_module(SOUND_KIND, at(x));
    let value = Some(SoundRef {
        preset: preset.into(),
        hash: String::new(),
        name: "Part".into(),
    });
    e.edit(vec![Op::SetSound { id, value }]);
    id
}

#[test]
fn part_cards_are_as_wide_as_their_knobs_need_and_do_not_overlap() {
    let mut e = PatchEditor::new();
    // Stored edge to edge at the narrowest width.
    let slot = |k: usize| rack::RACK_X + k as f32 * NARROW;
    let first = add_part(&mut e, AFTERGLOW, slot(0));
    let second = add_part(&mut e, AFTERGLOW, slot(1));
    let missing = add_part(&mut e, "factory:presets/no-such-sound", slot(2));
    let out = e.add_module("out", at(slot(3)));
    let stored = e.state().clone();
    let mut r = Rack::new(e);
    assert!(r.full_width(first) > NARROW, "Afterglow has several knobs");
    for zoom in [0.4, 0.58, 1.0, 1.5] {
        r.ui.zoom = zoom;
        r.settle();
        assert_eq!(r.ui.zoom, zoom);
        for id in [first, second, missing] {
            r.assert_full_width(id);
        }
        assert!((r.width(missing) - NARROW).abs() < 0.1);
        for pair in [first, second, missing, out].windows(2) {
            let (a, b) = (r.face(pair[0]), r.face(pair[1]));
            assert!(a.right() <= b.left() + 0.1, "{pair:?} overlap at {zoom}");
        }
    }
    assert_eq!(r.editor.state(), &stored);
}

#[test]
fn a_part_in_a_composite_has_its_width_inside_and_is_hidden_outside() {
    let mut e = PatchEditor::new();
    let part = add_part(&mut e, AFTERGLOW, rack::RACK_X);
    let mixer = e.add_module("mixer", at(600.0));
    e.connect(jack(part, "out"), jack(mixer, "in1"));
    let id =
        composites::encapsulate(&mut e, BTreeSet::from([part]), BTreeSet::new(), "Group").unwrap();
    let mut r = Rack::new(e);
    assert!(r.has(&format!("composite:{id}:body")));
    assert!(!r.has(&format!("module:{part}")));

    r.click(&format!("composite:{id}:open"));
    assert!(r.full_width(part) > NARROW);
    r.assert_full_width(part);
    assert!(!r.has(&format!("module:{mixer}")));
}

/// A macro with only `m1` on its face, whose output `m5` is cabled to a mixer.
fn off_face_macro() -> (PatchEditor, ModuleId, ModuleId, CableId) {
    let mut e = PatchEditor::new();
    let m = e.add_module("macro", at(rack::RACK_X));
    let mixer = e.add_module("mixer", at(600.0));
    let info = kabl_modules::registry::info_for("macro").unwrap();
    let face: Vec<bool> = info.params.iter().map(|p| p.name == "m1").collect();
    e.set_primary(m, &face);
    let cable = e.connect(jack(m, "m5"), jack(mixer, "in1"));
    (e, m, mixer, cable)
}

#[test]
fn a_cabled_macro_output_off_the_face_has_a_jack_and_its_cable() {
    let (e, m, _, cable) = off_face_macro();
    let r = Rack::new(e);
    assert!(r.has(&format!("out:{m}.m1")));
    assert!(r.has(&format!("out:{m}.m5")), "no jack");
    assert!(r.has(&format!("cable:{cable}")), "no cable");
    // Neither on the face nor cabled.
    assert!(!r.has(&format!("out:{m}.m6")));
}

#[test]
fn a_cable_out_of_a_composite_adds_only_the_jack_of_the_shown_macro() {
    let (mut e, m, mixer, _) = off_face_macro();
    let id =
        composites::encapsulate(&mut e, BTreeSet::from([m]), BTreeSet::new(), "Group").unwrap();
    let mut r = Rack::new(e);
    assert!(r.has(&format!("module:{mixer}")));
    assert!(!r.has(&format!("module:{m}")));

    r.click(&format!("composite:{id}:open"));
    assert!(r.has(&format!("out:{m}.m5")), "no jack");
    assert!(!r.has(&format!("module:{mixer}")));
}
