//! The design page's target editor: a knob or slider control gains and drops target
//! parameters, each with its own range, through the page's draft history and Apply.
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::composite::{Curve, Scale};
use kabl_core::{
    panel::{Kind, Panel, Placement},
    CompositeId, Exposure, ModuleState, PatchState, PortRef, Vec2,
};
use kabl_ui::{composites, design_page::Page, perform, show, PatchEditor, UiState};

/// The default patch's filter.
const FILTER: u64 = 3;

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    t: f64,
    events: Vec<Event>,
    id: CompositeId,
    /// The cutoff control, placed on the face as a knob.
    key: u64,
    /// Every text the last frame painted.
    texts: Vec<String>,
}

fn param(id: u64, param: &str) -> PortRef {
    PortRef::Param {
        id,
        param: param.into(),
    }
}

fn scale(lo: f32, hi: f32, curve: Curve) -> Scale {
    Scale { lo, hi, curve }
}

impl H {
    /// The filter as a composite whose cutoff control is a knob on its face, on its page with
    /// the knob selected.
    fn new() -> Self {
        Self::on(kabl_standalone::default_patch(), FILTER, "cutoff_hz")
    }

    /// Module `leaf` of `patch` as a composite whose control on `p` is a knob on its face.
    fn on(patch: PatchState, leaf: u64, p: &str) -> Self {
        let mut e = PatchEditor::seed_from(&patch);
        let id =
            composites::encapsulate(&mut e, [leaf].into(), Default::default(), "Tone").unwrap();
        composites::add_exposure(&mut e, id, param(leaf, p), true).unwrap();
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
            id,
            key,
            texts: Vec::new(),
        };
        // The first frames bind the page view to this editor and would drop a page opened before.
        h.frames(3);
        let c = h.editor.state().composites[&id].clone();
        kabl_ui::panels::open(&mut h.ui, id, &c);
        h.page_mut().selected = Some(key);
        h.frames(2);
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
            // Nothing is painted: the tests read the page state, hit rects and the frame's texts.
            let out = self.ctx.end_pass();
            self.texts.clear();
            let mut shapes: Vec<_> = out.shapes.into_iter().map(|c| c.shape).collect();
            while let Some(s) = shapes.pop() {
                match s {
                    egui::Shape::Text(t) => self.texts.push(t.galley.text().to_string()),
                    egui::Shape::Vec(v) => shapes.extend(v),
                    _ => {}
                }
            }
        }
    }

    fn move_to(&mut self, p: Pos2) {
        self.events.push(Event::PointerMoved(p));
        self.frames(1);
    }

    /// Whether the last frame painted `text` exactly.
    fn shows(&self, text: &str) -> bool {
        self.texts.iter().any(|t| t == text)
    }

    /// Closes the page without applying; the rack's face draws the applied composite.
    fn close(&mut self) {
        self.ui.panels.page = None;
        self.frames(2);
    }

    /// Reopens the page on the applied composite, the control selected.
    fn reopen(&mut self) {
        let c = self.editor.state().composites[&self.id].clone();
        kabl_ui::panels::open(&mut self.ui, self.id, &c);
        self.page_mut().selected = Some(self.key);
        self.frames(2);
    }

    /// Double-clicks the control on the rack's face.
    fn double_click_face(&mut self) {
        // Long enough after the last click (Apply) that egui counts two clicks, not three.
        self.frames(60);
        let at = self
            .hit(&format!("composite:{}:control:{}", self.id, self.key))
            .center();
        self.move_to(at);
        for _ in 0..2 {
            self.button(at, true);
            self.button(at, false);
        }
        self.frames(2);
    }

    /// The cutoff knob's scale on the draft: its first target's range.
    fn first_scale(&self) -> Scale {
        self.draft().mapping.as_ref().unwrap().scales[0]
    }

    /// The cutoff knob's applied scale.
    fn first_scale_applied(&self) -> Scale {
        self.applied().mapping.as_ref().unwrap().scales[0]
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

    /// Replaces field `key`'s text with `text` and leaves it with Enter.
    fn type_into(&mut self, key: &str, text: &str) {
        self.click(key);
        self.events.push(Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        });
        self.events.push(Event::Text(text.into()));
        self.frames(1);
        for pressed in [true, false] {
            self.events.push(Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        self.frames(3);
    }

    fn hit(&self, key: &str) -> Rect {
        *self
            .ui
            .hits
            .get(key)
            .unwrap_or_else(|| panic!("no hit rect {key}"))
    }

    fn page(&self) -> &Page {
        self.ui.panels.page.as_ref().expect("the page is open")
    }

    fn page_mut(&mut self) -> &mut Page {
        self.ui.panels.page.as_mut().expect("the page is open")
    }

    fn draft(&self) -> &Exposure {
        &self.page().draft.controls[&self.key]
    }

    fn applied(&self) -> &Exposure {
        &self.editor.state().composites[&self.id].controls[&self.key]
    }

    fn add(&mut self, target: PortRef) -> Result<(), String> {
        let (state, key) = (self.editor.state().clone(), self.key);
        let r = self.page_mut().add_target(&state, key, target);
        self.frames(2);
        r
    }

    fn set_scale(&mut self, i: usize, s: Scale) -> Result<(), String> {
        let (state, key) = (self.editor.state().clone(), self.key);
        let r = self.page_mut().set_scale(&state, key, i, s);
        self.frames(2);
        r
    }

    fn value(&self, p: &str) -> f32 {
        self.editor.state().modules[&FILTER].params[p]
    }
}

/// One scale per target, `target` then `also`.
fn in_step(e: &Exposure) -> bool {
    e.mapping
        .as_ref()
        .is_some_and(|m| m.scales.len() == e.targets().count())
}

#[test]
fn a_control_gains_and_drops_targets_with_one_scale_each() {
    let mut h = H::new();
    assert!(h.draft().mapping.is_none());
    h.add(param(FILTER, "resonance")).unwrap();
    let e = h.draft().clone();
    assert_eq!(
        e.targets().cloned().collect::<Vec<_>>(),
        [param(FILTER, "cutoff_hz"), param(FILTER, "resonance")]
    );
    assert!(in_step(&e), "{e:?}");
    // The new target covers its own whole range.
    let m = e.mapping.as_ref().unwrap();
    assert_eq!(m.scales[1], scale(0.0, 0.95, Curve::Linear));
    h.click("design:apply");
    assert_eq!(h.applied(), &e);

    // The inspector's Remove on the first target.
    h.click("design:map:0:remove");
    let e = h.draft().clone();
    assert_eq!(
        e.targets().cloned().collect::<Vec<_>>(),
        [param(FILTER, "resonance")]
    );
    assert!(in_step(&e), "{e:?}");
    assert_eq!(
        e.mapping.as_ref().unwrap().scales,
        [scale(0.0, 0.95, Curve::Linear)]
    );
    h.click("design:apply");
    assert_eq!(h.applied(), &e);
    // The last target stays.
    let (state, key) = (h.editor.state().clone(), h.key);
    let err = h.page_mut().remove_target(&state, key, 0).unwrap_err();
    assert_eq!(h.draft(), &e, "{err}");
}

#[test]
fn a_target_already_driven_or_on_a_cable_is_refused_with_a_reason() {
    let mut h = H::new();
    h.add(param(FILTER, "resonance")).unwrap();
    let draft = h.page().draft.clone();
    let err = h.add(param(FILTER, "resonance")).unwrap_err();
    assert_eq!(err, "Already a target of this control");
    assert_eq!(h.page().note.as_deref(), Some(err.as_str()));
    let cable = *h.editor.state().cables.keys().next().unwrap();
    let err = h
        .add(PortRef::CableParam {
            cable,
            param: "amount".into(),
        })
        .unwrap_err();
    assert!(err.contains("module parameters"), "{err}");
    // A module outside the composite.
    assert!(h.add(param(2, "base_hz")).is_err());
    assert_eq!(h.page().draft, draft);
}

#[test]
fn removing_the_first_target_carries_snapshot_values_to_the_next() {
    let mut h = H::new();
    h.add(param(FILTER, "resonance")).unwrap();
    let state = h.editor.state().clone();
    h.page_mut().capture(&state).unwrap();
    let key = h.key;
    h.page_mut().draft.snapshots[0]
        .values
        .insert(key, 632.455_5);
    h.click("design:map:0:remove");
    // 632 Hz is half way along 20-20000 Hz exponential: half of 0-0.95.
    let v: f32 = h.page().draft.snapshots[0].values[&key];
    assert!((v - 0.475).abs() < 1e-4, "{v}");
}

#[test]
fn after_apply_a_move_writes_each_target_through_its_own_range() {
    let mut h = H::new();
    h.add(param(FILTER, "resonance")).unwrap();
    h.set_scale(0, scale(200.0, 2000.0, Curve::Exponential))
        .unwrap();
    // The first range linear by the inspector's curve choice, the second exponential.
    h.click("design:map:0:Linear");
    h.type_into("design:map:1:lo", "0.1");
    h.type_into("design:map:1:hi", "0.9");
    h.click("design:map:1:Exponential");
    let m = h.draft().mapping.clone().unwrap();
    assert_eq!(
        m.scales,
        [
            scale(200.0, 2000.0, Curve::Linear),
            scale(0.1, 0.9, Curve::Exponential)
        ]
    );
    h.click("design:apply");
    let e = h.applied().clone();
    assert_eq!(e.mapping, Some(m.clone()));
    // Half way along the display: 1100 Hz linear, 0.1 * 9^0.5 = 0.3 exponential.
    perform::move_mapped(&mut h.editor, &e, m.display.at(0.5), true);
    assert!(
        (h.value("cutoff_hz") - 1100.0).abs() < 0.05,
        "{}",
        h.value("cutoff_hz")
    );
    assert!(
        (h.value("resonance") - 0.3).abs() < 1e-5,
        "{}",
        h.value("resonance")
    );
}

#[test]
fn equal_ends_are_refused_at_the_field_and_never_applied() {
    let mut h = H::new();
    h.add(param(FILTER, "resonance")).unwrap();
    h.click("design:apply");
    let before = h.editor.state().clone();
    let draft = h.page().draft.clone();
    h.type_into("design:map:1:lo", "0.95");
    assert_eq!(h.page().draft, draft);
    let note = h.page().range_note.clone().unwrap();
    assert_eq!(note, (h.key, 1, "The two ends must differ".into()));
    h.hit("design:map:1:why");
    h.click("design:apply");
    assert_eq!(h.editor.state(), &before);
}

#[test]
fn an_exponential_range_through_zero_is_refused_at_the_field_and_never_applied() {
    let mut h = H::new();
    h.add(param(FILTER, "resonance")).unwrap();
    h.click("design:apply");
    let before = h.editor.state().clone();
    let draft = h.page().draft.clone();
    // Resonance runs 0-0.95: exponential would start at zero.
    h.click("design:map:1:Exponential");
    assert_eq!(h.page().draft, draft);
    let note = h.page().range_note.clone().unwrap();
    assert_eq!(
        note,
        (
            h.key,
            1,
            "An exponential range cannot reach or cross zero".into()
        )
    );
    h.hit("design:map:1:why");
    // Across signs too.
    let err = h
        .set_scale(1, scale(-1.0, 1.0, Curve::Exponential))
        .unwrap_err();
    assert!(err.contains("zero"), "{err}");
    h.click("design:apply");
    assert_eq!(h.editor.state(), &before);
}

#[test]
fn page_undo_reverts_one_edit_and_apply_is_one_project_undo_step() {
    let mut h = H::new();
    let start = h.page().draft.clone();
    h.add(param(FILTER, "resonance")).unwrap();
    let added = h.page().draft.clone();
    h.set_scale(1, scale(0.1, 0.9, Curve::Linear)).unwrap();
    h.click("design:undo");
    assert_eq!(h.page().draft, added);
    h.click("design:undo");
    assert_eq!(h.page().draft, start);
    h.click("design:redo");
    h.click("design:redo");
    let before = h.editor.state().clone();
    h.click("design:apply");
    assert_eq!(h.applied().also, [param(FILTER, "resonance")]);
    assert!(h.editor.undo());
    assert_eq!(h.editor.state(), &before);
}

#[test]
fn a_control_that_gains_a_second_target_moves_its_first_as_before() {
    let mut h = H::new();
    let info = kabl_modules::registry::info_for("filter.svf")
        .unwrap()
        .params
        .iter()
        .find(|p| p.name == "cutoff_hz")
        .unwrap();
    // Before: the unmapped knob writes the param's own travel.
    let mut was = Vec::new();
    for t in [0.0, 0.25, 0.5, 0.9, 1.0] {
        h.editor.set_param(FILTER, "cutoff_hz", info.from_norm(t));
        was.push(h.value("cutoff_hz"));
    }
    h.add(param(FILTER, "resonance")).unwrap();
    h.click("design:apply");
    let e = h.applied().clone();
    let m = e.mapping.clone().unwrap();
    assert_eq!(m.unit, "Hz");
    assert_eq!(m.default, None);
    for (t, was) in [0.0, 0.25, 0.5, 0.9, 1.0].into_iter().zip(was) {
        perform::move_mapped(&mut h.editor, &e, m.display.at(t), true);
        let now = h.value("cutoff_hz");
        assert!((now - was).abs() <= was * 1e-5, "at {t}: {now} was {was}");
    }
}

#[test]
fn a_knob_whose_curve_no_mapping_reproduces_refuses_a_second_target() {
    // An attenuverter's amount travels on a cubic taper: -3 sits at a quarter of the knob.
    const ATT: u64 = 100;
    let mut patch = kabl_standalone::default_patch();
    patch.modules.insert(
        ATT,
        ModuleState {
            kind: "attenuverter".into(),
            pos: Vec2 { x: 0.0, y: 400.0 },
            params: [("amount".into(), -3.0), ("offset".into(), 0.0)].into(),
        },
    );
    let mut h = H::on(patch, ATT, "amount");
    let before = h.page().draft.clone();
    let err = h.add(param(ATT, "offset")).unwrap_err();
    assert_eq!(
        err,
        "Knobs with this curve can't drive more than one parameter yet."
    );
    assert_eq!(h.page().note.as_deref(), Some(err.as_str()));
    assert_eq!(h.page().draft, before);
    assert!(h.draft().mapping.is_none());
    h.click("design:apply");
    assert!(h.applied().mapping.is_none());
    assert_eq!(h.editor.state().modules[&ATT].params["amount"], -3.0);
}

#[test]
fn an_unmapped_control_shows_no_display_fields_or_default_action() {
    let mut h = H::new();
    assert!(h.draft().mapping.is_none());
    h.hit("design:map:add");
    for key in [
        "design:display:lo",
        "design:display:hi",
        "design:display:unit",
        "design:default:value",
        "design:default:set",
    ] {
        assert!(!h.ui.hits.contains_key(key), "{key} shown");
    }
    h.add(param(FILTER, "resonance")).unwrap();
    h.hit("design:display:unit");
    h.hit("design:default:set");
}

/// Cutoff (and resonance) mapped through a 0-100 % display, in the draft.
fn percent() -> H {
    let mut h = H::new();
    h.add(param(FILTER, "resonance")).unwrap();
    h.click("design:display:Linear");
    h.type_into("design:display:lo", "0");
    h.type_into("design:display:hi", "100");
    h.type_into("design:display:unit", "%");
    let m = h.draft().mapping.clone().unwrap();
    assert_eq!(m.display, scale(0.0, 100.0, Curve::Linear));
    assert_eq!(m.unit, "%");
    h
}

#[test]
fn after_apply_the_face_reads_out_in_the_display_range_and_unit() {
    let mut h = percent();
    h.click("design:apply");
    h.close();
    let e = h.applied().clone();
    perform::move_mapped(&mut h.editor, &e, 25.0, true);
    h.frames(2);
    assert!(h.shows("25 %"), "{:?}", h.texts);
    let cutoff = h.first_scale_applied().at(0.25);
    assert!((h.value("cutoff_hz") - cutoff).abs() <= cutoff * 1e-5);
}

#[test]
fn changing_the_display_range_moves_no_target() {
    let mut h = H::new();
    h.add(param(FILTER, "resonance")).unwrap();
    h.click("design:apply");
    let scales = h.applied().mapping.clone().unwrap().scales;
    let before = h.editor.state().modules[&FILTER].params.clone();
    let (state, key) = (h.editor.state().clone(), h.key);
    h.page_mut()
        .set_display(&state, key, scale(-12.0, 12.0, Curve::Linear))
        .unwrap();
    h.type_into("design:display:unit", "dB");
    h.click("design:apply");
    let m = h.applied().mapping.clone().unwrap();
    assert_eq!(m.display, scale(-12.0, 12.0, Curve::Linear));
    assert_eq!(m.unit, "dB");
    assert_eq!(m.scales, scales);
    assert_eq!(h.editor.state().modules[&FILTER].params, before);
}

#[test]
fn set_default_to_current_is_where_a_double_click_returns_and_clear_undoes_it() {
    let mut h = percent();
    h.click("design:apply");
    let at = h.first_scale().at(0.25);
    h.editor.set_param(FILTER, "cutoff_hz", at);
    h.frames(2);
    h.click("design:default:set");
    let d = h.draft().mapping.as_ref().unwrap().default.unwrap();
    assert!((d - 0.25).abs() < 1e-5, "{d}");
    assert!(h.shows("Default: 25 %"), "{:?}", h.texts);
    h.click("design:apply");
    h.close();
    h.editor
        .set_param(FILTER, "cutoff_hz", h.first_scale_applied().at(0.9));
    h.frames(2);
    h.double_click_face();
    let now = h.value("cutoff_hz");
    assert!((now - at).abs() <= at * 1e-4, "{now} want {at}");
    // Cleared, a reset maps cutoff's own default back.
    h.reopen();
    h.click("design:default:clear");
    assert_eq!(h.draft().mapping.as_ref().unwrap().default, None);
    h.click("design:apply");
    h.close();
    h.editor
        .set_param(FILTER, "cutoff_hz", h.first_scale_applied().at(0.9));
    h.frames(2);
    h.double_click_face();
    let own = kabl_modules::registry::info_for("filter.svf")
        .unwrap()
        .params
        .iter()
        .find(|p| p.name == "cutoff_hz")
        .unwrap()
        .default;
    let now = h.value("cutoff_hz");
    assert!((now - own).abs() <= own * 1e-4, "{now} want {own}");
}

#[test]
fn the_canvas_knob_draws_a_draft_only_mapping_and_follows_draft_edits() {
    let mut h = H::new();
    // Mapped in the draft only: the applied control has no mapping.
    h.add(param(FILTER, "resonance")).unwrap();
    assert!(h.applied().mapping.is_none());
    let at = h.first_scale().at(0.25);
    h.editor.set_param(FILTER, "cutoff_hz", at);
    h.frames(2);
    let m = h.draft().mapping.clone().unwrap();
    // Cutoff's own range, in whole hertz.
    let text = format!("{:.0} {}", m.display.at(0.25), m.unit);
    assert!(h.shows(&text), "{text} in {:?}", h.texts);
    // A display edit, before Apply.
    h.click("design:display:Linear");
    h.type_into("design:display:lo", "0");
    h.type_into("design:display:hi", "100");
    h.type_into("design:display:unit", "%");
    assert!(h.shows("25 %"), "{:?}", h.texts);
    // A range edit: cutoff now sits half way along the first target's range.
    h.set_scale(0, scale(at / 2.0, at * 1.5, Curve::Linear))
        .unwrap();
    assert!(h.shows("50 %"), "{:?}", h.texts);
    assert!(h.applied().mapping.is_none());
}

#[test]
fn a_unit_over_eight_characters_is_refused_at_the_field_and_never_applied() {
    let mut h = percent();
    h.click("design:apply");
    let before = h.editor.state().clone();
    let draft = h.page().draft.clone();
    h.type_into("design:display:unit", "123456789");
    assert_eq!(h.page().draft, draft);
    assert_eq!(h.draft().mapping.as_ref().unwrap().unit, "%");
    let note = h.page().display_note.clone().unwrap();
    assert_eq!(
        note,
        (h.key, "unit", "A unit is at most 8 characters".into())
    );
    h.hit("design:unit:why");
    h.click("design:apply");
    assert_eq!(h.editor.state(), &before);
}

#[test]
fn equal_or_zero_crossing_display_ends_are_refused_at_the_field_and_never_applied() {
    let mut h = percent();
    h.click("design:apply");
    let before = h.editor.state().clone();
    let draft = h.page().draft.clone();
    h.type_into("design:display:hi", "0");
    assert_eq!(h.page().draft, draft);
    let note = h.page().display_note.clone().unwrap();
    assert_eq!(note, (h.key, "display", "The two ends must differ".into()));
    h.hit("design:display:why");
    // 0-100 exponential would start at zero.
    h.click("design:display:Exponential");
    assert_eq!(h.page().draft, draft);
    let note = h.page().display_note.clone().unwrap();
    assert_eq!(
        note,
        (
            h.key,
            "display",
            "An exponential range cannot reach or cross zero".into()
        )
    );
    h.click("design:apply");
    assert_eq!(h.editor.state(), &before);
}

#[test]
fn a_default_outside_the_range_is_refused_at_the_field_and_never_applied() {
    let mut h = percent();
    h.set_scale(0, scale(200.0, 2000.0, Curve::Linear)).unwrap();
    h.click("design:apply");
    let before = h.editor.state().composites.clone();
    let draft = h.page().draft.clone();
    // 5 kHz is past the cutoff range's top: the control sits outside 0..1.
    h.editor.set_param(FILTER, "cutoff_hz", 5000.0);
    h.frames(2);
    h.click("design:default:set");
    assert_eq!(h.page().draft, draft);
    let (key, field, why) = h.page().display_note.clone().unwrap();
    assert_eq!((key, field), (h.key, "default"));
    assert!(why.contains("outside its range"), "{why}");
    h.hit("design:default:why");
    h.click("design:apply");
    assert_eq!(h.editor.state().composites, before);
}
