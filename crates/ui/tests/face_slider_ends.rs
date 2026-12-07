//! Composite face sliders print their range ends, clear of the readout and the handle, and
//! their groove stands out from the face in every built-in theme.
use egui::{Pos2, RawInput, Rect};
use kabl_core::composite::{Curve, Mapping, Scale};
use kabl_core::panel::{Kind, Panel, Placement};
use kabl_core::PortRef;
use kabl_ui::{composites, show, PatchEditor, UiState};

/// The default patch's filter.
const FILTER: u64 = 3;

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    t: f64,
    /// The face control's footprint.
    hit: String,
    /// Every string painted by the last frame, with its rect.
    texts: Vec<(String, Rect)>,
    /// Every circle painted by the last frame: centre and radius.
    circles: Vec<(Pos2, f32)>,
}

fn collect(shape: &egui::Shape, h: &mut H) {
    match shape {
        egui::Shape::Text(t) => h.texts.push((
            t.galley.text().to_string(),
            t.galley.rect.translate(t.pos.to_vec2()),
        )),
        egui::Shape::Circle(c) => h.circles.push((c.center, c.radius)),
        egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, h)),
        _ => {}
    }
}

impl H {
    /// The filter as a composite whose face is one slider of the default size on its cutoff,
    /// shown as 0-100 % when `mapped`.
    fn new(vertical: bool, mapped: bool) -> Self {
        let mut e = PatchEditor::seed_from(&kabl_standalone::default_patch());
        let id =
            composites::encapsulate(&mut e, [FILTER].into(), Default::default(), "Voice").unwrap();
        let target = PortRef::Param {
            id: FILTER,
            param: "cutoff_hz".into(),
        };
        composites::add_exposure(&mut e, id, target, true).unwrap();
        let mut c = e.state().composites[&id].clone();
        let key = *c.controls.keys().next().unwrap();
        if mapped {
            c.controls.get_mut(&key).unwrap().mapping = Some(Mapping {
                default: None,
                display: Scale {
                    lo: 0.0,
                    hi: 100.0,
                    curve: Curve::Linear,
                },
                unit: "%".into(),
                scales: vec![Scale {
                    lo: 20.0,
                    hi: 20000.0,
                    curve: Curve::Exponential,
                }],
            });
        }
        let mut panel = Panel::default();
        panel.placements.insert(
            key,
            Placement {
                kind: Kind::Slider,
                x: 12.0,
                y: 72.0,
                width: 120.0,
                height: 168.0,
                source: None,
                label: None,
                icons: Vec::new(),
            },
        );
        c.panel = Some(Box::new(panel));
        composites::set(&mut e, id, c).unwrap();
        let mut ui = UiState::default();
        ui.vertical_sliders = vertical;
        let mut h = H {
            ctx: egui::Context::default(),
            editor: e,
            ui,
            t: 0.0,
            hit: format!("composite:{id}:control:{key}"),
            texts: Vec::new(),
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
            self.texts.clear();
            self.circles.clear();
            for s in self.ctx.end_pass().shapes {
                collect(&s.shape, self);
            }
        }
    }

    /// The rects of the texts painted inside the face control.
    fn texts_in_face(&self) -> Vec<(String, Rect)> {
        let face = self.ui.hits[&self.hit];
        self.texts
            .iter()
            .filter(|(_, r)| face.contains(r.center()))
            .cloned()
            .collect()
    }

    /// The rects of every `text` inside the face control, lowest first: the readout strip
    /// is the bottom of the control.
    fn rects_of(&self, text: &str) -> Vec<Rect> {
        let mut v: Vec<Rect> = self
            .texts_in_face()
            .into_iter()
            .filter(|(s, _)| s == text)
            .map(|(_, r)| r)
            .collect();
        v.sort_by(|a, b| b.bottom().total_cmp(&a.bottom()));
        v
    }

    /// The slider handle: the largest circle inside the face control.
    fn handle(&self) -> Rect {
        let face = self.ui.hits[&self.hit];
        let (c, r) = self
            .circles
            .iter()
            .filter(|(c, _)| face.contains(*c))
            .copied()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("the slider draws its handle");
        Rect::from_center_size(c, egui::Vec2::splat(r * 2.0))
    }

    fn set_cutoff(&mut self, v: f32) {
        self.editor.set_param(FILTER, "cutoff_hz", v);
        self.frames(2);
    }
}

/// Sets the cutoff to each of `at` and checks that `ends` are painted inside the face, clear
/// of the readout (the cutoff's own text, lowest in the control) and of the handle.
fn assert_ends_clear(h: &mut H, ends: [&str; 2], at: &[(f32, &str)]) {
    for &(cutoff, shown) in at {
        h.set_cutoff(cutoff);
        let what = format!("vertical {}, cutoff {cutoff}", h.ui.vertical_sliders);
        let found = h.rects_of(shown);
        let readout = *found
            .first()
            .unwrap_or_else(|| panic!("{what}: no readout {shown:?} in {:?}", h.texts_in_face()));
        let handle = h.handle();
        for end in ends {
            let r = h
                .rects_of(end)
                .into_iter()
                .find(|r| *r != readout)
                .unwrap_or_else(|| {
                    panic!("{what}: no end label {end:?} in {:?}", h.texts_in_face())
                });
            assert!(
                !r.intersects(readout),
                "{what}: {end:?} {r:?} on the readout {readout:?}"
            );
            assert!(
                !r.intersects(handle),
                "{what}: {end:?} {r:?} on the handle {handle:?}"
            );
        }
    }
}

#[test]
fn a_mapped_face_slider_prints_its_ends_clear_of_readout_and_handle() {
    for vertical in [false, true] {
        let mut h = H::new(vertical, true);
        assert_ends_clear(
            &mut h,
            ["0 %", "100 %"],
            &[(20.0, "0 %"), (632.4555, "50 %"), (20000.0, "100 %")],
        );
    }
}

#[test]
fn an_unmapped_face_slider_prints_the_params_own_range() {
    let mut h = H::new(false, false);
    assert_ends_clear(
        &mut h,
        ["20 Hz", "20.00 kHz"],
        &[
            (20.0, "20 Hz"),
            (1000.0, "1.00 kHz"),
            (20000.0, "20.00 kHz"),
        ],
    );
}

#[test]
fn the_face_slider_groove_stands_at_three_to_one_on_the_face() {
    use kabl_ui::style::{builtin_a, builtin_b, contrast};
    for (name, f) in [("A", builtin_a as fn(bool) -> _), ("B", builtin_b)] {
        for dark in [false, true] {
            let st = f(dark);
            let c = contrast(
                kabl_ui::kit::face::slider_groove_color(&st),
                st.roles.surface,
            );
            assert!(c >= 3.0, "{name} dark {dark}: groove contrast {c:.2}");
        }
    }
}
