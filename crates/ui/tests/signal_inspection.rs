//! D03 through real egui input on the factory sounds: selecting a signal never edits,
//! measurements are accepted only for the current selection and graph lineage, "Why no
//! sound?" keeps facts, measurements and possibilities apart, the comparison reference restores
//! as one undo step, and the recipes start through the ordinary document protection.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::{PatchState, PortRef};
use kabl_engine::patch_engine::Command;
use kabl_engine::probe::{LaneStats, ProbeReport, ProbeStatus, ProbeTarget, PROBE_LANES};
use kabl_ui::browser::{is_modified, Dialog, DocOrigin};
use kabl_ui::inspect::{self, Context, Sel, Status};
use kabl_ui::library::Library;
use kabl_ui::{compare, lessons, show, PatchEditor, UiState};
use std::collections::HashMap;
use std::path::PathBuf;

fn factory() -> PathBuf {
    kabl_ui::library::built_factory_dir()
}

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    size: egui::Vec2,
    events: Vec<Event>,
    t: f64,
    _user: tempfile::TempDir,
}

impl H {
    fn new(w: f32, h: f32) -> Self {
        let user = tempfile::tempdir().unwrap();
        let mut ui = UiState::default();
        ui.library = Some(Library::open(Some(factory()), user.path().to_path_buf()));
        ui.inspect.audio = true;
        let mut h = H {
            ctx: egui::Context::default(),
            editor: PatchEditor::seed_from(&kabl_standalone::default_patch()),
            ui,
            size: egui::vec2(w, h),
            events: Vec::new(),
            t: 0.0,
            _user: user,
        };
        h.frame();
        h.frame();
        h
    }

    /// Opens a factory sound the way the browser does (no unsaved work here).
    fn open(&mut self, id: &str) {
        kabl_ui::browser::request(
            &mut self.editor,
            &mut self.ui,
            kabl_ui::browser::Pending::Open(id.into()),
        );
        self.frame();
        self.frame();
        self.editor.take_dirty();
        // main.rs clears these when it sends the fresh graph.
        self.ui.loaded = false;
        self.ui.load_stopped = false;
        self.ui.launches.clear();
    }

    fn frame(&mut self) {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events: std::mem::take(&mut self.events),
            time: Some(self.t),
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
        let _ = self.ctx.end_pass();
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
        self.frame();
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
        self.frame();
        self.frame();
    }

    fn snapshot(&self) -> (PatchState, usize, bool, bool) {
        (
            self.editor.state().clone(),
            self.editor.log().all_entries().len(),
            self.editor.can_undo(),
            is_modified(&self.editor, &self.ui),
        )
    }

    /// The last Inspect command sent, if any; clears the queue.
    fn sent(&mut self) -> Option<Option<ProbeTarget>> {
        let last = self.ui.launches.iter().rev().find_map(|c| match c {
            Command::Inspect(t) => Some(*t),
            _ => None,
        });
        self.ui.launches.clear();
        last
    }

    /// Selects output `port` of `id` with the drawer's port button.
    fn inspect(&mut self, id: u64, port: &str) -> ProbeTarget {
        self.ui.selected_module = Some(id);
        if !self.ui.inspect.open {
            self.click("inspect-open");
        }
        self.frame();
        self.click(&format!("inspect-port:{id}.{port}"));
        self.sent().flatten().expect("an Inspect command")
    }
}

fn report(t: &ProbeTarget, generation: u64, seq: u64, lane: LaneStats) -> ProbeReport {
    let mut lanes = [LaneStats::default(); PROBE_LANES];
    lanes[0] = lane;
    ProbeReport {
        token: t.token,
        generation,
        seq,
        end_sample: 0,
        status: ProbeStatus::Measured,
        fading: false,
        samples: 2432,
        lanes: 1,
        lanes_total: 1,
        voiced: false,
        lane: lanes,
        view: Default::default(),
    }
}

fn level(x: f32) -> LaneStats {
    LaneStats {
        min: -x,
        max: x,
        peak: x,
        sum_sq: x * x * 2432.0,
        last: x,
        ..Default::default()
    }
}

// patches/init-keyboard: MIDI #1, Osc #2, Filter #3, VCA #4, Output #5, ADSR #6.
const INIT: &str = "factory:init-keyboard";

#[test]
fn selecting_opening_and_closing_inspection_never_edits() {
    for (w, hgt) in [(1280.0, 800.0), (1440.0, 900.0)] {
        let mut h = H::new(w, hgt);
        h.open(INIT);
        let before = h.snapshot();
        let t = h.inspect(4, "out");
        assert_eq!((t.module, t.port, t.kind), (4, 0, "vca"));
        let t2 = h.inspect(6, "out");
        assert!(t2.token > t.token, "a new selection, a new token");
        assert!(Rect::from_min_size(Pos2::ZERO, h.size).contains_rect(h.ui.hits["why"]));
        h.click("why");
        h.click("inspect-close");
        assert_eq!(h.sent(), Some(None), "closing turns measurement off");
        // Closing the drawer also stops it.
        h.inspect(6, "out");
        h.click("routing");
        assert_eq!(h.sent(), Some(None));
        assert_eq!(h.snapshot(), before, "no edit, no undo step, not modified");
        assert!(!h.editor.take_dirty(), "no rebuild");
        assert!(h.ui.transport.is_empty());
    }
}

#[test]
fn only_current_measurements_are_shown_as_current() {
    let mut h = H::new(1440.0, 900.0);
    h.open(INIT);
    h.ui.inspect.rebuilt(10, None, h.editor.state(), h.t);
    let t = h.inspect(4, "out");
    let now = h.t;
    let st = |h: &H| h.ui.inspect.status(h.editor.state(), h.t);
    assert_eq!(st(&h), Status::Waiting);
    // Another selection's report is ignored.
    let mut other = t;
    other.token += 99;
    assert!(!h
        .ui
        .inspect
        .accept(report(&other, 10, 0, level(0.5)), now, 0.0));
    assert!(h.ui.inspect.accept(report(&t, 10, 0, level(0.5)), now, 0.0));
    assert_eq!(st(&h), Status::Live);

    // A parameter edit: the older graph's report still counts (labelled while the edit
    // compiles), so a turning knob keeps its meter.
    h.editor.set_param(3, "cutoff_hz", 900.0);
    h.ui.inspect.rebuilt(11, None, h.editor.state(), h.t);
    assert!(h.ui.inspect.accept(report(&t, 10, 1, level(0.4)), h.t, 0.0));
    // A topology edit: reports from before it are not the patch on screen.
    h.editor
        .disconnect(*h.editor.state().cables.keys().next().unwrap());
    h.ui.inspect.rebuilt(12, None, h.editor.state(), h.t);
    assert!(!h.ui.inspect.accept(report(&t, 11, 2, level(0.4)), h.t, 0.0));
    assert!(h.ui.inspect.accept(report(&t, 12, 3, level(0.3)), h.t, 0.0));
    // Overlapping swaps can't move it back.
    assert!(!h.ui.inspect.accept(report(&t, 11, 4, level(0.3)), h.t, 0.0));
    assert_eq!(
        h.ui.inspect.dropped, 1,
        "seq 2 was accepted-rejected, seq gap counted once"
    );

    // A failed compile: unavailable, never an old value as current.
    h.ui.inspect
        .rebuilt(13, Some("boom".into()), h.editor.state(), h.t);
    assert!(matches!(st(&h), Status::NotCompiled(_)));
    assert!(!h.ui.inspect.accept(report(&t, 12, 5, level(0.3)), h.t, 0.0));

    // Stale after half a second without reports.
    h.ui.inspect.rebuilt(14, None, h.editor.state(), h.t);
    assert!(h.ui.inspect.accept(report(&t, 14, 6, level(0.3)), h.t, 0.0));
    for _ in 0..40 {
        h.frame();
    }
    assert!(matches!(st(&h), Status::Stale(a) if a > 0.5));

    // Deleting the module: missing; undo brings it back.
    h.editor.remove_module(4);
    h.frame();
    assert_eq!(st(&h), Status::Missing(4));
    h.editor.undo();
    h.frame();
    assert_ne!(st(&h), Status::Missing(4));
}

#[test]
fn retry_resets_inspection_lineage_and_resends_selection() {
    for old_generation in [2, 20] {
        let mut h = H::new(1440.0, 900.0);
        h.open(INIT);
        h.ui.inspect
            .rebuilt(old_generation, None, h.editor.state(), h.t);
        let old = h.inspect(4, "out");
        assert!(h
            .ui
            .inspect
            .accept(report(&old, old_generation, 0, level(0.5)), h.t, 0.0));
        assert_eq!(h.ui.inspect.status(h.editor.state(), h.t), Status::Live);
        h.ui.inspect.reset_audio_session(h.t);
        h.ui.inspect.rebuilt(2, None, h.editor.state(), h.t);
        h.ui.inspect.audio = true;
        assert!(h.ui.inspect.reports.is_empty());
        assert!(!h
            .ui
            .inspect
            .accept(report(&old, 2, 1, level(0.5)), h.t, 0.0));
        h.frame();
        let new = h.sent().flatten().expect("session resends selected signal");
        assert!(new.token > old.token);
        assert!(h
            .ui
            .inspect
            .accept(report(&new, 2, 0, level(0.5)), h.t, 0.0));
        assert_eq!(h.ui.inspect.status(h.editor.state(), h.t), Status::Live);
    }
}

#[test]
fn another_sound_never_inherits_a_measurement_by_reused_id() {
    let mut h = H::new(1440.0, 900.0);
    h.open(INIT);
    let t = h.inspect(4, "out");
    assert!(h.ui.inspect.accept(report(&t, 1, 0, level(0.5)), h.t, 0.0));
    // The pluck recipe patch has a VCA #4 too.
    h.open("factory:recipes/pluck-to-pad");
    assert!(
        h.ui.inspect.sel.is_none(),
        "selection dropped with the old sound"
    );
    assert!(!h.ui.inspect.accept(report(&t, 2, 1, level(0.5)), h.t, 0.0));
}

#[test]
fn a_stuck_command_queue_is_retried() {
    let mut h = H::new(1440.0, 900.0);
    h.open(INIT);
    let t = h.inspect(4, "out");
    for _ in 0..80 {
        h.frame();
    }
    assert_eq!(h.sent(), Some(Some(t)), "re-sent after waiting");
    assert_eq!(
        h.ui.inspect.status(h.editor.state(), h.t),
        Status::NotArriving
    );
}

fn cx<'a>(
    clocks: &'a HashMap<u64, bool>,
    tap: Option<(&'a Sel, kabl_modules::PortType, Option<inspect::Summary>)>,
) -> Context<'a> {
    Context {
        clock_running: clocks,
        output_level: Some(0.0),
        tap,
        midi_input: None,
        sample_rate: 48000.0,
        output: None,
    }
}

fn summary(t_stats: LaneStats, lanes: usize) -> inspect::Summary {
    let mut i = inspect::Inspect::default();
    i.audio = true;
    i.select(
        Sel {
            id: 1,
            port: "x".into(),
        },
        0.0,
    );
    // token 1 after the first select
    let mut r = report(
        &ProbeTarget {
            token: 1,
            module: 1,
            port: 0,
            kind: "x",
        },
        0,
        0,
        t_stats,
    );
    r.lanes = lanes as u8;
    r.lanes_total = lanes as u16;
    r.voiced = lanes > 1;
    r.lane[..lanes].fill(t_stats);
    assert!(i.accept(r, 0.0, 0.0));
    i.summary(0.0).unwrap()
}

fn init_state() -> PatchState {
    kabl_core::format::load_kabl(&factory().join("init-keyboard.kabl"))
        .unwrap()
        .state()
        .clone()
}

fn cable_to(s: &PatchState, id: u64, port: &str) -> u64 {
    *s.cables
        .iter()
        .find(|(_, c)| matches!(&c.to, PortRef::Module { id: i, port: p } if *i == id && p == port))
        .unwrap()
        .0
}

#[test]
fn why_no_sound_a_removed_connection_is_a_graph_fact() {
    let clocks = HashMap::new();
    let mut s = init_state();
    let c = cable_to(&s, 5, "in");
    s.cables.remove(&c);
    let d = inspect::diagnose(&s, Some(2), &cx(&clocks, None));
    assert!(
        d.facts
            .iter()
            .any(|f| f.contains("Nothing is plugged into Output.")),
        "{d:?}"
    );
    assert!(d
        .facts
        .iter()
        .any(|f| f.contains("No signal cable path leads from VA Oscillator to Output")));
    // Facts only from the graph; no measurement is claimed.
    assert!(d.measured.iter().all(|m| !m.contains("peak")));
}

#[test]
fn why_no_sound_a_missing_trigger_is_an_observation() {
    let clocks = HashMap::new();
    let s = init_state();
    // MIDI #1 gate observed for a second: no edge, 8 lanes.
    let sel = Sel {
        id: 1,
        port: "gate".into(),
    };
    let sum = summary(LaneStats::default(), 8);
    let d = inspect::diagnose(
        &s,
        None,
        &cx(
            &clocks,
            Some((&sel, kabl_modules::PortType::Gate, Some(sum))),
        ),
    );
    assert!(
        d.measured
            .iter()
            .any(|m| m.contains("MIDI In gate: no rising edge above 0.5 over the last")),
        "{d:?}"
    );
    assert!(d
        .possible
        .iter()
        .any(|p| p.contains("No key started a note")));
    assert!(
        !d.facts
            .iter()
            .any(|f| f.contains("No cable") || f.contains("Nothing is plugged")),
        "the graph is fine: {d:?}"
    );
    // The same patch with the envelope's gate cable removed: a graph fact names it.
    let mut broken = s.clone();
    let c = cable_to(&broken, 6, "gate");
    broken.cables.remove(&c);
    let d = inspect::diagnose(&broken, Some(4), &cx(&clocks, None));
    assert!(
        d.facts
            .iter()
            .any(|f| f.contains("No cable into: ADSR Envelope gate")),
        "{d:?}"
    );
}

#[test]
fn why_no_sound_does_not_diagnose_a_valid_quiet_or_stopped_patch() {
    // A held gate (no new edge) and a stopped piece are not faults.
    let s = init_state();
    let clocks = HashMap::new();
    let sel = Sel {
        id: 1,
        port: "gate".into(),
    };
    let held = LaneStats {
        min: 1.0,
        max: 1.0,
        peak: 1.0,
        high: 2432,
        last: 1.0,
        ..Default::default()
    };
    let d = inspect::diagnose(
        &s,
        None,
        &cx(
            &clocks,
            Some((&sel, kabl_modules::PortType::Gate, Some(summary(held, 1)))),
        ),
    );
    assert!(d.measured.iter().any(|m| m.contains("held high")), "{d:?}");
    assert!(
        d.facts.iter().all(|f| f.starts_with("Signal path")),
        "nothing wrong in the graph: {d:?}"
    );
    assert!(
        !d.possible.iter().any(|p| p.contains("No key started")),
        "a held key is not a missing trigger: {d:?}"
    );

    let piece = kabl_core::format::load_kabl(&factory().join("interlocking.kabl"))
        .unwrap()
        .state()
        .clone();
    let stopped = HashMap::from([(1u64, false)]);
    let d = inspect::diagnose(&piece, None, &cx(&stopped, None));
    assert_eq!(
        d.facts,
        vec!["Clock is stopped (transport): what it drives gets no new steps.".to_string()]
    );
    // Audio measured at a stage: present signal points downstream, not at a fault.
    let sel = Sel {
        id: 11,
        port: "out".into(),
    };
    let running = HashMap::new();
    let d = inspect::diagnose(
        &piece,
        None,
        &cx(
            &running,
            Some((
                &sel,
                kabl_modules::PortType::Audio,
                Some(summary(level(0.2), 1)),
            )),
        ),
    );
    assert!(
        d.facts.iter().all(|f| f.starts_with("Signal path")),
        "{d:?}"
    );
    assert!(d
        .possible
        .iter()
        .any(|p| p.contains("inspect the next stage, Mixer")));
}

#[test]
fn why_no_sound_names_the_output_the_engine_plays() {
    let mut s = init_state();
    s.modules.insert(
        9,
        kabl_core::ModuleState {
            kind: "out".into(),
            pos: kabl_core::Vec2 { x: 0.0, y: 0.0 },
            params: Default::default(),
        },
    );
    let clocks = HashMap::new();
    let d = inspect::diagnose(&s, Some(4), &cx(&clocks, None));
    assert!(
        d.facts
            .iter()
            .any(|f| f.contains("2 Output modules: the engine plays only Output (2) (the last in its processing order); Output (1) is not heard.")),
        "{d:?}"
    );
}

#[test]
fn a_restore_is_one_undo_step_and_keeps_the_working_version() {
    let mut h = H::new(1440.0, 900.0);
    h.open("factory:palette/pad");
    h.frame();
    h.click("compare-open");
    let log_before = h.editor.log().all_entries().len();
    h.click("compare-capture");
    assert_eq!(
        h.editor.log().all_entries().len(),
        log_before,
        "capture edits nothing"
    );
    assert!(!is_modified(&h.editor, &h.ui));
    let reference = h.editor.state().clone();
    // An experiment plus an unrelated edit, a new module, a label and a route change.
    h.editor.set_param(7, "cutoff_hz", 333.0);
    h.editor.set_param(8, "attack_ms", 5.0);
    let added = h
        .editor
        .add_module("noise", kabl_core::Vec2 { x: 10.0, y: 10.0 });
    h.editor.set_label(7, "pin.cutoff_hz", Some("Dark".into()));
    let c = *h.editor.state().cables.keys().next().unwrap();
    h.editor.disconnect(c);
    h.frame();
    let working = h.editor.state().clone();
    let depth = h.editor.log().entries().len();
    // Restore asks first; Cancel changes nothing.
    h.click("compare-restore");
    assert!(matches!(h.ui.browser.dialog, Some(Dialog::Restore)));
    h.click("dlg:cancel");
    assert_eq!(h.editor.state(), &working);
    // Escape cancels too.
    h.click("compare-restore");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.ui.browser.dialog.is_none());
    assert_eq!(h.editor.state(), &working);
    h.click("compare-restore");
    h.click("dlg:restore");
    assert_eq!(h.editor.state(), &reference, "exactly the reference");
    assert_eq!(h.editor.log().entries().len(), depth + 1, "one step");
    assert!(h.editor.take_dirty(), "rebuilds like an ordinary edit");
    assert!(!h.ui.loaded, "not a fresh load: notes and tails continue");
    // Back to my version: everything, including the unrelated edits.
    h.click("compare-undo");
    assert_eq!(h.editor.state(), &working);
    h.click("compare-redo");
    assert_eq!(h.editor.state(), &reference);
    h.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(h.editor.state(), &working, "Ctrl+Z is the same");
    // The earlier history is intact: undo goes on through the edits before the capture.
    let mut n = 0;
    while h.editor.undo() {
        n += 1;
    }
    assert!(n >= 5);
    assert!(!h.editor.state().modules.contains_key(&added));
    // New ids never collide with restored ones.
    while h.editor.redo() {}
    let next = h
        .editor
        .add_module("noise", kabl_core::Vec2 { x: 0.0, y: 0.0 });
    assert!(next > added);
}

#[test]
fn the_restore_difference_reproduces_every_factory_sound() {
    let lib = Library::open(Some(factory()), tempfile::tempdir().unwrap().path().into());
    let states: Vec<PatchState> = lib
        .entries
        .iter()
        .map(|e| lib.read(&e.id).unwrap().state().clone())
        .collect();
    for a in &states {
        for b in &states {
            let ops = compare::diff(a, b).expect("reproduces");
            let mut s = a.clone();
            s.apply(&kabl_core::Op::Group { ops });
            assert_eq!(&s, b);
        }
    }
}

#[test]
fn another_sound_drops_the_reference_and_a_failed_open_keeps_it() {
    let mut h = H::new(1440.0, 900.0);
    h.open(INIT);
    h.ui.compare.capture(&h.editor, "you");
    // A failed open (missing sound) changes nothing.
    kabl_ui::browser::perform(
        &mut h.editor,
        &mut h.ui,
        kabl_ui::browser::Pending::Open("factory:nope".into()),
    );
    h.frame();
    assert!(h.ui.compare.reference.is_some());
    h.open("factory:palette/pad");
    assert!(h.ui.compare.reference.is_none());
    assert!(h.ui.compare.note.as_deref().unwrap().contains("dropped"));
}

#[test]
fn save_targets_the_current_patch_while_comparing() {
    let mut h = H::new(1440.0, 900.0);
    h.open(INIT);
    h.ui.compare.capture(&h.editor, "you");
    h.editor.set_param(3, "cutoff_hz", 500.0);
    h.frame();
    // Save As over an open comparison: saves exactly what is heard and edited.
    h.ui.compare.open = true;
    h.ui.inspect.open = true;
    h.frame();
    h.frame();
    h.click("sound-menu");
    h.click("save-as");
    match h.ui.browser.dialog.as_mut() {
        Some(Dialog::SaveAs { name, .. }) => *name = "Compared".into(),
        other => panic!("{other:?}"),
    }
    h.frame();
    h.click("dlg:save");
    let lib = h.ui.library.as_ref().unwrap();
    let saved = lib.read("user:compared").unwrap();
    assert_eq!(saved.state(), h.editor.state());
    assert!(
        h.ui.compare.reference.is_some(),
        "Save As keeps the same editor"
    );
    assert!(!is_modified(&h.editor, &h.ui));
}

#[test]
fn escape_in_a_dialog_over_inspection_and_comparison_closes_only_the_dialog() {
    let mut h = H::new(1280.0, 800.0);
    h.open(INIT);
    h.inspect(4, "out");
    h.ui.compare.open = true;
    h.frame();
    h.editor.set_param(3, "cutoff_hz", 500.0);
    h.frame();
    // Unsaved question from Open.
    kabl_ui::browser::request(
        &mut h.editor,
        &mut h.ui,
        kabl_ui::browser::Pending::Open("factory:palette/pad".into()),
    );
    h.frame();
    assert!(matches!(h.ui.browser.dialog, Some(Dialog::Unsaved { .. })));
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.ui.browser.dialog.is_none());
    assert!(h.ui.inspect.open && h.ui.compare.open && h.ui.inspect.sel.is_some());
    // Rename over the same.
    h.click("sound-menu");
    h.click("save-as");
    match h.ui.browser.dialog.as_mut() {
        Some(Dialog::SaveAs { name, .. }) => *name = "Mine".into(),
        other => panic!("{other:?}"),
    }
    h.frame();
    h.click("dlg:save");
    h.ui.browser.dialog = Some(Dialog::Rename {
        id: "user:mine".into(),
        name: "Mine 2".into(),
        error: None,
    });
    h.frame();
    h.key(Key::Escape, Modifiers::NONE);
    assert!(h.ui.browser.dialog.is_none());
    assert!(h.ui.inspect.open && h.ui.compare.open && h.ui.inspect.sel.is_some());
}

#[test]
fn every_lesson_target_resolves_on_its_patch() {
    let lib = Library::open(Some(factory()), tempfile::tempdir().unwrap().path().into());
    for l in lessons::all() {
        let state = if l.start.sound == lessons::START_PATCH {
            kabl_ui::first_run::start_patch().state().clone()
        } else {
            lib.read(&l.start.sound).unwrap().state().clone()
        };
        assert!((3..=5).contains(&l.steps.len()), "{}", l.id);
        for s in &l.steps {
            if let Some(t) = &s.show {
                assert!(lessons::resolve(&state, t).is_some(), "{}: {t:?}", l.id);
            }
            if let Some(p) = &s.inspect {
                assert_eq!(state.modules[&p.id].kind, p.kind, "{}", l.id);
                assert!(inspect::port_type(&state, p.id, &p.port).is_some());
            }
        }
    }
    // A same-id module of another kind is not a match.
    let mut s = lib
        .read("factory:recipes/pluck-to-pad")
        .unwrap()
        .state()
        .clone();
    s.modules.get_mut(&6).unwrap().kind = "lfo".into();
    let pluck = lessons::all()
        .iter()
        .find(|l| l.id == "pluck-to-pad")
        .unwrap();
    let t = pluck.steps[1].show.clone().unwrap();
    assert!(lessons::resolve(&s, &t).is_none());
}

/// Every step's anchor is a widget the running lesson really draws (after Show, when the step
/// has one), so a renamed hit key fails here, not in front of a user.
#[test]
fn every_lesson_anchor_is_on_screen_in_its_step() {
    for l in lessons::all() {
        let mut h = H::new(1440.0, 900.0);
        h.open(INIT);
        h.frame();
        h.click("learn-open");
        h.click(&format!("lesson:{}", l.id));
        assert!(h.ui.lessons.active.is_some(), "{}", l.id);
        for (i, s) in l.steps.iter().enumerate() {
            if s.show.is_some() {
                h.click("lesson-show");
                h.frame();
            }
            if let Some(a) = &s.anchor {
                assert!(
                    lessons::anchor_rect(&h.ui, a).is_some(),
                    "lesson {} step {}: anchor {a:?} is not drawn",
                    l.id,
                    i + 1
                );
            }
            h.click("lesson-next");
        }
        assert_eq!(h.ui.lessons.active.as_ref().unwrap().step, l.steps.len());
    }
}

#[test]
fn a_recipe_starts_through_the_unsaved_question_and_exit_keeps_the_patch() {
    for (w, hgt) in [(1280.0, 800.0), (1440.0, 900.0)] {
        let mut h = H::new(w, hgt);
        h.open(INIT);
        h.editor.set_param(3, "cutoff_hz", 444.0);
        h.frame();
        let song = h.editor.state().clone();
        h.frame();
        h.frame();
        h.click("learn-open");
        h.click("lesson:pluck-to-pad");
        assert!(matches!(h.ui.browser.dialog, Some(Dialog::Unsaved { .. })));
        h.click("dlg:cancel");
        assert_eq!(h.editor.state(), &song, "cancel: the song is untouched");
        assert!(h.ui.lessons.active.is_none());
        assert!(h
            .ui
            .lessons
            .note
            .as_deref()
            .unwrap()
            .contains("did not start"));

        h.click("lesson:pluck-to-pad");
        h.click("dlg:discard");
        let a = h.ui.lessons.active.clone().expect("started");
        assert_eq!(lessons::all()[a.lesson].id, "pluck-to-pad");
        assert_eq!((a.step, a.detached), (0, false));
        assert_eq!(
            h.ui.doc.as_ref().unwrap().origin,
            DocOrigin::Library("factory:recipes/pluck-to-pad".into())
        );
        assert!(h.ui.compare.reference.is_some(), "starting point captured");
        // Step 1: inspect the envelope, play the fixed test note.
        h.click("lesson-inspect");
        assert_eq!(
            h.sent().flatten().map(|t| (t.module, t.kind)),
            Some((6, "env.adsr"))
        );
        h.click("lesson-note");
        assert!(h
            .ui
            .launches
            .iter()
            .any(|c| matches!(c, Command::Preview { count: 1, .. })));
        h.ui.launches.clear();
        // Inspecting the envelope completed step 1 by itself. Step 2: Show reaches the
        // envelope's Sustain; Back returns.
        assert_eq!(h.ui.lessons.active.as_ref().unwrap().step, 1);
        h.click("lesson-show");
        assert_eq!(h.ui.inspected, Some((6, "sustain".into())));
        h.click("lesson-back");
        assert_ne!(h.ui.inspected, Some((6, "sustain".into())));
        // An edit, then the target deleted: a clear state, and undo brings it back.
        h.editor.set_param(6, "sustain", 0.7);
        h.editor.remove_module(6);
        h.frame();
        assert!(!h.ui.hits.contains_key("lesson-show"));
        h.editor.undo();
        h.frame();
        assert!(h.ui.hits.contains_key("lesson-show"));
        // The Sustain edit is back, so step 2 completed by itself.
        assert_eq!(h.ui.lessons.active.as_ref().unwrap().step, 2);
        // Through the last step to the unguided task; close keeps the patch and edits.
        for _ in 0..3 {
            h.click("lesson-next");
        }
        assert_eq!(h.ui.lessons.active.as_ref().unwrap().step, 5);
        let kept = h.editor.state().clone();
        h.click("routing-tab");
        assert!(h.ui.lessons.active.is_none());
        assert_eq!(h.editor.state(), &kept);
        assert_eq!(kept.modules[&6].params["sustain"], 0.7);
    }
}

#[test]
fn opening_another_sound_detaches_a_recipe() {
    let mut h = H::new(1440.0, 900.0);
    h.open(INIT);
    h.frame();
    h.click("learn-open");
    h.click("lesson:filter-movement");
    assert!(h.ui.lessons.active.is_some());
    h.open("factory:palette/pad");
    assert!(h.ui.lessons.active.as_ref().unwrap().detached);
    assert!(!h.ui.hits.contains_key("lesson-show"));
    assert!(h.ui.hits.contains_key("lesson-reopen"));
    h.click("lesson-reopen");
    let a = h.ui.lessons.active.clone().unwrap();
    assert!(!a.detached && lessons::all()[a.lesson].id == "filter-movement");
}

#[test]
fn a_path_search_that_hits_its_limit_is_unknown_not_disconnected() {
    // 600 VCAs in a chain into an Output: longer than the search visits.
    let mut s = PatchState::new();
    let m = |kind: &str| kabl_core::ModuleState {
        kind: kind.into(),
        pos: kabl_core::Vec2 { x: 0.0, y: 0.0 },
        params: Default::default(),
    };
    for id in 1..=600u64 {
        s.modules.insert(id, m("vca"));
    }
    s.modules.insert(601, m("out"));
    for id in 1..=600u64 {
        let to = if id == 600 {
            (601, "in")
        } else {
            (id + 1, "in")
        };
        s.cables.insert(
            id,
            kabl_core::CableState {
                from: PortRef::Module {
                    id,
                    port: "out".into(),
                },
                to: PortRef::Module {
                    id: to.0,
                    port: to.1.into(),
                },
                params: Default::default(),
                steps: Vec::new(),
            },
        );
    }
    let clocks = HashMap::new();
    let d = inspect::diagnose(&s, Some(1), &cx(&clocks, None));
    assert!(
        d.facts.iter().any(|f| f.contains("is unknown")),
        "{:?}",
        d.facts
    );
    assert!(!d.facts.iter().any(|f| f.contains("No signal cable path")));
}

#[test]
fn a_wiring_change_drops_what_was_measured_before_it() {
    let mut h = H::new(1440.0, 900.0);
    h.open(INIT);
    h.ui.inspect.rebuilt(10, None, h.editor.state(), h.t);
    let t = h.inspect(4, "out");
    assert!(h.ui.inspect.accept(report(&t, 10, 0, level(0.5)), h.t, 0.0));
    // The cable into the VCA goes: the old reading is not shown, as live or at all.
    let c = cable_to(h.editor.state(), 4, "in");
    h.editor.disconnect(c);
    h.ui.inspect.rebuilt(11, None, h.editor.state(), h.t);
    assert!(h.ui.inspect.summary(h.t).is_none());
    assert_eq!(h.ui.inspect.status(h.editor.state(), h.t), Status::Waiting);
    assert!(h.ui.inspect.accept(report(&t, 11, 1, level(0.0)), h.t, 0.0));
    let s = h.ui.inspect.summary(h.t).unwrap();
    assert_eq!((s.windows, s.generation, s.peak_all()), (1, 11, 0.0));
}

#[test]
fn a_report_that_waited_in_the_queue_is_not_live() {
    let mut h = H::new(1440.0, 900.0);
    h.open(INIT);
    let t = h.inspect(4, "out");
    // Read now, but produced 2 s ago on the audio clock (the UI was stalled).
    assert!(h.ui.inspect.accept(report(&t, 1, 0, level(0.5)), h.t, 2.0));
    assert!(
        h.ui.inspect.summary(h.t).is_none(),
        "outside the 1 s summary"
    );
    assert!(!matches!(
        h.ui.inspect.status(h.editor.state(), h.t),
        Status::Live
    ));
}

#[test]
fn why_no_sound_reads_defaults_and_routes_for_the_vca() {
    let clocks = HashMap::new();
    // A VCA with no stored params: the engine default gain is 1.0, not 0.
    let mut s = init_state();
    s.modules.get_mut(&4).unwrap().params.clear();
    let c = cable_to(&s, 4, "cv");
    s.cables.remove(&c);
    let d = inspect::diagnose(&s, Some(2), &cx(&clocks, None));
    assert!(!d.possible.iter().any(|p| p.contains("gain is 0")), "{d:?}");
    // Gain stored 0, no cv, but a route into Gain: modulated, not "passes nothing".
    let mut s = init_state();
    let c = cable_to(&s, 4, "cv");
    s.cables.remove(&c);
    s.cables.insert(
        99,
        kabl_core::CableState {
            from: PortRef::Module {
                id: 6,
                port: "out".into(),
            },
            to: PortRef::Param {
                id: 4,
                param: "gain".into(),
            },
            params: Default::default(),
            steps: Vec::new(),
        },
    );
    let d = inspect::diagnose(&s, Some(2), &cx(&clocks, None));
    assert!(
        d.possible.iter().any(|p| p.contains("routes into Gain")),
        "{d:?}"
    );
    assert!(!d.possible.iter().any(|p| p.contains("passes nothing")));
    // Gain 0, nothing drives it: the claim stays.
    let mut s = init_state();
    let c = cable_to(&s, 4, "cv");
    s.cables.remove(&c);
    let d = inspect::diagnose(&s, Some(2), &cx(&clocks, None));
    assert!(
        d.possible.iter().any(|p| p.contains("passes nothing")),
        "{d:?}"
    );
}

#[test]
fn library_errors_are_logged_without_paths_or_names() {
    use kabl_ui::library::LibError;
    let e = LibError::Io(
        "write /home/me/.local/share/kabl/sounds/my-secret-song: No space left on device".into(),
    );
    assert_eq!(e.log_text(), "io (No space left on device)");
    let e = LibError::ReplaceMismatch {
        target: "user:my-secret-song".into(),
        name: "My Secret Song".into(),
    };
    assert_eq!(e.log_text(), "replace-mismatch");
}

/// D03-R2: the cable into the VCA's audio input removed while the VCA out is inspected and
/// quiet. The missing audio input is a named graph fact; the envelope on its cv is not
/// suggested as the audio source; the filter left without a destination is offered as a
/// possibility, not as the user's intent.
#[test]
fn why_no_sound_names_an_unplugged_intermediate_audio_input() {
    let clocks = HashMap::new();
    let whole = init_state();
    let mut s = whole.clone();
    let c = cable_to(&s, 4, "in");
    s.cables.remove(&c);
    let sel = Sel {
        id: 4,
        port: "out".into(),
    };
    let quiet = summary(LaneStats::default(), 8);
    let d = inspect::diagnose(
        &s,
        None,
        &cx(
            &clocks,
            Some((&sel, kabl_modules::PortType::Audio, Some(quiet.clone()))),
        ),
    );
    assert!(
        d.facts
            .iter()
            .any(|f| f.starts_with("No cable into VCA in: that is its audio input")),
        "{d:?}"
    );
    // The graph fact does not claim the stage is silent (review R-03: a resonant filter or a
    // tail can keep sounding); that inference is a possibility, with its caveat.
    assert!(
        d.facts
            .iter()
            .all(|f| !f.contains("passes nothing") && !f.contains("silence")),
        "{d:?}"
    );
    assert!(
        d.possible
            .iter()
            .any(|p| p.contains("nothing new reaches VCA") && p.contains("tail")),
        "{d:?}"
    );
    // The measurement stays a measurement; the fact stays a fact.
    assert!(d.measured.iter().any(|m| m.contains("VCA out")), "{d:?}");
    assert!(d.facts.iter().all(|f| !f.contains("measured")));
    // Not the envelope on the cv: a CV reading says nothing about audio arriving.
    assert_ne!(d.next, Some((6, "out".to_string())), "{d:?}");
    assert_eq!(d.next, Some((3, "lp".to_string())), "{d:?}");
    assert!(
        d.possible
            .iter()
            .any(|p| p.contains("Audio outputs that feed nothing: SVF Filter lp")),
        "{d:?}"
    );
    assert!(d.possible.iter().all(|p| !p.contains("ADSR")), "{d:?}");
    // Without a tap the fact is the same.
    let d = inspect::diagnose(&s, Some(4), &cx(&clocks, None));
    assert!(d.facts.iter().any(|f| f.contains("No cable into VCA in")));

    // The whole patch (the state Undo restores): no missing input, and a quiet VCA still
    // points at its audio feed, the filter.
    let d = inspect::diagnose(
        &whole,
        None,
        &cx(
            &clocks,
            Some((&sel, kabl_modules::PortType::Audio, Some(quiet))),
        ),
    );
    assert!(
        d.facts.iter().all(|f| !f.contains("No cable into")),
        "{d:?}"
    );
    assert_eq!(d.next, Some((3, "lp".to_string())), "{d:?}");
}

/// Optional inputs are not faults: a VCA without cv (default gain), a mixer with one of four
/// channels, reverb and chorus fed on one side, a filter without cutoff CV.
#[test]
fn why_no_sound_leaves_optional_inputs_alone() {
    let clocks = HashMap::new();
    let mut s = init_state();
    let c = cable_to(&s, 4, "cv");
    s.cables.remove(&c);
    let d = inspect::diagnose(&s, Some(2), &cx(&clocks, None));
    assert!(
        d.facts.iter().all(|f| !f.contains("No cable into")),
        "{d:?}"
    );

    // VCA out -> mixer in2 -> reverb in_l -> chorus in_r -> out.
    let mut s = init_state();
    let c = cable_to(&s, 5, "in");
    s.cables.remove(&c);
    for (id, kind) in [(10, "mixer"), (11, "reverb"), (12, "chorus")] {
        s.modules.insert(
            id,
            kabl_core::ModuleState {
                kind: kind.into(),
                pos: kabl_core::Vec2 { x: 0.0, y: 0.0 },
                params: Default::default(),
            },
        );
    }
    let wire = |s: &mut PatchState, n: u64, from: (u64, &str), to: (u64, &str)| {
        s.cables.insert(
            n,
            kabl_core::CableState {
                from: PortRef::Module {
                    id: from.0,
                    port: from.1.into(),
                },
                to: PortRef::Module {
                    id: to.0,
                    port: to.1.into(),
                },
                params: Default::default(),
                steps: Vec::new(),
            },
        );
    };
    wire(&mut s, 50, (4, "out"), (10, "in2"));
    wire(&mut s, 51, (10, "out"), (11, "in"));
    wire(&mut s, 52, (11, "out"), (12, "in"));
    wire(&mut s, 53, (12, "out"), (5, "in"));
    let d = inspect::diagnose(&s, Some(2), &cx(&clocks, None));
    assert!(
        d.facts.iter().all(|f| !f.contains("No cable into")),
        "{d:?}"
    );
    // Every channel of the mixer unplugged: now the mixer has nothing to pass.
    s.cables.remove(&50);
    let d = inspect::diagnose(&s, Some(10), &cx(&clocks, None));
    assert!(
        d.facts
            .iter()
            .any(|f| f.contains("No cable into Mixer in1 / in2 / in3 / in4")),
        "{d:?}"
    );
}

/// Every input `needed_inputs` names exists on its module and carries audio.
#[test]
fn needed_inputs_are_real_audio_inputs() {
    for kind in kabl_modules::registry::KNOWN_KINDS {
        let info = kabl_modules::registry::info_for(kind).unwrap();
        for group in inspect::needed_inputs(kind) {
            for name in *group {
                let p = info
                    .ports
                    .iter()
                    .find(|p| p.name == *name && p.direction == kabl_modules::PortDirection::Input)
                    .unwrap_or_else(|| panic!("{kind} has no input {name}"));
                assert_eq!(p.port_type, kabl_modules::PortType::Audio, "{kind} {name}");
            }
        }
    }
}
