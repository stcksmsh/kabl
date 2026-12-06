//! The Perform page at 1440 by 900: Transport over Sequences in a 300 px left column, Macros
//! over Cues at the right; the macros card paints only knob, value and name, the cues card
//! only its lane and pad names, and a pad says "Playing" (filled) or "Queued" (outlined, with a
//! bar along its bottom) or nothing when idle.

use egui::epaint::{ClippedShape, RectShape, Shape};
use egui::{Pos2, RawInput, Rect};
use kabl_core::ModuleId;
use kabl_ui::perform::{self, toggle_pin, BANKS};
use kabl_ui::{show, PatchEditor, UiState};

fn load(path: &str) -> PatchEditor {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../patches")
        .join(path);
    PatchEditor::from_log(kabl_core::load(&dir).expect("patch"))
}

fn first(editor: &PatchEditor, kind: &str) -> ModuleId {
    *editor
        .state()
        .modules
        .iter()
        .find(|(_, m)| m.kind == kind)
        .unwrap_or_else(|| panic!("no {kind}"))
        .0
}

/// `patches/cue-macros` with its sequencer's banks pinned: transport, macros, cues, sequences.
fn cue_macros() -> PatchEditor {
    let mut editor = load("cue-macros");
    let seq = first(&editor, "seq");
    toggle_pin(&mut editor, seq, BANKS);
    editor
}

struct Frame {
    hits: std::collections::BTreeMap<String, Rect>,
    texts: Vec<(String, Rect)>,
    rects: Vec<RectShape>,
}

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    t: f64,
}

impl H {
    fn new(editor: PatchEditor) -> Self {
        let mut ui = UiState::default();
        ui.perform_open = true;
        ui.perform_tall = true;
        ui.drawer_open = false;
        kabl_ui::perform::rearm(&mut ui, -60.0);
        H {
            ctx: egui::Context::default(),
            editor,
            ui,
            t: 0.0,
        }
    }

    /// Draws `n` frames at 1440 by 900; what the last one recorded and painted.
    fn frames(&mut self, n: usize) -> Frame {
        self.frames_at(n, egui::vec2(1440.0, 900.0))
    }

    fn frames_at(&mut self, n: usize, size: egui::Vec2) -> Frame {
        let mut last = None;
        for _ in 0..n {
            self.ctx.begin_pass(RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(self.t),
                ..Default::default()
            });
            self.t += 1.0 / 60.0;
            let mut root = egui::Ui::new(
                self.ctx.clone(),
                egui::Id::new("root"),
                egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
            );
            show(&mut self.editor, &mut self.ui, &mut root);
            last = Some(self.ctx.end_pass());
        }
        let out = last.expect("a frame");
        let mut f = Frame {
            hits: self.ui.hits.clone(),
            texts: Vec::new(),
            rects: Vec::new(),
        };
        fn walk(s: &Shape, f: &mut Frame) {
            match s {
                Shape::Text(t) => f.texts.push((
                    t.galley.text().to_string(),
                    Rect::from_min_size(t.pos, t.galley.size()),
                )),
                Shape::Rect(r) => f.rects.push(r.clone()),
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, f)),
                _ => {}
            }
        }
        out.shapes
            .iter()
            .for_each(|c: &ClippedShape| walk(&c.shape, &mut f));
        f
    }
}

impl Frame {
    fn card(&self, key: &str) -> Rect {
        *self
            .hits
            .iter()
            .find(|(k, _)| k.starts_with("pcard:") && k.ends_with(key))
            .unwrap_or_else(|| panic!("no {key} card"))
            .1
    }

    /// The texts painted inside `r`.
    fn texts_in(&self, r: Rect) -> Vec<&str> {
        self.texts
            .iter()
            .filter(|(t, b)| !t.trim().is_empty() && r.contains_rect(*b))
            .map(|(t, _)| t.as_str())
            .collect()
    }

    /// The cue pads, in cue order.
    fn pads(&self) -> Vec<Rect> {
        let mut pads: Vec<(usize, Rect)> = self
            .hits
            .iter()
            .filter_map(|(k, r)| {
                let n = k.strip_prefix("pcue:")?.rsplit_once('.')?.1.parse().ok()?;
                Some((n, *r))
            })
            .collect();
        pads.sort_by_key(|p| p.0);
        pads.into_iter().map(|p| p.1).collect()
    }

    /// The rect shapes painted exactly over `r`: the pad's fill, then its outline.
    fn over(&self, r: Rect) -> Vec<&RectShape> {
        self.rects
            .iter()
            .filter(|s| s.rect.min.distance(r.min) < 0.5 && s.rect.max.distance(r.max) < 0.5)
            .collect()
    }

    fn fill(&self, r: Rect) -> egui::Color32 {
        self.over(r)
            .first()
            .unwrap_or_else(|| panic!("no pad at {r:?}"))
            .fill
    }

    fn outline(&self, r: Rect) -> f32 {
        self.over(r)
            .iter()
            .map(|s| s.stroke.width)
            .fold(0.0, f32::max)
    }
}

#[test]
fn transport_and_sequences_left_macros_then_cues_right() {
    let mut h = H::new(cue_macros());
    let f = h.frames(4);
    let macros = f.card(&format!("pcard:macros.{}", first(&h.editor, "macro")));
    let (transport, seqs, cues) = (
        f.card(".transport"),
        f.card("pcard:sequences"),
        f.card(".cues"),
    );
    for (name, r) in [("transport", transport), ("sequences", seqs)] {
        assert!(
            (r.width() - 300.0).abs() < 1.0,
            "{name} is {} wide, not the 300 px left column",
            r.width()
        );
    }
    assert!(
        (transport.left() - seqs.left()).abs() < 0.5 && transport.bottom() <= seqs.top(),
        "transport {transport:?} over sequences {seqs:?}"
    );
    assert!(
        macros.left() > transport.right() && (macros.left() - cues.left()).abs() < 0.5,
        "macros {macros:?} and cues {cues:?} share the right column"
    );
    assert!(
        cues.top() >= macros.bottom(),
        "cues {cues:?} below macros {macros:?}"
    );
    // The macros card is sized to its knobs, not the old 390 px.
    assert!(macros.height() < 260.0, "macros {} tall", macros.height());
}

#[test]
fn no_cues_module_no_cues_card_and_no_sequencer_transport_alone() {
    // Acid Line pins the transport and its macros only.
    let mut h = H::new(load("presets/acid-line"));
    let f = h.frames(4);
    assert!(f.hits.keys().all(|k| !k.ends_with(".cues")), "a cues card");
    assert!(!f.hits.contains_key("pcard:sequences"), "a sequences card");
    let transport = f.card(".transport");
    assert!((transport.width() - 300.0).abs() < 1.0);
    let macros = f.card(&format!("pcard:macros.{}", first(&h.editor, "macro")));
    assert!(macros.left() > transport.right());
}

#[test]
fn macros_and_cues_paint_names_and_values_only() {
    // Gantry maps its macros to CC 20-23 and routes each to controls; cue-macros adds a
    // sequencer. Before, both painted CC chips, a "MIDI CC" note, destination lines and
    // "Ready" on every idle pad.
    for editor in [load("presets/gantry"), cue_macros()] {
        let mut h = H::new(editor);
        let f = h.frames(4);
        let state = h.editor.state().clone();
        let names: Vec<String> = perform::pins(&state)
            .iter()
            .map(|p| perform::pin_label(&state, p))
            .collect();
        let macros = f.card(&format!("pcard:macros.{}", first(&h.editor, "macro")));
        for t in f.texts_in(macros) {
            let ok = t.eq_ignore_ascii_case("macros")
                || ["?", "\u{2026}"].contains(&t)
                || t.chars().all(|c| c.is_ascii_digit())
                || names.iter().any(|n| n == t);
            assert!(ok, "the macros card paints {t:?}");
        }
        let cues_id = first(&h.editor, "cues");
        let cues = kabl_ui::cues::cues(&state, cues_id);
        // A grouped card adds lane labels (the group names), group pads titled "<n>  <name>"
        // and numbered <n>, and a "Now" / "Next" header that names sections and "<group> <n>"
        // joined by " · ".
        let groups = kabl_ui::cues::groups(&state, cues_id);
        let mut short = Vec::new();
        let mut numbers = Vec::new();
        for c in &cues {
            match groups
                .iter()
                .find(|g| g.g == kabl_ui::cues::group_of(&state, cues_id, c.n))
            {
                None => short.push(c.name.clone()),
                Some(g) => {
                    let k = 1 + cues
                        .iter()
                        .take_while(|o| o.n != c.n)
                        .filter(|o| kabl_ui::cues::group_of(&state, cues_id, o.n) == g.g)
                        .count();
                    short.push(format!("{} {k}", g.name));
                    numbers.push(k.to_string());
                    numbers.push(format!("{k}  {}", c.name));
                }
            }
        }
        let card = f.card(".cues");
        for t in f.texts_in(card) {
            let ok = t.eq_ignore_ascii_case("cues")
                || ["?", "\u{2026}", "Next bar", "Sections", "Playing", "Queued"].contains(&t)
                || cues.iter().any(|c| c.name == t)
                || (!groups.is_empty() && ["Now", "Next"].contains(&t))
                || groups.iter().any(|g| g.name == t)
                || numbers.iter().any(|s| s == t)
                || (!groups.is_empty()
                    && t.split(" \u{b7} ").all(|p| short.iter().any(|s| s == p)));
            assert!(ok, "the cues card paints {t:?}");
        }
        // Only the cues that exist get a pad.
        assert_eq!(f.pads().len(), cues.len(), "empty pads");
        // Nothing removed is painted anywhere on the page.
        for (t, _) in &f.texts {
            for gone in ["Ready", "MIDI CC", "moves nothing yet", "Learn"] {
                assert!(!t.contains(gone), "{gone:?} painted in {t:?}");
            }
            assert!(!t.starts_with("CC "), "a CC badge {t:?}");
            assert!(!t.contains(" more"), "a destination overflow {t:?}");
        }
    }
}

#[test]
fn pads_say_playing_or_queued_and_nothing_when_idle() {
    // Every Lichen cue sets bank A of every sequencer, so all four would land at the same bar.
    let mut editor = load("presets/lichen");
    let id = first(&editor, "cues");
    let state = editor.state().clone();
    for c in kabl_ui::cues::cues(&state, id) {
        for (&s, _) in state.modules.iter().filter(|(_, m)| m.kind == "seq") {
            kabl_ui::cues::set_target(&mut editor, id, c.n, s, Some(0));
        }
    }
    let mut h = H::new(editor);
    // Lichen maps cues 1-4 to CC 40-43: launch cue 2.
    let t = h.t;
    perform::apply_cc(&mut h.editor, &mut h.ui, &[(0, 41, 127)], t);
    perform::apply_cc(&mut h.editor, &mut h.ui, &[(0, 41, 0)], t);
    let f = h.frames(3);
    let pads = f.pads();
    assert_eq!(pads.len(), 4);
    let state = h.editor.state().clone();
    let cues = kabl_ui::cues::cues(&state, id);
    let words = |f: &Frame, i: usize| -> Vec<String> {
        f.texts_in(pads[i])
            .into_iter()
            .filter(|t| *t != cues[i].name)
            .map(str::to_string)
            .collect()
    };
    let (idle_fill, idle_outline) = (f.fill(pads[0]), f.outline(pads[0]));
    for i in [0, 2, 3] {
        assert!(
            words(&f, i).is_empty(),
            "idle pad {i} paints {:?}",
            words(&f, i)
        );
    }
    assert_eq!(words(&f, 1), ["Playing"]);
    assert_ne!(f.fill(pads[1]), idle_fill, "a playing pad is filled");

    // Every sequencer waits for the banks cue 2 sets, a quarter of the way to the bar: cue 2
    // is queued (as in scene_states.rs).
    for c in &cues {
        for &(s, b) in &c.targets {
            h.ui.seq_banks.insert(s, (b, Some(b)));
        }
    }
    h.ui.clock_pos
        .insert(cues[1].clock.expect("cue 2 follows a clock"), 4.0);
    let f = h.frames(1);
    assert_eq!(words(&f, 1), ["Queued"]);
    assert_eq!(f.fill(pads[1]), idle_fill, "a queued pad is not filled");
    assert!(
        f.outline(pads[1]) > idle_outline,
        "a queued pad is outlined"
    );
    let bar = f
        .rects
        .iter()
        .find(|r| {
            (r.rect.bottom() - pads[1].bottom()).abs() < 0.5
                && (r.rect.left() - pads[1].left()).abs() < 0.5
                && r.rect.height() < 8.0
        })
        .expect("a progress bar along the queued pad's bottom");
    assert!(
        (bar.rect.width() / pads[1].width() - 0.25).abs() < 0.02,
        "bar {} of {}",
        bar.rect.width(),
        pads[1].width()
    );
}

#[test]
fn twenty_cues_wrap_into_rows_inside_their_card() {
    // Twenty cues wrap into three rows of eight; every row stays inside the cues card and off
    // every other card, in the columns, the narrow and the short layouts.
    let mut editor = cue_macros();
    let id = first(&editor, "cues");
    while kabl_ui::cues::cues(editor.state(), id).len() < 20 {
        kabl_ui::cues::add(&mut editor, id, &|_| 0).expect("a free cue");
    }
    let mut h = H::new(editor);
    // Look B paints each card's panel at the size it was given, so a card that grows past it
    // shows pads off its panel.
    h.ui.theme = "kabl.look_b".into();
    for size in [
        egui::vec2(1440.0, 900.0),
        egui::vec2(760.0, 900.0),
        egui::vec2(1440.0, 480.0),
    ] {
        let f = h.frames_at(4, size);
        let pads = f.pads();
        assert_eq!(pads.len(), 20, "at {size:?}");
        let card = f.card(".cues");
        // The panel is the shortest card-wide rect painted from the card's corner (the frame,
        // drawn after the content, takes the size the content grew to).
        let panel = f
            .rects
            .iter()
            .filter(|r| {
                r.rect.min.distance(card.min) < 0.5
                    && (r.rect.width() - card.width()).abs() < 0.5
                    && r.rect.height() > 60.0
            })
            .map(|r| r.rect)
            .min_by(|a, b| a.height().total_cmp(&b.height()))
            .expect("the cues card's panel");
        assert!(
            (panel.max - card.max).length() < 0.5,
            "at {size:?} the cues card {card:?} outgrew its panel {panel:?}"
        );
        for (i, p) in pads.iter().enumerate() {
            assert!(
                panel.contains_rect(*p),
                "at {size:?} pad {} {p:?} is off the cues card's panel {panel:?}",
                i + 1
            );
            for (k, r) in f.hits.iter().filter(|(k, _)| k.starts_with("pcard:")) {
                if r.contains_rect(card) || card.contains_rect(*r) {
                    continue;
                }
                assert!(
                    !r.intersects(*p),
                    "at {size:?} pad {} {p:?} overlaps {k} {r:?}",
                    i + 1
                );
            }
        }
    }
}
