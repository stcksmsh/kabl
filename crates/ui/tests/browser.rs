//! The browser workflow through real egui input (`show()`), on a real library with the
//! repository's factory sounds and a temporary user directory: browsing makes no sound,
//! Open / Play / Start, Save As and Save, unsaved-change questions (cancel, discard, save,
//! a failed save), undo back to the saved state, rename, missing recents, bad patches,
//! and every control reachable at both window sizes.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::sound_ref::{SoundRef, SOUND_KIND};
use kabl_core::{Op, PatchState, PortRef, Vec2};
use kabl_engine::patch_engine::Command;
use kabl_modules::builtins::Transport;
use kabl_ui::browser::{add_part, is_modified, part_blocked, Dialog, DocOrigin, Pending};
use kabl_ui::library::Library;
use kabl_ui::sound_preview;
use kabl_ui::{show, PatchEditor, UiState};
use std::path::{Path, PathBuf};

fn factory() -> PathBuf {
    kabl_ui::library::built_factory_dir()
}

struct H {
    focused: bool,
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    size: egui::Vec2,
    events: Vec<Event>,
    t: f64,
    pointer: Pos2,
    /// The audio end of the preview player, when `with_output` attached one.
    voice: Option<(basedrop::Collector, sound_preview::Voice)>,
    _user: tempfile::TempDir,
}

impl H {
    fn new(w: f32, h: f32) -> Self {
        let user = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        Self::with_user(w, h, user)
    }

    fn with_user(w: f32, h: f32, user: tempfile::TempDir) -> Self {
        let root = user.path().to_path_buf();
        Self::at_root(w, h, user, root)
    }

    /// A harness whose library is the process's user root (`test_sounds`), where the shared
    /// linker finds `user:` Sounds, so a Sound saved through it can be referenced.
    fn linked_user() -> Self {
        test_sounds();
        let user = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        Self::at_root(1440.0, 900.0, user, test_root())
    }

    fn at_root(w: f32, h: f32, user: tempfile::TempDir, root: PathBuf) -> Self {
        test_sounds();
        let mut ui = UiState::default();
        ui.browser_open = true;
        ui.library = Some(Library::open(Some(factory()), root));
        let mut h = H {
            focused: true,
            ctx: egui::Context::default(),
            editor: PatchEditor::seed_from(&kabl_standalone::default_patch()),
            ui,
            size: egui::vec2(w, h),
            events: Vec::new(),
            t: 0.0,
            pointer: Pos2::ZERO,
            voice: None,
            _user: user,
        };
        h.frame();
        h.frame();
        h
    }

    fn frame(&mut self) {
        self.pass();
    }

    /// One frame, returning what it painted.
    fn pass(&mut self) -> egui::FullOutput {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events: std::mem::take(&mut self.events),
            time: Some(self.t),
            focused: self.focused,
            ..Default::default()
        };
        self.t += 1.0 / 60.0;
        if let Some((_, v)) = &mut self.voice {
            v.poll();
        }
        self.ctx.begin_pass(raw);
        let mut root = egui::Ui::new(
            self.ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, self.size)),
        );
        show(&mut self.editor, &mut self.ui, &mut root);
        self.ctx.end_pass()
    }

    /// Every text one frame paints.
    fn texts(&mut self) -> Vec<String> {
        fn walk(s: &egui::Shape, out: &mut Vec<String>) {
            match s {
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for c in self.pass().shapes {
            walk(&c.shape, &mut out);
        }
        out
    }

    /// Presses on `key`, moves the pointer `dy` px down in ten steps, and lets go.
    fn drag(&mut self, key: &str, dy: f32) {
        let p = self
            .ui
            .hits
            .get(key)
            .unwrap_or_else(|| panic!("no hit target {key}"))
            .center();
        self.pointer = p;
        self.events.push(Event::PointerMoved(p));
        self.frame();
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.events.push(button(p, true));
        self.frame();
        for i in 1..=10 {
            self.pointer = p + egui::vec2(0.0, dy * i as f32 / 10.0);
            self.events.push(Event::PointerMoved(self.pointer));
            self.frame();
        }
        self.events.push(button(self.pointer, false));
        self.frame();
        self.frame();
    }

    /// Right-clicks just inside the top-left corner of `key` (a module's title, clear of knobs).
    fn right_click(&mut self, key: &str) {
        let r = self.ui.hits[key];
        self.pointer = r.left_top() + egui::vec2(8.0, 8.0);
        self.events.push(Event::PointerMoved(self.pointer));
        self.frame();
        for pressed in [true, false] {
            self.events.push(Event::PointerButton {
                pos: self.pointer,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.frame();
        }
        self.frame();
    }

    /// Rests the pointer on `key` until its tip shows, and returns every text on screen.
    fn hover(&mut self, key: &str) -> Vec<String> {
        self.pointer = self.ui.hits[key].center();
        self.events.push(Event::PointerMoved(self.pointer));
        for _ in 0..60 {
            self.frame();
        }
        self.texts()
    }

    fn has(&self, key: &str) -> bool {
        self.ui.hits.contains_key(key)
    }

    fn click(&mut self, key: &str) {
        let previous_query = self.ui.browser.query.clone();
        if let Some(id) = key
            .strip_prefix("sound:")
            .or_else(|| key.strip_prefix("fav:"))
            .or_else(|| key.strip_prefix("play:"))
        {
            self.ui.browser.query = self
                .ui
                .library
                .as_ref()
                .unwrap()
                .get(id)
                .unwrap()
                .meta
                .name
                .clone();
            self.frame();
            self.frame();
        }
        // Controls in the scrolling panel body are scrolled to first, as a user would.
        if let (Some(b), Some(r)) = (self.ui.hits.get("browser-body"), self.ui.hits.get(key)) {
            if r.left() >= b.left()
                && r.right() <= b.right()
                && !b.contains_rect(*r)
                && !["new", "browser-close"].contains(&key)
            {
                scroll_body_to(self, key);
            }
        }
        let p = self
            .ui
            .hits
            .get(key)
            .unwrap_or_else(|| panic!("no hit target {key}"))
            .center();
        self.pointer = p;
        self.events.push(Event::PointerMoved(p));
        self.frame();
        for pressed in [true, false] {
            self.events.push(Event::PointerButton {
                pos: self.pointer,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.frame();
        }
        self.frame();
        if ["sound:", "fav:", "play:"]
            .iter()
            .any(|p| key.starts_with(p))
        {
            self.ui.browser.query = previous_query;
            self.frame();
            self.frame();
        }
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

    /// Gives the browser a preview player, as the standalone has (tests have no device).
    fn with_output(mut self) -> Self {
        let collector = basedrop::Collector::new();
        let (player, voice) = sound_preview::channel(collector.handle());
        self.ui.browser.clips.attach(Some(player));
        self.ui.sample_rate = 48000.0;
        self.voice = Some((collector, voice));
        self.frame();
        self
    }

    /// Loads `id`, then shows Sounds again.
    fn open(&mut self, id: &str) {
        self.click(&format!("sound:{id}"));
        self.click("open");
        self.ui.browser_open = true;
        self.frame();
    }

    fn previews(&self) -> usize {
        self.ui
            .launches
            .iter()
            .filter(|c| matches!(c, Command::Preview { .. }))
            .count()
    }

    fn modified(&self) -> bool {
        is_modified(&self.editor, &self.ui)
    }

    fn doc_origin(&self) -> DocOrigin {
        self.ui.doc.as_ref().unwrap().origin.clone()
    }

    /// Sets the Save As name (typing is egui's job) and presses Save.
    fn save_as_named(&mut self, name: &str) {
        match self.ui.browser.dialog.as_mut() {
            Some(Dialog::SaveAs { name: n, .. }) => *n = name.into(),
            other => panic!("no Save As dialog: {other:?}"),
        }
        self.frame();
        self.click("dlg:save");
        // The modal re-centres over the next frames when its content grows (a banner).
        self.frame();
        self.frame();
    }

    /// An edit on the first knob-like param of module kind `kind`.
    fn edit(&mut self, kind: &str, param: &str, v: f32) {
        let id = *self
            .editor
            .state()
            .modules
            .iter()
            .find(|(_, m)| m.kind == kind)
            .unwrap()
            .0;
        self.editor.set_param(id, param, v);
        self.frame();
    }
}

#[test]
fn browsing_never_makes_sound_or_loads() {
    let mut t = H::new(1440.0, 900.0);
    let before = t.editor.state().clone();
    for id in [
        "factory:palette/pad",
        "factory:palette/bass",
        "factory:composition",
    ] {
        t.click(&format!("sound:{id}"));
        assert_eq!(t.ui.browser.selected.as_deref(), Some(id));
    }
    t.click("filter:favorites");
    t.click("filter:factory");
    t.click("fav:factory:palette/lead");
    t.click("search");
    t.key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(t.editor.state(), &before, "nothing loaded");
    assert!(!t.ui.loaded);
    assert!(t.ui.launches.is_empty(), "no preview, no command");
    assert!(t.ui.transport.is_empty());
    assert!(t
        .ui
        .library
        .as_ref()
        .unwrap()
        .prefs
        .favorites
        .contains("factory:palette/lead"));
}

#[test]
fn all_and_recent_filters_are_reachable() {
    use kabl_ui::browser::Filter;
    let mut t = H::new(1440.0, 900.0);
    t.click("filter:recent");
    assert_eq!(t.ui.browser.filter, Filter::Recent);
    t.click("filter:all");
    assert_eq!(t.ui.browser.filter, Filter::All);
}

#[test]
fn open_a_voice_and_audition_it() {
    let mut t = H::new(1440.0, 900.0);
    t.open("factory:palette/pad");
    assert!(t.ui.loaded && t.editor.take_dirty(), "a fresh load");
    assert!(!t.ui.load_stopped, "voices have no clock to stop");
    assert_eq!(
        t.doc_origin(),
        DocOrigin::Library("factory:palette/pad".into())
    );
    assert_eq!(t.ui.doc.as_ref().unwrap().name, "Evolving Pad");
    assert!(!t.modified());
    assert_eq!(t.previews(), 0, "opening doesn't play");
    assert!(
        t.ui.launches.contains(&Command::PreviewStop),
        "a load ends any preview"
    );
    t.ui.launches.clear();
    assert_eq!(
        t.ui.library.as_ref().unwrap().prefs.recents,
        ["factory:palette/pad"]
    );

    t.ui.browser.audition.chord = kabl_ui::browser::Chord::Major;
    t.ui.browser.audition.secs = 2.0;
    t.frame();
    t.click("play");
    match t.ui.launches.as_slice() {
        [Command::Preview {
            notes,
            count,
            velocity,
            blocks,
        }] => {
            assert_eq!(&notes[..*count as usize], &[60, 64, 67]);
            assert_eq!(*velocity, 90);
            assert_eq!(*blocks, 1500, "2 s at 48 kHz in 64-sample blocks");
        }
        other => panic!("{other:?}"),
    }
    t.click("stop-preview");
    assert_eq!(t.ui.launches.last(), Some(&Command::PreviewStop));
    assert!(!t.modified(), "auditioning is not an edit");
    assert!(!t.has("start"), "no clock, no Start");
}

#[test]
fn a_piece_opens_stopped_and_starts_explicitly() {
    let mut t = H::new(1440.0, 900.0);
    t.open("factory:palette/bass");
    assert!(t.ui.load_stopped, "its clocks start stopped");
    assert!(!t.has("play"), "no keyboard, no Play");
    // The audio thread would report the clock stopped.
    let clocks: Vec<u64> = t
        .editor
        .state()
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "clock")
        .map(|(&id, _)| id)
        .collect();
    for &id in &clocks {
        t.ui.clock_running.insert(id, false);
    }
    t.frame();
    t.click("start");
    assert_eq!(
        t.ui.transport,
        clocks
            .iter()
            .map(|&id| (id, Transport::Run))
            .collect::<Vec<_>>()
    );
    for &id in &clocks {
        t.ui.clock_running.insert(id, true);
    }
    t.ui.transport.clear();
    t.frame();
    t.click("stop");
    assert!(t.ui.transport.iter().all(|&(_, c)| c == Transport::Stop));
    assert!(!t.modified(), "transport is not an edit");
    // A piece with a keyboard has both.
    t.open("factory:composition");
    assert!(t.has("play") && t.has("start"));
}

#[test]
fn edit_save_as_reopen_and_the_factory_file_stays() {
    let mut t = H::new(1440.0, 900.0);
    let factory_log = std::fs::read(factory().join("palette/pad.kabl")).unwrap();
    t.open("factory:palette/pad");
    t.edit("filter.ladder", "cutoff_hz", 4321.0);
    assert!(t.modified());
    // Save on a factory sound asks for a name instead.
    t.click("save");
    assert!(
        matches!(t.ui.browser.dialog, Some(Dialog::SaveAs { ref name, .. }) if name == "My Evolving Pad")
    );
    t.save_as_named("Bright Pad");
    assert!(t.ui.browser.dialog.is_none());
    assert!(!t.modified());
    assert_eq!(t.doc_origin(), DocOrigin::Library("user:bright-pad".into()));
    assert_eq!(
        std::fs::read(factory().join("palette/pad.kabl")).unwrap(),
        factory_log
    );
    let saved = t.editor.state().clone();

    // Away and back: found under Your Sounds with the edit.
    t.open("factory:palette/lead");
    t.click("filter:user");
    t.open("user:bright-pad");
    assert_eq!(t.editor.state(), &saved);
    assert_eq!(t.ui.doc.as_ref().unwrap().name, "Bright Pad");

    // Save (in place) now writes without asking.
    t.edit("filter.ladder", "cutoff_hz", 1000.0);
    t.key(Key::S, Modifiers::COMMAND);
    assert!(t.ui.browser.dialog.is_none() && !t.modified());
    let lib = t.ui.library.as_ref().unwrap();
    assert_eq!(
        lib.read("user:bright-pad").unwrap().state(),
        t.editor.state()
    );
}

#[test]
fn unsaved_edits_ask_and_cancel_keeps_them_exactly() {
    let mut t = H::new(1440.0, 1000.0);
    t.open("factory:palette/strings");
    t.edit("chorus", "mix", 0.9);
    let work = t.editor.state().clone();
    let undo = t.editor.log().entries().len();

    for p in ["open", "new"] {
        if p == "open" {
            t.open("factory:palette/lead");
        } else {
            t.click("new");
        }
        assert!(
            matches!(t.ui.browser.dialog, Some(Dialog::Unsaved { .. })),
            "{p} asks"
        );
        t.click("dlg:cancel");
        assert!(t.ui.browser.dialog.is_none());
        assert_eq!(t.editor.state(), &work, "{p}: cancel keeps the work");
        assert_eq!(t.editor.log().entries().len(), undo, "and its undo history");
        assert!(t.modified());
    }
    // Escape cancels too.
    t.open("factory:palette/lead");
    t.key(Key::Escape, Modifiers::NONE);
    assert!(t.ui.browser.dialog.is_none());
    assert_eq!(t.editor.state(), &work);

    // Undo back to the saved state: nothing to ask.
    t.editor.undo();
    t.frame();
    assert!(!t.modified(), "undo to the opened state is clean");
    t.editor.redo();
    t.frame();
    assert!(t.modified());

    // Don't save: the other sound opens.
    t.open("factory:palette/lead");
    t.click("dlg:discard");
    assert_eq!(
        t.doc_origin(),
        DocOrigin::Library("factory:palette/lead".into())
    );
    assert!(!t.modified());

    // New starts from Init Keyboard, untitled and clean.
    t.edit("filter.ladder", "cutoff_hz", 900.0);
    t.click("new");
    t.click("dlg:discard");
    assert_eq!(t.doc_origin(), DocOrigin::New);
    assert!(t
        .editor
        .state()
        .modules
        .values()
        .any(|m| m.kind == "midi.in"));
    assert!(!t.modified());
}

#[test]
fn save_from_the_question_then_continues() {
    let mut t = H::new(1440.0, 900.0);
    t.open("factory:palette/breath");
    t.edit("chorus", "mix", 0.2);
    let work = t.editor.state().clone();
    t.open("factory:palette/pad");
    t.click("dlg:save");
    // A factory sound: Save goes through Save As, then the open continues.
    t.save_as_named("Soft Breath");
    assert_eq!(
        t.doc_origin(),
        DocOrigin::Library("factory:palette/pad".into())
    );
    let lib = t.ui.library.as_ref().unwrap();
    assert_eq!(lib.read("user:soft-breath").unwrap().state(), &work);
}

#[test]
fn delayed_open_preserves_an_edit_accepted_while_reading() {
    let mut t = H::new(1440.0, 900.0);
    t.open("factory:palette/breath");
    t.ui.browser.async_io = true;
    t.ui.browser.io_delay_ms = 500;
    kabl_ui::browser::request(
        &mut t.editor,
        &mut t.ui,
        Pending::Open("factory:palette/pad".into()),
    );
    assert!(kabl_ui::browser::io_busy(&t.ui));
    let started = std::time::Instant::now();
    t.edit("chorus", "mix", 0.23);
    let edited = t.editor.state().clone();
    assert!(started.elapsed().as_millis() < 350);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while kabl_ui::browser::io_busy(&t.ui) && std::time::Instant::now() < deadline {
        kabl_ui::browser::poll_io(&mut t.editor, &mut t.ui);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!kabl_ui::browser::io_busy(&t.ui));
    assert_eq!(t.editor.state(), &edited);
    assert_eq!(
        t.doc_origin(),
        DocOrigin::Library("factory:palette/breath".into())
    );
    assert!(matches!(t.ui.browser.dialog, Some(Dialog::Unsaved { .. })));
}

#[test]
fn delayed_save_commits_a_snapshot_without_hiding_a_later_edit() {
    let mut t = H::new(1440.0, 900.0);
    t.open("factory:palette/pad");
    t.click("sound-menu");
    t.click("save-as");
    t.save_as_named("Async Pad");
    t.edit("filter.ladder", "cutoff_hz", 4300.0);
    let saved = t.editor.state().clone();
    t.ui.browser.async_io = true;
    t.ui.browser.io_delay_ms = 500;
    let started = std::time::Instant::now();
    t.click("save");
    assert!(kabl_ui::browser::io_busy(&t.ui));
    t.edit("filter.ladder", "cutoff_hz", 1400.0);
    assert!(started.elapsed().as_millis() < 350);
    let later = t.editor.state().clone();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while kabl_ui::browser::io_busy(&t.ui) && std::time::Instant::now() < deadline {
        kabl_ui::browser::poll_io(&mut t.editor, &mut t.ui);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!kabl_ui::browser::io_busy(&t.ui));
    assert_eq!(t.editor.state(), &later);
    assert_eq!(saved_state(&t, "user:async-pad"), saved);
    assert!(t.modified());
}

#[test]
fn quit_with_unsaved_changes_asks() {
    let mut t = H::new(1440.0, 900.0);
    kabl_ui::browser::request(&mut t.editor, &mut t.ui, Pending::Quit);
    assert!(t.ui.quit_now, "nothing unsaved: quits");
    t.ui.quit_now = false;
    t.open("factory:palette/lead");
    t.edit("drive", "drive_db", 3.0);
    kabl_ui::browser::request(&mut t.editor, &mut t.ui, Pending::Quit);
    t.frame();
    assert!(!t.ui.quit_now);
    t.click("dlg:cancel");
    assert!(!t.ui.quit_now);
    kabl_ui::browser::request(&mut t.editor, &mut t.ui, Pending::Quit);
    t.frame();
    t.click("dlg:discard");
    assert!(t.ui.quit_now);
}

#[test]
fn a_failed_save_keeps_the_work_and_the_question() {
    let dir = tempfile::tempdir().unwrap();
    let user = tempfile::tempdir_in(dir.path()).unwrap();
    let mut t = H::with_user(1440.0, 900.0, user);
    t.open("factory:palette/pad");
    t.click("sound-menu");
    t.click("save-as");
    t.save_as_named("Mine");
    assert_eq!(t.doc_origin(), DocOrigin::Library("user:mine".into()));
    t.edit("filter.ladder", "cutoff_hz", 777.0);
    let work = t.editor.state().clone();
    // The sounds folder becomes unusable: a folder where the staged file goes.
    let sounds = t.ui.library.as_ref().unwrap().sounds_dir();
    std::fs::create_dir_all(sounds.join("mine.kabl.new")).unwrap();
    std::fs::write(sounds.join("mine.kabl.new/x"), b"x").unwrap();
    t.open("factory:palette/lead");
    t.click("dlg:save");
    match &t.ui.browser.dialog {
        Some(Dialog::Unsaved { error: Some(e), .. }) => {
            assert!(e.contains("Nothing was overwritten"), "{e}")
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(t.editor.state(), &work, "nothing opened, work kept");
    assert_eq!(t.doc_origin(), DocOrigin::Library("user:mine".into()));
    assert!(t.modified());
    t.click("dlg:cancel");
    assert_eq!(t.editor.state(), &work);
}

#[test]
fn save_as_onto_a_taken_name_offers_replace() {
    let mut t = H::new(1440.0, 900.0);
    t.open("factory:palette/pad");
    t.click("sound-menu");
    t.click("save-as");
    t.save_as_named("Twin");
    t.edit("filter.ladder", "cutoff_hz", 555.0);
    let second = t.editor.state().clone();
    t.click("sound-menu");
    t.click("save-as");
    t.save_as_named("twin");
    match &t.ui.browser.dialog {
        Some(Dialog::SaveAs {
            error: Some(e),
            taken: Some((id, _)),
            ..
        }) => {
            assert!(e.contains("already in Your Sounds"), "{e}");
            assert_eq!(id, "user:twin");
        }
        other => panic!("{other:?}"),
    }
    assert!(t.modified(), "not saved yet");
    t.click("dlg:replace");
    assert!(t.ui.browser.dialog.is_none());
    let lib = t.ui.library.as_ref().unwrap();
    assert_eq!(lib.read("user:twin").unwrap().state(), &second);
    assert_eq!(
        lib.entries
            .iter()
            .filter(|e| e.id.starts_with("user:"))
            .count(),
        1,
        "replaced, not duplicated"
    );
}

#[test]
fn choose_folder_after_a_save_error_opens_the_file_browser() {
    let mut t = H::new(1440.0, 900.0);
    t.open("factory:palette/pad");
    t.ui.browser.dialog = Some(Dialog::SaveAs {
        name: "Warm pad".into(),
        category: "Pad".into(),
        tags: String::new(),
        taken: None,
        then: None,
        error: Some("Permission denied".into()),
    });
    t.frame();
    t.frame();
    t.click("dlg:choose-folder");
    assert!(t.ui.browser.dialog.is_none());
    assert!(kabl_ui::filebrowser::is_open(
        &t.ui,
        kabl_ui::filebrowser::Purpose::PatchSave
    ));
}

#[test]
fn rename_through_the_browser() {
    let mut t = H::new(1440.0, 900.0);
    t.open("factory:palette/pad");
    t.click("sound-menu");
    t.click("save-as");
    t.save_as_named("First");
    t.click("sound-menu");
    t.click("save-as");
    t.save_as_named("Second");
    t.click("filter:user");
    t.click("sound:user:first");
    t.click("rename");
    if let Some(Dialog::Rename { name, .. }) = t.ui.browser.dialog.as_mut() {
        *name = "second".into();
    }
    t.frame();
    t.click("dlg:save");
    assert!(
        matches!(
            &t.ui.browser.dialog,
            Some(Dialog::Rename { error: Some(_), .. })
        ),
        "a taken name is refused"
    );
    if let Some(Dialog::Rename { name, .. }) = t.ui.browser.dialog.as_mut() {
        *name = "Renamed".into();
    }
    t.frame();
    t.click("dlg:save");
    assert!(t.ui.browser.dialog.is_none());
    let lib = t.ui.library.as_ref().unwrap();
    assert_eq!(lib.get("user:first").unwrap().meta.name, "Renamed");
    // The open document (Second) keeps its own name.
    assert_eq!(t.ui.doc.as_ref().unwrap().name, "Second");
}

#[test]
fn missing_recents_and_bad_patches_are_explained() {
    let user = tempfile::tempdir().unwrap();
    let sounds = user.path().join("sounds");
    // An uncompilable patch among the user's sounds.
    // (An unknown module kind is not uncompilable any more: it opens as a stand-in. A cable
    // from a port the module does not have still is.)
    let mut alien = kabl_core::PatchLog::new();
    alien.append(
        kabl_core::Op::AddModule {
            id: 1,
            kind: "filter.svf".into(),
            pos: kabl_core::Vec2::default(),
        },
        1,
        kabl_core::Source::User,
    );
    alien.append(
        kabl_core::Op::AddModule {
            id: 2,
            kind: "osc.va".into(),
            pos: kabl_core::Vec2::default(),
        },
        2,
        kabl_core::Source::User,
    );
    alien.append(
        kabl_core::Op::Connect {
            id: 1,
            from: kabl_core::PortRef::Module {
                id: 2,
                port: "no_such_port".into(),
            },
            to: kabl_core::PortRef::Module {
                id: 1,
                port: "in".into(),
            },
        },
        3,
        kabl_core::Source::User,
    );
    std::fs::create_dir_all(&sounds).unwrap();
    kabl_core::format::save_kabl(&sounds.join("alien.kabl"), &alien).unwrap();
    std::fs::write(
        user.path().join("library.json"),
        r#"{"favorites":["user:gone"],"recents":["user:gone","factory:palette/pad"]}"#,
    )
    .unwrap();
    let mut t = H::with_user(1440.0, 900.0, user);
    t.edit("filter.svf", "cutoff_hz", 300.0);
    let work: PatchState = t.editor.state().clone();
    t.click("filter:user");
    t.open("user:alien");
    t.click("dlg:discard");
    let msg = t.ui.last_message.clone().unwrap();
    assert!(
        msg.contains("no_such_port") && msg.contains("unchanged"),
        "{msg}"
    );
    assert_eq!(t.editor.state(), &work, "the working sound survives");
    assert!(t.modified(), "and is still unsaved");

    t.ui.browser.filter = kabl_ui::browser::Filter::Recent;
    t.frame();
    assert!(t.has("forget:user:gone"));
    assert!(t.has("sound:factory:palette/pad"));
    t.click("forget:user:gone");
    assert!(!t.has("forget:user:gone"));
    let prefs = &t.ui.library.as_ref().unwrap().prefs;
    assert!(!prefs.favorites.contains("user:gone"));
    assert_eq!(prefs.recents, ["factory:palette/pad"]);
}

/// Brings `key` into the visible part of the Sounds panel body by scrolling it.
fn scroll_into_view(t: &mut H, key: &str) {
    // The library and list columns do not scroll with the detail column's body: they are
    // reachable when they are on screen (the caller asserts that).
    let (body, r) = (t.ui.hits["browser-body"], t.ui.hits[key]);
    if r.right() <= body.left() {
        return;
    }
    if !scroll_body_to(t, key) {
        panic!("{key} cannot be scrolled into view: {:?}", t.ui.hits[key]);
    }
}

fn scroll_body_to(t: &mut H, key: &str) -> bool {
    for _ in 0..40 {
        let body = t.ui.hits["browser-body"];
        let r = t.ui.hits[key];
        if body.contains_rect(r) {
            // Let the scroll animation settle before anyone clicks.
            for _ in 0..8 {
                t.frame();
            }
            return t.ui.hits["browser-body"].contains_rect(t.ui.hits[key]);
        }
        // A spot outside the nested sound list, which owns the wheel while hovered.
        let at = ["search", "category", "play"]
            .iter()
            .filter_map(|k| t.ui.hits.get(*k).copied())
            .find(|k| body.contains_rect(*k))
            .map_or(body.center(), |k| k.center());
        t.pointer = at;
        t.events.push(Event::PointerMoved(at));
        t.frame();
        t.events.push(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, if r.top() < body.top() { 80.0 } else { -80.0 }),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
        });
        t.frame();
        t.frame();
    }
    false
}

#[test]
fn every_control_is_reachable_at_both_sizes() {
    for (w, h) in [(1440.0, 900.0), (1280.0, 800.0)] {
        let mut t = H::new(w, h);
        t.ui.perform_open = true;
        t.open("factory:composition");
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(w, h));
        // The toolbar and the panel header never scroll.
        for key in [
            "browser",
            "save",
            "sound-menu",
            "doc-name",
            "perform",
            "new",
        ] {
            let r = t.ui.hits.get(key).unwrap_or_else(|| panic!("{w}: {key}"));
            assert!(
                screen.contains_rect(*r),
                "{w}×{h}: {key} at {r:?} off screen"
            );
        }
        // Toolbar items don't overlap (the segments of the view switch abut by design).
        let row = ["browser", "doc-name", "save", "perform"];
        for (i, a) in row.iter().enumerate() {
            for b in &row[i + 1..] {
                assert!(
                    !t.ui.hits[*a].shrink(1.0).intersects(t.ui.hits[*b]),
                    "{w}: {a} overlaps {b}"
                );
            }
        }
        // The panel body scrolls: every control there can be brought on screen and operated.
        for key in [
            "search",
            "category",
            "open",
            "play",
            "start",
            "folder-header",
        ] {
            assert!(t.has(key), "{w}: {key} is drawn");
            scroll_into_view(&mut t, key);
            assert!(screen.contains_rect(t.ui.hits[key]), "{w}×{h}: {key}");
            if key == "folder-header" {
                let open = t.ui.browser.folder_open;
                t.click(key);
                assert_ne!(t.ui.browser.folder_open, open, "{w}×{h}: folder toggles");
                t.click(key);
            }
        }
    }
}

const KEYS: &str = "factory:init-keyboard";
const PAD: &str = "factory:palette/pad";

/// Nothing previews: no sound sounds, none waits for its clip.
fn silent(t: &H) -> bool {
    let c = &t.ui.browser.clips;
    c.playing().is_none() && !c.busy(KEYS) && !c.busy(PAD)
}

#[test]
fn a_row_click_never_previews_even_with_an_output() {
    let mut t = H::new(1440.0, 900.0).with_output();
    assert!(t.ui.browser.clips.available());
    for id in [KEYS, PAD] {
        t.click(&format!("sound:{id}"));
        assert_eq!(t.ui.browser.selected.as_deref(), Some(id));
        for _ in 0..5 {
            t.frame();
        }
        assert!(silent(&t), "a click on {id} previewed");
    }
    // An old library.json that turned "Preview when selected" on changes nothing.
    assert!(!t.has("preview-on-select"));
}

#[test]
fn play_previews_the_row_and_shows_its_card() {
    let mut t = H::new(1440.0, 900.0).with_output();
    t.click(&format!("sound:{PAD}"));
    assert!(t.has(&format!("card:{PAD}")));
    t.click(&format!("play:{KEYS}"));
    assert!(t.ui.browser.clips.busy(KEYS), "preview asked for");
    assert_eq!(t.ui.browser.selected.as_deref(), Some(KEYS));
    assert!(t.has(&format!("card:{KEYS}")), "its card is shown");
    assert!(!t.has(&format!("card:{PAD}")));
    // The clip renders, then really plays.
    let start = std::time::Instant::now();
    while t.ui.browser.clips.playing() != Some(KEYS) {
        assert!(start.elapsed().as_secs() < 60, "the clip never played");
        t.frame();
    }
    assert!(t.ui.launches.is_empty(), "a preview, not the patch");
}

#[test]
fn play_switches_toggles_and_stops_when_the_browser_closes() {
    let mut t = H::new(1440.0, 900.0).with_output();
    t.click(&format!("play:{KEYS}"));
    assert!(t.ui.browser.clips.busy(KEYS));
    // Another row's ▶: the first stops, the second starts, its card shows.
    t.click(&format!("play:{PAD}"));
    assert!(!t.ui.browser.clips.busy(KEYS));
    assert!(t.ui.browser.clips.busy(PAD));
    assert!(t.has(&format!("card:{PAD}")));
    // ▶ on the previewing row stops it; the card stays.
    t.click(&format!("play:{PAD}"));
    assert!(silent(&t));
    assert!(t.has(&format!("card:{PAD}")));
    // Space on the selected row is ▶.
    t.key(Key::Space, Modifiers::NONE);
    assert!(t.ui.browser.clips.busy(PAD));
    t.key(Key::Space, Modifiers::NONE);
    assert!(silent(&t));
    // Leaving the browser stops a preview.
    t.click(&format!("play:{PAD}"));
    assert!(t.ui.browser.clips.busy(PAD));
    t.click("rack");
    assert!(!t.ui.browser_open);
    assert!(silent(&t));
}

/// One frame with Space pressed; whether the press is still in the input after kabl's frame,
/// that is, whether it was left for the host.
fn space_left_for_the_host(t: &mut H) -> bool {
    t.events.push(Event::Key {
        key: Key::Space,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, t.size)),
        events: std::mem::take(&mut t.events),
        time: Some(t.t),
        focused: t.focused,
        ..Default::default()
    };
    t.t += 1.0 / 60.0;
    t.ctx.begin_pass(raw);
    let mut root = egui::Ui::new(
        t.ctx.clone(),
        egui::Id::new("root"),
        egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, t.size)),
    );
    show(&mut t.editor, &mut t.ui, &mut root);
    let left = t.ctx.input(|i| i.key_pressed(Key::Space));
    drop(t.ctx.end_pass());
    left
}

/// While the host plays there is no preview, and Space is not consumed: it reaches the host's
/// transport. Stopped, Space on the selected row previews again.
#[test]
fn space_goes_to_the_host_while_it_plays() {
    let mut t = H::new(1440.0, 900.0).with_output();
    t.click(&format!("sound:{PAD}"));
    assert_eq!(t.ui.browser.selected.as_deref(), Some(PAD));
    t.ui.host_playing = true;
    t.frame();
    assert!(space_left_for_the_host(&mut t), "Space was consumed");
    t.frame();
    assert!(silent(&t), "no preview while the host plays");
    t.ui.host_playing = false;
    t.frame();
    assert!(!space_left_for_the_host(&mut t), "Space previews");
    t.frame();
    assert!(t.ui.browser.clips.busy(PAD));
}

#[test]
fn losing_window_focus_stops_a_preview() {
    let mut t = H::new(1440.0, 900.0);
    t.open("factory:init-keyboard");
    t.click("play");
    t.ui.launches.clear();
    t.focused = false;
    t.frame();
    assert_eq!(t.ui.launches, [Command::PreviewStop]);
    t.focused = true;
    t.frame();
    t.frame();
    assert_eq!(t.ui.launches.len(), 1, "once");
    // Without a preview running, focus changes send nothing.
    t.ui.launches.clear();
    t.focused = false;
    t.frame();
    assert!(t.ui.launches.is_empty());
}

// ---- D01-R1 repairs (docs/find-play-save/repair-1) ----

fn saved_state(t: &H, id: &str) -> PatchState {
    t.ui.library
        .as_ref()
        .unwrap()
        .read(id)
        .unwrap()
        .state()
        .clone()
}

fn user_ids(t: &H) -> Vec<String> {
    t.ui.library
        .as_ref()
        .unwrap()
        .entries
        .iter()
        .filter(|e| e.id.starts_with("user:"))
        .map(|e| e.id.clone())
        .collect()
}

/// R1: after a collision, changing the name must not keep the old replacement target.
#[test]
fn replace_never_targets_a_sound_after_the_name_changed() {
    let mut t = H::new(1440.0, 900.0);
    t.open("factory:palette/pad");
    t.click("sound-menu");
    t.click("save-as");
    t.save_as_named("Alpha");
    let alpha = saved_state(&t, "user:alpha");
    t.edit("filter.ladder", "cutoff_hz", 1234.0);
    let work = t.editor.state().clone();
    t.click("sound-menu");
    t.click("save-as");
    t.save_as_named("alpha");
    assert!(t.has("dlg:replace"), "a collision offers Replace it");
    // The user types a new, unused name.
    if let Some(Dialog::SaveAs { name, .. }) = t.ui.browser.dialog.as_mut() {
        *name = "Beta".into();
    }
    t.frame();
    assert!(
        !t.has("dlg:replace"),
        "a new name drops the old confirmation"
    );
    assert!(
        matches!(
            &t.ui.browser.dialog,
            Some(Dialog::SaveAs {
                taken: None,
                error: None,
                ..
            })
        ),
        "and its message"
    );
    // The modal re-centres over the next frames when its content shrinks (the banner went).
    t.frame();
    t.frame();
    t.click("dlg:save");
    t.frame();
    t.frame();
    let lib = t.ui.library.as_ref().unwrap();
    assert!(
        saved_state(&t, "user:alpha") == alpha
            && lib.get("user:alpha").unwrap().meta.name == "Alpha",
        "Alpha was replaced: it is now named {:?}, and user sounds are {:?}",
        lib.get("user:alpha").unwrap().meta.name,
        user_ids(&t)
    );
    assert_eq!(
        lib.get("user:beta").map(|e| e.meta.name.as_str()),
        Some("Beta")
    );
    assert_eq!(saved_state(&t, "user:beta"), work);
    assert_eq!(t.doc_origin(), DocOrigin::Library("user:beta".into()));
    assert_eq!(user_ids(&t).len(), 2);
}

fn folder_doc(t: &mut H, dir: &Path) {
    t.ui.doc = Some(kabl_ui::browser::Doc::new(
        "folder",
        DocOrigin::Folder(dir.display().to_string()),
        t.editor.state(),
    ));
}

/// A failed save of a `.kabl` file leaves the file as it was and says so.
#[test]
fn a_failed_kabl_save_leaves_the_file_unchanged() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("song.kabl");
    let mut t = H::new(1440.0, 900.0);
    kabl_core::format::save_kabl(&file, t.editor.log()).unwrap();
    let before = std::fs::read(&file).unwrap();
    folder_doc(&mut t, &file);
    t.edit("filter.svf", "cutoff_hz", 321.0);
    kabl_ui::library::fail_saves_at(Some("kabl"));
    t.click("save");
    let msg = t.ui.last_message.clone().unwrap();
    assert!(msg.contains("Nothing was overwritten"), "{msg}");
    kabl_ui::library::fail_saves_at(None);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert!(t.modified(), "still unsaved");
    t.click("save");
    assert_eq!(
        kabl_core::format::load_kabl(&file).unwrap().state(),
        t.editor.state()
    );
}

/// R1: Cancel after a collision writes nothing.
#[test]
fn cancel_after_a_collision_keeps_the_other_sound() {
    let mut t = H::new(1440.0, 900.0);
    t.open("factory:palette/pad");
    t.click("sound-menu");
    t.click("save-as");
    t.save_as_named("Alpha");
    let dir =
        t.ui.library
            .as_ref()
            .unwrap()
            .get("user:alpha")
            .unwrap()
            .dir
            .clone();
    let bytes = |d: &Path| std::fs::read(d).unwrap();
    let before = bytes(&dir);
    t.edit("filter.ladder", "cutoff_hz", 999.0);
    let work = t.editor.state().clone();
    t.click("sound-menu");
    t.click("save-as");
    t.save_as_named("ALPHA");
    assert!(t.has("dlg:replace"));
    t.click("dlg:cancel");
    assert!(t.ui.browser.dialog.is_none());
    assert_eq!(bytes(&dir), before);
    assert_eq!(user_ids(&t), ["user:alpha"]);
    assert_eq!(t.editor.state(), &work);
    assert!(t.modified());
}

/// Sounds is a scene: the library, list and detail columns replace the rack (and the drawer
/// waits behind it), and every filter is on screen in the plugin's window.
#[test]
fn the_sounds_scene_replaces_the_rack_and_fits_the_plugin_window() {
    let mut t = H::new(1180.0, 680.0);
    t.ui.drawer_open = true;
    // The drawer slides away and the view fades in: let both finish.
    for _ in 0..40 {
        t.frame();
    }
    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(1180.0, 680.0));
    assert!(
        !t.ui.hits.keys().any(|k| k.starts_with("module:")),
        "no rack"
    );
    assert!(!t.has("help"), "the drawer waits behind the scene");
    for key in [
        "filter:favorites",
        "filter:factory",
        "filter:user",
        "search",
        "new",
    ] {
        assert!(screen.contains_rect(t.ui.hits[key]), "{key} on screen");
    }
    t.click("browser");
    assert!(!t.ui.browser_open);
}

const AFTERGLOW: &str = "factory:presets/afterglow";

/// The modules `t`'s patch holds that `before` did not.
fn added(t: &H, before: &PatchState) -> Vec<u64> {
    t.editor
        .state()
        .modules
        .keys()
        .copied()
        .filter(|id| !before.modules.contains_key(id))
        .collect()
}

#[test]
fn add_as_part_adds_one_reference_in_one_undo_step() {
    let mut t = H::new(1440.0, 900.0);
    let before = t.editor.state().clone();
    t.click(&format!("sound:{AFTERGLOW}"));
    t.click("add-part");
    let new = added(&t, &before);
    assert_eq!(new.len(), 1, "one module: {new:?}");
    let part = new[0];
    assert_eq!(t.editor.state().modules[&part].kind, SOUND_KIND);
    let linked = kabl_ui::library::link(AFTERGLOW).unwrap();
    assert_eq!(
        t.editor.state().sounds[&part],
        SoundRef {
            preset: AFTERGLOW.into(),
            hash: linked.hash.clone(),
            name: "Afterglow".into(),
        }
    );
    assert_eq!(t.ui.selected_module, Some(part));
    assert!(!t.ui.browser_open, "back to the rack");
    assert!(t.editor.undo());
    assert_eq!(t.editor.state(), &before, "one undo removes the part");
}

/// A patch with an encapsulated voice (every module but `out` and `midi.in`).
fn voice() -> (PatchEditor, u64) {
    let mut e = PatchEditor::seed_from(&kabl_standalone::default_patch());
    let members = e
        .state()
        .modules
        .iter()
        .filter(|(_, m)| m.kind != "out" && m.kind != "midi.in")
        .map(|(&id, _)| id)
        .collect();
    let id =
        kabl_ui::composites::encapsulate(&mut e, members, Default::default(), "Voice").unwrap();
    (e, id)
}

#[test]
fn add_as_part_is_refused_for_loops_pieces_and_inside_a_composite() {
    let mut t = H::new(1440.0, 900.0);
    let piece = "factory:palette/bass";
    let entry = t.ui.library.as_ref().unwrap().get(piece).unwrap().clone();
    assert!(entry.meta.sequence, "{piece} is a piece");
    assert_eq!(
        part_blocked(&t.ui, &entry),
        Some("Loops and pieces can't be parts")
    );
    let before = t.editor.state().clone();
    t.click(&format!("sound:{piece}"));
    t.click("add-part");
    assert_eq!(t.editor.state(), &before);
    assert!(t.ui.browser_open);

    // Inside a composite, entered from its card in the rack.
    let (e, cid) = voice();
    t.editor = e;
    t.ui.browser_open = false;
    t.frame();
    t.frame();
    t.click(&format!("composite:{cid}:open"));
    t.ui.browser_open = true;
    t.frame();
    t.frame();
    let glow =
        t.ui.library
            .as_ref()
            .unwrap()
            .get(AFTERGLOW)
            .unwrap()
            .clone();
    assert_eq!(
        part_blocked(&t.ui, &glow),
        Some("Leave the composite to add a part")
    );
    let before = t.editor.state().clone();
    t.click(&format!("sound:{AFTERGLOW}"));
    t.click("add-part");
    assert_eq!(t.editor.state(), &before);
    assert!(add_part(&mut t.editor, &mut t.ui, AFTERGLOW).is_err());
    assert_eq!(t.editor.state(), &before);
}

fn jack(id: u64, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

/// A patch of `modules` and `cables` (`from`, `to`).
fn patch(modules: &[(u64, &str)], cables: &[(PortRef, PortRef)]) -> PatchState {
    let mut p = PatchState::new();
    for &(id, kind) in modules {
        p.apply(&Op::AddModule {
            id,
            kind: kind.into(),
            pos: Vec2::default(),
        });
    }
    for (i, (from, to)) in cables.iter().enumerate() {
        p.apply(&Op::Connect {
            id: i as u64 + 1,
            from: from.clone(),
            to: to.clone(),
        });
    }
    p
}

#[test]
fn a_new_part_is_cabled_to_the_first_free_output_jack() {
    let mut t = H::new(1440.0, 900.0);
    let out_of = |t: &H, part: u64| -> Option<PortRef> {
        t.editor
            .state()
            .cables
            .values()
            .find(|c| c.from == jack(part, "out"))
            .map(|c| c.to.clone())
    };

    // A free `in` on the lowest-id `out`.
    t.editor = PatchEditor::seed_from(&patch(&[(5, "out"), (9, "out")], &[]));
    let part = add_part(&mut t.editor, &mut t.ui, AFTERGLOW).unwrap();
    assert_eq!(out_of(&t, part), Some(jack(5, "in")));

    // That `in` is fed by a mixer: its first free input.
    let mixed = patch(
        &[(2, "out"), (3, "mixer"), (4, "osc.va")],
        &[
            (jack(3, "out"), jack(2, "in")),
            (jack(4, "out"), jack(3, "in1")),
        ],
    );
    t.editor = PatchEditor::seed_from(&mixed);
    let part = add_part(&mut t.editor, &mut t.ui, AFTERGLOW).unwrap();
    assert_eq!(out_of(&t, part), Some(jack(3, "in2")));
    assert_eq!(t.editor.state().cables.len(), mixed.cables.len() + 1);

    // Fed by something else: left unpatched, and the message says so.
    let direct = patch(
        &[(2, "out"), (4, "osc.va")],
        &[(jack(4, "out"), jack(2, "in"))],
    );
    t.editor = PatchEditor::seed_from(&direct);
    let part = add_part(&mut t.editor, &mut t.ui, AFTERGLOW).unwrap();
    assert_eq!(out_of(&t, part), None);
    assert_eq!(t.editor.state().cables, direct.cables);
    assert_eq!(
        t.ui.last_message.as_deref(),
        Some("Added Afterglow; cable its Out to hear it.")
    );

    // Fed by a mixer with every input taken: left unpatched too.
    let full = patch(
        &[(2, "out"), (3, "mixer"), (4, "osc.va")],
        &[
            (jack(3, "out"), jack(2, "in")),
            (jack(4, "out"), jack(3, "in1")),
            (jack(4, "out"), jack(3, "in2")),
            (jack(4, "out"), jack(3, "in3")),
            (jack(4, "out"), jack(3, "in4")),
        ],
    );
    t.editor = PatchEditor::seed_from(&full);
    let part = add_part(&mut t.editor, &mut t.ui, AFTERGLOW).unwrap();
    assert_eq!(out_of(&t, part), None);
    assert_eq!(t.editor.state().cables, full.cables);
    assert_eq!(
        t.ui.last_message.as_deref(),
        Some("Added Afterglow; cable its Out to hear it.")
    );
}

#[test]
fn a_part_saves_as_a_reference_without_the_sounds_modules() {
    let mut t = H::new(1440.0, 900.0);
    let before = t.editor.state().clone();
    t.click(&format!("sound:{AFTERGLOW}"));
    t.click("add-part");
    let part = added(&t, &before)[0];
    t.ui.browser_open = true;
    t.frame();
    t.click("save");
    t.save_as_named("With A Part");
    assert!(!t.modified());
    let saved = saved_state(&t, "user:with-a-part");
    assert_eq!(saved.modules.len(), before.modules.len() + 1);
    assert_eq!(saved.modules[&part].kind, SOUND_KIND);
    assert_eq!(saved.sounds[&part].preset, AFTERGLOW);
    assert!(saved
        .modules
        .iter()
        .all(|(id, m)| *id == part || before.modules.get(id) == Some(m)));

    // Reopened, the patch holds the same reference.
    t.open("factory:palette/lead");
    t.click("filter:user");
    t.open("user:with-a-part");
    assert_eq!(t.editor.state(), &saved);
}

/// The keys of part `part`'s card knobs this frame.
fn card_keys(t: &H, part: u64) -> std::collections::BTreeSet<String> {
    let prefix = format!("part:{part}.");
    t.ui.hits
        .keys()
        .filter_map(|k| k.strip_prefix(&prefix))
        .map(str::to_string)
        .collect()
}

/// Adds Afterglow as a part through the browser and returns its id.
fn add_afterglow(t: &mut H) -> u64 {
    let before = t.editor.state().clone();
    t.click(&format!("sound:{AFTERGLOW}"));
    t.click("add-part");
    // Let the rack's camera settle on the new part.
    for _ in 0..120 {
        t.frame();
    }
    added(t, &before)[0]
}

#[test]
fn the_part_card_shows_only_pins_and_named_macros() {
    let mut t = H::new(1440.0, 900.0);
    let part = add_afterglow(&mut t);
    let linked = kabl_ui::library::link(AFTERGLOW).unwrap();
    // Every pin on a param its module has (a pin on a named macro is that macro), and every
    // named macro.
    let mut expected: std::collections::BTreeSet<String> = linked
        .pins
        .iter()
        .filter(|(id, p)| {
            kabl_modules::registry::info_for(&linked.state.modules[id].kind)
                .is_some_and(|i| i.params.iter().any(|q| q.name == p))
        })
        .map(|(id, p)| match linked.macros.get(p) {
            Some(m) if m == id => p.clone(),
            _ => format!("k.{id}.{p}"),
        })
        .collect();
    expected.extend(linked.macros.keys().cloned());
    assert!(expected.contains("m1"), "Afterglow names its macros");
    assert_eq!(card_keys(&t, part), expected);
    for key in ["transpose", "level_db", "pan"] {
        assert!(
            !t.has(&format!("part:{part}.{key}")),
            "{key} stays off the card"
        );
    }
}

#[test]
fn a_part_knob_edits_the_reference_and_undoes_in_one_step() {
    let mut t = H::new(1440.0, 900.0);
    let part = add_afterglow(&mut t);
    let key = format!("part:{part}.m1");
    t.ui.selected_module = None;
    let before = t.editor.state().clone();
    t.drag(&key, -60.0);
    let after = t.editor.state().clone();
    let m1 = after.modules[&part].params.get("m1").copied();
    assert!(m1.is_some(), "the drag stored m1 on the part");
    // Only the part's m1 changed: no other module, and no namespaced id, was written.
    let mut expect = before.clone();
    expect
        .modules
        .get_mut(&part)
        .unwrap()
        .params
        .insert("m1".into(), m1.unwrap());
    assert_eq!(after, expect);
    assert!(after.modules.keys().all(|&id| id < 1 << 24));
    assert_eq!(t.ui.selected_module, Some(part), "a press selects the part");
    assert!(t.editor.undo());
    assert_eq!(t.editor.state(), &before, "the drag undoes in one step");

    // A double-click returns it to following the Sound.
    t.drag(&key, -60.0);
    assert!(t.editor.state().modules[&part].params.contains_key("m1"));
    t.click(&key);
    t.click(&key);
    assert_eq!(t.editor.state(), &before, "the double-click unset m1");
}

/// A patch with an `out` and a reference per `(id, preset, name)`, side by side in row 0.
fn parts(refs: &[(u64, &str, &str)]) -> PatchState {
    test_sounds();
    let mut p = patch(&[(1, "out")], &[]);
    for (i, &(id, preset, name)) in refs.iter().enumerate() {
        p.apply(&Op::AddModule {
            id,
            kind: SOUND_KIND.into(),
            pos: Vec2 {
                x: 300.0 + 300.0 * i as f32,
                y: 10.0,
            },
        });
        // Stamped with the Sound as it is, so the card is not marked Changed.
        let hash = kabl_ui::library::link(preset).map_or(String::new(), |l| l.hash.clone());
        p.apply(&Op::SetSound {
            id,
            value: Some(SoundRef {
                preset: preset.into(),
                hash,
                name: name.into(),
            }),
        });
    }
    p
}

/// Shows `state` in the rack, the browser closed.
fn rack(t: &mut H, state: &PatchState) {
    t.editor = PatchEditor::seed_from(state);
    t.ui.browser_open = false;
    for _ in 0..3 {
        t.frame();
    }
}

#[test]
fn a_missing_part_shows_its_stored_name_and_no_knobs() {
    let mut t = H::new(1440.0, 900.0);
    let mut state = parts(&[
        (2, "factory:presets/no-such-sound", "Ghost"),
        (3, AFTERGLOW, "Afterglow"),
        (4, AFTERGLOW, "Afterglow"),
    ]);
    // A stored value the missing Sound no longer has a knob for is kept.
    state.apply(&Op::SetParam {
        target: kabl_core::ParamTarget::Module {
            id: 2,
            param: "m1".into(),
        },
        value: 0.25,
    });
    rack(&mut t, &state);
    assert!(card_keys(&t, 2).is_empty(), "no knobs on a missing part");
    assert!(!card_keys(&t, 3).is_empty());
    let texts = t.texts();
    // Condensed-caps titles paint one capital per glyph, so look in the joined text too.
    let joined = texts.concat();
    let painted = |s: &str| texts.iter().any(|x| x == s) || joined.contains(&s.to_uppercase());
    for s in ["Ghost (missing)", "Afterglow (1)", "Afterglow (2)"] {
        assert!(painted(s), "{s} in {texts:?}");
    }
    assert!(texts.iter().any(|x| x == "Sound not found"));
    assert!(
        !texts.iter().any(|x| x == "Sound") && !joined.contains("SOUND"),
        "no part is titled Sound"
    );
    assert_eq!(t.editor.state().modules[&2].params.get("m1"), Some(&0.25));
}

#[test]
fn the_keys_tag_marks_only_the_keyed_part() {
    let mut t = H::new(1440.0, 900.0);
    let state = parts(&[(2, AFTERGLOW, "Afterglow"), (3, AFTERGLOW, "Afterglow")]);
    rack(&mut t, &state);
    assert!(!t.has("part-keys:2") && !t.has("part-keys:3"));
    for (keyed, other) in [(2, 3), (3, 2)] {
        t.ui.keys_part = Some(keyed);
        t.frame();
        assert!(t.has(&format!("part-keys:{keyed}")));
        assert!(!t.has(&format!("part-keys:{other}")));
    }
    // A sequenced part never shows it.
    let mut cabled = state.clone();
    cabled.apply(&Op::AddModule {
        id: 9,
        kind: "midi.in".into(),
        pos: Vec2::default(),
    });
    cabled.apply(&Op::Connect {
        id: 1,
        from: jack(9, "gate"),
        to: jack(3, "gate"),
    });
    rack(&mut t, &cabled);
    t.ui.keys_part = Some(3);
    t.frame();
    assert!(!t.has("part-keys:3"));
}

/// The Sounds the part-card tests reference as `user:`: written once per run under this test
/// target's temp dir, which becomes the process's user library (`KABL_USER_DIR`) before any
/// test links a Sound, so the shared linker finds them.
fn test_sounds() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let root = test_root();
        let sounds = root.join("sounds");
        std::fs::create_dir_all(&sounds).unwrap();
        let svf = kabl_modules::registry::info_for("filter.svf").unwrap();
        // One `filter.svf` pinned on `cutoff_hz` and a clock pinned on its transport buttons.
        let pins = sound(&[(1, "out"), (2, "filter.svf"), (3, "clock")]);
        let pins = pinned(pins, &[(2, "cutoff_hz"), (3, kabl_ui::perform::TRANSPORT)]);
        // Nine filters with every param pinned: more knobs than the card has room for.
        let mut kinds = vec![(1, "out")];
        kinds.extend((2..=10).map(|id| (id, "filter.svf")));
        let all: Vec<_> = (2..=10)
            .flat_map(|id| svf.params.iter().map(move |p| (id, p.name)))
            .collect();
        let many = pinned(sound(&kinds), &all);
        // No `out`: found, but not something a part can play.
        let no_out = pinned(sound(&[(2, "filter.svf")]), &[(2, "cutoff_hz")]);
        // A filter pinned on `cutoff_hz` into a delay marked FX, into the out: dry point `2.lp`.
        let mut fx = pinned(
            sound(&[(1, "out"), (2, "filter.svf"), (3, "delay")]),
            &[(2, "cutoff_hz")],
        );
        for op in [
            Op::SetLabel {
                id: 3,
                key: kabl_core::sound_ref::FX_LABEL.into(),
                text: Some("FX".into()),
            },
            Op::Connect {
                id: 1,
                from: jack(2, "lp"),
                to: jack(3, "in"),
            },
            Op::Connect {
                id: 2,
                from: jack(3, "out"),
                to: jack(1, "in"),
            },
        ] {
            fx.append_new(op, 0, kabl_core::Source::User);
        }
        for (name, log) in [
            ("pins", pins),
            ("many", many),
            ("no-out", no_out),
            ("fx", fx),
        ] {
            kabl_core::format::save_kabl(&sounds.join(format!("{name}.kabl")), &log).unwrap();
        }
        std::env::set_var("KABL_USER_DIR", &root);
    });
}

/// The process's user library root, which `test_sounds` makes `KABL_USER_DIR`.
fn test_root() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("browser-user")
}

/// A Sound's log holding a module per `(id, kind)`.
fn sound(modules: &[(u64, &str)]) -> kabl_core::PatchLog {
    let mut log = kabl_core::PatchLog::new();
    for &(id, kind) in modules {
        log.append_new(
            Op::AddModule {
                id,
                kind: kind.into(),
                pos: Vec2::default(),
            },
            0,
            kabl_core::Source::User,
        );
    }
    log
}

/// `log` with a performance pin on each `(module, param)`, in order.
fn pinned(mut log: kabl_core::PatchLog, pins: &[(u64, &str)]) -> kabl_core::PatchLog {
    for (order, &(id, param)) in pins.iter().enumerate() {
        log.append_new(
            Op::SetParam {
                target: kabl_core::ParamTarget::Module {
                    id,
                    param: format!("pin.{param}"),
                },
                value: order as f32,
            },
            0,
            kabl_core::Source::User,
        );
    }
    log
}

/// The width of module `id`'s face, in rack units.
fn units(t: &H, id: u64) -> f32 {
    let w = t.ui.hits[&format!("module:{id}")].width();
    (w / (t.ui.zoom * kabl_ui::rack::UNIT)).round()
}

#[test]
fn a_card_follows_its_sound_without_an_edit() {
    let mut t = H::new(1440.0, 900.0);
    let file = test_root().join("sounds/resaved.kabl");
    let kinds: Vec<_> = std::iter::once((1, "out"))
        .chain((2..=9).map(|id| (id, "filter.svf")))
        .collect();
    let save = |pins: u64| {
        let pins: Vec<_> = (0..pins).map(|k| (2 + k, "cutoff_hz")).collect();
        kabl_core::format::save_kabl(&file, &pinned(sound(&kinds), &pins)).unwrap();
    };
    save(1);
    t.ui.library.as_mut().unwrap().rescan();
    rack(&mut t, &parts(&[(2, "user:resaved", "Resaved")]));
    assert_eq!(card_keys(&t, 2).len(), 1);
    assert_eq!(units(&t, 2), 6.0);
    let before = t.editor.state().clone();

    save(8);
    t.ui.library.as_mut().unwrap().rescan();
    t.frame();
    assert_eq!(card_keys(&t, 2).len(), 8);
    assert_eq!(units(&t, 2), 9.0, "two rows of four knobs");

    std::fs::remove_file(&file).unwrap();
    t.ui.library.as_mut().unwrap().rescan();
    t.frame();
    assert_eq!(units(&t, 2), 6.0);
    assert_eq!(t.editor.state(), &before, "nothing edited the patch");
}

#[test]
fn a_pin_off_a_macro_is_a_knob_that_writes_its_inner_key() {
    let mut t = H::new(1440.0, 900.0);
    rack(&mut t, &parts(&[(2, "user:pins", "Pins")]));
    let key = "k.2.cutoff_hz";
    assert!(card_keys(&t, 2).contains(key), "{:?}", card_keys(&t, 2));
    let before = t.editor.state().clone();
    t.drag(&format!("part:2.{key}"), -60.0);
    let after = t.editor.state().clone();
    let value = after.modules[&2].params.get(key).copied();
    assert!(value.is_some(), "the drag stored {key} on the part");
    let mut expect = before;
    expect
        .modules
        .get_mut(&2)
        .unwrap()
        .params
        .insert(key.into(), value.unwrap());
    assert_eq!(after, expect, "only the part's {key} changed");
}

#[test]
fn a_button_pin_has_no_knob_on_the_card() {
    let mut t = H::new(1440.0, 900.0);
    rack(&mut t, &parts(&[(2, "user:pins", "Pins")]));
    let linked = kabl_ui::library::link("user:pins").unwrap();
    assert!(linked
        .pins
        .contains(&(3, kabl_ui::perform::TRANSPORT.to_string())));
    assert_eq!(
        card_keys(&t, 2),
        std::collections::BTreeSet::from(["k.2.cutoff_hz".to_string()])
    );
}

#[test]
fn a_card_shows_sixteen_knobs_and_counts_the_rest() {
    let mut t = H::new(1440.0, 900.0);
    rack(&mut t, &parts(&[(2, "user:many", "Many")]));
    let pins = kabl_ui::library::link("user:many").unwrap().pins.len();
    assert!(pins > 16, "{pins} pins");
    assert_eq!(card_keys(&t, 2).len(), 16);
    let more = format!("+{}", pins - 16);
    let texts = t.texts();
    assert!(texts.contains(&more), "{more} in {texts:?}");
}

#[test]
fn a_sound_a_part_cannot_play_says_so_and_shows_no_knobs() {
    let mut t = H::new(1440.0, 900.0);
    rack(&mut t, &parts(&[(2, "user:no-out", "No Out")]));
    assert!(!kabl_ui::library::link("user:no-out").unwrap().supported);
    assert!(card_keys(&t, 2).is_empty());
    let texts = t.texts();
    assert!(
        texts.iter().any(|x| x == "Can't play this Sound as a part"),
        "{texts:?}"
    );
}

#[test]
fn a_zoomed_out_card_still_names_its_keys_tag_and_count() {
    let mut t = H::new(1440.0, 900.0);
    let state = parts(&[(2, AFTERGLOW, "Afterglow"), (3, "user:many", "Many")]);
    rack(&mut t, &state);
    t.ui.keys_part = Some(2);
    // Below full zoom, where a compact-text style drops captions.
    t.ui.auto_fit = false;
    t.ui.zoom = 0.73;
    t.frame();
    assert!(t.has("part-keys:2"));
    let texts = t.texts();
    for s in ["Keys", "+2"] {
        assert!(texts.iter().any(|x| x == s), "{s} in {texts:?}");
    }
}

/// Stamps part `id` with a version of its Sound that never existed.
fn stale(state: &mut PatchState, id: u64, name: &str) {
    let preset = state.sounds[&id].preset.clone();
    state.apply(&Op::SetSound {
        id,
        value: Some(SoundRef {
            preset,
            hash: "0".repeat(64),
            name: name.into(),
        }),
    });
}

/// A name no other test run uses, for pieces and Sounds written to the shared user library.
fn unique(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    format!("{prefix}{}x{nanos}", std::process::id())
}

/// The shared user library's file for a new user Sound called `name`, removed first.
fn fresh_user_file(name: &str) -> PathBuf {
    let file = test_root()
        .join("sounds")
        .join(format!("{}.kabl", kabl_ui::library::slug(name)));
    let _ = std::fs::remove_file(&file);
    file
}

fn afterglow() -> std::sync::Arc<kabl_core::sound_ref::Linked> {
    kabl_ui::library::link(AFTERGLOW).unwrap()
}

#[test]
fn a_changed_sound_marks_its_part() {
    let mut t = H::new(1440.0, 900.0);
    let mut state = parts(&[
        (2, AFTERGLOW, "Afterglow"),
        (3, AFTERGLOW, "Afterglow"),
        (4, "user:pins", "pins"),
    ]);
    stale(&mut state, 2, "Afterglow");
    stale(&mut state, 4, "pins");
    rack(&mut t, &state);
    assert!(t.has("part-changed:2"));
    assert!(!t.has("part-changed:3"), "a current part is not marked");
    assert!(t.texts().iter().any(|x| x == "Changed"));
    // On the narrowest card, beside the Keys tag, the chip stays clear of it.
    t.ui.keys_part = Some(4);
    t.frame();
    let (chip, keys, face) = (
        t.ui.hits["part-changed:4"],
        t.ui.hits["part-keys:4"],
        t.ui.hits["module:4"],
    );
    assert!(chip.right() <= keys.left(), "{chip:?} overlaps {keys:?}");
    assert!(chip.left() >= face.left() && keys.right() <= face.right());
}

#[test]
fn no_mark_or_make_local_on_a_missing_or_unsupported_part() {
    let mut t = H::new(1440.0, 900.0);
    let mut state = parts(&[
        (2, "factory:presets/no-such-sound", "Ghost"),
        (3, "user:no-out", "No out"),
    ]);
    stale(&mut state, 2, "Ghost");
    stale(&mut state, 3, "No out");
    rack(&mut t, &state);
    let before = t.editor.state().clone();
    let undo = (t.editor.can_undo(), t.editor.log().entries().len());
    for id in [2, 3] {
        assert!(!t.has(&format!("part-changed:{id}")));
        t.right_click(&format!("module:{id}"));
        assert!(t.has("menu:remove"), "the module menu is open");
        assert!(!t.has("menu:part-accept") && !t.has("menu:part-make-local"));
        t.key(Key::Escape, Modifiers::NONE);
        assert!(kabl_ui::browser::make_local(&mut t.editor, &mut t.ui, id).is_err());
        assert_eq!(t.editor.state(), &before);
        assert_eq!((t.editor.can_undo(), t.editor.log().entries().len()), undo);
    }
}

#[test]
fn use_this_version_restamps_in_one_undo_step() {
    let mut t = H::new(1440.0, 900.0);
    let mut state = parts(&[(2, AFTERGLOW, "Afterglow")]);
    stale(&mut state, 2, "Old name");
    state.apply(&Op::SetParam {
        target: kabl_core::ParamTarget::Module {
            id: 2,
            param: "m1".into(),
        },
        value: 0.25,
    });
    rack(&mut t, &state);
    let before = t.editor.state().clone();
    t.click("part-changed:2");
    t.click("menu:part-accept");
    let r = &t.editor.state().sounds[&2];
    assert_eq!((&r.hash, &r.name), (&afterglow().hash, &afterglow().name));
    assert_eq!(r.preset, AFTERGLOW);
    assert_eq!(
        t.editor.state().modules[&2].params,
        before.modules[&2].params
    );
    t.frame();
    assert!(!t.has("part-changed:2"));
    assert!(t.editor.undo());
    assert_eq!(t.editor.state(), &before, "one undo restores hash and name");
    t.frame();
    assert!(t.has("part-changed:2"));
}

#[test]
fn make_local_copies_and_repoints_in_one_undo_step() {
    let mut t = H::linked_user();
    let piece = unique("Balcony");
    let name = format!("Afterglow ({piece})");
    let file = fresh_user_file(&name);
    let mut state = parts(&[(2, AFTERGLOW, "Afterglow")]);
    state.apply(&Op::SetParam {
        target: kabl_core::ParamTarget::Module {
            id: 2,
            param: "m1".into(),
        },
        value: 0.25,
    });
    rack(&mut t, &state);
    t.ui.doc = Some(kabl_ui::browser::Doc::new(
        &piece,
        DocOrigin::New,
        t.editor.state(),
    ));
    let before = t.editor.state().clone();
    t.right_click("module:2");
    t.click("menu:part-make-local");
    let lib = t.ui.library.as_ref().unwrap();
    let copy = lib
        .user_named(&name, None)
        .expect("the copy is a user Sound");
    assert_eq!(copy.dir, file);
    let id = copy.id.clone();
    let r = &t.editor.state().sounds[&2];
    assert_eq!((&r.preset, &r.hash), (&id, &afterglow().hash));
    assert_eq!(
        t.editor.state().modules[&2].params,
        before.modules[&2].params
    );
    assert_eq!(
        t.ui.last_message.as_deref(),
        Some(format!("Made \"{name}\"; this part follows it now.").as_str())
    );
    t.frame();
    assert!(!t.has("part-changed:2"));
    assert!(t.editor.undo());
    assert_eq!(t.editor.state(), &before, "one undo points back");
    assert!(file.is_file(), "undo keeps the copy");
    assert!(t.editor.redo());
    assert_eq!(t.editor.state().sounds[&2].preset, id);
    let _ = std::fs::remove_file(&file);
}

#[test]
fn the_local_copy_is_named_after_the_piece() {
    use kabl_ui::browser::local_name;
    let none = |_: &str| false;
    assert_eq!(
        local_name("Afterglow", "Balcony", none),
        "Afterglow (Balcony)"
    );
    let taken = |names: &'static [&'static str]| {
        move |n: &str| names.iter().any(|t| t.eq_ignore_ascii_case(n))
    };
    assert_eq!(
        local_name("Afterglow", "Balcony", taken(&["afterglow (balcony)"])),
        "Afterglow (Balcony) 2"
    );
    assert_eq!(
        local_name(
            "Afterglow",
            "Balcony",
            taken(&["Afterglow (Balcony)", "Afterglow (Balcony) 2"])
        ),
        "Afterglow (Balcony) 3"
    );
    assert_eq!(local_name("Afterglow", "  ", none), "Afterglow (Untitled)");
    // A Sound whose own name ends in "(…)" is not a cut copy.
    assert_eq!(local_name("X (…)", "Balcony", none), "X (…) (Balcony)");
    // A copy whose piece part was cut with "…" is copied again without nesting the suffix.
    let long = "An Equally Long Name For The Whole Piece Of Music";
    let base = "A Very Long Sound Name For A Pad Of Some";
    let first = local_name(base, long, none);
    assert!(first.contains("…)"), "{first}");
    let second = local_name(&first, long, |n| n == first);
    assert_eq!(second.matches('(').count(), 1, "{second}");
    assert!(second.ends_with(" 2"), "{second}");
    assert!(second.starts_with(&format!("{base} (An")), "{second}");
    assert!(second.chars().count() <= 60, "{second}");
    assert_eq!(
        local_name(
            "Afterglow (Balcony)",
            "Balcony",
            taken(&["Afterglow (Balcony)"])
        ),
        "Afterglow (Balcony) 2"
    );
    let sound = "A Very Long Sound Name For A Pad Of Some";
    let piece = "An Equally Long Name For The Whole Piece";
    for name in [
        local_name(sound, piece, none),
        local_name(sound, piece, |n| !n.ends_with(" 2")),
    ] {
        assert!(name.chars().count() <= 60, "{name}");
        assert!(name.starts_with(&format!("{sound} (An")), "{name}");
        assert!(name.contains("…)"), "{name}");
    }
}

#[test]
fn make_local_into_an_unwritable_library_changes_nothing() {
    let user = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    std::fs::write(user.path().join("sounds"), "not a folder").unwrap();
    let mut t = H::with_user(1440.0, 900.0, user);
    rack(&mut t, &parts(&[(2, AFTERGLOW, "Afterglow")]));
    t.ui.doc = Some(kabl_ui::browser::Doc::new(
        "Unwritable",
        DocOrigin::New,
        t.editor.state(),
    ));
    let before = t.editor.state().clone();
    let entries = user_ids(&t);
    let undo = (t.editor.can_undo(), t.editor.log().entries().len());
    let err = kabl_ui::browser::make_local(&mut t.editor, &mut t.ui, 2).unwrap_err();
    assert!(err.starts_with("Couldn't make a local copy"), "{err}");
    assert_eq!(t.editor.state(), &before);
    assert_eq!((t.editor.can_undo(), t.editor.log().entries().len()), undo);
    assert_eq!(user_ids(&t), entries);
}

#[test]
fn make_local_waits_for_file_io() {
    let mut t = H::linked_user();
    let piece = unique("Waiting");
    let file = fresh_user_file(&format!("Afterglow ({piece})"));
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let doc = dir.path().join("piece.kabl");
    rack(&mut t, &parts(&[(2, AFTERGLOW, "Afterglow")]));
    kabl_core::format::save_kabl(&doc, t.editor.log()).unwrap();
    t.ui.doc = Some(kabl_ui::browser::Doc::new(
        &piece,
        DocOrigin::Folder(doc.display().to_string()),
        t.editor.state(),
    ));
    t.ui.browser.async_io = true;
    t.ui.browser.io_delay_ms = 500;
    kabl_ui::browser::save(&mut t.editor, &mut t.ui, None);
    assert!(kabl_ui::browser::io_busy(&t.ui));
    let err = kabl_ui::browser::make_local(&mut t.editor, &mut t.ui, 2).unwrap_err();
    assert_eq!(err, "Wait for the sound being read or saved.");
    assert_eq!(t.editor.state().sounds[&2].preset, AFTERGLOW);
    wait_for_io(&mut t);
    assert!(!file.exists(), "nothing was copied");
}

fn wait_for_io(t: &mut H) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while kabl_ui::browser::io_busy(&t.ui) && std::time::Instant::now() < deadline {
        kabl_ui::browser::poll_io(&mut t.editor, &mut t.ui);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!kabl_ui::browser::io_busy(&t.ui));
}

#[test]
fn saving_the_piece_restamps_changed_parts() {
    for async_io in [false, true] {
        let mut t = H::new(1440.0, 900.0);
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let file = dir.path().join("piece.kabl");
        let mut state = parts(&[(2, AFTERGLOW, "Afterglow")]);
        stale(&mut state, 2, "Afterglow");
        rack(&mut t, &state);
        kabl_core::format::save_kabl(&file, t.editor.log()).unwrap();
        folder_doc(&mut t, &file);
        assert!(t.has("part-changed:2"));
        t.ui.browser.async_io = async_io;
        kabl_ui::browser::save(&mut t.editor, &mut t.ui, None);
        wait_for_io(&mut t);
        t.frame();
        assert!(!t.has("part-changed:2"), "async {async_io}");
        assert!(!t.modified(), "async {async_io}");
        let back = kabl_core::format::load_kabl(&file).unwrap();
        assert_eq!(back.state().sounds[&2].hash, afterglow().hash);
        assert!(t.editor.undo());
        t.frame();
        assert!(t.has("part-changed:2"));
        assert!(t.modified());
    }
}

/// A failed save puts the piece back exactly as it was: no re-stamp step, no undo or log
/// change, the part still marked Changed, nothing modified.
struct Snapshot {
    can_undo: bool,
    entries: usize,
    state: PatchState,
}

impl Snapshot {
    fn of(t: &H) -> Self {
        Snapshot {
            can_undo: t.editor.can_undo(),
            entries: t.editor.log().entries().len(),
            state: t.editor.state().clone(),
        }
    }

    fn assert_kept(&self, t: &mut H, what: &str) {
        t.ui.browser_open = false;
        t.frame();
        assert!(t.has("part-changed:2"), "{what}: the chip stays");
        assert!(!t.modified(), "{what}: not modified");
        assert_eq!(t.editor.can_undo(), self.can_undo, "{what}: can_undo");
        assert_eq!(t.editor.log().entries().len(), self.entries, "{what}: log");
        assert_eq!(t.editor.state(), &self.state, "{what}: state");
    }
}

/// An unmodified piece with one stale part, as a document of `origin`.
fn stale_piece(t: &mut H, origin: DocOrigin) {
    let mut state = parts(&[(2, AFTERGLOW, "Afterglow")]);
    stale(&mut state, 2, "Afterglow");
    rack(t, &state);
    t.ui.doc = Some(kabl_ui::browser::Doc::new(
        "Piece",
        origin,
        t.editor.state(),
    ));
    assert!(t.has("part-changed:2"));
}

/// A path no file can be written to: its parent is a plain file.
fn unwritable(dir: &Path) -> PathBuf {
    let blocker = dir.join("blocker");
    std::fs::write(&blocker, "not a folder").unwrap();
    blocker.join("piece.kabl")
}

#[test]
fn a_failed_save_keeps_the_changed_mark() {
    for async_io in [false, true] {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let mut t = H::new(1440.0, 900.0);
        let target = unwritable(dir.path());
        stale_piece(&mut t, DocOrigin::Folder(target.display().to_string()));
        t.ui.browser.async_io = async_io;
        t.ui.browser.io_delay_ms = 50;
        let before = Snapshot::of(&t);
        kabl_ui::browser::save(&mut t.editor, &mut t.ui, None);
        assert_eq!(kabl_ui::browser::io_busy(&t.ui), async_io);
        wait_for_io(&mut t);
        assert!(
            t.ui.last_message
                .as_deref()
                .is_some_and(|m| m.contains("save failed")),
            "{:?}",
            t.ui.last_message
        );
        before.assert_kept(&mut t, if async_io { "async save" } else { "save" });
    }
}

/// An edit made while the async save runs is the user's: the failed save leaves it, and the
/// re-stamp under it, in place.
#[test]
fn a_failed_async_save_keeps_an_edit_made_meanwhile() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let mut t = H::new(1440.0, 900.0);
    let target = unwritable(dir.path());
    stale_piece(&mut t, DocOrigin::Folder(target.display().to_string()));
    t.ui.browser.async_io = true;
    t.ui.browser.io_delay_ms = 100;
    kabl_ui::browser::save(&mut t.editor, &mut t.ui, None);
    assert!(kabl_ui::browser::io_busy(&t.ui));
    let stamped = t.editor.log().entries().len();
    t.editor.set_label(1, "note", Some("meanwhile".into()));
    wait_for_io(&mut t);
    assert_eq!(t.editor.log().entries().len(), stamped + 1);
    assert_eq!(t.editor.state().label(1, "note"), Some("meanwhile"));
    assert!(t.modified());
    assert!(t.editor.undo(), "the user's edit is the newest step");
    assert_eq!(t.editor.state().label(1, "note"), None);
}

/// Undoing the re-stamp and editing again leaves the log as long as it was; the edit is
/// still not the re-stamp.
#[test]
fn a_failed_async_save_keeps_an_edit_made_after_undo() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let mut t = H::new(1440.0, 900.0);
    let target = unwritable(dir.path());
    stale_piece(&mut t, DocOrigin::Folder(target.display().to_string()));
    t.ui.browser.async_io = true;
    t.ui.browser.io_delay_ms = 100;
    kabl_ui::browser::save(&mut t.editor, &mut t.ui, None);
    assert!(kabl_ui::browser::io_busy(&t.ui));
    let stamped = t.editor.log().entries().len();
    assert!(t.editor.undo());
    t.editor.set_label(1, "note", Some("after undo".into()));
    assert_eq!(t.editor.log().entries().len(), stamped);
    wait_for_io(&mut t);
    assert_eq!(t.editor.log().entries().len(), stamped);
    assert_eq!(t.editor.state().label(1, "note"), Some("after undo"));
    assert!(t.editor.undo(), "the user's edit is the newest step");
    assert_eq!(t.editor.state().label(1, "note"), None);
}

#[test]
fn a_failed_save_as_keeps_the_changed_mark() {
    for async_io in [false, true] {
        let user = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        std::fs::write(user.path().join("sounds"), "not a folder").unwrap();
        let mut t = H::with_user(1440.0, 900.0, user);
        stale_piece(&mut t, DocOrigin::New);
        t.ui.browser.async_io = async_io;
        let before = Snapshot::of(&t);
        kabl_ui::browser::save(&mut t.editor, &mut t.ui, None);
        t.ui.browser_open = true;
        t.frame();
        t.frame();
        t.save_as_named("Failing");
        wait_for_io(&mut t);
        t.frame();
        assert!(
            matches!(
                &t.ui.browser.dialog,
                Some(Dialog::SaveAs { error: Some(_), .. })
            ),
            "async {async_io}: {:?}",
            t.ui.browser.dialog
        );
        before.assert_kept(&mut t, if async_io { "async save as" } else { "save as" });
    }
}

#[test]
fn a_failed_folder_save_keeps_the_changed_mark() {
    for async_io in [false, true] {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let mut t = H::new(1440.0, 900.0);
        stale_piece(&mut t, DocOrigin::New);
        t.ui.browser.async_io = async_io;
        t.ui.browser.folder = unwritable(dir.path()).display().to_string();
        t.ui.browser.folder_open = true;
        t.ui.browser_open = true;
        t.frame();
        let before = Snapshot::of(&t);
        scroll_into_view(&mut t, "save-folder");
        t.click("save-folder");
        wait_for_io(&mut t);
        assert!(
            t.ui.last_message
                .as_deref()
                .is_some_and(|m| m.contains("save failed")),
            "{:?}",
            t.ui.last_message
        );
        before.assert_kept(&mut t, if async_io { "async folder" } else { "folder" });
    }
}

#[test]
fn a_failed_save_of_a_current_piece_takes_no_undo_step() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let mut t = H::new(1440.0, 900.0);
    rack(&mut t, &parts(&[(2, AFTERGLOW, "Afterglow")]));
    t.editor.set_label(1, "note", Some("edited".into()));
    let target = unwritable(dir.path());
    t.ui.doc = Some(kabl_ui::browser::Doc::new(
        "Piece",
        DocOrigin::Folder(target.display().to_string()),
        t.editor.state(),
    ));
    let before = Snapshot::of(&t);
    kabl_ui::browser::save(&mut t.editor, &mut t.ui, None);
    assert_eq!(t.editor.can_undo(), before.can_undo);
    assert_eq!(t.editor.log().entries().len(), before.entries);
    assert_eq!(t.editor.state(), &before.state);
}

#[test]
fn a_user_sound_saved_again_is_linked_anew() {
    let mut t = H::linked_user();
    let name = unique("Resaved");
    let file = fresh_user_file(&name);
    let meta = || kabl_ui::library::Meta {
        name: name.clone(),
        ..Default::default()
    };
    let first = sound(&[(1, "out"), (2, "filter.svf")]);
    let second = sound(&[(1, "out"), (2, "filter.svf"), (3, "filter.svf")]);
    let lib = t.ui.library.as_mut().unwrap();
    let id = lib.save(&first, meta(), None).unwrap();
    let old = kabl_ui::library::link(&id).expect("the new Sound links");
    lib.save(&second, meta(), Some(&id)).unwrap();
    let new = kabl_ui::library::link(&id).unwrap();
    assert_eq!(new.hash, kabl_core::sound_ref::content_hash(second.state()));
    assert_ne!(new.hash, old.hash);
    let mut state = parts(&[(2, id.as_str(), name.as_str())]);
    state.apply(&Op::SetSound {
        id: 2,
        value: Some(SoundRef {
            preset: id.clone(),
            hash: old.hash.clone(),
            name: name.clone(),
        }),
    });
    rack(&mut t, &state);
    assert!(t.has("part-changed:2"));
    let _ = std::fs::remove_file(&file);
}

/// Part `id`'s stored `dry`, if any.
fn dry(t: &H, id: u64) -> Option<f32> {
    t.editor.state().modules[&id]
        .params
        .get(kabl_core::sound_ref::DRY)
        .copied()
}

/// `state` with part `id`'s `dry` set to 1.
fn with_dry(state: &PatchState, id: u64) -> PatchState {
    let mut s = state.clone();
    s.apply(&Op::SetParam {
        target: kabl_core::ParamTarget::Module {
            id,
            param: kabl_core::sound_ref::DRY.into(),
        },
        value: 1.0,
    });
    s
}

#[test]
fn the_fx_toggle_switches_a_part_to_dry_and_back_in_one_undo_step_each() {
    let mut t = H::new(1440.0, 900.0);
    rack(&mut t, &parts(&[(2, "user:fx", "FX")]));
    t.ui.selected_module = None;
    let before = t.editor.state().clone();
    let entries = t.editor.log().entries().len();
    t.click("part-fx:2");
    assert_eq!(t.editor.state(), &with_dry(&before, 2), "only dry was set");
    assert_eq!(t.editor.log().entries().len(), entries + 1);
    assert_eq!(t.ui.selected_module, Some(2), "a press selects the part");
    assert!(t.editor.undo());
    assert_eq!(t.editor.state(), &before, "one undo restores the state");
    assert!(t.editor.redo());
    assert_eq!(dry(&t, 2), Some(1.0));
    t.click("part-fx:2");
    assert_eq!(t.editor.state(), &before, "the second click unset dry");
    assert_eq!(t.editor.log().entries().len(), entries + 2);
    assert!(t.editor.undo());
    assert_eq!(dry(&t, 2), Some(1.0), "each click is its own undo step");
    assert!(t.editor.undo());
    assert_eq!(t.editor.state(), &before);
}

#[test]
fn the_fx_toggle_reaches_the_expansion() {
    use kabl_engine::sound_ref::{expand, namespaced};
    let mut t = H::new(1440.0, 900.0);
    rack(&mut t, &parts(&[(2, "user:fx", "FX")]));
    let linker = kabl_ui::library::linker();
    let full = expand(t.editor.state(), &linker);
    assert!(
        full.modules.contains_key(&namespaced(2, 3)),
        "full plays the delay"
    );
    t.click("part-fx:2");
    let dry = expand(t.editor.state(), &linker);
    assert!(
        !dry.modules.contains_key(&namespaced(2, 3)),
        "dry leaves it out"
    );
    assert!(kabl_engine::runtime::runtime_changes(&full, &dry).is_none());
}

#[test]
fn the_fx_toggle_is_greyed_for_a_sound_with_no_partition() {
    let mut t = H::new(1440.0, 900.0);
    // The user:pins part is stored dry: greyed, it keeps the value.
    let state = with_dry(
        &parts(&[(2, AFTERGLOW, "Afterglow"), (3, "user:pins", "Pins")]),
        3,
    );
    rack(&mut t, &state);
    for preset in [AFTERGLOW, "user:pins"] {
        let l = kabl_ui::library::link(preset).unwrap();
        assert!(!kabl_engine::sound_ref::has_partition(&l), "{preset}");
    }
    let before = t.editor.state().clone();
    let undo = (t.editor.can_undo(), t.editor.log().entries().len());
    for id in [2, 3] {
        assert!(t.has(&format!("part-fx:{id}")));
        t.click(&format!("part-fx:{id}"));
        assert_eq!(t.editor.state(), &before);
        assert_eq!((t.editor.can_undo(), t.editor.log().entries().len()), undo);
    }
    assert_eq!(dry(&t, 3), Some(1.0));
}

#[test]
fn no_fx_toggle_on_a_missing_or_unsupported_part() {
    let mut t = H::new(1440.0, 900.0);
    rack(
        &mut t,
        &parts(&[
            (2, "factory:presets/no-such-sound", "Ghost"),
            (3, "user:no-out", "No out"),
            (4, "user:fx", "FX"),
        ]),
    );
    assert!(!t.has("part-fx:2") && !t.has("part-fx:3"));
    assert!(t.has("part-fx:4"));
}

#[test]
fn the_fx_toggle_stays_clear_of_the_changed_chip_and_keys_tag() {
    let mut t = H::new(1440.0, 900.0);
    let mut state = parts(&[(2, "user:fx", "FX")]);
    stale(&mut state, 2, "FX");
    rack(&mut t, &state);
    t.ui.keys_part = Some(2);
    t.frame();
    let check = |t: &mut H| {
        let (fx, chip, keys, face) = (
            t.ui.hits["part-fx:2"],
            t.ui.hits["part-changed:2"],
            t.ui.hits["part-keys:2"],
            t.ui.hits["module:2"],
        );
        assert!(face.contains_rect(fx), "{fx:?} outside {face:?}");
        assert!(fx.right() < chip.left(), "{fx:?} overlaps {chip:?}");
        assert!(chip.right() < keys.left(), "{chip:?} overlaps {keys:?}");
    };
    check(&mut t);
    t.ui.auto_fit = false;
    t.ui.zoom = 0.73;
    t.frame();
    check(&mut t);
}

#[test]
fn use_this_version_keeps_the_fx_mode() {
    let mut t = H::new(1440.0, 900.0);
    let mut state = parts(&[(2, "user:fx", "FX")]);
    stale(&mut state, 2, "FX");
    rack(&mut t, &state);
    t.click("part-fx:2");
    assert_eq!(dry(&t, 2), Some(1.0));
    t.click("part-changed:2");
    t.click("menu:part-accept");
    t.frame();
    assert!(!t.has("part-changed:2"), "the part was re-stamped");
    assert_eq!(dry(&t, 2), Some(1.0));
}

#[test]
fn a_sound_in_use_lists_what_uses_it() {
    let user = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let sounds = user.path().join("sounds");
    std::fs::create_dir_all(&sounds).unwrap();
    let long = "A very long name that cannot fit the detail column";
    for (file, name, category, clock, preset) in [
        ("a", long, "Groove", true, AFTERGLOW),
        ("b", "B Song", "Piece", true, AFTERGLOW),
        ("c", "C Plain", "Bass", false, AFTERGLOW),
        ("d", "D Riff", "Groove", true, AFTERGLOW),
        ("e", "E Riff", "Groove", true, "factory:presets/brick-dust"),
        ("f", "F Riff", "Groove", true, "factory:presets/brick-dust"),
        ("g", "G Riff", "Groove", true, "factory:presets/brick-dust"),
    ] {
        let mut log = sound(if clock {
            &[(1, "out"), (2, "clock"), (3, SOUND_KIND)]
        } else {
            &[(1, "out"), (3, SOUND_KIND)]
        });
        log.append_new(
            Op::SetSound {
                id: 3,
                value: Some(SoundRef {
                    preset: preset.into(),
                    hash: String::new(),
                    name: "part".into(),
                }),
            },
            0,
            kabl_core::Source::User,
        );
        let meta = format!("name = \"{name}\"\ncategory = \"{category}\"");
        let path = sounds.join(format!("{file}.kabl"));
        kabl_core::format::save_kabl_meta(&path, &log, Some(&meta)).unwrap();
    }
    let mut t = H::with_user(1280.0, 800.0, user);

    t.click(&format!("sound:{AFTERGLOW}"));
    for key in ["used-by:user:a", "used-by:user:b", "used-by:user:c"] {
        assert!(t.has(key), "{key}");
    }
    assert!(!t.has("used-by:user:d"));
    assert!(scroll_body_to(&mut t, "used-by-more"));
    let body = t.ui.hits["browser-body"];
    assert!(t.ui.hits["used-by:user:a"].right() <= body.right());
    let texts = t.texts();
    let joined = texts.concat();
    assert!(joined.contains("USED BY"), "{texts:?}");
    for line in [
        &format!("{long} (Loop)"),
        "B Song (Piece)",
        "C Plain",
        "... 1 more",
    ] {
        assert!(texts.iter().any(|x| x == line), "{line} in {texts:?}");
    }
    assert!(!joined.contains("D Riff") && !joined.contains("C Plain ("));
    let tip = t.hover("used-by-more");
    assert!(tip.iter().any(|x| x == "D Riff (Loop)"), "{tip:?}");

    // Exactly three: no "more" line.
    t.click("sound:factory:presets/brick-dust");
    assert!(t.has("used-by:user:g") && !t.has("used-by-more"));

    t.click("sound:factory:presets/corduroy");
    assert!(!t.ui.hits.keys().any(|k| k.starts_with("used-by")));
    let joined = t.texts().concat();
    assert!(!joined.contains("USED BY") && !joined.contains("Used by"));
}

/// `stem`, `name`, `category` and the Sounds its parts use.
type UserFile<'a> = (&'a str, &'a str, &'a str, &'a [&'a str]);

const SOFT: &str = "user:soft-bass";

/// Writes user Sounds under `root`; a Groove or Piece runs a sequence.
fn write_sounds(root: &Path, files: &[UserFile]) {
    let sounds = root.join("sounds");
    std::fs::create_dir_all(&sounds).unwrap();
    for (stem, name, category, uses) in files {
        let mut log = if ["Groove", "Piece"].contains(category) {
            sound(&[(1, "out"), (2, "clock")])
        } else {
            sound(&[(1, "out")])
        };
        for (id, preset) in (3..).zip(*uses) {
            for op in [
                Op::AddModule {
                    id,
                    kind: SOUND_KIND.into(),
                    pos: Vec2::default(),
                },
                Op::SetSound {
                    id,
                    value: Some(SoundRef {
                        preset: (*preset).into(),
                        hash: String::new(),
                        name: "part".into(),
                    }),
                },
            ] {
                log.append_new(op, 0, kabl_core::Source::User);
            }
        }
        let meta = format!("name = \"{name}\"\ncategory = \"{category}\"");
        let path = sounds.join(format!("{stem}.kabl"));
        kabl_core::format::save_kabl_meta(&path, &log, Some(&meta)).unwrap();
    }
}

/// A browser on Your Sounds holding `files`, a new sound without parts in the rack.
fn with_sounds(w: f32, h: f32, files: &[UserFile]) -> H {
    let user = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    write_sounds(user.path(), files);
    let mut t = H::with_user(w, h, user);
    t.click("filter:user");
    t
}

/// Clicks Delete on `id` and lets the prompt settle.
fn ask_delete(t: &mut H, id: &str) {
    t.click(&format!("sound:{id}"));
    t.click("delete");
    for _ in 0..3 {
        t.frame();
    }
}

fn delete_order(t: &H) -> Option<Vec<String>> {
    match &t.ui.browser.dialog {
        Some(Dialog::DeleteSound { order, .. }) => Some(order.clone()),
        None => None,
        other => panic!("{other:?}"),
    }
}

fn user_file(t: &H, stem: &str) -> PathBuf {
    let root = &t.ui.library.as_ref().unwrap().user_root;
    root.join("sounds").join(format!("{stem}.kabl"))
}

/// The Edit buttons of the prompt, top to bottom.
fn edit_rows(t: &H) -> Vec<String> {
    let mut rows: Vec<_> = (t.ui.hits.iter())
        .filter_map(|(k, r)| Some((r.top(), k.strip_prefix("dlg:edit:")?.to_string())))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, id)| id).collect()
}

#[test]
fn an_unused_sound_is_deleted_after_a_confirmation() {
    let mut t = with_sounds(
        1440.0,
        900.0,
        &[
            ("soft-bass", "Soft Bass", "Bass", &[SOFT]),
            ("lead", "Lead", "Lead", &[]),
        ],
    );
    let file = user_file(&t, "soft-bass");
    ask_delete(&mut t, SOFT);
    let texts = t.texts();
    for line in [
        "Delete sound?",
        "\u{201c}Soft Bass\u{201d} is removed from Your Sounds. This can't be undone.",
        "Patches saved outside Your Sounds and DAW projects are not checked.",
    ] {
        assert!(texts.iter().any(|x| x == line), "{line} in {texts:?}");
    }
    assert!(edit_rows(&t).is_empty(), "not listed as its own dependant");
    t.click("dlg:cancel");
    assert!(t.ui.browser.dialog.is_none() && file.exists());
    ask_delete(&mut t, SOFT);
    t.key(Key::Escape, Modifiers::NONE);
    assert!(t.ui.browser.dialog.is_none() && file.exists());

    ask_delete(&mut t, SOFT);
    t.click("dlg:delete");
    assert!(t.ui.browser.dialog.is_none() && !file.exists());
    assert_eq!(t.ui.browser.selected, None);
    assert_eq!(user_ids(&t), ["user:lead"]);
    assert_eq!(t.ui.last_message.as_deref(), Some("deleted \"Soft Bass\""));

    t.click("filter:factory");
    t.click(&format!("sound:{AFTERGLOW}"));
    assert!(t.has(&format!("card:{AFTERGLOW}")) && !t.has("delete"));
}

#[test]
fn the_delete_prompt_lists_every_dependant_and_deletes_them_all() {
    let mut files: Vec<UserFile> = vec![
        ("soft-bass", "Soft Bass", "Bass", &[]),
        // Uses both, so it is listed once and named after Soft Bass.
        ("both", "Both", "Piece", &["user:rope-walk", SOFT]),
        ("rope-walk", "Rope Walk", "Groove", &[SOFT, SOFT]),
        ("a-long-set", "A Long Set", "Piece", &["user:rope-walk"]),
        ("lead", "Lead", "Lead", &[AFTERGLOW]),
    ];
    let more: Vec<_> = (0..12)
        .map(|n| (format!("z{n:02}"), format!("Z{n:02}")))
        .collect();
    for (stem, name) in &more {
        files.push((stem, name, "Bass", &[SOFT]));
    }
    let mut t = with_sounds(1280.0, 800.0, &files);
    ask_delete(&mut t, SOFT);
    let texts = t.texts();
    for line in [
        "Delete sound in use?",
        "Soft Bass is used in Both (Piece)",
        "Soft Bass is used in Rope Walk (Loop)",
        "Delete all removes these 16 sounds. This can't be undone.",
    ] {
        assert!(texts.iter().any(|x| x == line), "{line} in {texts:?}");
    }
    let rows = edit_rows(&t);
    assert_eq!(rows.len(), 15, "{rows:?}");
    assert_eq!(rows[..2], ["user:both", "user:rope-walk"]);
    assert_eq!(rows[14], "user:a-long-set", "indirect ones come last");
    let screen = Rect::from_min_size(Pos2::ZERO, t.size);
    for key in ["dlg:delete", "dlg:cancel"] {
        assert!(screen.contains_rect(t.ui.hits[key]), "{key}");
    }
    // The indirect row is scrolled out of view: bring it in.
    t.pointer = t.ui.hits["dlg:edit:user:both"].center();
    t.events.push(Event::PointerMoved(t.pointer));
    t.events.push(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -2000.0),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    for _ in 0..30 {
        t.frame();
    }
    let texts = t.texts();
    let line = "Rope Walk is used in A Long Set (Piece)";
    assert!(texts.iter().any(|x| x == line), "{texts:?}");
    assert!(t.ui.hits["dlg:edit:user:a-long-set"].bottom() < t.ui.hits["dlg:delete"].top());

    let before = user_ids(&t);
    t.click("dlg:cancel");
    assert!(t.ui.browser.dialog.is_none());
    assert!(before.len() == 17 && user_ids(&t) == before);
    assert!(files.iter().all(|f| user_file(&t, f.0).exists()));

    ask_delete(&mut t, SOFT);
    t.click("dlg:delete");
    assert!(t.ui.browser.dialog.is_none());
    assert_eq!(user_ids(&t), ["user:lead"]);
    for f in &files {
        assert_eq!(user_file(&t, f.0).exists(), f.0 == "lead", "{}", f.0);
    }
    assert_eq!(
        t.ui.last_message.as_deref(),
        Some("deleted \"Soft Bass\" and 15 more")
    );
}

#[test]
fn edit_in_the_delete_prompt_opens_the_dependant_and_keeps_unsaved_work() {
    let mut t = with_sounds(
        1440.0,
        900.0,
        &[
            ("soft-bass", "Soft Bass", "Bass", &[]),
            ("rope-walk", "Rope Walk", "Groove", &[SOFT]),
            ("long-set", "Long Set", "Piece", &["user:rope-walk"]),
        ],
    );
    let ids = user_ids(&t);
    // The indirect dependant itself opens, not the one in between.
    ask_delete(&mut t, SOFT);
    t.click("dlg:edit:user:long-set");
    assert!(t.ui.browser.dialog.is_none() && !t.ui.browser_open);
    assert_eq!(t.doc_origin(), DocOrigin::Library("user:long-set".into()));

    // It is open already, by id or by path: its unsaved edit stays.
    t.editor.set_label(1, "note", Some("mine".into()));
    let by_path = DocOrigin::Folder(user_file(&t, "long-set").display().to_string());
    for origin in [DocOrigin::Library("user:long-set".into()), by_path] {
        t.ui.doc.as_mut().unwrap().origin = origin.clone();
        t.ui.browser_open = true;
        t.frame();
        ask_delete(&mut t, SOFT);
        t.click("dlg:edit:user:long-set");
        assert!(t.ui.browser.dialog.is_none() && !t.ui.browser_open);
        assert_eq!(t.editor.state().label(1, "note"), Some("mine"));
        assert_eq!(t.doc_origin(), origin);
    }

    // Another one asks about the edit first.
    for (answer, opened) in [("dlg:cancel", false), ("dlg:discard", true)] {
        t.ui.browser_open = true;
        t.frame();
        ask_delete(&mut t, SOFT);
        t.click("dlg:edit:user:rope-walk");
        assert!(matches!(
            &t.ui.browser.dialog,
            Some(Dialog::Unsaved { then: Pending::Open(id), .. }) if id == "user:rope-walk"
        ));
        t.click(answer);
        let origin = DocOrigin::Library("user:rope-walk".into());
        assert_eq!(t.doc_origin() == origin, opened, "{answer}");
        let kept = t.editor.state().label(1, "note") == Some("mine");
        assert_eq!(kept, !opened, "{answer}");
    }
    assert_eq!(user_ids(&t), ids);
    assert!(["soft-bass", "rope-walk", "long-set"]
        .iter()
        .all(|s| user_file(&t, s).exists()));
}

#[test]
fn a_failed_delete_all_leaves_no_broken_reference() {
    let mut t = with_sounds(
        1440.0,
        900.0,
        &[
            ("soft-bass", "Soft Bass", "Bass", &[]),
            ("rope-walk", "Rope Walk", "Groove", &[SOFT]),
            ("long-set", "Long Set", "Piece", &["user:rope-walk"]),
            ("zed", "Zed", "Bass", &[SOFT]),
        ],
    );
    ask_delete(&mut t, SOFT);
    kabl_ui::library::fail_saves_at(Some("delete:rope-walk"));
    t.click("dlg:delete");
    kabl_ui::library::fail_saves_at(None);
    let error = match &t.ui.browser.dialog {
        Some(Dialog::DeleteSound { error, .. }) => error.clone().unwrap(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        error,
        "Deleted: Long Set. Couldn't delete Rope Walk: injected failure at delete:rope-walk."
    );
    let texts = t.texts();
    assert!(texts.iter().any(|x| x == "Not deleted"), "{texts:?}");
    assert_eq!(user_ids(&t), ["user:rope-walk", SOFT, "user:zed"]);
    assert!(!user_file(&t, "long-set").exists());
    let lib = t.ui.library.as_ref().unwrap();
    for e in lib.entries.iter().filter(|e| e.id.starts_with("user:")) {
        assert!(e.dir.exists());
        assert!(e.refs.iter().all(|r| lib.get(&r.preset).is_some()));
    }
    t.frame();
    assert_eq!(edit_rows(&t), ["user:rope-walk", "user:zed"]);

    // The first one fails: nothing was deleted, and the text does not claim it.
    kabl_ui::library::fail_saves_at(Some("delete:rope-walk"));
    t.click("dlg:delete");
    kabl_ui::library::fail_saves_at(None);
    assert!(matches!(
        &t.ui.browser.dialog,
        Some(Dialog::DeleteSound { error: Some(e), .. }) if e.starts_with("Couldn't delete Rope")
    ));
    t.frame();
    t.frame();
    t.click("dlg:delete");
    assert!(t.ui.browser.dialog.is_none() && user_ids(&t).is_empty());
}

#[test]
fn the_delete_prompt_checks_the_disk_again_and_names_unreadable_files() {
    let mut t = with_sounds(
        1440.0,
        900.0,
        &[
            ("soft-bass", "Soft Bass", "Bass", &[]),
            ("rope-walk", "Rope Walk", "Groove", &[SOFT]),
        ],
    );
    let root = t.ui.library.as_ref().unwrap().user_root.clone();
    std::fs::write(user_file(&t, "broken"), "not a patch").unwrap();
    ask_delete(&mut t, SOFT);
    let warning = "Couldn't read broken.kabl, so it may use \u{201c}Soft Bass\u{201d}.";
    let texts = t.texts();
    assert!(texts.iter().any(|x| x == warning), "{texts:?}");

    write_sounds(&root, &[("late", "Late", "Piece", &["user:rope-walk"])]);
    t.click("dlg:delete");
    for stem in ["soft-bass", "rope-walk", "late", "broken"] {
        assert!(user_file(&t, stem).exists(), "{stem}");
    }
    t.frame();
    assert_eq!(edit_rows(&t), ["user:rope-walk", "user:late"]);
    let texts = t.texts();
    let changed = "What uses it has changed. Check the list.";
    assert!(texts.iter().any(|x| x == changed), "{texts:?}");
    t.frame();
    t.click("dlg:delete");
    assert!(t.ui.browser.dialog.is_none());
    assert_eq!(user_ids(&t), ["user:broken"]);

    // The unreadable one can go too, and is not warned about itself.
    ask_delete(&mut t, "user:broken");
    assert!(!t.texts().concat().contains("Couldn't read"));
    std::fs::remove_file(user_file(&t, "broken")).unwrap();
    t.click("dlg:delete");
    assert!(t.ui.browser.dialog.is_none() && user_ids(&t).is_empty());
    assert_eq!(
        t.ui.last_message.as_deref(),
        Some("\"broken\" is already gone")
    );
}

#[test]
fn the_open_patch_is_never_left_with_a_deleted_part() {
    let mut t = with_sounds(
        1440.0,
        900.0,
        &[
            ("soft-bass", "Soft Bass", "Bass", &[]),
            ("rope-walk", "Rope Walk", "Groove", &[SOFT]),
        ],
    );
    let in_use = |t: &mut H, name: &str| {
        ask_delete(t, SOFT);
        let texts = t.texts();
        let line = format!(
            "The open patch uses \u{201c}{name}\u{201d}. Make that part local, remove it, or open \
             another patch first."
        );
        assert!(texts.contains(&line), "{texts:?}");
        assert!(!t.has("dlg:delete") && t.has("dlg:edit:user:rope-walk"));
        t.click("dlg:cancel");
    };
    // A part of a patch saved nowhere, on the sound itself and on something that uses it.
    let new = t.editor.state().clone();
    for (preset, name) in [(SOFT, "Soft Bass"), ("user:rope-walk", "Rope Walk")] {
        t.editor = PatchEditor::seed_from(&parts(&[(2, preset, name)]));
        t.frame();
        in_use(&mut t, name);
    }
    t.editor = PatchEditor::seed_from(&new);

    // An open dependant, then the same with its part removed but not saved.
    kabl_ui::browser::perform(
        &mut t.editor,
        &mut t.ui,
        Pending::Open("user:rope-walk".into()),
    );
    in_use(&mut t, "Soft Bass");
    let part = *t.editor.state().sounds.keys().next().unwrap();
    t.editor.remove_module(part);
    let edited = t.editor.state().clone();
    ask_delete(&mut t, SOFT);
    t.click("dlg:delete");
    assert!(user_ids(&t).is_empty());
    assert_eq!(t.editor.state(), &edited, "the rack keeps the edited patch");
    assert!(t.modified());
    assert_eq!(t.doc_origin(), DocOrigin::New);
    let said = t.ui.last_message.clone().unwrap();
    assert!(said.contains("still in the rack"), "{said}");
    t.click("save");
    assert!(matches!(t.ui.browser.dialog, Some(Dialog::SaveAs { .. })));
    assert!(!user_file(&t, "rope-walk").exists());
    t.click("dlg:cancel");

    // Opened by its path.
    let root = t.ui.library.as_ref().unwrap().user_root.clone();
    write_sounds(&root, &[("soft-bass", "Soft Bass", "Bass", &[])]);
    let file = user_file(&t, "soft-bass");
    t.ui.library.as_mut().unwrap().rescan();
    let path = root
        .join("sounds")
        .join("..")
        .join("sounds")
        .join("soft-bass.kabl");
    kabl_ui::browser::perform(
        &mut t.editor,
        &mut t.ui,
        Pending::OpenFolder(path.display().to_string()),
    );
    let open = t.editor.state().clone();
    ask_delete(&mut t, SOFT);
    t.click("dlg:delete");
    assert!(!file.exists());
    assert_eq!(t.editor.state(), &open);
    assert_eq!(t.doc_origin(), DocOrigin::New);
    t.click("save");
    assert!(matches!(t.ui.browser.dialog, Some(Dialog::SaveAs { .. })));
    assert!(!file.exists());
}

#[test]
fn delete_waits_for_a_running_save() {
    let mut t = with_sounds(1440.0, 900.0, &[("soft-bass", "Soft Bass", "Bass", &[])]);
    t.open(SOFT);
    t.click(&format!("sound:{SOFT}"));
    t.ui.browser.async_io = true;
    t.ui.browser.io_delay_ms = 1500;
    assert!(t.has("delete"));
    kabl_ui::browser::save(&mut t.editor, &mut t.ui, None);
    t.frame();
    assert!(kabl_ui::browser::io_busy(&t.ui));
    // The whole panel gives way to a note while a file is read or saved.
    assert!(!t.has("delete"));
    wait_for_io(&mut t);
    t.frame();
    t.click("delete");
    assert_eq!(delete_order(&t), Some(vec![SOFT.to_string()]));
    t.click("dlg:delete");
    assert!(!user_file(&t, "soft-bass").exists());
    assert_eq!(t.doc_origin(), DocOrigin::New);
}

#[test]
fn a_new_sound_with_a_deleted_name_starts_clean() {
    let with_macro = |name: &str| {
        // Audible, so the preview plays; the test voice never processes audio, so it never ends.
        let mut log = sound(&[(1, "out"), (2, "macro"), (3, "midi.in"), (4, "osc.va")]);
        let label = Op::SetLabel {
            id: 2,
            key: "name.m1".into(),
            text: Some(name.into()),
        };
        let cable = Op::Connect {
            id: 1,
            from: jack(4, "out"),
            to: jack(1, "in"),
        };
        for op in [label, cable] {
            log.append_new(op, 0, kabl_core::Source::User);
        }
        log
    };
    let meta = |name: &str| kabl_ui::library::Meta {
        name: name.into(),
        category: "Bass".into(),
        ..Default::default()
    };
    let mut t = H::new(1440.0, 900.0).with_output();
    let lib = t.ui.library.as_mut().unwrap();
    let id = lib
        .save(&with_macro("Old Knob"), meta("Soft Bass"), None)
        .unwrap();
    assert_eq!(id, SOFT);
    lib.toggle_favorite(SOFT);
    t.click("filter:user");
    t.click(&format!("sound:{SOFT}"));
    assert!(t.texts().iter().any(|x| x == "Old Knob"));
    t.click(&format!("play:{SOFT}"));
    assert!(t.ui.browser.clips.busy(SOFT));
    let idle = |t: &H| matches!(t.ui.browser.clips.look(SOFT), sound_preview::ClipLook::Idle);
    assert!(!idle(&t));

    t.click("delete");
    t.frame();
    t.click("dlg:delete");
    assert!(!t.ui.browser.clips.busy(SOFT), "its preview stops");
    assert!(idle(&t), "the old preview is gone");

    let lib = t.ui.library.as_mut().unwrap();
    let id = lib
        .save(&with_macro("New Knob"), meta("Soft Bass"), None)
        .unwrap();
    assert_eq!(id, SOFT);
    assert!(!lib.prefs.favorites.contains(SOFT));
    t.click(&format!("sound:{SOFT}"));
    let texts = t.texts();
    assert!(texts.iter().any(|x| x == "New Knob"), "{texts:?}");
    assert!(!texts.iter().any(|x| x == "Old Knob"));
}

/// Publishes a composite called `name` with a part on each of `uses`; returns the instance.
fn publish_parts(root: &Path, name: &str, uses: &[&str]) -> (PatchEditor, u64) {
    let refs: Vec<_> = (2..).zip(uses).map(|(id, p)| (id, *p, "part")).collect();
    let mut e = PatchEditor::seed_from(&parts(&refs));
    let members = refs.iter().map(|r| r.0).collect();
    let id = kabl_ui::composites::encapsulate(&mut e, members, Default::default(), name).unwrap();
    kabl_ui::composites::publish(e.state(), id, root).unwrap();
    (e, id)
}

#[test]
fn the_delete_prompt_names_composites_that_use_the_sound() {
    let mut t = with_sounds(
        1440.0,
        900.0,
        &[
            ("soft-bass", "Soft Bass", "Bass", &[]),
            ("lead", "Lead", "Lead", &[]),
        ],
    );
    let root = t.ui.library.as_ref().unwrap().user_root.clone();
    let (e, id) = publish_parts(&root, "Bass Rig", &[SOFT]);
    kabl_ui::composites::publish(e.state(), id, &root).unwrap();
    publish_parts(&root, "Other Rig", &["user:lead"]);
    let files = kabl_ui::composites::entries(&root);
    assert_eq!(files.len(), 3, "two versions and another composite");
    let bytes = || -> Vec<_> { files.iter().map(|f| std::fs::read(f).unwrap()).collect() };
    let before = bytes();

    ask_delete(&mut t, SOFT);
    let texts = t.texts();
    let line = "Your composite \u{201c}Bass Rig\u{201d} uses \u{201c}Soft Bass\u{201d}. It stays, \
                and that part will be missing when you insert it.";
    assert!(texts.iter().any(|x| x == line), "{texts:?}");
    assert_eq!(texts.concat().matches("Bass Rig").count(), 1);
    assert!(!texts.concat().contains("Other Rig"));
    t.click("dlg:cancel");

    // Two composites, and a file that can't be read.
    publish_parts(&root, "Two Rig", &[SOFT, SOFT]);
    std::fs::create_dir_all(root.join("composites/odd")).unwrap();
    std::fs::write(root.join("composites/odd/v1.json"), "{").unwrap();
    ask_delete(&mut t, SOFT);
    let shown = t.texts().concat();
    assert!(shown.contains("Your composites \u{201c}"), "{shown}");
    assert!(
        shown.contains(" use Sounds listed here. They stay, and those parts will be missing when"),
        "{shown}"
    );
    assert!(
        shown.contains("\u{201c}Bass Rig\u{201d}") && shown.contains("\u{201c}Two Rig\u{201d}")
    );
    let odd = Path::new("composites").join("odd").join("v1.json");
    let warning = format!("Couldn't read {}, so it may use", odd.display());
    assert!(shown.contains(&warning), "{shown}");

    t.click("dlg:delete");
    assert_eq!(user_ids(&t), ["user:lead"]);
    assert_eq!(bytes(), before, "composite files are untouched");
}

fn delete_error(t: &H) -> String {
    match &t.ui.browser.dialog {
        Some(Dialog::DeleteSound { error, .. }) => error.clone().unwrap(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_sound_removed_outside_is_let_go_like_a_deleted_one() {
    let files: [UserFile; 2] = [
        ("soft-bass", "Soft Bass", "Bass", &[]),
        ("rope-walk", "Rope Walk", "Groove", &[SOFT]),
    ];
    // Alone it is "already gone"; with something left that uses it, the delete goes on.
    for used in [false, true] {
        for by_path in [false, true] {
            let mut t = with_sounds(1440.0, 900.0, &files[..1 + usize::from(used)]);
            let file = user_file(&t, "soft-bass");
            let open = match by_path {
                true => Pending::OpenFolder(file.display().to_string()),
                false => Pending::Open(SOFT.into()),
            };
            kabl_ui::browser::perform(&mut t.editor, &mut t.ui, open);
            assert_ne!(t.doc_origin(), DocOrigin::New);
            t.ui.library.as_mut().unwrap().toggle_favorite(SOFT);
            ask_delete(&mut t, SOFT);
            std::fs::remove_file(&file).unwrap();
            t.click("dlg:delete");
            assert!(t.ui.browser.dialog.is_none());
            assert_eq!(t.doc_origin(), DocOrigin::New);
            let lib = t.ui.library.as_ref().unwrap();
            assert!(!lib.prefs.favorites.contains(SOFT));
            assert!(!lib.prefs.recents.iter().any(|r| r == SOFT));
            assert!(user_ids(&t).is_empty());
            let said = t.ui.last_message.clone().unwrap();
            assert_eq!(said.contains("is already gone"), !used, "{said}");
            assert!(said.contains("still in the rack, not saved"), "{said}");
            t.click("save");
            assert!(matches!(t.ui.browser.dialog, Some(Dialog::SaveAs { .. })));
            assert!(!file.exists());
        }
    }
}

/// Two files can share an id only where names differ by case.
#[cfg(target_os = "linux")]
#[test]
fn a_delete_is_refused_when_two_files_share_an_id() {
    let mut t = with_sounds(
        1440.0,
        900.0,
        &[
            ("soft-bass", "Soft Bass", "Bass", &[]),
            ("rope", "Alpha", "Bass", &[]),
            ("top", "Top", "Piece", &["user:rope"]),
        ],
    );
    let root = t.ui.library.as_ref().unwrap().user_root.clone();
    let twin = root.join("sounds/rope.KABL");
    std::fs::rename(user_file(&t, "rope"), &twin).unwrap();
    write_sounds(&root, &[("rope", "Rope", "Groove", &[SOFT])]);
    t.ui.library.as_mut().unwrap().rescan();
    let refused = |t: &mut H, id: &str, order: &[&str]| {
        ask_delete(t, id);
        assert_eq!(delete_order(t).unwrap(), order);
        t.click("dlg:delete");
        let error = delete_error(t);
        assert!(
            error.contains("rope.kabl") && error.contains("rope.KABL"),
            "{error}"
        );
        assert!(!error.contains("Deleted"), "{error}");
        for stem in ["soft-bass", "rope", "top"] {
            assert!(user_file(t, stem).exists(), "{stem}");
        }
        assert!(twin.exists());
        t.click("dlg:cancel");
    };
    refused(&mut t, SOFT, &["user:top", "user:rope", SOFT]);
    refused(&mut t, "user:rope", &["user:top", "user:rope"]);

    std::fs::remove_file(&twin).unwrap();
    ask_delete(&mut t, SOFT);
    t.click("dlg:delete");
    assert!(t.ui.browser.dialog.is_none() && user_ids(&t).is_empty());
}

#[test]
fn a_delete_is_refused_when_a_factory_sound_is_in_the_list() {
    let mut t = with_sounds(
        1440.0,
        900.0,
        &[
            ("soft-bass", "Soft Bass", "Bass", &[]),
            ("top", "Top", "Piece", &["factory:sounds/odd"]),
        ],
    );
    let root = t.ui.library.as_ref().unwrap().user_root.clone();
    let shipped = root.join("shipped");
    write_sounds(&shipped, &[("odd", "Odd", "Groove", &[SOFT])]);
    t.ui.library = Some(Library::open(Some(shipped.clone()), root));
    ask_delete(&mut t, SOFT);
    let order = delete_order(&t).unwrap();
    assert_eq!(order, ["user:top", "factory:sounds/odd", SOFT]);
    t.click("dlg:delete");
    let error = delete_error(&t);
    assert!(error.starts_with("Couldn't delete Odd: factory"), "{error}");
    assert!(user_file(&t, "top").exists() && user_file(&t, "soft-bass").exists());
    assert!(shipped.join("sounds/odd.kabl").exists());
}

#[test]
fn edit_in_the_delete_prompt_leaves_perform() {
    let mut t = with_sounds(
        1440.0,
        900.0,
        &[
            ("soft-bass", "Soft Bass", "Bass", &[]),
            ("rope-walk", "Rope Walk", "Groove", &[SOFT]),
        ],
    );
    t.ui.perform_open = true;
    ask_delete(&mut t, SOFT);
    t.click("dlg:edit:user:rope-walk");
    assert_eq!(t.doc_origin(), DocOrigin::Library("user:rope-walk".into()));
    assert!(!t.ui.browser_open && !t.ui.perform_open);
}

#[test]
fn load_sound_enter_and_a_double_click_load_and_leave_sounds() {
    for way in ["button", "Enter", "double-click"] {
        let mut t = with_sounds(1440.0, 900.0, &[("soft-bass", "Soft Bass", "Bass", &[])]);
        t.ui.perform_open = true;
        t.frame();
        let row = format!("sound:{SOFT}");
        t.click(&row);
        assert!(t.has("open") && !t.has("open-rack"), "one load button");
        assert!(t.ui.browser_open, "a selection stays in Sounds");
        match way {
            "button" => t.click("open"),
            "Enter" => t.key(Key::Enter, Modifiers::NONE),
            _ => {
                // Clear of the click that selected the row.
                t.t += 5.0;
                let at = t.ui.hits[&row].center();
                t.events.push(Event::PointerMoved(at));
                for pressed in [true, false, true, false] {
                    t.events.push(Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    });
                    t.frame();
                }
                t.frame();
            }
        }
        assert_eq!(t.doc_origin(), DocOrigin::Library(SOFT.into()), "{way}");
        assert!(!t.ui.browser_open && !t.ui.perform_open, "{way}");
    }
}

#[test]
fn a_sound_with_a_guide_loads_into_perform() {
    for async_io in [false, true] {
        let mut t = H::new(1440.0, 900.0);
        t.ui.browser.async_io = async_io;
        t.click("sound:factory:composition");
        t.click("open");
        wait_for_io(&mut t);
        assert_eq!(
            t.doc_origin(),
            DocOrigin::Library("factory:composition".into())
        );
        assert!(t.ui.perform_open && !t.ui.browser_open, "{async_io}");
    }
}

#[test]
fn load_with_unsaved_changes_asks_over_the_rack_and_cancel_stays_there() {
    let mut t = with_sounds(1440.0, 900.0, &[("soft-bass", "Soft Bass", "Bass", &[])]);
    t.editor.add_module("vca", Vec2::default());
    let before = t.editor.state().clone();
    t.click(&format!("sound:{SOFT}"));
    t.click("open");
    assert!(!t.ui.browser_open && t.ui.browser.dialog.is_some());
    t.click("dlg:cancel");
    assert_eq!(t.editor.state(), &before);
    assert!(!t.ui.browser_open && t.ui.browser.dialog.is_none());
    assert_eq!(t.ui.browser.selected.as_deref(), Some(SOFT));
}

#[test]
fn the_delete_prompt_keeps_its_buttons_on_screen() {
    let long: Vec<_> = (0..80)
        .map(|n| (format!("z{n:02}"), format!("Quite A Long Name {n:02}")))
        .collect();
    let mut files: Vec<UserFile> = vec![("soft-bass", "Soft Bass", "Bass", &[])];
    files.extend(long.iter().map(|(s, n)| (&**s, &**n, "Bass", &[SOFT][..])));
    let mut t = with_sounds(1280.0, 800.0, &files);
    for n in 0..120 {
        std::fs::write(user_file(&t, &format!("unreadable-{n:03}")), "no").unwrap();
    }
    let on_screen = |t: &mut H| {
        let texts = t.texts().concat();
        assert!(texts.contains("Couldn't read unreadable-"), "{texts}");
        let screen = Rect::from_min_size(Pos2::ZERO, t.size);
        for key in ["dlg:delete", "dlg:cancel"] {
            let r = t.ui.hits[key];
            assert!(screen.contains_rect(r), "{key} {r:?}");
        }
    };
    ask_delete(&mut t, SOFT);
    on_screen(&mut t);
    // Half of them go, so the error lists 60 names above the rows that are left.
    kabl_ui::library::fail_saves_at(Some("delete:z60"));
    t.click("dlg:delete");
    kabl_ui::library::fail_saves_at(None);
    assert!(delete_error(&t).contains("Quite A Long Name 59. Couldn't delete"));
    for _ in 0..3 {
        t.frame();
    }
    assert!(!edit_rows(&t).is_empty());
    assert!(t.texts().iter().any(|x| x == "Not deleted"));
    on_screen(&mut t);
}

#[test]
fn a_failed_delete_says_the_open_patch_is_unsaved() {
    let mut t = with_sounds(
        1440.0,
        900.0,
        &[
            ("soft-bass", "Soft Bass", "Bass", &[]),
            ("rope-walk", "Rope Walk", "Groove", &[SOFT]),
        ],
    );
    kabl_ui::browser::perform(
        &mut t.editor,
        &mut t.ui,
        Pending::Open("user:rope-walk".into()),
    );
    let part = *t.editor.state().sounds.keys().next().unwrap();
    t.editor.remove_module(part);
    ask_delete(&mut t, SOFT);
    kabl_ui::library::fail_saves_at(Some("delete:soft-bass"));
    // It is still said when the next try deletes nothing more.
    for _ in 0..2 {
        t.click("dlg:delete");
        let error = delete_error(&t);
        assert!(error.contains("Couldn't delete Soft Bass"), "{error}");
        assert!(
            error.ends_with(" The open patch is still in the rack, not saved anywhere."),
            "{error}"
        );
        t.frame();
        t.frame();
    }
    kabl_ui::library::fail_saves_at(None);
    assert_eq!(t.doc_origin(), DocOrigin::New);
    t.click("dlg:delete");
    assert_eq!(
        t.ui.last_message.as_deref(),
        Some("deleted \"Soft Bass\"; the open patch is still in the rack, not saved anywhere")
    );
}

#[test]
fn a_delete_reports_favorites_it_could_not_save() {
    let files: [UserFile; 2] = [
        ("soft-bass", "Soft Bass", "Bass", &[]),
        ("rope-walk", "Rope Walk", "Groove", &[SOFT]),
    ];
    let mut t = with_sounds(1440.0, 900.0, &files);
    let root = t.ui.library.as_ref().unwrap().user_root.clone();
    // A directory in its place: the file can't be written.
    let prefs = root.join("library.json");
    let _ = std::fs::remove_file(&prefs);
    std::fs::create_dir(&prefs).unwrap();
    let said = |t: &mut H, start: &str| {
        let text = t.ui.last_message.take().unwrap();
        assert!(text.starts_with(start), "{text}");
        assert!(text.contains("favorites/recents not saved: "), "{text}");
    };
    ask_delete(&mut t, SOFT);
    kabl_ui::library::fail_saves_at(Some("delete:soft-bass"));
    t.click("dlg:delete");
    kabl_ui::library::fail_saves_at(None);
    said(&mut t, "favorites/recents");
    t.frame();
    t.frame();
    t.click("dlg:delete");
    said(&mut t, "deleted \"Soft Bass\"; ");

    write_sounds(&root, &files[..1]);
    t.ui.library.as_mut().unwrap().rescan();
    ask_delete(&mut t, SOFT);
    std::fs::remove_file(user_file(&t, "soft-bass")).unwrap();
    t.click("dlg:delete");
    said(&mut t, "\"Soft Bass\" is already gone; ");
}
