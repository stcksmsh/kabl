//! The lesson runner on the real factory patches, through `kabl_ui::show`: every step of every
//! lesson completes only once its conditions hold, the runner never edits the patch, and
//! progress survives a save and reload of library.json.

use std::path::Path;

use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::PortRef;
use kabl_ui::browser::{self, Dialog, DocOrigin, Pending};
use kabl_ui::inspect::Sel;
use kabl_ui::lessons::{self, Cond, Progress};
use kabl_ui::library::{Library, Prefs};
use kabl_ui::{compare, explain, routing, show, sound_preview, PatchEditor, UiState};

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    t: f64,
    /// The audio side of the Sounds preview, once one is attached.
    preview: Option<sound_preview::Voice>,
    /// What the last frame painted.
    shapes: Vec<egui::epaint::ClippedShape>,
}

impl H {
    fn new(user: &Path) -> Self {
        let mut ui = UiState::default();
        ui.library = Some(Library::open(
            Some(kabl_ui::library::built_factory_dir()),
            user.to_path_buf(),
        ));
        let mut h = H {
            ctx: egui::Context::default(),
            editor: PatchEditor::seed_from(&kabl_standalone::default_patch()),
            ui,
            t: 0.0,
            preview: None,
            shapes: Vec::new(),
        };
        h.frame();
        h.frame();
        h
    }

    fn frame_with(&mut self, events: Vec<Event>) {
        let size = egui::vec2(1440.0, 900.0);
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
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
        self.shapes = self.ctx.end_pass().shapes;
    }

    fn frame(&mut self) {
        self.frame_with(Vec::new());
    }

    fn click(&mut self, key: &str) {
        let p = self
            .ui
            .hits
            .get(key)
            .unwrap_or_else(|| panic!("no hit target {key}"))
            .center();
        self.frame_with(vec![Event::PointerMoved(p)]);
        for pressed in [true, false] {
            self.frame_with(vec![Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.frame();
    }

    /// Opens the Learn tab and starts lesson `id` from its card (no unsaved work here).
    fn start(&mut self, id: &str) {
        self.click("learn-open");
        self.click(&format!("lesson:{id}"));
        assert!(self.ui.lessons.active.is_some(), "{id} did not start");
    }

    fn step(&self) -> usize {
        self.ui.lessons.active.as_ref().unwrap().step
    }
}

fn route_cable(h: &H, from: u64, port: &str, to: u64, param: &str) -> kabl_core::CableId {
    *h.editor
        .state()
        .cables
        .iter()
        .find(|(_, c)| {
            matches!(&c.from, PortRef::Module { id, port: p } if *id == from && p == port)
                && matches!(&c.to, PortRef::Param { id, param: p } if *id == to && p == param)
        })
        .expect("the lesson's route is in its patch")
        .0
}

fn value(h: &H, id: u64, param: &str) -> f32 {
    let info = explain::param_of(h.editor.state(), id, param).expect("the lesson's parameter");
    routing::base_value(h.editor.state(), id, info)
}

/// Does what the user would to make `c` hold. When the condition has a threshold, first goes
/// only part of the way and asserts that alone did not complete `step`.
fn satisfy(h: &mut H, c: &Cond, step: usize) {
    match c {
        Cond::Inspecting { id, port } => {
            h.ui.inspect.select(
                Sel {
                    id: *id,
                    port: port.clone(),
                },
                h.t,
            );
        }
        Cond::ParamMoved { id, param, by, .. } => {
            let start = value(h, *id, param);
            h.editor.set_param(*id, param, start + by * 0.4);
            h.frame();
            assert_eq!(h.step(), step, "{c:?}: completed on less than `by`");
            h.editor.set_param(*id, param, start + by);
        }
        Cond::Route {
            from,
            port,
            to,
            param,
            amount_below,
            ..
        } => {
            let cable = route_cable(h, *from, port, *to, param);
            h.editor.set_route_bypass(cable, false);
            if let Some(below) = amount_below {
                h.frame();
                assert_eq!(h.step(), step, "{c:?}: completed before the depth crossed");
                h.editor.set_route_amount(cable, below - 0.2, true);
            }
        }
        Cond::CompareRestored => {
            compare::restore(&mut h.editor, &mut h.ui);
        }
        Cond::AnyParamMoved { id, params, by, .. } => {
            let p = &params[0];
            let start = value(h, *id, p);
            h.editor.set_param(*id, p, start + by * 0.4);
            h.frame();
            assert_eq!(h.step(), step, "{c:?}: completed on less than `by`");
            h.editor.set_param(*id, p, start + by);
        }
        Cond::SoundsOpen => h.ui.browser_open = true,
        Cond::Opened(id) => {
            browser::request(&mut h.editor, &mut h.ui, Pending::Open(id.clone()));
            h.frame();
        }
        Cond::PreviewPlayed => {
            let id = doc_id(h);
            play_preview(h, &id);
        }
        Cond::NotesPlayed => {
            h.ui.keys.strip_to(Some(60));
            h.frame();
            h.ui.keys.strip_to(None);
        }
        Cond::Favorited => {
            let id = doc_id(h);
            let lib = h.ui.library.as_mut().unwrap();
            if !lib.prefs.favorites.contains(&id) {
                lib.toggle_favorite(&id);
            }
        }
        Cond::SavedAsUser => {
            let lesson = h.ui.lessons.active.as_ref().unwrap().lesson;
            let name = match lessons::all()[lesson].id.as_str() {
                "find-and-play" => "My first variation",
                _ => "My pad",
            };
            save_as(h, name);
        }
        Cond::ExplainOpen { id, key } => {
            h.ui.perform_open = true;
            h.frame();
            h.click(&format!("pexplain:{id}.{key}"));
            assert!(
                h.ui.explain.subject
                    == Some(explain::Subject::Control {
                        id: *id,
                        key: key.clone()
                    }),
                "{c:?}: the card's ? did not open it"
            );
        }
        Cond::Pinned { id, param } => kabl_ui::perform::toggle_pin(&mut h.editor, *id, param),
        Cond::CableRemoved {
            from,
            port,
            to,
            input,
        } => {
            let cable = *h
                .editor
                .state()
                .cables
                .iter()
                .find(|(_, c)| {
                    matches!(&c.from, PortRef::Module { id, port: p } if id == from && p == port)
                        && matches!(&c.to, PortRef::Module { id, port: p } if id == to && p == input)
                })
                .expect("the lesson's cable is in its patch")
                .0;
            h.editor.disconnect(cable);
        }
        Cond::ReachesOutput { .. } => assert!(h.editor.undo(), "{c:?}: nothing to undo"),
        Cond::PerformOpen => h.click("perform"),
        Cond::CueLaunched { id } => {
            h.ui.perform_open = true;
            h.frame();
            h.click(&format!("pcue:{id}.2"));
        }
        Cond::CueStored { id } => {
            // What "Store macros into …" does, with values of the user's own.
            let n = h.ui.last_cue.get(id).copied().unwrap_or(1);
            kabl_ui::cues::store_macros(&mut h.editor, *id, n, &|_, k| 0.3 + 0.1 * k as f32);
        }
        Cond::CcMapped => {
            let (id, param) = first_macro(h);
            h.ui.learn = Some((id, param));
            kabl_ui::perform::apply_cc(&mut h.editor, &mut h.ui, &[(0, 30, 64)], h.t);
        }
        Cond::Recorded { secs } => {
            let take = record_until(h, secs * 0.4);
            h.frame();
            assert_eq!(h.step(), step, "{c:?}: completed on a shorter take");
            feed_until(h, take, *secs);
        }
        Cond::HostPlaying => h.ui.host_playing = true,
        Cond::HostClock => h.ui.host_clock = true,
        Cond::AutomationTarget { kind } => {
            // A lane on a module of another kind does not count.
            let other = h
                .editor
                .state()
                .modules
                .iter()
                .find(|(_, m)| m.kind == "filter.svf")
                .map(|(&id, _)| id)
                .expect("a filter to automate");
            h.ui.automation = vec![lane(h, other, "filter.svf", "cutoff_hz")];
            h.frame();
            assert_eq!(h.step(), step, "{c:?}: completed on a lane off {kind}");
            let (id, param) = first_macro(h);
            h.ui.automation = vec![lane(h, id, kind, &param)];
        }
        Cond::AutomationMoved { by, .. } => {
            let own = h.ui.automation[0].value;
            let to = |d: f32| if own + d <= 1.0 { own + d } else { own - d };
            h.ui.automation[0].value = to(by * 0.4);
            h.frame();
            assert_eq!(h.step(), step, "{c:?}: completed on less than `by`");
            h.ui.automation[0].value = to(*by);
        }
        Cond::ModuleRemoved { id } => h.editor.remove_module(*id),
        Cond::Connected {
            from,
            port,
            to,
            input,
        } => {
            let (f, t) = (of_kind(h, from), of_kind(h, to));
            h.editor.connect(
                PortRef::Module {
                    id: f,
                    port: port.clone(),
                },
                PortRef::Module {
                    id: t,
                    port: input.clone(),
                },
            );
        }
        Cond::Path { from, to } => {
            let (f, t) = (of_kind(h, from), of_kind(h, to));
            let port = |id: u64, d: kabl_modules::info::PortDirection| {
                let kind = &h.editor.state().modules[&id].kind;
                kabl_modules::registry::info_for(kind)
                    .unwrap()
                    .ports
                    .iter()
                    .find(|p| p.direction == d)
                    .unwrap()
                    .name
                    .to_string()
            };
            let (out, inp) = (
                port(f, kabl_modules::info::PortDirection::Output),
                port(t, kabl_modules::info::PortDirection::Input),
            );
            h.editor.connect(
                PortRef::Module { id: f, port: out },
                PortRef::Module { id: t, port: inp },
            );
        }
        Cond::Modulates {
            from,
            port,
            to,
            param,
        } => {
            let (f, t) = (of_kind(h, from), of_kind(h, to));
            let cable = h.editor.connect_route(
                PortRef::Module {
                    id: f,
                    port: port.clone(),
                },
                t,
                param,
            );
            h.editor.set_route_bypass(cable, true);
            h.frame();
            assert_eq!(h.step(), step, "{c:?}: completed on a bypassed route");
            h.editor.set_route_bypass(cable, false);
        }
        Cond::KindMoved { kind, param, by } => {
            let id = of_kind(h, kind);
            let start = value(h, id, param);
            let max = explain::param_of(h.editor.state(), id, param).unwrap().max;
            let to = |d: f32| {
                if start + d <= max {
                    start + d
                } else {
                    start - d
                }
            };
            h.editor.set_param(id, param, to(by * 0.4));
            h.frame();
            assert_eq!(h.step(), step, "{c:?}: completed on less than `by`");
            h.editor.set_param(id, param, to(*by));
        }
        Cond::ClockRunning => {
            let id = of_kind(h, "clock");
            h.ui.clock_running.insert(id, false);
            h.frame();
            assert_eq!(h.step(), step, "{c:?}: completed on a stopped clock");
            h.ui.clock_running.insert(id, true);
        }
        Cond::Encapsulated { ids } => {
            kabl_ui::composites::encapsulate(
                &mut h.editor,
                ids.iter().copied().collect(),
                Default::default(),
                "My voice",
            )
            .unwrap();
        }
        Cond::Exposed { controls, .. } => {
            let cid = own_composite(h);
            let state = h.editor.state().clone();
            let targets: Vec<PortRef> = kabl_core::composite::leaves(&state, cid)
                .into_iter()
                .flat_map(|leaf| {
                    let kind = &state.modules[&leaf].kind;
                    kabl_modules::registry::info_for(kind)
                        .unwrap()
                        .params
                        .iter()
                        .map(move |p| PortRef::Param {
                            id: leaf,
                            param: p.name.into(),
                        })
                })
                .filter(|t| {
                    !state.composites[&cid]
                        .controls
                        .values()
                        .any(|e| e.target == *t)
                })
                .take(*controls)
                .collect();
            for (k, t) in targets.into_iter().enumerate() {
                if k > 0 {
                    h.frame();
                    assert_eq!(h.step(), step, "{c:?}: completed on too few controls");
                }
                kabl_ui::composites::add_exposure(&mut h.editor, cid, t, true).unwrap();
            }
        }
        Cond::Published => {
            let cid = own_composite(h);
            let root = h.ui.library.as_ref().unwrap().user_root.clone();
            kabl_ui::composites::publish(h.editor.state(), cid, &root).unwrap();
        }
        Cond::CompositeOpen { definition } => {
            let cid = browser::insert_composite(&mut h.editor, &mut h.ui, definition, 1).unwrap();
            h.frame();
            assert_eq!(h.step(), step, "{c:?}: completed on insert alone");
            open_insides(h, cid);
        }
    }
}

/// The first module of `kind`, added when the patch has none: the user adds it.
fn of_kind(h: &mut H, kind: &str) -> u64 {
    let found = h
        .editor
        .state()
        .modules
        .iter()
        .find(|(_, m)| m.kind == kind)
        .map(|(&id, _)| id);
    found.unwrap_or_else(|| {
        h.editor
            .add_module(kind, kabl_core::Vec2 { x: 40.0, y: 40.0 })
    })
}

/// The composite of the user's own in the patch.
fn own_composite(h: &H) -> kabl_core::CompositeId {
    *h.editor
        .state()
        .composites
        .iter()
        .find(|(_, c)| {
            !c.definition
                .id
                .starts_with(kabl_ui::composites::FACTORY_PREFIX)
        })
        .expect("a composite of the user's own")
        .0
}

/// Presses Inspect internals on composite `cid`, first scrolling it into the window as a user
/// would when it sits below the fold.
fn open_insides(h: &mut H, cid: kabl_core::CompositeId) {
    let key = format!("composite:{cid}:open");
    for _ in 0..12 {
        let r = h.ui.hits[&key];
        if r.max.y <= 800.0 {
            break;
        }
        h.frame_with(vec![
            Event::PointerMoved(egui::pos2(600.0, 450.0)),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -120.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    // The scroll eases out over frames; let it settle so the press lands where it aims.
    for _ in 0..60 {
        h.frame();
    }
    h.click(&key);
}

/// The first macro module and its first output.
fn first_macro(h: &H) -> (u64, String) {
    let id = h
        .editor
        .state()
        .modules
        .iter()
        .find(|(_, m)| m.kind == "macro")
        .map(|(&id, _)| id)
        .expect("a macro");
    (id, "m1".into())
}

/// A plugin automation lane on `id`.`param` with the host value where the patch has it.
fn lane(h: &H, id: u64, kind: &str, param: &str) -> lessons::AutomationLane {
    let info = explain::param_of(h.editor.state(), id, param).expect("the lane's parameter");
    lessons::AutomationLane {
        module: id,
        kind: kind.into(),
        param: param.into(),
        value: info.to_norm(routing::base_value(h.editor.state(), id, info)),
    }
}

/// Starts a take on a recorder of the UI's own and feeds it silence until it has `secs`.
fn record_until(h: &mut H, secs: f32) -> kabl_ui::record::Tap {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static TAKE: AtomicUsize = AtomicUsize::new(0);
    let (mut rec, tap) = kabl_ui::record::pair(48000);
    // Numbered per run, so the next run overwrites these takes instead of adding to them.
    let name = format!("lesson-take-{}.wav", TAKE.fetch_add(1, Ordering::Relaxed));
    rec.start_at(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name))
        .unwrap();
    h.ui.recorder = Some(rec);
    feed_until(h, tap, secs)
}

/// The writer counts frames behind the tap, so each block is waited for before the next: the
/// take ends within one block of `secs` instead of growing on after the loop.
fn feed_until(h: &mut H, mut tap: kabl_ui::record::Tap, secs: f32) -> kabl_ui::record::Tap {
    let start = std::time::Instant::now();
    let elapsed = |h: &H| h.ui.recorder.as_ref().unwrap().elapsed();
    while elapsed(h) < secs {
        assert!(start.elapsed().as_secs() < 30, "the take never grew");
        if tap.begin(512) {
            let before = elapsed(h);
            for _ in 0..512 {
                tap.frame(0.0, 0.0);
            }
            while elapsed(h) <= before {
                assert!(start.elapsed().as_secs() < 30, "the writer stalled");
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        } else {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    tap
}

/// The library id of the open document.
fn doc_id(h: &H) -> String {
    match &h.ui.doc.as_ref().unwrap().origin {
        DocOrigin::Library(id) => id.clone(),
        other => panic!("not a library sound: {other:?}"),
    }
}

/// Plays `id`'s preview (what ▶ in Sounds does) with a preview output attached.
fn play_preview(h: &mut H, id: &str) {
    if h.preview.is_none() {
        let (player, voice) = sound_preview::channel(basedrop::Collector::new().handle());
        h.ui.browser.clips.attach(Some(player));
        h.preview = Some(voice);
    }
    // Previews play only with Sounds open.
    h.ui.browser_open = true;
    let e = h.ui.library.as_ref().unwrap().get(id).unwrap().clone();
    h.ui.browser.clips.ensure(id, &e.dir, &e.meta, 48000.0);
    h.ui.browser.clips.play(id);
    let start = std::time::Instant::now();
    while h.ui.browser.clips.playing() != Some(id) {
        assert!(
            start.elapsed().as_secs() < 60,
            "{id}: the preview never played"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        h.frame();
    }
}

/// Save As from the sound menu under `name`; a taken name is replaced.
fn save_as(h: &mut H, name: &str) {
    h.click("sound-menu");
    h.click("save-as");
    match h.ui.browser.dialog.as_mut() {
        Some(Dialog::SaveAs { name: n, .. }) => *n = name.into(),
        other => panic!("no Save As dialog: {other:?}"),
    }
    h.frame();
    h.click("dlg:save");
    if matches!(
        h.ui.browser.dialog,
        Some(Dialog::SaveAs { taken: Some(_), .. })
    ) {
        // The modal re-centres over the next frames when the banner appears.
        h.frame();
        h.frame();
        h.click("dlg:replace");
    }
    let start = std::time::Instant::now();
    while browser::io_busy(&h.ui) {
        assert!(start.elapsed().as_secs() < 30, "the save never finished");
        browser::poll_io(&mut h.editor, &mut h.ui);
    }
    h.frame();
    assert!(h.ui.browser.dialog.is_none(), "{:?}", h.ui.browser.dialog);
}

#[test]
fn every_step_completes_only_once_its_conditions_hold() {
    // The Start card's lesson opens with a listen-only step; tests/first_run.rs walks it.
    for l in lessons::all().iter().filter(|l| !l.card) {
        let user = tempfile::tempdir().unwrap();
        let mut h = H::new(user.path());
        h.start(&l.id);
        // This harness has no audio devices, so it runs as the plugin: steps for the
        // standalone app only are passed over (the standalone tests below walk those).
        let next = |i: usize| (i + 1..l.steps.len()).find(|&k| l.steps[k].applies(true));
        for (i, s) in l.steps.iter().enumerate() {
            if !s.applies(true) {
                continue;
            }
            assert_eq!(h.step(), i, "{}: not on step {}", l.id, i + 1);
            assert!(!s.done.is_empty(), "{} step {}: no conditions", l.id, i + 1);
            for _ in 0..5 {
                h.frame();
            }
            assert_eq!(h.step(), i, "{} step {}: completed on its own", l.id, i + 1);
            for (k, c) in s.done.iter().enumerate() {
                satisfy(&mut h, c, i);
                h.frame();
                if k + 1 < s.done.len() {
                    assert_eq!(h.step(), i, "{} step {}: completed early", l.id, i + 1);
                }
            }
            h.frame();
            let after = next(i).unwrap_or(l.steps.len());
            assert_eq!(h.step(), after, "{} step {}: never completed", l.id, i + 1);
        }
        assert_eq!(h.step(), l.steps.len());
    }
}

fn inspect_envelope(h: &mut H) {
    h.ui.inspect.select(
        Sel {
            id: 6,
            port: "out".into(),
        },
        h.t,
    );
}

fn step_done(h: &H) -> bool {
    let a = h.ui.lessons.active.as_ref().unwrap();
    a.done[a.step]
}

/// A step whose conditions already hold when it is reached counts as done at once: it stays
/// put, shows done, and Next moves on. Nothing has to be undone and redone.
#[test]
fn a_step_already_satisfied_when_reached_is_done_and_next_moves_on() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    h.start("pluck-to-pad");
    h.click("lesson-next");
    assert_eq!(h.step(), 1);
    inspect_envelope(&mut h);
    h.click("lesson-prev");
    for _ in 0..5 {
        h.frame();
    }
    assert_eq!(h.step(), 0, "a step met on arrival does not skip itself");
    assert!(step_done(&h), "a step met on arrival counts as done");
    h.click("lesson-next");
    assert_eq!(h.step(), 1);
}

/// Going back to a step completed earlier shows it done and asks for nothing again.
#[test]
fn a_completed_step_stays_done_when_revisited() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    h.start("pluck-to-pad");
    inspect_envelope(&mut h);
    h.frame();
    assert_eq!(h.step(), 1);
    h.ui.inspect.clear();
    h.click("lesson-prev");
    for _ in 0..5 {
        h.frame();
    }
    assert_eq!(h.step(), 0);
    assert!(
        step_done(&h),
        "a completed step stays done though its condition no longer holds"
    );
    h.click("lesson-next");
    assert_eq!(h.step(), 1);
    assert!(!step_done(&h), "step 2 was never done");
}

/// The runner is view only: walking every lesson with its own buttons (Show, Inspect, test
/// note, Compare, Next) adds nothing to the op log and leaves the patch as it opened.
#[test]
fn the_runner_never_edits_the_patch() {
    for l in lessons::all() {
        let user = tempfile::tempdir().unwrap();
        let mut h = H::new(user.path());
        h.start(&l.id);
        let ops = h.editor.log().all_entries().len();
        let state = h.editor.state().clone();
        for _ in 0..4 * l.steps.len() {
            if h.step() >= l.steps.len() {
                break;
            }
            for key in [
                "lesson-show",
                "lesson-inspect",
                "lesson-note",
                "lesson-compare",
            ] {
                if h.ui.hits.contains_key(key) && h.step() < l.steps.len() {
                    h.click(key);
                }
            }
            for _ in 0..30 {
                h.frame();
            }
            if h.step() < l.steps.len() {
                h.click("lesson-next");
            }
        }
        assert_eq!(h.step(), l.steps.len(), "{}", l.id);
        assert_eq!(h.editor.log().all_entries().len(), ops, "{}", l.id);
        assert_eq!(h.editor.state(), &state, "{}", l.id);
    }
}

#[test]
fn progress_survives_library_json_and_a_reopened_lesson_resumes() {
    let user = tempfile::tempdir().unwrap();
    {
        let mut h = H::new(user.path());
        h.start("filter-movement");
        h.click("lesson-next");
        h.click("lesson-next");
        assert_eq!(h.step(), 2);
    }
    let saved = Library::open(None, user.path().into()).prefs.lessons["filter-movement"];
    assert_eq!(
        saved,
        Progress {
            step: 2,
            done: false
        }
    );
    // A new session (or the plugin) reads the same file and resumes at the saved step.
    let mut h = H::new(user.path());
    h.start("filter-movement");
    assert_eq!(h.step(), 2);
    let n = lessons::all()
        .iter()
        .find(|l| l.id == "filter-movement")
        .unwrap()
        .steps
        .len();
    for _ in 2..n {
        h.click("lesson-next");
    }
    let saved = Library::open(None, user.path().into()).prefs.lessons["filter-movement"];
    assert!(saved.done);
    // Finished: opening it again starts from the top.
    h.click("routing-tab");
    h.start("filter-movement");
    assert_eq!(h.step(), 0);
}

#[test]
fn a_library_json_from_before_lessons_loads_with_no_progress() {
    let old = r#"{"favorites":["factory:palette/pad"],"recents":[],"first_run_done":true}"#;
    let p: Prefs = serde_json::from_str(old).unwrap();
    assert!(p.lessons.is_empty());
    assert!(p.first_run_done && p.favorites.contains("factory:palette/pad"));
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("library.json"), old).unwrap();
    let lib = Library::open(None, dir.path().into());
    assert_eq!(lib.prefs, p, "an old file keeps everything it had");
}

fn lesson(id: &str) -> &'static lessons::Lesson {
    lessons::all().iter().find(|l| l.id == id).unwrap()
}

fn moved(id: u64, kind: &str, param: &str, by: f32) -> Cond {
    Cond::ParamMoved {
        id,
        kind: kind.into(),
        param: param.into(),
        by,
    }
}

fn inspecting(id: u64) -> Cond {
    Cond::Inspecting {
        id,
        port: "out".into(),
    }
}

/// Lessons 1-3 against docs/pivot/firstrun-learning-design.md §4 rows 1-3, with the
/// deviations the PR states: one preview, notes only (no clock), the macros as the knob;
/// lesson 2 on Pluck to pad without a macro or Compare; lesson 3 with two taps.
#[test]
fn lessons_one_to_three_check_what_the_design_asks() {
    let macros = Cond::AnyParamMoved {
        id: 1,
        kind: "macro".into(),
        params: ["m1", "m2", "m3", "m4"].map(String::from).into(),
        by: 0.05,
    };
    let want: [(&str, Vec<Vec<Cond>>); 3] = [
        (
            "find-and-play",
            vec![
                vec![Cond::PreviewPlayed],
                vec![Cond::Opened("factory:presets/glass-elevator".into())],
                vec![Cond::NotesPlayed],
                vec![Cond::Favorited, macros],
                vec![Cond::SavedAsUser],
            ],
        ),
        (
            "change-sounds",
            vec![
                vec![Cond::ExplainOpen {
                    id: 6,
                    key: "sustain".into(),
                }],
                vec![moved(6, "env.adsr", "sustain", 0.3)],
                vec![moved(6, "env.adsr", "release_ms", 300.0)],
                vec![moved(6, "env.adsr", "attack_ms", 300.0)],
                vec![
                    Cond::Pinned {
                        id: 3,
                        param: "cutoff_hz".into(),
                    },
                    Cond::SavedAsUser,
                ],
            ],
        ),
        (
            "signal-flow",
            vec![
                vec![inspecting(2)],
                vec![inspecting(4)],
                vec![Cond::CableRemoved {
                    from: 4,
                    port: "out".into(),
                    to: 5,
                    input: "in".into(),
                }],
                vec![Cond::ReachesOutput {
                    id: 4,
                    kind: "vca".into(),
                }],
                vec![Cond::Route {
                    from: 7,
                    port: "out".into(),
                    to: 3,
                    kind: "filter.svf".into(),
                    param: "cutoff_hz".into(),
                    amount_below: None,
                }],
            ],
        ),
    ];
    for (id, steps) in want {
        let l = lesson(id);
        let got: Vec<_> = l.steps.iter().map(|s| s.done.clone()).collect();
        assert_eq!(got, steps, "{id}");
    }
    // The included steps are the recipes' own, text and all.
    assert_eq!(
        lesson("change-sounds").steps[1..4],
        lesson("pluck-to-pad").steps[1..4]
    );
    assert_eq!(
        lesson("signal-flow").steps[4],
        lesson("filter-movement").steps[1]
    );
}

/// Satisfies every step of lesson `id` in order, as the user would, and asserts it finishes.
fn walk(h: &mut H, id: &str) {
    h.start(id);
    let l = lesson(id);
    for (i, s) in l.steps.iter().enumerate() {
        assert_eq!(h.step(), i, "{id}: not on step {}", i + 1);
        // A step met before any frame watched it is only marked done; act after it is up.
        h.frame();
        for c in &s.done {
            satisfy(h, c, i);
            h.frame();
        }
        assert_eq!(h.step(), i + 1, "{id} step {}: never completed", i + 1);
    }
    let lib = h.ui.library.as_ref().unwrap();
    assert!(lib.prefs.lessons[id].done, "{id}: not recorded as finished");
}

fn user_sound<'a>(h: &'a H, name: &str) -> &'a kabl_ui::library::Entry {
    let lib = h.ui.library.as_ref().unwrap();
    lib.entries
        .iter()
        .find(|e| e.id.starts_with("user:") && e.meta.name == name)
        .unwrap_or_else(|| panic!("no user sound {name}"))
}

#[test]
fn lesson_one_ends_with_a_favorite_and_a_saved_variation() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    walk(&mut h, "find-and-play");
    let lib = h.ui.library.as_ref().unwrap();
    assert!(lib
        .prefs
        .favorites
        .contains("factory:presets/glass-elevator"));
    let saved = user_sound(&h, "My first variation").id.clone();
    let log = h.ui.library.as_ref().unwrap().read(&saved).unwrap();
    assert_eq!(log.state(), h.editor.state(), "the variation, macro turned");
}

/// A variation of the same name from an earlier run: Save As offers Replace, and the check
/// still passes on the replaced sound.
#[test]
fn lesson_one_passes_when_my_first_variation_already_exists() {
    let user = tempfile::tempdir().unwrap();
    {
        let mut h = H::new(user.path());
        walk(&mut h, "find-and-play");
    }
    let mut h = H::new(user.path());
    walk(&mut h, "find-and-play");
    let lib = h.ui.library.as_ref().unwrap();
    let mine = lib
        .entries
        .iter()
        .filter(|e| e.meta.name == "My first variation")
        .count();
    assert_eq!(mine, 1, "replaced, not duplicated");
}

#[test]
fn lesson_two_ends_with_a_saved_pad() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    walk(&mut h, "change-sounds");
    let saved = user_sound(&h, "My pad").id.clone();
    let log = h.ui.library.as_ref().unwrap().read(&saved).unwrap();
    let s = log.state();
    let p = |param: &str| s.modules[&6].params[param];
    let recipe = Library::open(
        Some(kabl_ui::library::built_factory_dir()),
        user.path().into(),
    )
    .read("factory:recipes/pluck-to-pad")
    .unwrap();
    let r = |param: &str| recipe.state().modules[&6].params[param];
    assert!(
        p("sustain") >= r("sustain") + 0.3,
        "held at the sustain level"
    );
    assert!(p("attack_ms") >= r("attack_ms") + 300.0, "a slow attack");
    assert!(p("release_ms") >= r("release_ms") + 300.0, "a long release");
    assert!(kabl_ui::perform::is_pinned(s, 3, "cutoff_hz"));
}

fn moving_filter(h: &H) -> bool {
    h.editor.state().cables.values().any(|c| {
        matches!(&c.from, PortRef::Module { id: 7, port } if port == "out")
            && matches!(&c.to, PortRef::Param { id: 3, param } if param == "cutoff_hz")
            && c.params.get("bypass").is_none_or(|b| *b < 0.5)
    })
}

#[test]
fn lesson_three_ends_with_the_moving_filter_patch() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    walk(&mut h, "signal-flow");
    assert!(moving_filter(&h), "the LFO route is on");
    let reaches = explain::path_to_output(h.editor.state(), 4);
    assert!(matches!(reaches, Ok(Some(_))), "VCA #4 is plugged back in");
}

/// Undo of the unplugged cable: done in its own step it completes "Fix it"; done before the
/// lesson asks, "Break the chain" stays done and "Fix it" is not done by a cable never pulled.
#[test]
fn lesson_three_undo_of_the_removed_cable() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    h.start("signal-flow");
    let l = lesson("signal-flow");
    let unplug = &l.steps[2].done[0];
    satisfy(&mut h, unplug, 0);
    h.frame();
    assert_eq!(h.step(), 0, "an early step does not move the lesson");
    h.editor.undo();
    h.frame();
    let a = h.ui.lessons.active.as_ref().unwrap();
    assert!(a.done[2], "unplugged once: Break the chain stays done");
    assert!(
        !a.done[3],
        "plugged back before it was asked: Fix it is not done yet"
    );

    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    h.start("signal-flow");
    h.click("lesson-next");
    h.click("lesson-next");
    assert_eq!(h.step(), 2);
    satisfy(&mut h, unplug, 2);
    h.frame();
    assert_eq!(h.step(), 3, "unplugged: on to Fix it");
    h.frame();
    assert_eq!(h.step(), 3, "silence does not fix itself");
    h.editor.undo();
    h.frame();
    assert_eq!(h.step(), 4, "Undo plugged it back");
    h.click("lesson-prev");
    h.click("lesson-prev");
    assert_eq!(h.step(), 2);
    let a = h.ui.lessons.active.as_ref().unwrap();
    assert!(a.done[2] && a.done[3], "both stay done with the cable back");
}

/// A harness that runs as the standalone app (it has devices), not the plugin.
fn standalone(user: &Path) -> H {
    let mut h = H::new(user);
    h.ui.devices = Some(Default::default());
    h.frame();
    h
}

/// Starts lesson `id` and presses Next until it is on step `step`.
fn at(h: &mut H, id: &str, step: usize) {
    h.start(id);
    while h.step() < step {
        h.click("lesson-next");
    }
    assert_eq!(h.step(), step, "{id}: not on step {}", step + 1);
}

/// The current step does not complete before its conditions are made to hold, then does
/// (moving to `to`).
fn completes_once_set(h: &mut H, to: usize) {
    let a = h.ui.lessons.active.as_ref().unwrap();
    let (step, l) = (a.step, &lessons::all()[a.lesson]);
    for _ in 0..5 {
        h.frame();
    }
    assert_eq!(
        h.step(),
        step,
        "{} step {}: completed on its own",
        l.id,
        step + 1
    );
    for c in &l.steps[step].done {
        satisfy(h, c, step);
        h.frame();
    }
    h.frame();
    assert_eq!(h.step(), to, "{} step {}: never completed", l.id, step + 1);
}

#[test]
fn lessons_six_and_eight_list_in_stage_order() {
    let ids: Vec<&str> = lessons::all().iter().map(|l| l.id.as_str()).collect();
    let pos = |id: &str| ids.iter().position(|&i| i == id).unwrap();
    assert!(pos("signal-flow") < pos("perform"));
    assert!(pos("perform") < pos("kabl-in-a-daw"));
    assert!(pos("kabl-in-a-daw") < pos("pluck-to-pad"));
    assert_eq!(lesson("perform").start.sound, "factory:cue-macros");
    assert_eq!(
        lesson("kabl-in-a-daw").start.sound,
        "factory:presets/laundromat"
    );

    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    h.click("learn-open");
    let card = |id: &str| {
        let r = h.ui.hits[&format!("lesson:{id}")];
        (r.min.y, r.min.x)
    };
    let order = ["signal-flow", "perform", "kabl-in-a-daw", "pluck-to-pad"];
    for w in order.windows(2) {
        assert!(card(w[0]) < card(w[1]), "{} drawn after {}", w[0], w[1]);
    }
}

#[test]
fn perform_open_holds_once_perform_is_open() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    at(&mut h, "perform", 0);
    let [open, macros] = &lesson("perform").steps[0].done[..] else {
        panic!("Open Perform has two conditions")
    };
    assert_eq!(open, &Cond::PerformOpen);
    satisfy(&mut h, macros, 0);
    h.frame();
    assert_eq!(h.step(), 0, "a macro moved with Perform closed");
    satisfy(&mut h, open, 0);
    h.frame();
    assert_eq!(h.step(), 1);
}

#[test]
fn cue_launched_holds_once_a_scene_is_launched() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    at(&mut h, "perform", 1);
    h.ui.perform_open = true;
    completes_once_set(&mut h, 2);
}

#[test]
fn cue_stored_holds_once_a_scene_stores_new_macros() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    at(&mut h, "perform", 1);
    satisfy(&mut h, &Cond::CueLaunched { id: 13 }, 1);
    h.frame();
    assert_eq!(h.step(), 2);
    // Verse jumps (no morph): macros stored there are not a scene that morphs to them.
    kabl_ui::cues::store_macros(&mut h.editor, 13, 1, &|_, k| 0.3 + 0.1 * k as f32);
    h.frame();
    assert_eq!(h.step(), 2, "stored into a scene without a morph");
    completes_once_set(&mut h, 3);
}

#[test]
fn cc_mapped_holds_once_a_knob_is_learned() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    at(&mut h, "perform", 3);
    completes_once_set(&mut h, 5);
}

#[test]
fn recorded_holds_once_a_take_runs_long_enough() {
    let user = tempfile::tempdir().unwrap();
    let mut h = standalone(user.path());
    at(&mut h, "perform", 4);
    completes_once_set(&mut h, 5);
    h.ui.recorder.as_mut().unwrap().stop();
}

#[test]
fn host_playing_holds_once_the_host_plays() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    at(&mut h, "kabl-in-a-daw", 0);
    completes_once_set(&mut h, 1);
}

#[test]
fn host_clock_holds_once_the_host_clock_is_on() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    at(&mut h, "kabl-in-a-daw", 1);
    completes_once_set(&mut h, 2);
}

/// `satisfy` first gives a filter a lane and checks that it does not count.
#[test]
fn automation_target_holds_once_a_macro_has_a_lane() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    at(&mut h, "kabl-in-a-daw", 2);
    completes_once_set(&mut h, 3);
}

/// `satisfy` first moves the lane less than `by` and checks that it does not count.
#[test]
fn automation_moved_holds_once_the_host_moves_a_macro() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    at(&mut h, "kabl-in-a-daw", 2);
    completes_once_set(&mut h, 3);
    // A filter lane moved by the host does not move a macro.
    let (id, param) = first_macro(&h);
    let filter = h
        .editor
        .state()
        .modules
        .iter()
        .find(|(_, m)| m.kind == "filter.svf")
        .map(|(&id, _)| id)
        .unwrap();
    let mut off = lane(&h, filter, "filter.svf", "cutoff_hz");
    off.value = if off.value > 0.5 { 0.0 } else { 1.0 };
    h.ui.automation = vec![lane(&h, id, "macro", &param), off];
    for _ in 0..5 {
        h.frame();
    }
    assert_eq!(h.step(), 3, "a filter lane moved");
    // The last plugin step: the lesson ends.
    completes_once_set(&mut h, 5);
}

/// The plugin fills its slots before the lesson starts: those lanes do not count, a slot
/// retargeted to another macro output does.
#[test]
fn automation_target_ignores_lanes_already_there_at_the_step() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    h.start("kabl-in-a-daw");
    let (id, param) = first_macro(&h);
    h.ui.automation = vec![lane(&h, id, "macro", &param)];
    // As if the plugin had filled the slot before the lesson started.
    let a = h.ui.lessons.active.as_mut().unwrap();
    a.origin = lessons::Baseline::of(&h.editor, &h.ui.automation);
    while h.step() < 2 {
        h.click("lesson-next");
    }
    for _ in 0..5 {
        h.frame();
    }
    assert_eq!(h.step(), 2, "completed on a lane there at the start");
    assert!(
        !h.ui.lessons.active.as_ref().unwrap().done[2],
        "completed on a lane there at the start"
    );
    h.ui.automation = vec![lane(&h, id, "macro", "m2")];
    h.frame();
    h.frame();
    assert_eq!(h.step(), 3, "a retargeted lane");
}

/// A host value already away from the patch's when the step begins does not count; moving it
/// from there does.
#[test]
fn automation_moved_counts_from_the_value_at_the_step() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    h.start("kabl-in-a-daw");
    let (id, param) = first_macro(&h);
    let mut l = lane(&h, id, "macro", &param);
    l.value = if l.value > 0.5 { 0.0 } else { 1.0 };
    h.ui.automation = vec![l];
    // As if the plugin had filled the slot before the lesson started.
    let a = h.ui.lessons.active.as_mut().unwrap();
    a.origin = lessons::Baseline::of(&h.editor, &h.ui.automation);
    while h.step() < 3 {
        h.click("lesson-next");
    }
    for _ in 0..5 {
        h.frame();
    }
    assert_eq!(h.step(), 3, "completed on a value set before the step");
    assert!(
        !h.ui.lessons.active.as_ref().unwrap().done[3],
        "completed on a value set before the step"
    );
    h.ui.automation[0].value = 0.5;
    h.frame();
    h.frame();
    assert!(h.step() > 3, "a host move from the step's value");
}

#[test]
fn lesson_eight_in_the_standalone_runs_only_its_standalone_step() {
    let user = tempfile::tempdir().unwrap();
    let mut h = standalone(user.path());
    h.start("kabl-in-a-daw");
    assert_eq!(h.step(), 4, "starts on the standalone step");
    assert_eq!(
        lesson("kabl-in-a-daw").skip_note(false).as_deref(),
        Some("4 steps are for the plugin only, skipped here.")
    );
    h.click("lesson-prev");
    assert_eq!(h.step(), 4, "no plugin step behind it");
    completes_once_set(&mut h, 5);
    let lib = h.ui.library.as_ref().unwrap();
    assert!(lib.prefs.lessons["kabl-in-a-daw"].done);
}

#[test]
fn lesson_six_in_the_plugin_skips_the_record_step() {
    let skipped = Some("1 step is for the standalone app only, skipped here.");
    assert_eq!(lesson("perform").skip_note(true).as_deref(), skipped);
    assert_eq!(lesson("kabl-in-a-daw").skip_note(true).as_deref(), skipped);
    assert_eq!(lesson("perform").skip_note(false), None);
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    at(&mut h, "perform", 3);
    h.click("lesson-next");
    assert_eq!(h.step(), 5, "Next passes over the record step");
    h.click("lesson-prev");
    assert_eq!(h.step(), 3, "and so does Previous");
}

/// Lesson 6 as the user plays it: Perform and a macro, Chorus from its pad, Store macros
/// into Chorus from the Scenes menu, the optional knob passed over, then a take (standalone
/// only). Ends on the `[end]` card.
fn walk_perform(h: &mut H, standalone: bool) {
    h.start("perform");
    h.click("perform");
    satisfy(
        h,
        &Cond::AnyParamMoved {
            id: 12,
            kind: "macro".into(),
            params: vec!["m2".into()],
            by: 0.2,
        },
        0,
    );
    h.frame();
    assert_eq!(h.step(), 1, "Open Perform");
    h.click("pcue:13.2");
    assert_eq!(h.step(), 2, "Launch a scene");
    h.click("pmenu:13.cues");
    h.click("pcue-store:13");
    assert_eq!(h.step(), 3, "Make the scene yours");
    // Back to the rack, where the Learn panel is: let the drawer finish sliding back.
    h.ui.perform_open = false;
    for _ in 0..30 {
        h.frame();
    }
    h.click("lesson-next");
    if standalone {
        assert_eq!(h.step(), 4, "on to Record a take");
        let take = record_until(h, 4.0);
        h.frame();
        drop(take);
        h.ui.recorder.as_mut().unwrap().stop();
    }
    assert_eq!(h.step(), 5, "the [end] card");
    assert!(h.ui.library.as_ref().unwrap().prefs.lessons["perform"].done);
    h.click("lesson-next");
    assert_eq!(h.step(), 5, "nothing after the [end] card");
}

#[test]
fn lesson_six_walks_to_its_end_in_the_standalone() {
    let user = tempfile::tempdir().unwrap();
    let mut h = standalone(user.path());
    walk_perform(&mut h, true);
}

#[test]
fn lesson_six_walks_to_its_end_in_the_plugin() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    walk_perform(&mut h, false);
}

#[test]
fn lessons_zero_to_eight_list_in_stage_order() {
    let stages = [
        "start-here",
        "find-and-play",
        "change-sounds",
        "signal-flow",
        "build-a-voice",
        "movement",
        "perform",
        "reusable-modules",
        "kabl-in-a-daw",
    ];
    let ids: Vec<&str> = lessons::all().iter().map(|l| l.id.as_str()).collect();
    assert_eq!(
        &ids[..stages.len()],
        &stages,
        "files 00 to 08 come first, in order"
    );
    for id in ["build-a-voice", "movement", "reusable-modules"] {
        assert_eq!(lesson(id).start.sound, "factory:init-keyboard", "{id}");
    }

    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    h.click("learn-open");
    let card = |id: &str| {
        let r = h.ui.hits[&format!("lesson:{id}")];
        (r.min.y, r.min.x)
    };
    for w in stages.windows(2) {
        assert!(card(w[0]) < card(w[1]), "{} drawn after {}", w[0], w[1]);
    }
    for l in lessons::all() {
        let r = h.ui.hits[&format!("lesson:{}", l.id)];
        assert!(r.max.y <= 900.0, "{}: card below the 900 px window", l.id);
    }
}

/// `holds` on the patch as it is, measured from `base`.
fn holds(h: &H, c: &Cond, base: &lessons::Baseline) -> bool {
    lessons::holds(c, &h.editor, &h.ui, base)
}

/// Init Keyboard open, no lesson running, and its baseline.
fn on_init_keyboard(user: &Path) -> (H, lessons::Baseline) {
    let mut h = H::new(user);
    browser::request(
        &mut h.editor,
        &mut h.ui,
        Pending::Open("factory:init-keyboard".into()),
    );
    h.frame();
    let base = lessons::Baseline::of(&h.editor, &[]);
    (h, base)
}

#[test]
fn module_removed_holds_once_the_module_is_gone() {
    let user = tempfile::tempdir().unwrap();
    let (mut h, base) = on_init_keyboard(user.path());
    let c = Cond::ModuleRemoved { id: 2 };
    assert!(!holds(&h, &c, &base));
    h.editor.remove_module(3);
    assert!(!holds(&h, &c, &base), "another module removed");
    h.editor.remove_module(2);
    assert!(holds(&h, &c, &base));
}

#[test]
fn connected_holds_on_a_cable_between_those_kinds_and_ports() {
    let user = tempfile::tempdir().unwrap();
    let (mut h, base) = on_init_keyboard(user.path());
    let c = Cond::Connected {
        from: "midi.in".into(),
        port: "gate".into(),
        to: "env.adsr".into(),
        input: "gate".into(),
    };
    assert!(holds(&h, &c, &base), "Init Keyboard has the cable");
    h.editor.remove_module(6);
    assert!(!holds(&h, &c, &base));
    let env = of_kind(&mut h, "env.adsr");
    let gate = |id| PortRef::Module {
        id,
        port: "gate".into(),
    };
    let pitch = PortRef::Module {
        id: 1,
        port: "pitch".into(),
    };
    h.editor.connect(pitch, gate(env));
    assert!(!holds(&h, &c, &base), "the wrong port");
    h.editor.connect(gate(1), gate(env));
    assert!(holds(&h, &c, &base));
}

#[test]
fn path_holds_through_modules_not_through_routes() {
    let user = tempfile::tempdir().unwrap();
    let (mut h, base) = on_init_keyboard(user.path());
    let c = Cond::Path {
        from: "osc.va".into(),
        to: "out".into(),
    };
    assert!(holds(&h, &c, &base), "osc, filter, VCA, output");
    let cable = *h
        .editor
        .state()
        .cables
        .iter()
        .find(|(_, c)| matches!(&c.from, PortRef::Module { id: 3, .. }))
        .unwrap()
        .0;
    h.editor.disconnect(cable);
    assert!(!holds(&h, &c, &base), "the filter no longer feeds the VCA");
    h.editor.connect_route(
        PortRef::Module {
            id: 3,
            port: "lp".into(),
        },
        4,
        "gain",
    );
    assert!(!holds(&h, &c, &base), "a route into a param is no path");
}

#[test]
fn modulates_holds_on_a_live_route_only() {
    let user = tempfile::tempdir().unwrap();
    let (mut h, base) = on_init_keyboard(user.path());
    let c = Cond::Modulates {
        from: "env.adsr".into(),
        port: "out".into(),
        to: "filter.svf".into(),
        param: "cutoff_hz".into(),
    };
    assert!(!holds(&h, &c, &base));
    let cable = h.editor.connect_route(
        PortRef::Module {
            id: 6,
            port: "out".into(),
        },
        3,
        "cutoff_hz",
    );
    assert!(holds(&h, &c, &base));
    h.editor.set_route_bypass(cable, true);
    assert!(!holds(&h, &c, &base), "bypassed");
}

#[test]
fn kind_moved_counts_from_the_step_start_or_the_default() {
    let user = tempfile::tempdir().unwrap();
    let (mut h, base) = on_init_keyboard(user.path());
    let c = Cond::KindMoved {
        kind: "clock".into(),
        param: "swing".into(),
        by: 10.0,
    };
    assert!(!holds(&h, &c, &base), "no clock");
    let clock = of_kind(&mut h, "clock");
    assert!(!holds(&h, &c, &base), "a new clock at its default");
    h.editor.set_param(clock, "swing", 5.0);
    assert!(!holds(&h, &c, &base), "less than `by`");
    h.editor.set_param(clock, "swing", 12.0);
    assert!(holds(&h, &c, &base));
    let base = lessons::Baseline::of(&h.editor, &[]);
    assert!(!holds(&h, &c, &base), "measured from the new step's start");
}

#[test]
fn clock_running_holds_on_a_clock_not_stopped() {
    let user = tempfile::tempdir().unwrap();
    let (mut h, base) = on_init_keyboard(user.path());
    assert!(!holds(&h, &Cond::ClockRunning, &base), "no clock");
    let clock = of_kind(&mut h, "clock");
    h.ui.clock_running.insert(clock, false);
    assert!(!holds(&h, &Cond::ClockRunning, &base), "stopped");
    h.ui.clock_running.insert(clock, true);
    assert!(holds(&h, &Cond::ClockRunning, &base));
}

/// Encapsulates Init Keyboard's voice as the user's own composite.
fn wrap_voice(h: &mut H) -> kabl_core::CompositeId {
    kabl_ui::composites::encapsulate(
        &mut h.editor,
        [2, 3, 4, 6].into(),
        Default::default(),
        "My voice",
    )
    .unwrap()
}

#[test]
fn encapsulated_holds_on_a_composite_of_the_users_own_with_those_modules() {
    let user = tempfile::tempdir().unwrap();
    let (mut h, base) = on_init_keyboard(user.path());
    let c = Cond::Encapsulated {
        ids: vec![2, 3, 4, 6],
    };
    assert!(!holds(&h, &c, &base));
    kabl_ui::composites::encapsulate(&mut h.editor, [2, 3].into(), Default::default(), "Part")
        .unwrap();
    assert!(!holds(&h, &c, &base), "not every module inside");
    assert!(h.editor.undo());
    browser::insert_composite(&mut h.editor, &mut h.ui, "kabl.analog-voice", 1).unwrap();
    assert!(!holds(&h, &c, &base), "a factory composite");
    wrap_voice(&mut h);
    assert!(holds(&h, &c, &base));
}

#[test]
fn exposed_holds_once_enough_controls_and_ports_are_exposed() {
    let user = tempfile::tempdir().unwrap();
    let (mut h, base) = on_init_keyboard(user.path());
    let c = Cond::Exposed {
        controls: 2,
        ports: 3,
    };
    let cid = wrap_voice(&mut h);
    assert_eq!(
        h.editor.state().composites[&cid].ports.len(),
        3,
        "the crossing cables"
    );
    assert_eq!(
        h.editor.state().composites[&cid].controls.len(),
        5,
        "Init Keyboard's pins"
    );
    assert!(!holds(&h, &c, &base), "the pinned knobs do not count");
    let control = |id, param: &str| PortRef::Param {
        id,
        param: param.into(),
    };
    kabl_ui::composites::add_exposure(&mut h.editor, cid, control(6, "decay_ms"), true).unwrap();
    assert!(!holds(&h, &c, &base), "one control");
    kabl_ui::composites::add_exposure(&mut h.editor, cid, control(6, "sustain"), true).unwrap();
    assert!(holds(&h, &c, &base));
}

#[test]
fn published_holds_once_a_version_is_in_the_user_library() {
    let user = tempfile::tempdir().unwrap();
    let (mut h, base) = on_init_keyboard(user.path());
    let cid = wrap_voice(&mut h);
    assert!(!holds(&h, &Cond::Published, &base));
    kabl_ui::composites::publish(h.editor.state(), cid, user.path()).unwrap();
    assert!(holds(&h, &Cond::Published, &base));
}

#[test]
fn composite_open_holds_while_that_definitions_insides_are_open() {
    let user = tempfile::tempdir().unwrap();
    let (mut h, base) = on_init_keyboard(user.path());
    let c = Cond::CompositeOpen {
        definition: "kabl.tone-stage".into(),
    };
    let cid = browser::insert_composite(&mut h.editor, &mut h.ui, "kabl.tone-stage", 1).unwrap();
    h.frame();
    assert!(!holds(&h, &c, &base), "inserted, not open");
    open_insides(&mut h, cid);
    assert!(holds(&h, &c, &base));
    let other = Cond::CompositeOpen {
        definition: "kabl.analog-voice".into(),
    };
    assert!(!holds(&h, &other, &base), "another definition");
}

/// Walks lesson `id` with `satisfy`, then a few idle frames; the step it rests on.
fn walk_and_rest(id: &str) -> usize {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    walk(&mut h, id);
    for _ in 0..5 {
        h.frame();
    }
    h.step()
}

#[test]
fn lesson_four_builds_a_voice_to_its_end() {
    let end = lesson("build-a-voice").steps.len();
    assert_eq!(walk_and_rest("build-a-voice"), end, "the [end] card");
}

#[test]
fn lesson_five_sequences_the_voice_to_its_end() {
    let end = lesson("movement").steps.len();
    assert_eq!(walk_and_rest("movement"), end, "the [end] card");
}

/// Lesson 7 the way a user does it: the Composites window to encapsulate and publish, the
/// face to play, Sounds' library to insert a composite.
#[test]
fn lesson_seven_encapsulates_exposes_publishes_and_reuses() {
    let user = tempfile::tempdir().unwrap();
    let mut h = H::new(user.path());
    h.start("reusable-modules");
    h.frame();

    h.click("composites");
    for id in [2, 3, 4, 6] {
        h.click(&format!("composite:select:{id}"));
    }
    h.ui.composites.name = "My voice".into();
    h.click("composite:encapsulate");
    assert_eq!(h.step(), 1, "encapsulated");
    let cid = own_composite(&h);
    assert_eq!(h.editor.state().composites[&cid].name, "My voice");

    h.frame();
    satisfy(&mut h, &lesson("reusable-modules").steps[1].done[0], 1);
    h.frame();
    assert_eq!(h.step(), 2, "two controls, three ports");

    h.frame();
    satisfy(&mut h, &moved(3, "filter.svf", "cutoff_hz", 200.0), 2);
    h.frame();
    assert_eq!(h.step(), 2, "played no notes yet");
    satisfy(&mut h, &Cond::NotesPlayed, 2);
    h.frame();
    assert_eq!(h.step(), 3, "played from outside");

    h.frame();
    h.click(&format!("composite:{cid}:tools"));
    let over = h.ui.hits[&format!("composite:{cid}:tools")].center();
    for _ in 0..8 {
        h.frame_with(vec![
            Event::PointerMoved(over),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -120.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    h.click(&format!("composite:{cid}:publish"));
    assert_eq!(h.step(), 4, "published");
    h.ui.composites.panel = false;
    h.frame();

    let tone = browser::insert_composite(&mut h.editor, &mut h.ui, "kabl.tone-stage", 1).unwrap();
    h.frame();
    assert_eq!(h.step(), 4, "inserted, not open");
    open_insides(&mut h, tone);
    assert_eq!(h.step(), 5, "the [end] card");
    let lib = h.ui.library.as_ref().unwrap();
    assert!(lib.prefs.lessons["reusable-modules"].done);
}

/// The rack shows module names ("VA Oscillator", "VCA"), not "#<id>" suffixes, so the text
/// every lesson shows (its steps, included steps, its last page) must not use ids the learner
/// cannot find.
#[test]
fn lesson_text_names_modules_without_ids() {
    for l in lessons::all() {
        let texts = l
            .steps
            .iter()
            .map(|s| s.text.as_str())
            .chain([l.end.unguided.as_str()]);
        for t in texts {
            let b = t.as_bytes();
            let has_id = b
                .windows(2)
                .enumerate()
                .any(|(i, w)| w == b" #" && b.get(i + 2).is_some_and(u8::is_ascii_digit));
            assert!(!has_id, "module id in lesson {} text: {t}", l.id);
        }
    }
}

/// The Plex faces are the only fonts built in, and a character they lack is drawn as "?".
#[test]
fn lesson_text_has_only_characters_the_fonts_can_draw() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = H::new(dir.path());
    kabl_ui::theme::install_fonts(&h.ctx);
    h.frame();
    // Not `has_glyph`: it says no for everything in the face that also supplies the "?".
    let glyph = |c: char| {
        let font = egui::FontId::proportional(13.0);
        let galley = h
            .ctx
            .fonts_mut(|f| f.layout_no_wrap(c.to_string(), font, egui::Color32::WHITE));
        galley.rows[0].glyphs[0].uv_rect
    };
    let missing = glyph('\u{10FFFD}');
    for l in lessons::all() {
        let shown = l
            .steps
            .iter()
            .flat_map(|s| [s.text_for(false), s.text_for(true)])
            .chain([l.title.as_str(), l.summary.as_str(), &l.end.unguided]);
        for t in shown {
            for c in t.chars().filter(|&c| c != '?' && !c.is_whitespace()) {
                assert!(glyph(c) != missing, "lesson {}: {c:?}", l.id);
            }
        }
    }
}

/// One frame as the app runs it: a finished background open is taken up first.
fn poll(h: &mut H) {
    browser::poll_io(&mut h.editor, &mut h.ui);
    h.frame();
}

/// The titles of the toasts now up.
fn toasts(h: &H) -> Vec<String> {
    h.ui.toasts.iter().map(|t| t.title.clone()).collect()
}

fn opened_toasts(h: &H) -> usize {
    toasts(h)
        .iter()
        .filter(|t| t.starts_with("opened "))
        .count()
}

fn reading_toasts(h: &H) -> usize {
    toasts(h)
        .iter()
        .filter(|t| t.starts_with("file operation in progress"))
        .count()
}

/// The unsaved question comes first: the read it then starts is still the lesson's own.
#[test]
fn a_lesson_started_over_unsaved_work_leaves_no_toast_either() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = H::new(dir.path());
    h.ui.browser.async_io = true;
    h.editor.set_param(3, "cutoff_hz", 1234.0);
    h.frame();
    h.click("learn-open");
    h.click("lesson:filter-movement");
    assert!(matches!(h.ui.browser.dialog, Some(Dialog::Unsaved { .. })));
    h.click("dlg:discard");
    for _ in 0..500 {
        if !browser::io_busy(&h.ui) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        poll(&mut h);
    }
    h.frame();
    assert!(h.ui.lessons.active.is_some(), "{:?}", h.ui.lessons.note);
    assert_eq!(toasts(&h), Vec::<String>::new());
}

#[test]
fn a_cancelled_unsaved_question_drops_the_lesson() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = H::new(dir.path());
    h.ui.browser.async_io = true;
    h.editor.set_param(3, "cutoff_hz", 1234.0);
    h.frame();
    h.click("learn-open");
    h.click("lesson:filter-movement");
    h.click("dlg:cancel");
    assert!(h.ui.lessons.active.is_none());
    assert_eq!(
        h.ui.lessons.note.as_deref(),
        Some("The lesson did not start; your sound is unchanged.")
    );
}

#[test]
fn a_lesson_clicked_during_the_users_own_file_operation_does_not_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = H::new(dir.path());
    h.ui.browser.async_io = true;
    h.click("learn-open");
    browser::request(
        &mut h.editor,
        &mut h.ui,
        Pending::Open("factory:presets/glass-elevator".into()),
    );
    assert!(browser::io_busy(&h.ui));
    // Nothing takes up the read until `poll`, so the click lands while it runs.
    h.click("lesson:filter-movement");
    assert_eq!(
        h.ui.lessons.note.as_deref(),
        Some("The lesson did not start; your sound is unchanged.")
    );
    for _ in 0..500 {
        poll(&mut h);
        if !browser::io_busy(&h.ui) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.frame();
    // The user's open finishing must not pass for the lesson's.
    assert!(h.ui.lessons.active.is_none());
}

/// A Piece loads stopped and the toast that said so is dropped, so the lesson has to say how
/// to run it. Lesson 08 is for the plugin in a DAW and no step of it needs the Piece running.
#[test]
fn a_lesson_on_a_stopped_piece_says_how_to_start_it() {
    let lib = Library::open(
        Some(kabl_ui::library::built_factory_dir()),
        tempfile::tempdir().unwrap().path().to_path_buf(),
    );
    let mut pieces = 0;
    for l in lessons::all() {
        if l.id == "kabl-in-a-daw" || l.start.sound == lessons::START_PATCH {
            continue;
        }
        let log = lib.read(&l.start.sound).unwrap();
        if !kabl_ui::library::Meta::play_of(log.state()).1 {
            continue;
        }
        pieces += 1;
        for plugin in [false, true] {
            assert!(
                l.steps.iter().any(|s| {
                    let t = s.text_for(plugin);
                    t.contains("Start") || t.contains("play button")
                }),
                "lesson {}, plugin {plugin}",
                l.id
            );
        }
    }
    assert!(pieces > 0);
}

#[test]
fn starting_a_lesson_leaves_no_opened_toast() {
    for async_io in [false, true] {
        // A Piece too: its "opened" message carries the "press Start" hint after a colon.
        for id in ["filter-movement", "perform"] {
            let dir = tempfile::tempdir().unwrap();
            let mut h = H::new(dir.path());
            h.ui.browser.async_io = async_io;
            h.click("learn-open");
            h.click(&format!("lesson:{id}"));
            for _ in 0..500 {
                if !browser::io_busy(&h.ui) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
                poll(&mut h);
            }
            assert!(
                h.ui.lessons.active.is_some(),
                "{id} did not start, async_io {async_io}: {:?}",
                h.ui.lessons.note
            );
            assert_eq!(opened_toasts(&h), 0, "{id}, async_io {async_io}");
            assert_eq!(reading_toasts(&h), 0, "{id}, async_io {async_io}");

            // The user's own open while the lesson runs says so as before.
            browser::request(
                &mut h.editor,
                &mut h.ui,
                Pending::Open("factory:presets/glass-elevator".into()),
            );
            for _ in 0..500 {
                poll(&mut h);
                if !browser::io_busy(&h.ui) && opened_toasts(&h) > 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert_eq!(opened_toasts(&h), 1, "{id}, async_io {async_io}");
            assert_eq!(
                reading_toasts(&h),
                usize::from(async_io),
                "{id}, async_io {async_io}"
            );
        }
    }
}

#[test]
fn a_lesson_whose_sound_does_not_open_still_says_why() {
    for async_io in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut h = H::new(dir.path());
        // No factory shelf: the lesson's sound is not there to open.
        h.ui.library = Some(Library::open(None, dir.path().to_path_buf()));
        h.ui.browser.async_io = async_io;
        h.click("learn-open");
        h.click("lesson:filter-movement");
        for _ in 0..500 {
            if !browser::io_busy(&h.ui) && !h.ui.toasts.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            poll(&mut h);
        }
        assert!(h.ui.lessons.active.is_none());
        assert!(
            toasts(&h).iter().any(|t| t == "couldn't open"),
            "async_io {async_io}: {:?}",
            toasts(&h)
        );
    }
}

#[test]
fn the_drawers_step_counter_and_summary_are_at_least_11_px() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = H::new(dir.path());
    h.start("filter-movement");
    h.frame();
    let summary = &lessons::all()[h.ui.lessons.active.as_ref().unwrap().lesson].summary;
    for want in [summary.as_str(), "Step 1 of "] {
        let sizes: Vec<f32> = h
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text().starts_with(want) => Some(t),
                _ => None,
            })
            .flat_map(|t| t.galley.job.sections.iter().map(|s| s.format.font_id.size))
            .collect();
        assert!(
            !sizes.is_empty() && sizes.iter().all(|&s| s >= 11.0),
            "{want}: {sizes:?}"
        );
    }
}

#[test]
fn lesson_01_names_the_button_that_loads_a_sound() {
    let l = lessons::all()
        .iter()
        .find(|l| l.id == "find-and-play")
        .unwrap();
    let step = l
        .steps
        .iter()
        .find(|s| s.title.as_deref() == Some("Open one"))
        .unwrap();
    assert!(step.text_for(false).contains("press Load sound."));
}
