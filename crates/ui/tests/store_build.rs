//! The Microsoft Store build (`kabl_ui::store`), driven through real egui input in the default
//! build: `UiState::store` is what the standalone start-up sets from `STORE_BUILD`. A Store build
//! shows the plugins note once per profile, over lesson 00's Start card, and keeps an "Install
//! plugins..." item in the settings menu; a default build shows neither and writes nothing.
use egui::{Event, Key, Modifiers, OutputCommand, PointerButton, Pos2, RawInput, Rect};
use kabl_ui::library::Library;
use kabl_ui::store::{self, PLUGINS_URL};
use kabl_ui::{first_run, show, PatchEditor, UiState};

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    dir: tempfile::TempDir,
    events: Vec<Event>,
    t: f64,
    /// Every URL the UI asked the platform to open.
    opened: Vec<String>,
}

impl H {
    /// What the standalone app does on launch with no patch named, on the profile in `dir`,
    /// as a Store build or not.
    fn launch(dir: tempfile::TempDir, store: bool) -> Self {
        let mut ui = UiState::default();
        ui.store = store;
        ui.library = Some(Library::open(None, dir.path().to_path_buf()));
        ui.devices = Some(Default::default());
        ui.drawer_open = false;
        let editor = first_run::open(&mut ui);
        let mut h = H {
            ctx: egui::Context::default(),
            editor,
            ui,
            dir,
            events: Vec::new(),
            t: 0.0,
            opened: Vec::new(),
        };
        h.frames(3);
        h
    }

    fn fresh(store: bool) -> Self {
        H::launch(tempfile::tempdir().unwrap(), store)
    }

    /// Closes the app and launches it again on the same profile.
    fn relaunch(self) -> Self {
        let store = self.ui.store;
        H::launch(self.dir, store)
    }

    fn frame(&mut self) {
        let size = egui::vec2(1440.0, 900.0);
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events: std::mem::take(&mut self.events),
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
        let out = self.ctx.end_pass();
        for c in out.platform_output.commands {
            if let OutputCommand::OpenUrl(u) = c {
                self.opened.push(u.url);
            }
        }
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    fn has(&self, key: &str) -> bool {
        self.ui.hits.contains_key(key)
    }

    fn press(&mut self, at: Pos2, pressed: bool) {
        self.events.push(Event::PointerMoved(at));
        self.events.push(Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        self.frame();
    }

    fn click(&mut self, key: &str) {
        let at = self
            .ui
            .hits
            .get(key)
            .unwrap_or_else(|| panic!("no hit target {key}"))
            .center();
        self.events.push(Event::PointerMoved(at));
        self.frame();
        self.press(at, true);
        self.press(at, false);
        self.frames(3);
    }

    fn esc(&mut self) {
        for pressed in [true, false] {
            self.events.push(Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
            self.frame();
        }
    }

    fn note_up(&self) -> bool {
        self.has("store-note:ok") && self.has("store-note:open")
    }

    /// The flag as `library.json` holds it.
    fn seen_on_disk(&self) -> bool {
        Library::open(None, self.dir.path().to_path_buf())
            .prefs
            .store_note_seen
    }

    /// Lesson 00's step, `None` when it is not running.
    fn lesson_step(&self) -> Option<usize> {
        self.ui.lessons.active.as_ref().map(|a| a.step)
    }
}

#[test]
fn store_build_follows_the_feature_and_starts_off() {
    // False in the default build, which CI tests; true only with `--features store`.
    #[cfg(not(feature = "store"))]
    const {
        assert!(!store::STORE_BUILD)
    };
    #[cfg(feature = "store")]
    const {
        assert!(store::STORE_BUILD)
    };
    assert!(!UiState::default().store);
    assert_eq!(PLUGINS_URL, "https://kostavukicevic.com/kabl/win-plugins/");
}

#[test]
fn default_build_shows_no_note_no_menu_item_and_writes_no_flag() {
    let mut h = H::fresh(false);
    assert!(!h.note_up());
    assert!(!store::note_due(&h.ui));
    h.click("view-menu");
    assert!(h.has("menu:about"), "the settings menu is open");
    assert!(!h.has("menu:install-plugins"));
    assert!(h.opened.is_empty());
    assert!(!h.seen_on_disk());
    let text = std::fs::read_to_string(h.dir.path().join(kabl_ui::library::PREFS_FILE))
        .expect("lesson 00 wrote library.json");
    assert!(!text.contains("store_note_seen"), "{text}");
    // A later launch is no different.
    let h = h.relaunch();
    assert!(!h.note_up());
}

#[test]
fn ok_dismisses_the_note_for_good() {
    let mut h = H::fresh(true);
    assert!(h.note_up(), "a fresh profile shows the note");
    assert!(!h.seen_on_disk());
    h.click("store-note:ok");
    assert!(!h.note_up());
    assert!(h.ui.store_note_seen);
    assert!(h.seen_on_disk());
    assert!(h.opened.is_empty(), "OK opens nothing");
    let h = h.relaunch();
    assert!(!h.note_up(), "never again on this profile");
}

#[test]
fn open_the_page_requests_the_url_and_dismisses_for_good() {
    let mut h = H::fresh(true);
    assert!(h.note_up());
    h.click("store-note:open");
    assert_eq!(h.opened, [PLUGINS_URL]);
    assert!(!h.note_up());
    assert!(h.seen_on_disk());
    let h = h.relaunch();
    assert!(!h.note_up());
}

#[test]
fn close_button_dismisses_the_note_for_good_and_leaves_the_lesson() {
    let mut h = H::fresh(true);
    let step = h.lesson_step();
    assert!(step.is_some(), "lesson 00 runs on a fresh profile");
    assert!(h.note_up() && h.has("store-note:close"));
    h.click("store-note:close");
    assert!(!h.note_up());
    assert!(!h.has("store-note:close"));
    assert!(h.ui.store_note_seen);
    assert!(h.seen_on_disk());
    assert!(h.opened.is_empty(), "the close button opens nothing");
    assert_eq!(h.lesson_step(), step, "X closed the note, not the lesson");
    assert!(h.has("start-card"), "the Start card is still up");
    let h = h.relaunch();
    assert!(!h.note_up(), "never again on this profile");
}

#[test]
fn closing_the_app_with_the_note_up_shows_it_again() {
    let h = H::fresh(true);
    assert!(h.note_up());
    assert!(!h.seen_on_disk());
    let h = h.relaunch();
    assert!(h.note_up());
}

#[test]
fn esc_hides_the_note_for_the_session_and_leaves_the_lesson() {
    let mut h = H::fresh(true);
    let step = h.lesson_step();
    assert!(step.is_some(), "lesson 00 runs on a fresh profile");
    assert!(h.note_up());
    h.esc();
    h.frames(2);
    assert!(!h.note_up());
    assert!(
        !h.seen_on_disk(),
        "only the buttons and the close button dismiss it for good"
    );
    assert_eq!(h.lesson_step(), step, "Esc closed the note, not the lesson");
    let h = h.relaunch();
    assert!(h.note_up(), "shown again on the next launch");
}

#[test]
fn menu_item_opens_the_page_and_stays_on_later_launches() {
    let mut h = H::fresh(true);
    h.click("store-note:ok");
    h.click("view-menu");
    assert!(h.has("menu:install-plugins"));
    h.click("menu:install-plugins");
    assert_eq!(h.opened, [PLUGINS_URL]);
    assert!(!h.has("menu:about"), "the menu closed");
    let mut h = h.relaunch();
    assert!(!h.note_up());
    h.click("view-menu");
    assert!(h.has("menu:install-plugins"), "the item is permanent");
}

#[test]
fn note_sits_over_the_start_card_and_leaves_the_lesson_as_it_was() {
    let mut h = H::fresh(true);
    let step = h.lesson_step();
    assert!(step.is_some(), "lesson 00 runs on a fresh profile");
    assert!(h.note_up() && h.has("start-card"), "both are up");
    h.click("store-note:ok");
    assert!(!h.note_up());
    assert_eq!(h.lesson_step(), step);
    assert!(h.has("start-card"), "the Start card is still up");
    assert!(
        Library::open(None, h.dir.path().to_path_buf())
            .prefs
            .first_run_done
    );
}

#[test]
fn start_card_takes_no_click_while_the_note_is_up() {
    let mut h = H::fresh(true);
    let step = h.lesson_step();
    assert!(h.note_up() && h.has("start-next"));
    // A press outside the note lands on its backdrop: the note hides for this session only
    // (the press may have been meant for the card), the card's Next is not pressed.
    h.click("start-next");
    assert_eq!(h.lesson_step(), step);
    assert!(!h.note_up());
    assert!(!h.seen_on_disk());
    assert!(h.has("start-card"));
    let h = h.relaunch();
    assert!(h.note_up(), "shown again on the next launch");
}

#[test]
fn unwritable_profile_keeps_the_note_dismissed_for_the_session() {
    let base = tempfile::tempdir().unwrap();
    let blocker = base.path().join("file");
    std::fs::write(&blocker, "").unwrap();
    let mut ui = UiState::default();
    ui.store = true;
    // A profile folder under a file: nothing can be written there.
    ui.library = Some(Library::open(None, blocker.join("profile")));
    let editor = first_run::open(&mut ui);
    let mut h = H {
        ctx: egui::Context::default(),
        editor,
        ui,
        dir: base,
        events: Vec::new(),
        t: 0.0,
        opened: Vec::new(),
    };
    h.frames(3);
    assert!(h.note_up());
    h.click("store-note:ok");
    assert!(!h.note_up());
    h.frames(3);
    assert!(!h.note_up(), "still dismissed for this session");
    let lib = h.ui.library.as_ref().unwrap();
    assert!(lib.prefs.store_note_seen, "dismissed in memory");
    assert!(
        lib.save_prefs().is_some(),
        "the profile really can't be written"
    );
}
