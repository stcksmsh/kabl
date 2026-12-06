//! Perform's mapping view ("KeyLab · show mapping"): a yellow badge on every control a hardware
//! control drives, labelled by what drives it, and none while the view is off; the view never
//! reaches the patch. The KeyLab Essential mk3 encoders drive the first macro module's macros.

use egui::{Event, Pos2, RawInput, Rect};
use kabl_core::{ModuleId, Vec2};
use kabl_modules::registry;
use kabl_ui::perform::{self, toggle_pin, BANKS, CUE_PADS, TRANSPORT};
use kabl_ui::{cues, routing, show, PatchEditor, UiState};

const KEYLAB: &str = "KL Essential 49 mk3 MIDI 24:0";
/// The KeyLab Essential mk3's encoders 1-8 in User 1 (`knob_maps::CONTROLLERS`).
const ENCODERS: [u8; 8] = [74, 71, 76, 77, 93, 18, 19, 16];

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    events: Vec<Event>,
    t: f64,
    clock: ModuleId,
    seq: ModuleId,
    mac: ModuleId,
    cues: ModuleId,
}

impl H {
    /// A clock, a sequencer, a macro and a cues module holding part groups `groups`, each pinned
    /// to Perform (the macro's eight knobs too), on the KeyLab's port.
    fn new(groups: &[usize]) -> Self {
        let mut editor = PatchEditor::new();
        let at = Vec2 { x: 0.0, y: 0.0 };
        let clock = editor.add_module("clock", at);
        let seq = editor.add_module("seq", at);
        let mac = editor.add_module("macro", at);
        let id = editor.add_module("cues", at);
        for g in groups {
            assert_eq!(cues::add_group(&mut editor, id), Some(*g));
        }
        toggle_pin(&mut editor, clock, TRANSPORT);
        for k in 1..=8 {
            toggle_pin(&mut editor, mac, &format!("m{k}"));
        }
        toggle_pin(&mut editor, id, CUE_PADS);
        toggle_pin(&mut editor, seq, BANKS);
        let mut h = H {
            ctx: egui::Context::default(),
            editor,
            ui: UiState::default(),
            events: Vec::new(),
            t: 0.0,
            clock,
            seq,
            mac,
            cues: id,
        };
        h.ui.perform_open = true;
        h.ui.perform_tall = true;
        h.ui.drawer_open = false;
        h.ui.midi_input = Some(KEYLAB.into());
        h
    }

    /// Adds a cue in group `g` (0 = Sections).
    fn cue(&mut self, g: usize) -> usize {
        let n = cues::add(&mut self.editor, self.cues, &|_| 0).unwrap();
        cues::set_group(&mut self.editor, self.cues, n, g);
        n
    }

    fn frames(&mut self, n: usize) {
        let size = egui::vec2(1440.0, 900.0);
        for _ in 0..n {
            self.ctx.begin_pass(RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                events: std::mem::take(&mut self.events),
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
            let _ = self.ctx.end_pass();
        }
    }

    fn click(&mut self, key: &str) {
        let at = self
            .ui
            .hits
            .get(key)
            .unwrap_or_else(|| panic!("no hit target {key}"))
            .center();
        self.events.push(Event::PointerMoved(at));
        self.frames(1);
        for pressed in [true, false] {
            self.events.push(Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
            self.frames(1);
        }
        self.frames(2);
    }

    /// Learns the next CC to `param` (`btn.<action>` for a button) of module `id`.
    fn learn_cc(&mut self, id: ModuleId, param: &str, cc: u8) {
        self.ui.learn = Some((id, param.to_string()));
        perform::apply_cc(&mut self.editor, &mut self.ui, &[(0, cc, 127)], self.t);
        assert!(self.ui.learn.is_none());
    }

    /// Learns `note` on channel 10 to cue `n`'s button.
    fn learn_note(&mut self, n: usize, note: u8) {
        self.ui.learn = Some((self.cues, format!("btn.cue.{n}")));
        let mut last = None;
        perform::note_on(&mut self.editor, &mut self.ui, &mut last, (9, note), self.t);
        assert!(self.ui.learn.is_none());
    }

    /// The badges drawn: control → label.
    fn badges(&self) -> Vec<(String, String)> {
        self.ui
            .hits
            .keys()
            .filter_map(|k| k.strip_prefix("map:")?.split_once('='))
            .map(|(c, l)| (c.to_string(), l.to_string()))
            .collect()
    }

    fn badge(&self, control: &str) -> Option<String> {
        let all: Vec<_> = self
            .badges()
            .into_iter()
            .filter(|(c, _)| c == control)
            .collect();
        assert!(all.len() <= 1, "{control}: one badge, not {all:?}");
        all.into_iter().next().map(|(_, l)| l)
    }

    fn value(&self, id: ModuleId, param: &str) -> f32 {
        let p = registry::info_for(&self.editor.state().modules[&id].kind)
            .and_then(|i| i.params.iter().find(|p| p.name == param))
            .unwrap();
        routing::base_value(self.editor.state(), id, p)
    }

    /// Turns encoder CC `cc` up from 0 (the macros start there), in steps, as the hardware
    /// sends it.
    fn turn(&mut self, cc: u8) {
        for v in (0..=60).step_by(3) {
            perform::apply_cc(&mut self.editor, &mut self.ui, &[(0, cc, v)], self.t);
            self.t += 0.02;
        }
        self.t += 2.0;
    }
}

/// With the view on, each bound control carries its label: the learned bindings (transport,
/// BPM, a macro, a bank, a cue) as what they are bound to, the KeyLab's pads and encoders as
/// A1-B8 and E1-E8, a learned one over the default. Off, none is drawn.
#[test]
fn the_toggle_badges_every_bound_control_and_off_draws_none() {
    let mut h = H::new(&[1, 2]);
    let s1 = h.cue(0);
    let s2 = h.cue(0);
    let s3 = h.cue(0);
    let g1 = h.cue(1);
    let g2 = h.cue(2);
    let (clock, seq, mac, id) = (h.clock, h.seq, h.mac, h.cues);
    h.learn_cc(clock, "btn.run", 20);
    h.learn_cc(clock, "bpm", 21);
    h.learn_cc(mac, "m1", 22);
    h.learn_cc(seq, "btn.bank.0", 23);
    h.learn_cc(clock, "btn.restart", 24);
    // Pad A1's note, learned to section 3: A1 then launches section 3, and section 1 has no pad.
    h.learn_note(s3, 40);
    h.frames(4);
    assert!(
        h.ui.hits.contains_key("show-mapping"),
        "the toggle is in the top bar"
    );
    assert_eq!(h.badges(), vec![], "off: no badge");

    h.click("show-mapping");
    assert!(h.ui.show_mapping);
    let want = [
        (format!("{clock}.run"), "CC 20"),
        (format!("{clock}.restart"), "CC 24"),
        (format!("{clock}.bpm"), "CC 21"),
        (format!("{mac}.m1"), "CC 22"),
        (format!("{mac}.m2"), "E2"),
        (format!("{mac}.m8"), "E8"),
        (format!("{seq}.bank.0"), "CC 23"),
        (format!("{id}.cue.{s2}"), "A2"),
        (format!("{id}.cue.{s3}"), "Note 40"),
        (format!("{id}.cue.{g1}"), "B1"),
        (format!("{id}.cue.{g2}"), "B5"),
    ];
    for (control, label) in &want {
        assert_eq!(h.badge(control).as_deref(), Some(*label), "{control}");
    }
    assert_eq!(
        h.badge(&format!("{id}.cue.{s1}")),
        None,
        "its pad's note is learned away"
    );
    assert_eq!(h.badge(&format!("{seq}.bank.1")), None, "not bound");
    for k in 3..=7 {
        assert_eq!(h.badge(&format!("{mac}.m{k}")), Some(format!("E{k}")));
    }

    // Another port: only the learned bindings keep a badge.
    h.ui.midi_input = Some("USB MIDI Keyboard 20:0".into());
    h.frames(2);
    assert_eq!(h.badge(&format!("{mac}.m2")), None);
    assert_eq!(h.badge(&format!("{id}.cue.{s2}")), None);
    assert_eq!(h.badge(&format!("{clock}.run")).as_deref(), Some("CC 20"));

    h.click("show-mapping");
    assert!(!h.ui.show_mapping);
    assert_eq!(h.badges(), vec![], "off again: no badge");
}

/// No controller and nothing learned: the toggle is there, and on it draws nothing.
#[test]
fn with_nothing_bound_the_view_shows_no_badge() {
    let mut h = H::new(&[]);
    h.cue(0);
    h.ui.midi_input = None;
    h.frames(4);
    h.click("show-mapping");
    assert!(h.ui.show_mapping);
    assert_eq!(h.badges(), vec![]);
}

/// A flat patch: bank A is cue n, bank B does nothing, so no B badge; a ninth cue has no pad.
#[test]
fn a_flat_patch_badges_bank_a_only() {
    let mut h = H::new(&[]);
    let n: Vec<_> = (0..10).map(|_| h.cue(0)).collect();
    h.ui.show_mapping = true;
    h.frames(4);
    let id = h.cues;
    for (k, c) in n.iter().enumerate().take(8) {
        assert_eq!(
            h.badge(&format!("{id}.cue.{c}")),
            Some(format!("A{}", k + 1))
        );
    }
    assert_eq!(h.badge(&format!("{id}.cue.{}", n[8])), None);
    assert_eq!(h.badge(&format!("{id}.cue.{}", n[9])), None);
    assert!(!h.badges().iter().any(|(_, l)| l.starts_with('B')));
}

/// Three groups: bank B's columns are the groups, top row cue 1, bottom row cue 2; a third cue
/// has no pad and no badge.
#[test]
fn three_groups_badge_bank_b_by_column() {
    let mut h = H::new(&[1, 2, 3]);
    let lanes: Vec<Vec<usize>> = (1..=3)
        .map(|g| (0..3).map(|_| h.cue(g)).collect())
        .collect();
    let (state, ui, id) = (h.editor.state(), &h.ui, h.cues);
    for (col, lane) in lanes.iter().enumerate() {
        let b = |n| perform::cue_binding(state, ui, id, n);
        assert_eq!(b(lane[0]), Some(format!("B{}", col + 1)));
        assert_eq!(b(lane[1]), Some(format!("B{}", col + 5)));
        assert_eq!(b(lane[2]), None);
    }
}

/// The view is UI state: the patch saved with it on is byte for byte the one saved with it off,
/// and toggling it adds nothing to the undo log.
#[test]
fn the_view_is_not_saved_in_the_patch() {
    let mut h = H::new(&[1]);
    h.cue(0);
    h.cue(1);
    h.frames(4);
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("cg8-mapping-save");
    let save = |h: &H, name: &str| {
        let d = dir.join(name);
        let _ = std::fs::remove_dir_all(&d);
        kabl_core::save(&d, h.editor.log()).unwrap();
        let mut files: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .map(|e| {
                let p = e.unwrap().path();
                (
                    p.file_name().unwrap().to_owned(),
                    std::fs::read(&p).unwrap(),
                )
            })
            .collect();
        files.sort();
        files
    };
    let off = save(&h, "off");
    let entries = h.editor.log().entries().len();
    h.click("show-mapping");
    assert!(h.ui.show_mapping);
    assert_eq!(h.editor.log().entries().len(), entries);
    assert_eq!(save(&h, "on"), off);
    let _ = std::fs::remove_dir_all(&dir);
}

/// KeyLab encoders 1-8 drive macros 1-8 of the first macro module on the KeyLab's port, nothing
/// on another port, and a CC learned to a macro takes it from its encoder.
#[test]
fn keylab_encoders_drive_the_first_macros_only_on_its_port_and_learned_wins() {
    let mut h = H::new(&[]);
    let mac = h.mac;
    for (k, &cc) in ENCODERS.iter().enumerate() {
        let m = format!("m{}", k + 1);
        let before = h.value(mac, &m);
        h.turn(cc);
        assert!(h.value(mac, &m) > before, "encoder {} moves {m}", k + 1);
    }

    let mut h = H::new(&[]);
    h.ui.midi_input = Some("USB MIDI Keyboard 20:0".into());
    for &cc in &ENCODERS {
        h.turn(cc);
    }
    for k in 1..=8 {
        assert_eq!(
            h.value(h.mac, &format!("m{k}")),
            0.0,
            "another port: m{k} stays"
        );
    }

    let mut h = H::new(&[]);
    let mac = h.mac;
    h.learn_cc(mac, "m1", 22);
    let m1 = h.value(mac, "m1");
    h.turn(ENCODERS[0]);
    assert_eq!(h.value(mac, "m1"), m1, "encoder 1 no longer drives m1");
    h.turn(22);
    assert!(h.value(mac, "m1") > m1, "the learned CC does");
}

/// A pad bank switched to Notes in the top bar's Pads menu loses its cue badges; the other bank
/// keeps its own.
#[test]
fn a_pad_bank_in_notes_shows_no_cue_badges() {
    let mut h = H::new(&[1]);
    let section = h.cue(0);
    let part = h.cue(1);
    h.ui.show_mapping = true;
    h.frames(4);
    let id = h.cues;
    let (a, b) = (format!("{id}.cue.{section}"), format!("{id}.cue.{part}"));
    assert_eq!(h.badge(&a), Some("A1".into()));
    assert_eq!(h.badge(&b), Some("B1".into()));
    h.click("pads-menu");
    h.click("pads:B.Notes");
    assert!(!cues::pads_launch(h.editor.state(), id, 1));
    assert_eq!(h.badge(&a), Some("A1".into()));
    assert_eq!(h.badge(&b), None);
    h.click("pads:A.Notes");
    assert!(!cues::pads_launch(h.editor.state(), id, 0));
    assert_eq!(h.badge(&a), None);
    assert_eq!(h.badge(&b), None);
    h.click("pads:B.Cues");
    assert_eq!(h.badge(&b), Some("B1".into()));
}
