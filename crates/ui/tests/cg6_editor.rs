//! The cues editor's groups, through real egui input: the groups list adds (at most four),
//! renames and deletes groups; each cue has a group dropdown and each section a pick dropdown
//! per group, refusing a pick over the launch limit; "Add cue" in a part group captures only
//! the targets the group owns, or asks which sequencers its first cue plays; sections count
//! their launch, and two groups setting one target warn. A flat preset shows only "Add group".

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::{ModuleId, Op, ParamTarget, Vec2};
use kabl_engine::patch_engine::Command;
use kabl_ui::{cues, show, PatchEditor, UiState};

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    events: Vec<Event>,
    t: f64,
    id: ModuleId,
    /// Every string painted by the last frame.
    texts: Vec<String>,
}

const SIZE: egui::Vec2 = egui::vec2(1440.0, 1400.0);

fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

/// A patch with a clock, `seqs` sequencers, one macro module and a cues module.
fn patch(seqs: usize) -> (PatchEditor, ModuleId, Vec<ModuleId>, ModuleId) {
    let mut editor = PatchEditor::new();
    let at = |y: f32| Vec2 { x: 24.0, y };
    editor.add_module("clock", at(0.0));
    let seqs = (0..seqs)
        .map(|k| editor.add_module("seq", at(300.0 * (k + 1) as f32)))
        .collect();
    let mac = editor.add_module("macro", at(-300.0));
    let id = editor.add_module("cues", at(-600.0));
    (editor, id, seqs, mac)
}

impl H {
    fn new(editor: PatchEditor, id: ModuleId) -> Self {
        let mut h = H {
            ctx: egui::Context::default(),
            editor,
            ui: UiState::default(),
            events: Vec::new(),
            t: 0.0,
            id,
            texts: Vec::new(),
        };
        h.settle();
        h.ui.drawer_open = true;
        h.ui.selected_module = Some(id);
        h.settle();
        h
    }

    fn frame(&mut self) {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events: std::mem::take(&mut self.events),
            modifiers: Modifiers::NONE,
            time: Some(self.t),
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
        self.texts.clear();
        for s in self.ctx.end_pass().shapes {
            texts(&s.shape, &mut self.texts);
        }
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame();
        }
    }

    fn has(&self, key: &str) -> bool {
        self.ui.hits.contains_key(key)
    }

    fn click(&mut self, key: &str) {
        let p = self
            .ui
            .hits
            .get(key)
            .unwrap_or_else(|| panic!("no hit target {key}"))
            .center();
        self.events.push(Event::PointerMoved(p));
        self.frame();
        for pressed in [true, false] {
            self.events.push(Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.frame();
        }
        self.settle();
    }

    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        self.settle();
    }

    /// Clicks group `g`'s name field, deletes `erase` characters, types `text` and presses Enter.
    fn rename_group(&mut self, g: usize, erase: usize, text: &str) {
        self.click(&format!("cue-group-name:{}.{g}", self.id));
        self.key(Key::End);
        for _ in 0..erase {
            self.key(Key::Backspace);
        }
        self.events.push(Event::Text(text.into()));
        self.settle();
        self.key(Key::Enter);
    }

    fn all(&self) -> Vec<cues::Cue> {
        cues::cues(self.editor.state(), self.id)
    }

    fn group_names(&self) -> Vec<String> {
        cues::groups(self.editor.state(), self.id)
            .into_iter()
            .map(|g| g.name)
            .collect()
    }

    fn param(&self, k: &str) -> Option<f32> {
        self.editor.state().modules[&self.id].params.get(k).copied()
    }
}

#[test]
fn a_flat_preset_shows_only_the_add_group_control() {
    let (mut editor, id, _, _) = patch(1);
    cues::add(&mut editor, id, &|_| 0);
    cues::add(&mut editor, id, &|_| 1);
    let mut h = H::new(editor, id);
    h.click(&format!("cue-card:{id}.1"));
    assert!(h.has(&format!("cue-group-add:{id}")));
    assert!(
        h.has(&format!("cue-add:{id}")),
        "the one Add button as before"
    );
    for k in ["cue-group-name:", "cue-group:", "cue-pick:", "cue-add:"] {
        let k = format!("{k}{id}.");
        assert!(!h.ui.hits.keys().any(|h| h.starts_with(&k)), "{k} drawn");
    }
    assert!(!h
        .texts
        .iter()
        .any(|t| t.starts_with("seq ") || t == "SECTIONS"));
}

#[test]
fn the_groups_list_adds_up_to_four_renames_and_deletes_in_one_undo_step() {
    let (mut editor, id, _, _) = patch(1);
    cues::add(&mut editor, id, &|_| 0);
    cues::add(&mut editor, id, &|_| 1);
    let mut h = H::new(editor, id);
    for _ in 0..5 {
        h.click(&format!("cue-group-add:{id}"));
    }
    assert_eq!(
        h.group_names(),
        ["Group 1", "Group 2", "Group 3", "Group 4"]
    );
    // One add is one undo step.
    assert!(h.editor.undo());
    h.settle();
    assert_eq!(h.group_names().len(), 3);

    h.rename_group(1, 0, " Drums");
    assert_eq!(h.group_names()[0], "Group 1 Drums");
    h.rename_group(1, "Group 1 Drums".len(), "");
    assert_eq!(
        h.group_names()[0],
        "Group 1",
        "empty falls back to the default"
    );
    h.rename_group(2, "Group 2".len(), "Stab");
    assert_eq!(h.group_names()[1], "Stab");

    // Cue 2 moves to Stab through its group dropdown, then Stab goes.
    h.click(&format!("cue-card:{id}.2"));
    h.click(&format!("cue-group:{id}.2"));
    h.click(&format!("cue-group-item:{id}.2.2"));
    assert_eq!(cues::group_of(h.editor.state(), id, 2), 2);
    let before = h.editor.state().clone();
    h.click(&format!("cue-group-delete:{id}.2"));
    assert_eq!(h.group_names(), ["Group 1", "Group 3"]);
    assert_eq!(cues::group_of(h.editor.state(), id, 2), 0);
    assert_eq!(h.param("cue2.group"), None);
    assert_eq!(h.all().len(), 2, "its cue is kept, as a section");
    assert!(h.editor.undo());
    assert_eq!(h.editor.state(), &before, "the delete is one undo step");
}

/// Sections 1 and 2 and two part groups of two cues each: group 1 sets the seqs `seqs[0]`, group
/// 2 the macro outputs 0 and 1.
fn grouped(seqs: usize) -> (H, Vec<ModuleId>, ModuleId, [usize; 4]) {
    let (mut editor, id, seqs, mac) = patch(seqs);
    cues::add_to(&mut editor, id, 0, &[(seqs[0], 0)], &[]).unwrap();
    cues::add_to(&mut editor, id, 0, &[(seqs[0], 1)], &[]).unwrap();
    cues::add_group(&mut editor, id);
    cues::add_group(&mut editor, id);
    let a = cues::add_to(&mut editor, id, 1, &[(seqs[0], 2)], &[]).unwrap();
    let b = cues::add_to(&mut editor, id, 1, &[(seqs[0], 3)], &[]).unwrap();
    let c = cues::add_to(&mut editor, id, 2, &[], &[(mac, 0, 0.2)]).unwrap();
    let d = cues::add_to(&mut editor, id, 2, &[], &[(mac, 1, 0.4)]).unwrap();
    (H::new(editor, id), seqs, mac, [a, b, c, d])
}

#[test]
fn a_sections_pick_dropdown_lists_its_groups_cues_and_keep() {
    let (mut h, _, _, [a, b, c, _]) = grouped(1);
    let id = h.id;
    // A group cue's card has a group dropdown but no picks.
    h.click(&format!("cue-card:{id}.{a}"));
    assert!(h.has(&format!("cue-group:{id}.{a}")));
    assert!(!h.has(&format!("cue-pick:{id}.{a}.2")));
    h.click(&format!("cue-card:{id}.1"));
    h.click(&format!("cue-pick:{id}.1.1"));
    for k in ["keep", &a.to_string(), &b.to_string()] {
        assert!(h.has(&format!("cue-pick-item:{id}.1.1.{k}")), "{k} offered");
    }
    for other in [1, 2, c] {
        assert!(!h.has(&format!("cue-pick-item:{id}.1.1.{other}")));
    }
    // Group cues go by their place in their lane, as on Perform.
    assert!(h.texts.iter().any(|t| *t == format!("2  Cue {b}")));
    h.click(&format!("cue-pick-item:{id}.1.1.{b}"));
    assert_eq!(h.param("cue1.pick.1"), Some(b as f32));
    assert_eq!(cues::picks(h.editor.state(), id, 1), [(1, b)]);
    h.click(&format!("cue-pick:{id}.1.1"));
    h.click(&format!("cue-pick-item:{id}.1.1.keep"));
    assert_eq!(h.param("cue1.pick.1"), None);

    // Moving a picked cue to another group drops the pick in the same undo step.
    cues::set_pick(&mut h.editor, id, 1, 1, Some(a));
    let before = h.editor.state().clone();
    h.settle();
    h.click(&format!("cue-card:{id}.{a}"));
    h.click(&format!("cue-group:{id}.{a}"));
    h.click(&format!("cue-group-item:{id}.{a}.2"));
    assert_eq!(h.param(&format!("cue{a}.group")), Some(2.0));
    assert_eq!(h.param("cue1.pick.1"), None);
    assert!(h.editor.undo());
    assert_eq!(h.editor.state(), &before);
}

#[test]
fn a_pick_over_the_launch_limit_is_refused_and_says_why() {
    let (mut h, seqs, _, [a, b, ..]) = grouped(17);
    let id = h.id;
    // Section 1 sets sixteen sequencers; cue b of group 1 a seventeenth.
    for &s in &seqs[1..16] {
        cues::set_target(&mut h.editor, id, 1, s, Some(0));
    }
    cues::set_target(&mut h.editor, id, b, seqs[16], Some(0));
    h.settle();
    assert!(cues::pick_fits(h.editor.state(), id, 1, 1, a));
    assert!(!cues::pick_fits(h.editor.state(), id, 1, 1, b));
    h.click(&format!("cue-card:{id}.1"));
    h.click(&format!("cue-pick:{id}.1.1"));
    let refused = format!("2  Cue {b}: over 16+16");
    assert!(h.texts.contains(&refused), "{:?}", h.texts);
    h.click(&format!("cue-pick-item:{id}.1.1.{b}"));
    assert_eq!(h.param("cue1.pick.1"), None, "the refused pick is not set");
    // The click closes the list, as any click on a menu does; the selection stays "keep".
    assert!(!h.has(&format!("cue-pick-item:{id}.1.1.{a}")));
    h.click(&format!("cue-pick:{id}.1.1"));
    h.click(&format!("cue-pick-item:{id}.1.1.{a}"));
    assert_eq!(h.param("cue1.pick.1"), Some(a as f32));
}

#[test]
fn adding_in_a_part_group_captures_only_the_targets_it_owns() {
    let (mut editor, id, seqs, mac) = patch(3);
    cues::add(&mut editor, id, &|_| 0);
    cues::add_group(&mut editor, id);
    let mut h = H::new(editor, id);
    let (s0, s1, s2) = (seqs[0], seqs[1], seqs[2]);
    for (s, b) in [(s0, 2), (s1, 1), (s2, 3)] {
        h.ui.seq_banks.insert(s, (b, None));
    }
    // The group owns nothing yet: its first cue asks which sequencers to include.
    h.click(&format!("cue-add:{id}.1"));
    assert_eq!(h.all().len(), 1);
    assert!(h.has(&format!("cue-include:{id}.{s2}")));
    // Including nothing adds nothing.
    h.click(&format!("cue-include-add:{id}"));
    assert_eq!(h.all().len(), 1);
    h.click(&format!("cue-include:{id}.{s0}"));
    h.click(&format!("cue-include:{id}.{s1}"));
    h.click(&format!("cue-include:{id}.{s1}"));
    h.click(&format!("cue-include:{id}.{s1}"));
    h.click(&format!("cue-include-add:{id}"));
    let first = h
        .all()
        .into_iter()
        .find(|c| c.n != 1)
        .expect("the first cue");
    assert_eq!(cues::group_of(h.editor.state(), id, first.n), 1);
    let mut got = first.targets.clone();
    got.sort();
    assert_eq!(got, [(s0, 2), (s1, 1)], "exactly the chosen sequencers");
    assert!(first.macros.is_empty());
    assert!(
        !h.has(&format!("cue-include:{id}.{s0}")),
        "the prompt closes"
    );

    // It owns s0, s1 and macro m1 now; s2 plays but is not the group's.
    cues::set_macro(&mut h.editor, id, first.n, mac, 0, Some(0.9));
    h.editor.edit(vec![Op::SetParam {
        target: ParamTarget::Module {
            id: mac,
            param: "m1".into(),
        },
        value: 0.3,
    }]);
    let now = h.ui.macro_now(h.editor.state(), mac, 0);
    // Owned targets are stored at their current bank whether playing or not.
    h.ui.seq_banks.insert(s0, (0, None));
    h.ui.seq_banks.remove(&s1);
    h.settle();
    h.click(&format!("cue-add:{id}.1"));
    let next = h.all().into_iter().last().unwrap();
    assert_ne!(next.n, first.n);
    assert_eq!(cues::group_of(h.editor.state(), id, next.n), 1);
    let mut got = next.targets.clone();
    got.sort();
    assert_eq!(got, [(s0, 0), (s1, 0)]);
    assert_eq!(next.macros, [(mac, 0, now)]);
    // One add is one undo step.
    assert!(h.editor.undo());
    assert_eq!(h.all().len(), 2);

    // A section added with groups holds every sequencer except the group's.
    h.click(&format!("cue-add:{id}.0"));
    let section = h.all().into_iter().last().unwrap();
    assert_eq!(cues::group_of(h.editor.state(), id, section.n), 0);
    assert_eq!(section.targets, [(s2, 3)]);
}

#[test]
fn capture_on_a_part_group_cue_sets_only_its_groups_targets() {
    let (mut h, seqs, mac, [a, _, c, _]) = grouped(3);
    let id = h.id;
    for (k, &s) in seqs.iter().enumerate() {
        h.ui.seq_banks.insert(s, (k + 1, None));
    }
    h.settle();
    let cue = |h: &H, n: usize| h.all().into_iter().find(|x| x.n == n).unwrap();
    // Group 1 owns seqs[0] only.
    h.click(&format!("cue-card:{id}.{a}"));
    h.click(&format!("cue-capture:{id}.{a}"));
    assert_eq!(cue(&h, a).targets, [(seqs[0], 1)]);
    assert!(cue(&h, a).macros.is_empty());
    // Group 2 owns macro outputs 1 and 2, no sequencer.
    h.click(&format!("cue-card:{id}.{c}"));
    h.click(&format!("cue-capture:{id}.{c}"));
    let got = cue(&h, c);
    assert!(got.targets.is_empty(), "{:?}", got.targets);
    let mut outs: Vec<_> = got.macros.iter().map(|m| (m.0, m.1)).collect();
    outs.sort();
    assert_eq!(outs, [(mac, 0), (mac, 1)]);
    // One capture is one undo step.
    assert!(h.editor.undo());
    assert_eq!(cue(&h, c).macros.len(), 1);
}

#[test]
fn a_new_section_leaves_group_targets_to_its_picks() {
    let (mut h, seqs, _, [a, ..]) = grouped(2);
    let id = h.id;
    h.ui.seq_banks.insert(seqs[0], (1, None));
    h.ui.seq_banks.insert(seqs[1], (2, None));
    h.settle();
    // Group 1 owns seqs[0]: neither add nor capture puts it in a section.
    h.click(&format!("cue-add:{id}.0"));
    let n = h.all().iter().map(|c| c.n).max().unwrap();
    assert_eq!(cues::group_of(h.editor.state(), id, n), 0);
    let targets = |h: &H| h.all().into_iter().find(|c| c.n == n).unwrap().targets;
    assert_eq!(targets(&h), [(seqs[1], 2)]);
    h.click(&format!("cue-card:{id}.{n}"));
    h.click(&format!("cue-capture:{id}.{n}"));
    assert_eq!(targets(&h), [(seqs[1], 2)]);
    // So its pick of group 1 launches the pick's bank: a sets seqs[0] to bank 2.
    cues::set_pick(&mut h.editor, id, n, 1, Some(a));
    let mut out = Vec::new();
    cues::launch(&mut out, h.editor.state(), id, n).unwrap();
    match out.as_slice() {
        [Command::Launch(l)] => {
            let mut got = l.targets[..l.count].to_vec();
            got.sort();
            assert_eq!(got, [(seqs[0], 2), (seqs[1], 2)]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_section_moved_into_a_group_drops_its_picks_in_one_undo_step() {
    let (mut h, _, _, [a, _, c, _]) = grouped(1);
    let id = h.id;
    cues::set_pick(&mut h.editor, id, 1, 1, Some(a));
    cues::set_pick(&mut h.editor, id, 1, 2, Some(c));
    let before = h.editor.state().clone();
    cues::set_group(&mut h.editor, id, 1, 2);
    assert_eq!(h.param("cue1.group"), Some(2.0));
    assert_eq!(h.param("cue1.pick.1"), None);
    assert_eq!(h.param("cue1.pick.2"), None);
    assert!(h.editor.undo());
    assert_eq!(h.editor.state(), &before);
}

#[test]
fn sections_count_their_launch_and_two_groups_on_one_target_warn() {
    let (mut h, seqs, mac, [a, _, c, d]) = grouped(2);
    let id = h.id;
    cues::set_target(&mut h.editor, id, 1, seqs[1], Some(0));
    cues::set_pick(&mut h.editor, id, 1, 1, Some(a));
    cues::set_pick(&mut h.editor, id, 1, 2, Some(c));
    h.settle();
    // Section 1: its two sequencers (group 1's seqs[0] is its own already) and c's macro.
    assert_eq!(cues::launch_counts(h.editor.state(), id, 1), (2, 1));
    assert!(
        h.texts.iter().any(|t| t == "seq 2/16 · macro 1/16"),
        "{:?}",
        h.texts
    );
    assert!(h.texts.iter().any(|t| t == "seq 1/16 · macro 0/16"));
    // Sections and group 1 both set seqs[0].
    let conflict = |h: &H| -> Vec<String> {
        h.texts
            .iter()
            .filter(|t| t.starts_with("Conflict: "))
            .cloned()
            .collect()
    };
    assert_eq!(
        conflict(&h),
        [format!(
            "Conflict: Seq #{} is set by Sections and Group 1",
            seqs[0]
        )]
    );
    // Group 1 also sets group 2's macro m2.
    cues::set_macro(&mut h.editor, id, a, mac, 1, Some(0.5));
    h.settle();
    assert_eq!(
        cues::conflicts(h.editor.state(), id),
        [
            (cues::Target::Seq(seqs[0]), vec![0, 1]),
            (cues::Target::Macro(mac, 1), vec![1, 2]),
        ]
    );
    assert!(conflict(&h).contains(&format!(
        "Conflict: Macro #{mac} m2 is set by Group 1 and Group 2"
    )));
    // Taking it back clears the warning.
    cues::set_macro(&mut h.editor, id, a, mac, 1, None);
    cues::set_macro(&mut h.editor, id, d, mac, 1, None);
    h.settle();
    assert_eq!(conflict(&h).len(), 1);
}
