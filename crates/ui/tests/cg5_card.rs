//! The Perform cues card with groups: a lane per group (Sections first), group cues called by
//! their place in the lane, a section's picks as coloured dots that outline the picked cues
//! while it is hovered, and a header that says what plays now and, while something is queued,
//! what comes next with four beat dots counting down to its boundary.

use egui::epaint::{CircleShape, ClippedShape, RectShape, Shape};
use egui::{Color32, Event, Pos2, RawInput, Rect};
use kabl_core::ModuleId;
use kabl_ui::cues::{self, Active};
use kabl_ui::perform::{toggle_pin, BANKS};
use kabl_ui::{show, PatchEditor, UiState};

fn first(editor: &PatchEditor, kind: &str) -> ModuleId {
    *editor
        .state()
        .modules
        .iter()
        .find(|(_, m)| m.kind == kind)
        .unwrap_or_else(|| panic!("no {kind}"))
        .0
}

/// `patches/cue-macros` with its sequencer's banks pinned: a flat cues module (no groups).
fn cue_macros() -> PatchEditor {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/cue-macros");
    let mut editor = PatchEditor::from_log(kabl_core::load(&dir).expect("patch"));
    let seq = first(&editor, "seq");
    toggle_pin(&mut editor, seq, BANKS);
    editor
}

/// Adds a cue to group `g` that sets no sequencer and moves macro output 0: it plays or waits
/// as its group's active cue says.
fn macro_cue(editor: &mut PatchEditor, id: ModuleId, g: usize, name: &str) -> usize {
    let n = cues::add(editor, id, &|_| 0).expect("a free cue");
    let seqs: Vec<ModuleId> = editor
        .state()
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "seq")
        .map(|(&s, _)| s)
        .collect();
    for s in seqs {
        cues::set_target(editor, id, n, s, None);
    }
    let mac = first(editor, "macro");
    cues::set_macro(editor, id, n, mac, 0, Some(0.3));
    cues::rename(editor, id, n, name);
    cues::set_group(editor, id, n, g);
    n
}

struct Frame {
    hits: std::collections::BTreeMap<String, Rect>,
    texts: Vec<(String, Rect)>,
    rects: Vec<RectShape>,
    circles: Vec<CircleShape>,
}

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    t: f64,
    pointer: Option<Pos2>,
}

impl H {
    fn new(editor: PatchEditor) -> Self {
        let mut ui = UiState::default();
        ui.perform_open = true;
        ui.perform_tall = true;
        ui.drawer_open = false;
        kabl_ui::perform::rearm(&mut ui, -60.0);
        // The app's fonts, so text is measured as it paints.
        let ctx = egui::Context::default();
        kabl_ui::theme::install_fonts(&ctx);
        H {
            ctx,
            editor,
            ui,
            t: 0.0,
            pointer: None,
        }
    }

    fn frames(&mut self, n: usize) -> Frame {
        self.frames_at(n, egui::vec2(1440.0, 900.0))
    }

    /// Draws `n` frames at `size`, the pointer at `pointer`; what the last one recorded and
    /// painted.
    fn frames_at(&mut self, n: usize, size: egui::Vec2) -> Frame {
        let mut last = None;
        for _ in 0..n {
            let events = match self.pointer {
                Some(p) => vec![Event::PointerMoved(p)],
                None => vec![Event::PointerGone],
            };
            self.ctx.begin_pass(RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(self.t),
                events,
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
            circles: Vec::new(),
        };
        fn walk(s: &Shape, f: &mut Frame) {
            match s {
                Shape::Text(t) => f.texts.push((
                    t.galley.text().to_string(),
                    Rect::from_min_size(t.pos, t.galley.size()),
                )),
                Shape::Rect(r) => f.rects.push(r.clone()),
                Shape::Circle(c) => f.circles.push(*c),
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
    fn hit(&self, key: &str) -> Rect {
        *self
            .hits
            .get(key)
            .unwrap_or_else(|| panic!("nothing recorded as {key}"))
    }

    /// The texts painted inside `r`, left to right.
    fn texts_in(&self, r: Rect) -> Vec<&str> {
        let mut t: Vec<_> = self
            .texts
            .iter()
            .filter(|(t, b)| !t.trim().is_empty() && r.contains_rect(*b))
            .collect();
        t.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        t.into_iter().map(|(t, _)| t.as_str()).collect()
    }

    /// The circles painted inside `r`, left to right.
    fn circles_in(&self, r: Rect) -> Vec<CircleShape> {
        let mut c: Vec<_> = self
            .circles
            .iter()
            .filter(|c| r.contains(c.center))
            .copied()
            .collect();
        c.sort_by(|a, b| a.center.x.total_cmp(&b.center.x));
        c
    }

    /// The lanes of cues module `id`, top to bottom: (group, label rect).
    fn lanes(&self, id: ModuleId) -> Vec<(usize, Rect)> {
        let prefix = format!("pcue-lane:{id}.");
        let mut lanes: Vec<(usize, Rect)> = self
            .hits
            .iter()
            .filter_map(|(k, r)| Some((k.strip_prefix(&prefix)?.parse().ok()?, *r)))
            .collect();
        lanes.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        lanes
    }

    /// The colour of group `g`'s lane dot.
    fn lane_colour(&self, id: ModuleId, g: usize) -> Color32 {
        let lane = self.hit(&format!("pcue-lane:{id}.{g}"));
        self.circles_in(lane).first().expect("a lane dot").fill
    }

    /// The cues outlined as the hovered section's picks.
    fn picked(&self, id: ModuleId) -> Vec<usize> {
        let prefix = format!("pcue-picked:{id}.");
        self.hits
            .keys()
            .filter_map(|k| k.strip_prefix(&prefix)?.parse().ok())
            .collect()
    }

    fn no_ready(&self) {
        for (t, _) in &self.texts {
            assert!(!t.contains("Ready"), "{t:?} painted");
        }
    }
}

#[test]
fn a_flat_preset_shows_only_the_sections_lane() {
    let mut h = H::new(cue_macros());
    let id = first(&h.editor, "cues");
    let f = h.frames(4);
    let lanes = f.lanes(id);
    assert_eq!(
        lanes.iter().map(|l| l.0).collect::<Vec<_>>(),
        [0],
        "lanes {lanes:?}"
    );
    assert_eq!(f.texts_in(lanes[0].1), ["Sections"]);
    // Section pads keep their bare names.
    for c in cues::cues(h.editor.state(), id) {
        let pad = f.hit(&format!("pcue:{id}.{}", c.n));
        assert_eq!(f.texts_in(pad).first().copied(), Some(c.name.as_str()));
    }
}

#[test]
fn groups_get_a_lane_each_in_group_order_under_sections() {
    let mut editor = cue_macros();
    let id = first(&editor, "cues");
    for _ in 0..3 {
        cues::add_group(&mut editor, id).expect("a free group");
    }
    // Group 2 goes; 1 and 3 stay, 3 with no cues (its lane shows with no pads).
    cues::delete_group(&mut editor, id, 2);
    cues::rename_group(&mut editor, id, 1, "Drums");
    cues::rename_group(&mut editor, id, 3, "Stab");
    let four = macro_cue(&mut editor, id, 1, "Four");
    let broken = macro_cue(&mut editor, id, 1, "Broken");
    let sections: Vec<usize> = cues::cues(editor.state(), id)
        .iter()
        .filter(|c| cues::group_of(editor.state(), id, c.n) == 0)
        .map(|c| c.n)
        .collect();
    let mut h = H::new(editor);
    let f = h.frames(4);
    let lanes = f.lanes(id);
    assert_eq!(
        lanes.iter().map(|l| l.0).collect::<Vec<_>>(),
        [0, 1, 3],
        "lanes {lanes:?}"
    );
    for ((_, r), name) in lanes.iter().zip(["Sections", "Drums", "Stab"]) {
        assert_eq!(f.texts_in(*r), [name]);
    }
    let card = f.hit(&format!("pcard:{id}.{}", kabl_ui::perform::CUE_PADS));
    for &(_, r) in &lanes {
        assert!(card.contains_rect(r), "lane {r:?} off the card {card:?}");
    }
    // Each pad sits in its lane's row, after the label; a group's cue shows its place.
    let row = |g: usize| lanes.iter().find(|l| l.0 == g).unwrap().1;
    for &n in &sections {
        let pad = f.hit(&format!("pcue:{id}.{n}"));
        assert!(
            (pad.top() - row(0).top()).abs() < 0.5,
            "section {n} {pad:?}"
        );
    }
    for (n, text) in [(four, "1  Four"), (broken, "2  Broken")] {
        let pad = f.hit(&format!("pcue:{id}.{n}"));
        assert!((pad.top() - row(1).top()).abs() < 0.5, "cue {n} {pad:?}");
        assert!(pad.left() > row(1).right());
        assert_eq!(f.texts_in(pad), [text]);
    }
    // Every lane's dot has its own colour.
    let colours: Vec<Color32> = [0, 1, 3].iter().map(|&g| f.lane_colour(id, g)).collect();
    assert!(
        colours[0] != colours[1] && colours[1] != colours[2] && colours[0] != colours[2],
        "{colours:?}"
    );
}

#[test]
fn a_section_shows_its_valid_picks_and_outlines_them_while_hovered() {
    let mut editor = cue_macros();
    let id = first(&editor, "cues");
    cues::add_group(&mut editor, id).expect("group 1");
    cues::add_group(&mut editor, id).expect("group 2");
    let sections: Vec<usize> = cues::cues(editor.state(), id).iter().map(|c| c.n).collect();
    assert!(sections.len() >= 2, "cue-macros has two sections");
    let (s1, s2) = (sections[0], sections[1]);
    let x = macro_cue(&mut editor, id, 1, "X");
    let y = macro_cue(&mut editor, id, 1, "Y");
    let z = macro_cue(&mut editor, id, 2, "Z");
    cues::set_pick(&mut editor, id, s1, 1, Some(y));
    cues::set_pick(&mut editor, id, s1, 2, Some(z));
    // Section 2 picks X in group 1; X then moves to group 2, so the pick is stale.
    cues::set_pick(&mut editor, id, s2, 1, Some(x));
    cues::set_group(&mut editor, id, x, 2);
    assert_eq!(cues::picks(editor.state(), id, s2), []);
    // Now group 1 holds Y (place 1), group 2 holds X and Z (places 1 and 2).
    let mut h = H::new(editor);
    let f = h.frames(4);
    let (g1, g2) = (f.lane_colour(id, 1), f.lane_colour(id, 2));
    let pad1 = f.hit(&format!("pcue:{id}.{s1}"));
    let dots: Vec<Color32> = f.circles_in(pad1).iter().map(|c| c.fill).collect();
    assert_eq!(dots, [g1, g2], "section {s1}'s pick dots");
    let name1 = cues::cues(h.editor.state(), id)[0].name.clone();
    assert_eq!(f.texts_in(pad1), [name1.as_str(), "1", "2"]);
    let pad2 = f.hit(&format!("pcue:{id}.{s2}"));
    assert!(f.circles_in(pad2).is_empty(), "a stale pick has a dot");
    assert_eq!(f.texts_in(pad2).len(), 1, "{:?}", f.texts_in(pad2));
    assert_eq!(f.picked(id), Vec::<usize>::new(), "outlined with no hover");

    h.pointer = Some(pad1.center());
    let f = h.frames(3);
    let mut picked = f.picked(id);
    picked.sort();
    assert_eq!(picked, [y, z], "section {s1} hovered");
    // The outline is painted over each picked pad, in its group's colour.
    for (n, colour) in [(y, g1), (z, g2)] {
        let pad = f.hit(&format!("pcue:{id}.{n}"));
        assert!(
            f.rects
                .iter()
                .any(|r| r.rect == pad && r.stroke.color == colour),
            "cue {n} not outlined in its group's colour"
        );
    }

    h.pointer = Some(pad2.center());
    let f = h.frames(3);
    assert_eq!(f.picked(id), Vec::<usize>::new(), "section {s2} hovered");
}

#[test]
fn pads_say_playing_or_queued_and_the_header_counts_down_while_queued() {
    let mut editor = cue_macros();
    let id = first(&editor, "cues");
    cues::add_group(&mut editor, id).expect("group 1");
    cues::rename_group(&mut editor, id, 1, "Drums");
    macro_cue(&mut editor, id, 1, "Four");
    let broken = macro_cue(&mut editor, id, 1, "Broken");
    let mut h = H::new(editor);
    let clock = cues::cues(h.editor.state(), id)[0]
        .clock
        .expect("cue-macros' cues follow a clock");
    for c in cues::cues(h.editor.state(), id) {
        cues::set_clock(&mut h.editor, id, c.n, clock);
    }
    // Every sequencer on a bank no cue sets: no section plays.
    for (&s, m) in &h.editor.state().modules.clone() {
        if m.kind == "seq" {
            h.ui.seq_banks.insert(s, (3, None));
        }
    }
    let f = h.frames(3);
    f.no_ready();
    let card = f.hit(&format!("pcard:{id}.{}", kabl_ui::perform::CUE_PADS));
    let timing = f.hit(&format!("pcue-timing:{id}"));
    assert!(!f.hits.contains_key(&format!("pcue-beats:{id}")));
    assert!(
        !f.texts_in(card).contains(&"Next"),
        "Next with nothing queued"
    );
    assert!(
        !f.texts_in(card).contains(&"Now"),
        "Now with nothing playing"
    );

    // Broken waits for the bar, its clock at beat 3: two beats to go.
    h.ui.clock_pos.insert(clock, 8.0);
    h.ui.cue_active.insert(
        (id, 1),
        Active {
            n: broken,
            clock,
            at: Some(16.0),
        },
    );
    let f = h.frames(2);
    f.no_ready();
    let pad = f.hit(&format!("pcue:{id}.{broken}"));
    assert_eq!(f.texts_in(pad), ["2  Broken", "Queued"]);
    let bar = f
        .rects
        .iter()
        .find(|r| (r.rect.bottom() - pad.bottom()).abs() < 0.5 && r.rect.height() < 8.0)
        .expect("a progress bar along the queued pad's bottom");
    assert!((bar.rect.width() / pad.width() - 0.5).abs() < 0.02);
    let head = Rect::from_x_y_ranges(card.x_range(), card.top()..=timing.bottom());
    let texts = f.texts_in(head);
    let at = texts.iter().position(|t| *t == "Next").expect("Next");
    assert_eq!(texts[at + 1], "Drums 2");
    let beats = f.hit(&format!("pcue-beats:{id}"));
    assert!(head.contains_rect(beats) && !beats.intersects(timing));
    let dots: Vec<Color32> = f.circles_in(beats).iter().map(|c| c.fill).collect();
    assert_eq!(dots.len(), 4, "{dots:?}");
    assert!(
        dots[0] == dots[1] && dots[2] == dots[3] && dots[0] != dots[2],
        "two of four beats lit: {dots:?}"
    );
    // A beat later, one is left.
    h.ui.clock_pos.insert(clock, 12.0);
    let f = h.frames(1);
    let dots: Vec<Color32> = f.circles_in(beats).iter().map(|c| c.fill).collect();
    assert!(dots[0] != dots[1] && dots[1] == dots[3], "{dots:?}");

    // It lands: playing, filled, no Next and no dots; the header says what plays.
    h.ui.clock_pos.insert(clock, 16.0);
    let f = h.frames(2);
    f.no_ready();
    assert_eq!(f.texts_in(pad), ["2  Broken", "Playing"]);
    assert!(!f.hits.contains_key(&format!("pcue-beats:{id}")));
    let texts = f.texts_in(head);
    assert!(!texts.contains(&"Next"), "{texts:?}");
    let at = texts.iter().position(|t| *t == "Now").expect("Now");
    assert_eq!(texts[at + 1], "Drums 2");
}

#[test]
fn the_timing_chip_stays_clear_of_the_header_tools() {
    let mut editor = cue_macros();
    let id = first(&editor, "cues");
    cues::add_group(&mut editor, id).expect("group 1");
    macro_cue(&mut editor, id, 1, "Four");
    let mut h = H::new(editor);
    let key = format!("{id}.{}", kabl_ui::perform::CUE_PADS);
    for size in [egui::vec2(1440.0, 900.0), egui::vec2(760.0, 900.0)] {
        let card = h.frames_at(4, size).hit(&format!("pcard:{key}"));
        // Over the card the tools fade in.
        h.pointer = Some(card.center());
        let f = h.frames_at(20, size);
        h.pointer = None;
        let chip = f.hit(&format!("pcue-timing:{id}"));
        assert!(card.contains_rect(chip), "at {size:?}");
        for tool in ["pmenu", "pexplain"] {
            let r = f.hit(&format!("{tool}:{key}"));
            assert!(
                !chip.intersects(r),
                "at {size:?} chip {chip:?} over {tool} {r:?}"
            );
        }
        assert_eq!(f.texts_in(chip), ["Next bar"]);
        // The text is measured in the font the chip paints it with, so it keeps clear of the
        // outline on both sides.
        let text = f
            .texts
            .iter()
            .find(|(t, _)| t == "Next bar")
            .expect("the chip's text")
            .1;
        assert!(
            chip.shrink2(egui::vec2(3.0, 0.0)).contains_rect(text),
            "at {size:?} text {text:?} touches chip {chip:?}"
        );
    }
}

#[test]
fn a_cue_queued_by_a_section_pick_counts_down_to_the_sections_boundary() {
    use kabl_engine::patch_engine::Timing;
    let mut editor = cue_macros();
    let id = first(&editor, "cues");
    cues::add_group(&mut editor, id).expect("group 1");
    let broken = macro_cue(&mut editor, id, 1, "Broken");
    // Broken on its own would land on the next step; picked by a section on the bar, it waits
    // for the bar.
    cues::set_timing(&mut editor, id, broken, Timing::NextStep);
    let mut h = H::new(editor);
    let clock = cues::cues(h.editor.state(), id)[0]
        .clock
        .expect("cue-macros' cues follow a clock");
    cues::set_clock(&mut h.editor, id, broken, clock);
    for (&s, m) in &h.editor.state().modules.clone() {
        if m.kind == "seq" {
            h.ui.seq_banks.insert(s, (3, None));
        }
    }
    h.ui.clock_pos.insert(clock, 4.0);
    h.ui.cue_active.insert(
        (id, 1),
        Active {
            n: broken,
            clock,
            at: Some(16.0),
        },
    );
    let f = h.frames(2);
    let beats = f.hit(&format!("pcue-beats:{id}"));
    let dots: Vec<Color32> = f.circles_in(beats).iter().map(|c| c.fill).collect();
    assert_eq!(dots.len(), 4, "{dots:?}");
    assert!(
        dots[0] == dots[1] && dots[1] == dots[2] && dots[2] != dots[3],
        "three of four beats lit: {dots:?}"
    );
}
