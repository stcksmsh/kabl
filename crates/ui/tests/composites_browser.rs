//! Composites in the Sounds browser through real egui input (`show()`): the section lists the
//! factory bank and Your composites, search finds them, Insert matches `composites::insert`,
//! publish shows up without a restart, rename and delete for user definitions only, and an
//! unreadable file is listed.

use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_ui::browser::Dialog;
use kabl_ui::library::Library;
use kabl_ui::{composites, show, PatchEditor, UiState};
use std::collections::BTreeSet;
use std::path::Path;

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    t: f64,
    user: tempfile::TempDir,
}

impl H {
    fn new() -> Self {
        let user = tempfile::tempdir().unwrap();
        let mut ui = UiState::default();
        ui.browser_open = true;
        ui.library = Some(Library::open(
            Some(kabl_ui::library::built_factory_dir()),
            user.path().to_path_buf(),
        ));
        let mut h = H {
            ctx: egui::Context::default(),
            editor: PatchEditor::seed_from(&kabl_standalone::default_patch()),
            ui,
            t: 0.0,
            user,
        };
        h.frame();
        h.frame();
        h
    }

    fn frame_with(&mut self, events: Vec<Event>) {
        let size = egui::vec2(1600.0, 1200.0);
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
        // Nothing is painted in these tests: the hits recorded during the pass are the output.
        let _ = self.ctx.end_pass();
    }

    fn frame(&mut self) {
        self.frame_with(Vec::new());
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
        self.frame();
    }

    fn open_section(&mut self) {
        self.click("filter:composites");
        assert_eq!(self.ui.browser.filter, kabl_ui::browser::Filter::Composites);
    }

    fn search(&mut self, q: &str) {
        self.ui.browser.query = q.into();
        self.frame();
        self.frame();
    }

    fn root(&self) -> &Path {
        self.user.path()
    }
}

/// The default voice without its output and MIDI input, encapsulated as `name`, in a fresh
/// editor. Returns the editor and the composite.
fn voice(name: &str) -> (PatchEditor, u64) {
    let mut e = PatchEditor::seed_from(&kabl_standalone::default_patch());
    let members = e
        .state()
        .modules
        .iter()
        .filter(|(_, m)| m.kind != "out" && m.kind != "midi.in")
        .map(|(&id, _)| id)
        .collect();
    let id = composites::encapsulate(&mut e, members, BTreeSet::new(), name).unwrap();
    (e, id)
}

/// Publishes a composite named `name` into `root` and returns its definition id.
fn publish(root: &Path, name: &str) -> String {
    let (e, id) = voice(name);
    composites::publish(e.state(), id, root).unwrap();
    e.state().composites[&id].definition.id.clone()
}

fn files(root: &Path, id: &str) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(root.join("composites").join(id))
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

#[test]
fn section_lists_factory_and_user_composites() {
    let mut h = H::new();
    let id = publish(h.root(), "Pocket Voice");
    h.open_section();
    assert!(h.has("composites:factory"), "factory group");
    assert!(h.has("composites:user"), "Your composites group");
    let bank = composites::factory_entries(&composites::find_factory_bank().unwrap());
    assert!(!bank.is_empty());
    for e in &bank {
        assert!(
            h.has(&format!("composite:{}", e.definition.id)),
            "{} listed",
            e.definition.id
        );
    }
    assert!(h.has(&format!("composite:{id}")), "user definition listed");
    // The factory group comes first.
    assert!(h.ui.hits["composites:factory"].top() < h.ui.hits["composites:user"].top());
}

#[test]
fn empty_user_library_shows_how_to_make_one() {
    let mut h = H::new();
    h.open_section();
    assert!(h.has("composites:user"));
    assert!(!h.ui.hits.keys().any(|k| k.starts_with("composite:kabl-")));
}

#[test]
fn search_finds_composites_by_name_and_inner_module_kind() {
    let mut h = H::new();
    let id = publish(h.root(), "Pocket Voice");
    h.open_section();
    h.search("pocket");
    assert!(h.has(&format!("composite:{id}")));
    assert!(!h.has("composite:kabl.space"), "a non-match is hidden");
    // A module kind inside exactly one composite, named nowhere in any name or description.
    let shelf = composites::shelf(composites::find_factory_bank().as_deref(), h.root());
    let (kind, owner) = shelf
        .defs
        .iter()
        .flat_map(|d| d.kinds.iter().map(move |k| (k.clone(), d.id.clone())))
        .find(|(k, _)| {
            shelf.defs.iter().filter(|d| d.kinds.contains(k)).count() == 1
                && shelf.defs.iter().all(|d| {
                    !format!("{} {}", d.name, d.help)
                        .to_lowercase()
                        .contains(&k.to_lowercase())
                })
        })
        .expect("a module kind unique to one composite");
    h.search(&kind);
    let shown: Vec<_> =
        h.ui.hits
            .keys()
            .filter_map(|k| k.strip_prefix("composite:"))
            .filter(|k| k.starts_with("kabl"))
            .map(String::from)
            .collect();
    assert_eq!(shown, vec![owner], "search {kind}");
}

#[test]
fn insert_from_the_browser_equals_composites_insert_and_shows_the_rack() {
    let mut h = H::new();
    let id = publish(h.root(), "Pocket Voice");
    h.open_section();
    h.click(&format!("composite:{id}"));
    assert!(h.has(&format!("composite-card:{id}")));
    assert!(h.has("composite-controls"));
    let before = h.editor.state().clone();
    let mut reference = PatchEditor::seed_from(&before);
    let pkg = kabl_ui::panels::read_package(&files(h.root(), &id)[0]).unwrap();
    let expected = composites::insert(&mut reference, &pkg).unwrap();
    h.click("composite-insert");
    assert_eq!(h.editor.state(), reference.state());
    assert!(!h.ui.browser_open, "back to the rack");
    assert_eq!(h.ui.selected_composite(), Some(expected));
}

#[test]
fn insert_is_refused_without_an_open_patch() {
    let mut h = H::new();
    let id = publish(h.root(), "Pocket Voice");
    h.open_section();
    h.ui.doc = None;
    assert!(kabl_ui::browser::insert_blocked(&h.ui).is_some());
    let before = h.editor.state().clone();
    assert!(kabl_ui::browser::insert_composite(&mut h.editor, &mut h.ui, &id, 1).is_err());
    assert_eq!(h.editor.state(), &before);
}

#[test]
fn publish_from_the_rack_lists_the_definition_without_restart() {
    let mut h = H::new();
    h.open_section();
    assert!(!h.ui.hits.keys().any(|k| k.starts_with("composite:kabl-")));
    let (e, cid) = voice("Fresh Voice");
    h.editor = e;
    let id = h.editor.state().composites[&cid].definition.id.clone();
    // A new editor resets the side window's state, closed; then open it.
    h.frame();
    // The publish action where it was: the composite's tools in the rack's side window.
    h.ui.composites.panel = true;
    h.frame();
    h.frame();
    h.click(&format!("composite:{cid}:tools"));
    // The button sits below the window's fold: scroll the window to it, as a user would.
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
    assert_eq!(files(h.root(), &id).len(), 1, "published");
    h.ui.composites.panel = false;
    h.frame();
    h.frame();
    assert!(h.has(&format!("composite:{id}")), "listed without restart");
}

#[test]
fn two_versions_are_both_reachable_newest_first() {
    let mut h = H::new();
    let (mut e, cid) = voice("Pocket Voice");
    composites::publish(e.state(), cid, h.root()).unwrap();
    let leaf = *kabl_core::composite::leaves(e.state(), cid)
        .iter()
        .next()
        .unwrap();
    let param = e.state().modules[&leaf]
        .params
        .keys()
        .next()
        .unwrap()
        .clone();
    e.set_param(leaf, &param, 0.25);
    composites::publish(e.state(), cid, h.root()).unwrap();
    let id = e.state().composites[&cid].definition.id.clone();
    h.open_section();
    h.click(&format!("composite:{id}"));
    let (v1, v2) = (
        h.ui.hits["composite-version:v1"],
        h.ui.hits["composite-version:v2"],
    );
    assert!(v2.left() < v1.left(), "newest first");
    h.click("composite-version:v1");
    h.click("composite-insert");
    let inserted = h.ui.selected_composite().unwrap();
    assert_eq!(h.editor.state().composites[&inserted].definition.version, 1);
}

fn package_value(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn rename_changes_only_the_display_name_and_refuses_a_taken_name() {
    let mut h = H::new();
    let id = publish(h.root(), "Pocket Voice");
    let other = publish(h.root(), "Other Voice");
    let path = files(h.root(), &id)[0].clone();
    let before = package_value(&path);
    h.open_section();
    h.click(&format!("composite:{id}"));
    h.click("composite-rename");
    let set_name = |h: &mut H, n: &str| {
        let Some(Dialog::RenameComposite { name, .. }) = h.ui.browser.dialog.as_mut() else {
            panic!("rename dialog");
        };
        *name = n.into();
    };
    // Another user composite has that name, case aside.
    set_name(&mut h, "other voice");
    h.click("dlg:save");
    assert!(matches!(
        &h.ui.browser.dialog,
        Some(Dialog::RenameComposite { error: Some(e), .. }) if e.contains("already in")
    ));
    assert_eq!(
        package_value(&path),
        before,
        "refused rename writes nothing"
    );
    set_name(&mut h, "Night Voice");
    h.click("dlg:save");
    assert!(h.ui.browser.dialog.is_none());
    assert_eq!(
        files(h.root(), &id),
        vec![path.clone()],
        "same id, same file"
    );
    let mut after = package_value(&path);
    let root = after["root"].to_string();
    let name = &mut after["patch"]["composites"][&root]["name"];
    assert_eq!(name, "Night Voice");
    *name = "Pocket Voice".into();
    assert_eq!(after, before, "nothing but the name changed");
    let shelf = composites::shelf(None, h.root());
    let renamed = shelf.defs.iter().find(|d| d.id == id).unwrap();
    assert_eq!(renamed.name, "Night Voice");
    assert!(h.has(&format!("composite:{other}")));
}

#[test]
fn delete_removes_the_files_and_the_embedded_instance_still_plays_and_saves() {
    let mut h = H::new();
    let id = publish(h.root(), "Pocket Voice");
    h.open_section();
    h.click(&format!("composite:{id}"));
    h.click("composite-insert");
    let inserted = h.ui.selected_composite().unwrap();
    kabl_ui::browser::show_composites(&mut h.ui);
    h.frame();
    h.frame();
    h.click(&format!("composite:{id}"));
    h.click("composite-delete");
    assert!(matches!(
        h.ui.browser.dialog,
        Some(Dialog::DeleteComposite { .. })
    ));
    h.click("dlg:delete");
    assert!(h.ui.browser.dialog.is_none());
    assert!(files(h.root(), &id).is_empty(), "definition files removed");
    assert!(!h.has(&format!("composite:{id}")));
    assert_eq!(h.editor.state().composites[&inserted].definition.id, id);
    let mut engine = kabl_engine::compile::compile(h.editor.state(), 48000.0, 8).unwrap();
    engine.note_on(0, 0.0, 0.8);
    let mut audio = Vec::new();
    for _ in 0..400 {
        engine.process_block();
        audio.extend(engine.left().iter().chain(engine.right()).copied());
    }
    assert!(audio.iter().any(|v: &f32| v.abs() > 0.001), "still plays");
    let dir = tempfile::tempdir().unwrap();
    kabl_core::save(dir.path(), h.editor.log()).unwrap();
    let back = kabl_core::load(dir.path()).unwrap();
    assert_eq!(
        back.state().composites[&inserted],
        h.editor.state().composites[&inserted],
        "still saves"
    );
}

#[test]
fn factory_definitions_offer_neither_rename_nor_delete() {
    let mut h = H::new();
    let id = publish(h.root(), "Pocket Voice");
    h.open_section();
    h.click(&format!("composite:{id}"));
    assert!(h.has("composite-rename") && h.has("composite-delete"));
    h.click("composite:kabl.space");
    assert!(h.has("composite-card:kabl.space"));
    assert!(!h.has("composite-rename"));
    assert!(!h.has("composite-delete"));
    assert!(composites::rename_definition(h.root(), "kabl.space", "Mine").is_err());
    assert!(composites::delete_definition(h.root(), "kabl.space").is_err());
}

#[test]
fn malformed_user_file_is_listed_as_unreadable() {
    let mut h = H::new();
    let dir = h.root().join("composites").join("kabl-broken");
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("v1.json");
    std::fs::write(&bad, b"{ not a package").unwrap();
    h.open_section();
    assert!(h.has(&format!("composite-unreadable:{}", bad.display())));
    assert!(h.has("composites:factory"), "the rest still lists");
}
