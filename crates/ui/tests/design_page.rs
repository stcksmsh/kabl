//! The composite design page: entry points, snapped drags, refused drops, draft history,
//! Apply, and the questions it asks before dropping a draft.
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::{
    panel::{Kind, Panel, Placement},
    CompositeId, PortRef,
};
use kabl_ui::{composites, design_page::Page, show, PatchEditor, UiState};

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    t: f64,
    events: Vec<Event>,
    /// The filter as a composite with no panel, and the oscillator as one with an authored face.
    plain: CompositeId,
    authored: CompositeId,
    /// What the last frame painted.
    shapes: Vec<egui::epaint::ClippedShape>,
}

fn param(id: u64, param: &str) -> PortRef {
    PortRef::Param {
        id,
        param: param.into(),
    }
}

fn port(id: u64, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

impl H {
    fn new() -> Self {
        let mut e = PatchEditor::seed_from(&kabl_standalone::default_patch());
        let plain =
            composites::encapsulate(&mut e, [3].into(), Default::default(), "Voice").unwrap();
        for (target, control) in [
            (param(3, "cutoff_hz"), true),
            (port(3, "in"), false),
            (port(3, "lp"), false),
        ] {
            composites::add_exposure(&mut e, plain, target, control).unwrap();
        }
        let authored =
            composites::encapsulate(&mut e, [2].into(), Default::default(), "Osc").unwrap();
        composites::add_exposure(&mut e, authored, param(2, "base_hz"), true).unwrap();
        let mut c = e.state().composites[&authored].clone();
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
        composites::set(&mut e, authored, c).unwrap();
        let mut h = H {
            ctx: egui::Context::default(),
            editor: e,
            ui: UiState::default(),
            t: 0.0,
            events: Vec::new(),
            plain,
            authored,
            shapes: Vec::new(),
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
            self.shapes = self.ctx.end_pass().shapes;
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

    fn click(&mut self, key: &str) {
        let p = self.hit(key).center();
        self.events.push(Event::PointerMoved(p));
        self.frames(1);
        self.button(p, true);
        self.button(p, false);
        self.frames(2);
    }

    /// Presses at `from` and releases at `from + d` (screen points), moving in steps.
    fn drag(&mut self, from: Pos2, d: egui::Vec2) {
        self.events.push(Event::PointerMoved(from));
        self.frames(1);
        self.button(from, true);
        for i in 1..=8 {
            self.events
                .push(Event::PointerMoved(from + d * (i as f32 / 8.0)));
            self.frames(1);
        }
        self.button(from + d, false);
        self.frames(2);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
        self.frames(2);
    }

    fn hit(&self, key: &str) -> Rect {
        *self
            .ui
            .hits
            .get(key)
            .unwrap_or_else(|| panic!("no hit rect {key}"))
    }

    fn page(&self) -> &Page {
        self.ui
            .panels
            .page
            .as_ref()
            .expect("the design page is open")
    }

    fn open(&mut self, id: CompositeId) {
        let c = self.editor.state().composites[&id].clone();
        kabl_ui::panels::open(&mut self.ui, id, &c);
        self.frames(2);
    }

    /// Exposure keys of `id`: controls, then ports.
    fn keys(&self, id: CompositeId) -> Vec<u64> {
        let c = &self.editor.state().composites[&id];
        c.controls.keys().chain(c.ports.keys()).copied().collect()
    }

    fn placed(&self, key: u64) -> [f32; 4] {
        let p = &self.page().draft.panel.placements[&key];
        [p.x, p.y, p.width, p.height]
    }

    /// Screen points per rack point on the canvas.
    fn zoom(&self, key: u64) -> f32 {
        self.hit(&format!("design:el:{key}")).width() / self.placed(key)[2]
    }

    /// The screen point of rack point `at`, measured from placed element `by`.
    fn screen(&self, by: u64, at: Pos2) -> Pos2 {
        let [x, y, ..] = self.placed(by);
        self.hit(&format!("design:el:{by}")).min + (at - egui::pos2(x, y)) * self.zoom(by)
    }

    /// Presses at `from` and moves to `to` in steps, the button still down.
    fn hold(&mut self, from: Pos2, to: Pos2) {
        self.events.push(Event::PointerMoved(from));
        self.frames(1);
        self.button(from, true);
        for i in 1..=8 {
            self.events
                .push(Event::PointerMoved(from + (to - from) * (i as f32 / 8.0)));
            self.frames(1);
        }
    }

    /// The plain composite's page with its last jack placed by a click; returns the knob and
    /// that jack.
    fn with_jack() -> (Self, u64, u64) {
        let mut h = H::new();
        h.open(h.plain);
        let keys = h.keys(h.plain);
        h.click(&format!("design:palette:{}", keys[2]));
        (h, keys[0], keys[2])
    }
}

#[test]
fn every_edit_face_entry_opens_the_page_for_its_composite() {
    let mut h = H::new();
    for id in [h.plain, h.authored] {
        h.click(&format!("composite:{id}:design"));
        assert_eq!(h.page().id, id, "rack face of #{id}");
        h.click("design:close");
        assert!(h.ui.panels.page.is_none());
    }
    h.ui.composites.panel = true;
    h.frames(2);
    for id in [h.plain, h.authored] {
        h.click(&format!("composite:{id}:tools"));
        // Past the collapsing animation.
        h.frames(20);
        h.click(&format!("composite:{id}:list-design"));
        assert_eq!(h.page().id, id, "composite list entry of #{id}");
        h.click("design:close");
        assert!(h.ui.panels.page.is_none());
        // Collapsed again, so the next entry is inside the window.
        h.click(&format!("composite:{id}:tools"));
        h.frames(20);
    }
}

#[test]
fn a_composite_with_no_panel_opens_on_the_default_face() {
    let mut h = H::new();
    h.open(h.plain);
    assert_eq!(h.page().draft.panel, Panel::default());
    assert!(!h.page().dirty());
}

#[test]
fn drags_move_and_resize_on_the_six_point_grid() {
    let mut h = H::new();
    h.open(h.plain);
    let key = h.keys(h.plain)[0];
    h.click(&format!("design:palette:{key}"));
    let [x, y, w, height] = h.placed(key);
    assert_eq!((x, y), (12.0, 66.0));
    let z = h.zoom(key);
    // 13 and 7 rack points snap to 12 and 6.
    let from = h.hit(&format!("design:el:{key}")).center();
    h.drag(from, egui::vec2(13.0, 7.0) * z);
    assert_eq!(h.placed(key), [24.0, 72.0, w, height]);
    // The bottom-right corner, 10 and 5 points out: the right edge snaps from 118 to 120, the
    // bottom edge from 187 to 186.
    let corner = h.hit(&format!("design:corner:{key}:se")).center();
    h.drag(corner, egui::vec2(10.0, 5.0) * z);
    assert_eq!(h.placed(key), [24.0, 72.0, 96.0, 114.0]);
}

#[test]
fn an_overlapping_or_off_canvas_drop_is_refused_and_the_draft_kept() {
    let mut h = H::new();
    h.open(h.plain);
    let keys = h.keys(h.plain);
    for &k in &keys {
        h.click(&format!("design:palette:{k}"));
    }
    let (knob, jack) = (keys[0], keys[2]);
    let before = h.page().draft.clone();
    let z = h.zoom(jack);
    let [kx, ky, ..] = h.placed(knob);
    let [jx, jy, ..] = h.placed(jack);
    // Onto the knob.
    let from = h.hit(&format!("design:el:{jack}")).center();
    h.drag(from, egui::vec2(kx + 12.0 - jx, ky + 12.0 - jy) * z);
    assert_eq!(h.page().draft, before);
    assert_eq!(h.page().refused.map(|(k, _)| k), Some(jack));
    // Off the face to the left.
    let from = h.hit(&format!("design:el:{jack}")).center();
    h.drag(from, egui::vec2(-jx - 60.0, 0.0) * z);
    assert_eq!(h.page().draft, before);
    let (k, [x, ..]) = h.page().refused.unwrap();
    assert_eq!(k, jack);
    assert!(x < 8.0);
}

#[test]
fn a_palette_drag_places_the_element_snapped_where_it_drops() {
    let (mut h, knob, jack) = H::with_jack();
    let from = h.hit(&format!("design:palette:{knob}")).center();
    // The 84 x 110 knob is held by its middle: released over rack point (220.7, 201.9), its
    // top-left is (178.7, 146.9), which snaps to (180, 144).
    let to = h.screen(jack, egui::pos2(220.7, 201.9));
    h.drag(from, to - from);
    assert_eq!(h.placed(knob), [180.0, 144.0, 84.0, 110.0]);
    assert_eq!(h.page().selected, Some(knob));
    assert!(h.page().refused.is_none());
}

#[test]
fn a_palette_drop_overlapping_or_off_the_face_is_refused_and_the_draft_kept() {
    let (mut h, knob, jack) = H::with_jack();
    let before = h.page().draft.clone();
    let from = h.hit(&format!("design:palette:{knob}")).center();
    // Onto the jack at (12, 66).
    let to = h.screen(jack, egui::pos2(60.0, 130.0));
    h.drag(from, to - from);
    assert_eq!(h.page().draft, before);
    assert_eq!(h.page().refused.map(|(k, _)| k), Some(knob));
    // Off the face to the left, still over the canvas.
    let to = h.screen(jack, egui::pos2(-20.0, 200.0));
    h.drag(from, to - from);
    assert_eq!(h.page().draft, before);
    let (k, [x, ..]) = h.page().refused.unwrap();
    assert_eq!(k, knob);
    assert!(x < 0.0);
}

#[test]
fn esc_during_a_palette_drag_cancels_it() {
    let (mut h, knob, jack) = H::with_jack();
    let before = h.page().draft.clone();
    let from = h.hit(&format!("design:palette:{knob}")).center();
    let to = h.screen(jack, egui::pos2(220.0, 200.0));
    h.hold(from, to);
    h.key(Key::Escape, Modifiers::NONE);
    h.button(to, false);
    h.frames(2);
    assert_eq!(h.page().draft, before);
    assert!(h.page().refused.is_none());
    // The Esc went to the drag, not to the page.
    assert!(h.page().ask.is_none());
}

#[test]
fn a_palette_drag_released_over_the_palette_cancels_it() {
    let (mut h, knob, jack) = H::with_jack();
    let before = h.page().draft.clone();
    let from = h.hit(&format!("design:palette:{knob}")).center();
    let out = h.screen(jack, egui::pos2(220.0, 200.0));
    h.hold(from, out);
    let back = from + egui::vec2(20.0, 4.0);
    for i in 1..=8 {
        h.events
            .push(Event::PointerMoved(out + (back - out) * (i as f32 / 8.0)));
        h.frames(1);
    }
    h.button(back, false);
    h.frames(2);
    assert_eq!(h.page().draft, before);
    assert!(h.page().refused.is_none());
}

#[test]
fn a_placed_palette_item_does_not_drag() {
    let (mut h, _, jack) = H::with_jack();
    let before = h.page().draft.clone();
    let from = h.hit(&format!("design:palette:{jack}")).center();
    let to = h.screen(jack, egui::pos2(220.0, 200.0));
    h.drag(from, to - from);
    assert_eq!(h.page().draft, before);
}

#[test]
fn a_palette_drop_is_one_page_undo_step() {
    let (mut h, knob, jack) = H::with_jack();
    let before = h.page().draft.clone();
    let from = h.hit(&format!("design:palette:{knob}")).center();
    let to = h.screen(jack, egui::pos2(220.0, 200.0));
    h.drag(from, to - from);
    assert_eq!(h.page().draft.panel.placements.len(), 2);
    h.click("design:undo");
    assert_eq!(h.page().draft, before);
    // The step before it is the jack's click-add.
    h.click("design:undo");
    assert_eq!(h.page().draft.panel, Panel::default());
}

#[test]
fn page_undo_walks_the_draft_and_apply_is_one_project_undo_step() {
    let mut h = H::new();
    h.open(h.plain);
    let keys = h.keys(h.plain);
    h.click(&format!("design:palette:{}", keys[0]));
    h.click(&format!("design:palette:{}", keys[1]));
    assert_eq!(h.page().draft.panel.placements.len(), 2);
    h.click("design:undo");
    assert_eq!(h.page().draft.panel.placements.len(), 1);
    h.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(h.page().draft.panel, Panel::default());
    h.click("design:redo");
    h.key(Key::Y, Modifiers::COMMAND);
    assert_eq!(h.page().draft.panel.placements.len(), 2);
    // Page undo leaves the project alone.
    assert!(h.editor.state().composites[&h.plain].panel.is_none());

    let before = h.editor.state().clone();
    h.click("design:apply");
    let applied = h.editor.state().composites[&h.plain].panel.clone().unwrap();
    assert_eq!(applied.placements.len(), 2);
    assert_eq!(h.page().draft.base, h.editor.state().composites[&h.plain]);
    assert!(h.editor.undo());
    assert_eq!(*h.editor.state(), before);
}

#[test]
fn apply_replaces_only_the_panel_snapshots_and_next_interface() {
    let mut h = H::new();
    h.open(h.plain);
    let key = h.keys(h.plain)[0];
    h.click(&format!("design:palette:{key}"));
    let draft = h.page().draft.clone();
    let before = h.editor.state().clone();
    h.click("design:apply");
    let after = h.editor.state().clone();
    assert_eq!(
        after.composites[&h.plain].panel.as_deref(),
        Some(&draft.panel)
    );
    // Every other field, and everything else in the project, is as it was.
    let mut restored = after.clone();
    let c = restored.composites.get_mut(&h.plain).unwrap();
    let b = &before.composites[&h.plain];
    c.panel = b.panel.clone();
    c.snapshots = b.snapshots.clone();
    c.next_interface = b.next_interface;
    assert_eq!(restored, before);
}

#[test]
fn draft_history_keeps_each_image_once() {
    let mut h = H::new();
    h.open(h.plain);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("face.png");
    image::RgbaImage::from_pixel(32, 32, image::Rgba([120, 140, 110, 255]))
        .save(&path)
        .unwrap();
    h.ui.panels.path = path.to_string_lossy().into_owned();
    h.frames(1);
    h.click("design:import-light");
    h.click("design:import-dark");
    assert_eq!(h.page().pool_len(), 1);
    // The same PNG again, under both slots and after a clear, adds nothing to the pool.
    h.click("design:clear-art");
    h.click("design:import-light");
    h.click("design:import-dark");
    assert!(h.page().draft.panel.dark.is_some());
    assert_eq!(h.page().pool_len(), 1);
    h.click("design:undo");
    h.click("design:undo");
    h.click("design:undo");
    assert!(h.page().draft.panel.light.is_some() && h.page().draft.panel.dark.is_some());
}

#[test]
fn closing_asks_only_when_the_draft_is_unapplied() {
    let mut h = H::new();
    h.open(h.plain);
    h.click("design:close");
    assert!(h.ui.panels.page.is_none(), "no changes: no question");

    h.open(h.plain);
    let key = h.keys(h.plain)[0];
    h.click(&format!("design:palette:{key}"));
    h.click("design:close");
    assert_eq!(h.page().ask, Some(kabl_ui::design_page::Ask::Close));
    h.click("design:ask:keep");
    assert!(h.page().ask.is_none());
    h.click("design:close");
    h.click("design:ask:discard");
    assert!(h.ui.panels.page.is_none());
    assert!(h.editor.state().composites[&h.plain].panel.is_none());
}

#[test]
fn a_composite_changed_under_the_page_blocks_apply_until_reload() {
    let mut h = H::new();
    h.open(h.plain);
    let key = h.keys(h.plain)[0];
    h.click(&format!("design:palette:{key}"));
    let mut c = h.editor.state().composites[&h.plain].clone();
    c.name = "Renamed".into();
    composites::set(&mut h.editor, h.plain, c).unwrap();
    h.frames(2);
    h.hit("design:changed");
    h.click("design:apply");
    assert!(h.editor.state().composites[&h.plain].panel.is_none());
    h.click("design:reload");
    assert_eq!(h.page().ask, Some(kabl_ui::design_page::Ask::Reload));
    h.click("design:ask:discard");
    assert_eq!(h.page().draft.base.name, "Renamed");
    assert!(!h.page().dirty());
    assert!(!h.ui.hits.contains_key("design:changed"));
}

#[test]
fn a_composite_removed_under_the_page_keeps_the_draft_and_blocks_apply() {
    let mut h = H::new();
    h.open(h.authored);
    h.click("design:width-up");
    let draft = h.page().draft.clone();
    assert!(h.page().dirty());
    // Project undo (the toolbar's Undo stays live) back past the encapsulation.
    while h.editor.state().composites.contains_key(&h.authored) {
        assert!(h.editor.undo());
    }
    h.frames(2);
    assert_eq!(h.page().draft, draft);
    h.hit("design:changed");
    h.click("design:apply");
    assert_eq!(h.page().draft, draft);
    assert!(!h.editor.state().composites.contains_key(&h.authored));
    h.click("design:close");
    assert_eq!(h.page().ask, Some(kabl_ui::design_page::Ask::Close));
    h.click("design:ask:keep");
    h.click("design:reload");
    assert_eq!(h.page().ask, Some(kabl_ui::design_page::Ask::Reload));
    h.click("design:ask:discard");
    assert!(h.ui.panels.page.is_none());
}

#[test]
fn the_kind_chooser_turns_a_continuous_control_into_a_slider() {
    let mut h = H::new();
    h.open(h.plain);
    let key = h.keys(h.plain)[0];
    h.click(&format!("design:palette:{key}"));
    assert_eq!(h.page().selected, Some(key));
    let knob = h.page().draft.panel.placements[&key].clone();
    assert_eq!(knob.kind, Kind::Knob);
    h.click("design:kind:Slider");
    let slider = &h.page().draft.panel.placements[&key];
    assert_eq!(slider.kind, Kind::Slider, "{:?}", h.page().note);
    // Same corner, grown to fit either slider variant.
    assert_eq!(
        [slider.x, slider.y, slider.width, slider.height],
        [knob.x, knob.y, 120.0, 168.0]
    );
    h.click("design:undo");
    assert_eq!(h.page().draft.panel.placements[&key].kind, Kind::Knob);
    h.click("design:redo");
    h.click("design:apply");
    let applied = h.editor.state().composites[&h.plain].panel.clone().unwrap();
    assert_eq!(applied.placements[&key].kind, Kind::Slider);
}

#[test]
fn the_kind_chooser_offers_a_toggle_only_for_a_two_option_param() {
    let mut h = H::new();
    // A continuous control: knob or slider, no toggle.
    h.open(h.plain);
    let key = h.keys(h.plain)[0];
    h.click(&format!("design:palette:{key}"));
    assert!(h.ui.hits.contains_key("design:kind:Slider"));
    assert!(!h.ui.hits.contains_key("design:kind:Toggle"));
    h.ui.panels.page = None;
    // The VCA's two-option "exponential" switch.
    let amp =
        composites::encapsulate(&mut h.editor, [5].into(), Default::default(), "Amp").unwrap();
    composites::add_exposure(&mut h.editor, amp, param(5, "exponential"), true).unwrap();
    h.frames(2);
    h.open(amp);
    let key = h.keys(amp)[0];
    h.click(&format!("design:palette:{key}"));
    let selector = h.page().draft.panel.placements[&key].clone();
    assert_eq!(selector.kind, Kind::Selector);
    h.click("design:kind:Toggle");
    let toggle = &h.page().draft.panel.placements[&key];
    assert_eq!(toggle.kind, Kind::Toggle, "{:?}", h.page().note);
    assert_eq!([toggle.x, toggle.y], [selector.x, selector.y]);
    h.click("design:apply");
    let applied = h.editor.state().composites[&amp].panel.clone().unwrap();
    assert_eq!(applied.placements[&key].kind, Kind::Toggle);
}

impl H {
    fn page_mut(&mut self) -> &mut Page {
        self.ui
            .panels
            .page
            .as_mut()
            .expect("the design page is open")
    }

    /// The plain composite's page with one snapshot captured by the list's Capture button.
    fn with_snapshot() -> (Self, u64) {
        let mut h = H::new();
        h.open(h.plain);
        h.click("design:snap:capture");
        let id = h.page().draft.snapshots[0].id;
        (h, id)
    }

    fn cutoff(&self) -> f32 {
        self.editor.state().modules[&3].params["cutoff_hz"]
    }
}

#[test]
fn capture_is_one_draft_step_holding_every_exposed_control() {
    let mut h = H::new();
    h.open(h.plain);
    let before = h.page().draft.clone();
    h.click("design:snap:capture");
    let s = &h.page().draft.snapshots[0];
    assert_eq!(s.name, "Snapshot 1");
    assert_eq!((s.morph_beats, s.clock), (0.0, None));
    let cutoff = h.keys(h.plain)[0];
    assert_eq!(s.values, [(cutoff, 3000.0)].into());
    assert_eq!(h.page().draft.next_interface, before.next_interface + 1);
    h.click("design:snap:capture");
    assert_eq!(h.page().draft.snapshots[1].name, "Snapshot 2");
    h.click("design:undo");
    h.click("design:undo");
    assert_eq!(h.page().draft, before);
}

#[test]
fn capture_is_refused_past_the_limit() {
    let mut h = H::new();
    h.open(h.plain);
    let state = h.editor.state().clone();
    for _ in 0..16 {
        h.page_mut().capture(&state).unwrap();
    }
    let draft = h.page().draft.clone();
    assert!(h.page_mut().capture(&state).is_err());
    assert_eq!(h.page().draft, draft);
}

#[test]
fn recapture_takes_the_current_values_as_one_step() {
    let (mut h, id) = H::with_snapshot();
    let before = h.page().draft.clone();
    // Nothing changed: no step.
    h.click(&format!("design:snap:recapture:{id}"));
    assert_eq!(h.page().draft, before);
    h.editor.set_param(3, "cutoff_hz", 800.0);
    h.click(&format!("design:snap:recapture:{id}"));
    let cutoff = h.keys(h.plain)[0];
    assert_eq!(h.page().draft.snapshots[0].values[&cutoff], 800.0);
    h.click("design:undo");
    assert_eq!(h.page().draft, before);
}

#[test]
fn rename_trims_refuses_bad_names_and_is_one_step() {
    let (mut h, id) = H::with_snapshot();
    let before = h.page().draft.clone();
    assert!(h.page_mut().rename(id, "   ").is_err());
    assert!(h.page_mut().rename(id, &"x".repeat(41)).is_err());
    assert_eq!(h.page().draft, before);
    h.page_mut().rename(id, "  Drop  ").unwrap();
    assert_eq!(h.page().draft.snapshots[0].name, "Drop");
    assert!(h.page_mut().undo());
    assert_eq!(h.page().draft, before);
}

#[test]
fn morph_beats_and_clock_are_one_step_and_the_clock_must_be_a_clock() {
    let (mut h, id) = H::with_snapshot();
    let clock = h.editor.add_module("clock", Default::default());
    let state = h.editor.state().clone();
    let before = h.page().draft.clone();
    assert!(h.page_mut().set_morph(&state, id, 4.0, Some(3)).is_err());
    assert_eq!(h.page().draft, before);
    h.page_mut()
        .set_morph(&state, id, 40.0, Some(clock))
        .unwrap();
    let s = &h.page().draft.snapshots[0];
    assert_eq!((s.morph_beats, s.clock), (16.0, Some(clock)));
    assert!(h.page_mut().undo());
    assert_eq!(h.page().draft, before);
}

#[test]
fn deleting_a_snapshot_drops_its_buttons_in_the_same_step() {
    let (mut h, id) = H::with_snapshot();
    h.click(&format!("design:button:snapshot:{id}"));
    h.click("design:block:snapshots");
    let kinds = |h: &H| -> Vec<Kind> {
        h.page()
            .draft
            .panel
            .placements
            .values()
            .map(|p| p.kind)
            .collect()
    };
    assert_eq!(kinds(&h).len(), 2, "{:?}", h.page().note);
    assert!(kinds(&h).contains(&Kind::Snapshots));
    let before = h.page().draft.clone();
    h.click(&format!("design:snap:delete:{id}"));
    assert!(h.page().draft.snapshots.is_empty());
    assert_eq!(kinds(&h), vec![Kind::Snapshots]);
    h.click("design:undo");
    assert_eq!(h.page().draft, before);
}

#[test]
fn applied_snapshots_recall_from_the_list() {
    let (mut h, id) = H::with_snapshot();
    // Recall is offered only once Apply has written the snapshot.
    h.editor.set_param(3, "cutoff_hz", 800.0);
    h.click(&format!("design:snap:recall:{id}"));
    assert_eq!(h.cutoff(), 800.0);
    h.click("design:apply");
    assert_eq!(h.editor.state().composites[&h.plain].snapshots.len(), 1);
    h.click(&format!("design:snap:recall:{id}"));
    assert_eq!(h.cutoff(), 3000.0);
}

#[test]
fn the_fold_line_snaps_to_rack_units_and_each_change_is_one_step() {
    let mut h = H::new();
    h.open(h.plain);
    let knob = h.keys(h.plain)[0];
    h.click(&format!("design:palette:{knob}"));
    h.click("design:width-up");
    h.click("design:width-up");
    assert_eq!(h.page().draft.panel.width, 360.0);
    assert_eq!(h.page().draft.panel.compact_width, None);
    // From the right edge to rack point 247, which snaps to 240.
    let z = h.zoom(knob);
    let fold = h.hit("design:fold").center();
    h.drag(fold, egui::vec2(-113.0, 0.0) * z);
    assert_eq!(h.page().draft.panel.compact_width, Some(240.0));
    h.click("design:undo");
    assert_eq!(h.page().draft.panel.compact_width, None);
    assert_eq!(h.page().draft.panel.width, 360.0);
    h.click("design:redo");
    assert_eq!(h.page().draft.panel.compact_width, Some(240.0));
    h.click("design:no-compact");
    assert_eq!(h.page().draft.panel.compact_width, None);
    h.click("design:undo");
    assert_eq!(h.page().draft.panel.compact_width, Some(240.0));
}

#[test]
fn elements_crossing_the_fold_are_marked_and_block_apply_until_moved() {
    let mut h = H::new();
    h.open(h.plain);
    let knob = h.keys(h.plain)[0];
    h.click(&format!("design:palette:{knob}"));
    let page = h.ui.panels.page.as_mut().unwrap();
    page.place(h.editor.state(), knob, [150.0, 72.0, 84.0, 110.0])
        .unwrap();
    h.frames(2);
    // The fold may land on the knob: the knob is marked and Apply refuses.
    let z = h.zoom(knob);
    let fold = h.hit("design:fold").center();
    h.drag(fold, egui::vec2(-120.0, 0.0) * z);
    assert_eq!(h.page().draft.panel.compact_width, Some(180.0));
    assert_eq!(
        h.page().crossing(),
        vec![(knob, "crosses the compact face's edge")]
    );
    h.click("design:apply");
    assert!(h.editor.state().composites[&h.plain].panel.is_none());
    let note = h.page().note.clone().unwrap_or_default();
    assert!(note.contains("Move it before applying"), "{note}");
    // A drop that still crosses is refused; one clear of the fold is taken, and Apply with it.
    let before = h.page().draft.clone();
    let from = h.hit(&format!("design:el:{knob}")).center();
    h.drag(from, egui::vec2(-12.0, 0.0) * z);
    assert_eq!(h.page().draft, before);
    let from = h.hit(&format!("design:el:{knob}")).center();
    h.drag(from, egui::vec2(-138.0, 0.0) * z);
    assert_eq!(h.placed(knob)[0], 12.0);
    assert!(h.page().crossing().is_empty());
    h.click("design:apply");
    let applied = h.editor.state().composites[&h.plain].panel.clone().unwrap();
    assert_eq!(applied.compact_width, Some(180.0));
}

/// `shape` with its groups opened.
fn flat(shape: &egui::Shape) -> Vec<&egui::Shape> {
    match shape {
        egui::Shape::Vec(v) => v.iter().flat_map(flat).collect(),
        s => vec![s],
    }
}

impl H {
    /// The rects of the painted texts that `want` accepts.
    fn texts(&self, want: impl Fn(&str) -> bool) -> Vec<Rect> {
        self.shapes
            .iter()
            .flat_map(|c| flat(&c.shape))
            .filter_map(|s| match s {
                egui::Shape::Text(t) if want(t.galley.text()) => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .collect()
    }

    /// The smallest box painted around `r` and wider than it.
    fn frame_of(&self, r: Rect) -> Rect {
        self.shapes
            .iter()
            .flat_map(|c| flat(&c.shape))
            .filter_map(|s| match s {
                egui::Shape::Rect(s) if s.rect.contains_rect(r) && s.rect.width() > r.width() => {
                    Some(s.rect)
                }
                _ => None,
            })
            .min_by(|a, b| a.area().total_cmp(&b.area()))
            .expect("a box around it")
    }
}

/// On the module whose palette rows are longest, by parameter and module name.
#[test]
fn palette_rows_share_a_left_edge_and_keep_the_chip_in_the_column() {
    let longest = |i: &kabl_modules::ModuleInfo| {
        i.params.iter().map(|p| p.name.len()).max().unwrap_or(0) + i.name.len()
    };
    let info = kabl_modules::registry::KNOWN_KINDS
        .iter()
        .filter_map(|k| kabl_modules::registry::info_for(k))
        .max_by_key(|i| longest(i))
        .unwrap();
    let mut params: Vec<&str> = info.params.iter().map(|p| p.name).collect();
    params.sort_by_key(|p| std::cmp::Reverse(p.len()));
    let mut h = H::new();
    let m = h
        .editor
        .add_module(info.kind, kabl_core::Vec2 { x: 24.0, y: 20.0 });
    let id =
        composites::encapsulate(&mut h.editor, [m].into(), Default::default(), "Long").unwrap();
    for p in params.iter().take(4) {
        composites::add_exposure(&mut h.editor, id, param(m, p), true).unwrap();
    }
    composites::add_exposure(&mut h.editor, id, port(m, info.ports[0].name), false).unwrap();
    h.open(id);
    let keys = h.keys(id);
    for key in &keys[..3] {
        h.click(&format!("design:palette:{key}"));
    }
    // Past the hover fades, the pointer off the rows.
    h.events.push(Event::PointerMoved(egui::pos2(720.0, 890.0)));
    h.frames(30);
    let first = h.hit(&format!("design:palette:{}", keys[0]));
    // The column's own fill: the 260 point wide box the rows are in.
    let column = h
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(s) if s.rect.width() == 260.0 && s.rect.contains(first.min) => {
                Some(s.rect)
            }
            _ => None,
        })
        .expect("the palette column");
    let rows: Vec<Rect> = keys
        .iter()
        .map(|k| h.hit(&format!("design:palette:{k}")))
        .collect();
    for r in &rows {
        assert!(column.shrink(12.0).contains_rect(*r), "{column:?} {r:?}");
    }
    let mut names = h.texts(|t| t.ends_with(&format!(" · {}", info.name)));
    names.retain(|r| rows.iter().any(|row| row.contains(r.center())));
    names.sort_by(|a, b| a.top().total_cmp(&b.top()));
    assert_eq!(names.len(), keys.len());
    for n in &names {
        assert_eq!(n.left(), names[0].left(), "one left edge: {names:?}");
    }
    let chips: Vec<Rect> = h
        .texts(|t| t == "placed")
        .into_iter()
        .map(|t| h.frame_of(t))
        .collect();
    assert_eq!(chips.len(), 3);
    for (chip, (row, name)) in chips.iter().zip(rows.iter().zip(&names)) {
        assert!(chip.right() <= column.right() - 12.0, "{column:?} {chip:?}");
        assert!(name.right() < chip.left(), "{name:?} {chip:?}");
        assert!(row.contains_rect(*chip), "the row holds its chip");
    }

    // A cut name shows in full while the pointer rests on its row. The names start with the
    // kind, which the labels on the face leave out.
    let long = info.params.iter().find(|p| p.name == params[0]).unwrap();
    let label = kabl_ui::routing::target_label(long);
    let full = format!(" · {label} · {}", info.name);
    assert_eq!(h.texts(|t| t.ends_with(&full)).len(), 1, "{full}");
    h.events.push(Event::PointerMoved(names[0].center()));
    h.frames(60);
    assert_eq!(h.texts(|t| t.ends_with(&full)).len(), 2, "{full}");
}

#[test]
fn the_position_and_size_labels_stay_clear_of_their_fields() {
    let (mut h, knob, _) = H::with_jack();
    h.click(&format!("design:palette:{knob}"));
    let fields: Vec<Rect> = ["x", "y", "w", "h"]
        .iter()
        .map(|n| h.frame_of(h.hit(&format!("design:{n}"))))
        .collect();
    for (i, n) in ["x", "y", "w", "h"].into_iter().enumerate() {
        let label = h.texts(|t| t == n);
        assert_eq!(label.len(), 1, "{n}");
        assert!(label[0].right() <= fields[i].left(), "{n}: {label:?}");
        for f in &fields {
            assert!(!f.intersects(label[0]), "{n}: {f:?} {label:?}");
        }
    }
}
