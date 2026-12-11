//! The routing drawer's tabs and its patch-wide cable list.
use egui::epaint::{ClippedShape, Shape};
use egui::{Event, PointerButton, Pos2, RawInput, Rect};
use kabl_core::PortRef;
use kabl_ui::{show, PatchEditor, UiState};

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    size: egui::Vec2,
    t: f64,
    events: Vec<Event>,
    /// The last frame's painted shapes.
    shapes: Vec<ClippedShape>,
}

impl H {
    fn new() -> Self {
        Self::load("patches/reference")
    }

    fn load(patch: &str) -> Self {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(patch);
        let mut h = H {
            ctx: egui::Context::default(),
            editor: PatchEditor::from_log(kabl_core::load(&dir).expect("patch")),
            ui: UiState::default(),
            size: egui::vec2(1440.0, 900.0),
            t: 0.0,
            events: Vec::new(),
            shapes: Vec::new(),
        };
        h.frames(3);
        h
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                time: Some(self.t),
                events: std::mem::take(&mut self.events),
                ..Default::default()
            };
            self.t += 1.0 / 60.0;
            self.ctx.begin_pass(raw);
            let mut root = egui::Ui::new(
                self.ctx.clone(),
                egui::Id::new("root"),
                egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, self.size)),
            );
            show(&mut self.editor, &mut self.ui, &mut root);
            self.shapes = self.ctx.end_pass().shapes;
        }
    }

    fn click(&mut self, key: &str) {
        let p = self.ui.hits[key].center();
        self.events.push(Event::PointerMoved(p));
        self.frames(1);
        for pressed in [true, false] {
            self.events.push(Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
            self.frames(1);
        }
        self.frames(2);
    }
}

#[test]
fn the_cable_list_draws_rows_for_jack_cables() {
    let h = H::new();
    let jack_cables = h
        .editor
        .state()
        .cables
        .values()
        .filter(|c| {
            matches!(c.from, PortRef::Module { .. }) && matches!(c.to, PortRef::Module { .. })
        })
        .count();
    let rows =
        h.ui.hits
            .keys()
            .filter(|k| k.starts_with("cable-row:"))
            .count();
    assert!(jack_cables > 0);
    // Rows below the drawer's visible part are not drawn into hits, so count at most all.
    assert!(
        rows > 0 && rows <= jack_cables,
        "{rows} rows, {jack_cables} cables"
    );
}

/// The text shown inside `r`, left to right.
fn text_in(shapes: &[ClippedShape], r: Rect) -> String {
    fn walk(s: &Shape, clip: Rect, r: Rect, out: &mut Vec<(f32, String)>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, clip, r, out)),
            Shape::Text(t) => {
                let c = t.pos + t.galley.rect.center().to_vec2();
                // Text clipped away (the rack's, under the drawer) is not shown.
                if r.contains(c) && clip.contains(c) {
                    out.push((t.pos.x, t.galley.text().to_string()));
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for cs in shapes {
        walk(&cs.shape, cs.clip_rect, r, &mut out);
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    let words: Vec<String> = out.into_iter().map(|(_, t)| t).collect();
    words.join(" ")
}

/// Lichen's three sequencers all take the clock's gate: their rows name them Seq (1), Seq (2)
/// in rack order, as the rest of the app numbers same-named modules, so no two rows read alike.
#[test]
fn cable_rows_number_modules_that_share_a_name() {
    let mut h = H::load("patches/presets/lichen");
    h.ui.drawer_open = true;
    h.frames(3);
    // Rows scrolled out of the drawer are recorded but show nothing.
    let rows: Vec<(String, String)> =
        h.ui.hits
            .iter()
            .filter(|(k, _)| k.starts_with("cable-row:"))
            .map(|(k, r)| (k.clone(), text_in(&h.shapes, *r)))
            .filter(|(_, t)| !t.is_empty())
            .collect();
    assert!(rows.len() > 8, "{} rows shown", rows.len());
    let row = |id: u64| {
        rows.iter()
            .find(|(k, _)| *k == format!("cable-row:{id}"))
            .map(|(_, t)| t.clone())
            .unwrap_or_default()
    };
    // Cables 1 and 9: the clock's gate into the first and second sequencer's clock.
    assert_eq!(row(1), "01 Clock Gate → Seq (1) Clock");
    assert_eq!(row(9), "09 Clock Gate → Seq (2) Clock");
    let mut seen = std::collections::BTreeMap::new();
    for (k, t) in &rows {
        let route = t.split_once(' ').map_or(t.as_str(), |(_, r)| r);
        if let Some(other) = seen.insert(route.to_string(), k.clone()) {
            panic!("{k} and {other} both read {route:?}");
        }
    }
}

#[test]
fn the_explain_view_belongs_to_routing_and_the_routing_tab_closes_it() {
    let mut h = H::new();
    let id = *h.editor.state().modules.keys().next().unwrap();
    h.ui.selected_module = Some(id);
    h.frames(2);
    kabl_ui::explain::open(&mut h.ui, kabl_ui::explain::Subject::Module(id), None);
    h.frames(1);
    assert!(h.ui.explain.is_open());
    h.click("routing-tab");
    assert!(!h.ui.explain.is_open());
}

#[test]
fn the_inspect_tab_toggles_the_inspector() {
    let mut h = H::new();
    h.click("inspect-open");
    assert!(h.ui.inspect.open);
    h.click("routing-tab");
    assert!(!h.ui.inspect.open);
}

/// The plugin's "Not exposed to DAW" hint: shown under the inspected control it names, its
/// link asks the plugin to open the setting, and nothing shows without it (standalone).
#[test]
fn the_not_exposed_hint_links_to_the_setting_and_shows_only_when_set() {
    let mut h = H::new();
    let key = (4, "decay_ms".to_string());
    let hit = "not-exposed:4.decay_ms";
    h.ui.selected_module = Some(key.0);
    h.ui.inspected = Some(key.clone());
    h.frames(2);
    assert!(!h.ui.hits.contains_key(hit));

    h.ui.not_exposed = Some(((key.0, "attack_ms".into()), "advanced controls are off"));
    h.frames(2);
    assert!(!h.ui.hits.contains_key(hit), "another control's hint");

    h.ui.not_exposed = Some((key, "advanced controls are off"));
    h.frames(2);
    assert!(!h.ui.open_exposed);
    h.click(hit);
    assert!(h.ui.open_exposed);
}
