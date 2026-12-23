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
    /// Every string the last frame painted.
    painted: Vec<String>,
}

fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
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
            painted: Vec::new(),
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
        self.painted.clear();
        for s in self.ctx.end_pass().shapes {
            texts(&s.shape, &mut self.painted);
        }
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
fn a_composites_library_id_is_never_shown() {
    const ID: &str = "kabl-1-1-1";
    let mut h = H::new();
    let made = publish(h.root(), "Pocket Voice");
    let mut pkg = kabl_ui::panels::read_package(&files(h.root(), &made)[0]).unwrap();
    pkg.patch
        .composites
        .get_mut(&pkg.root)
        .unwrap()
        .definition
        .id = ID.into();
    let dir = h.root().join("composites");
    std::fs::create_dir(dir.join(ID)).unwrap();
    std::fs::write(
        dir.join(ID).join("v1.json"),
        serde_json::to_vec(&pkg).unwrap(),
    )
    .unwrap();
    std::fs::remove_dir_all(dir.join(made)).unwrap();
    let no_id = |h: &H, shown: &str| {
        let all = h.painted.iter().chain(&h.ui.last_message);
        let all: Vec<_> = all.collect();
        assert!(all.iter().any(|t| t.contains(shown)), "{shown}: {all:?}");
        assert!(!all.iter().any(|t| t.contains(ID)), "{all:?}");
    };

    h.open_section();
    h.click(&format!("composite:{ID}"));
    no_id(&h, "1 version(s) · inside: ");
    h.click("composite-insert");
    no_id(
        &h,
        "Inserted Pocket Voice v1; it keeps this version when the library changes.",
    );
    let cid = h.ui.selected_composite().unwrap();
    h.ui.composites.panel = true;
    h.frame();
    h.frame();
    h.click(&format!("composite:{cid}:tools"));
    for _ in 0..30 {
        h.frame();
    }
    no_id(&h, "Embedded definition v1");

    // Gone from the library, or never the user's: the refusals name no id either.
    let mut why = kabl_ui::browser::insert_composite(&mut h.editor, &mut h.ui, ID, 9).unwrap_err();
    assert_eq!(why, "That composite (v9) is no longer in the library");
    why = composites::rename_definition(h.root(), "kabl-2-2-2", "New").unwrap_err();
    assert_eq!(why, "This composite is no longer in Your composites");
    why = composites::rename_definition(h.root(), "kabl.space", "New").unwrap_err();
    assert_eq!(why, "This composite is a read-only factory definition");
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

/// Factory `kabl.sequenced-part` v1 copied into the user library as `id`, as publish would
/// write it: a part that plays by itself once clocked.
fn user_part(root: &Path, id: &str) {
    let bank = composites::find_factory_bank().unwrap();
    let entry = composites::factory_entries(&bank)
        .into_iter()
        .find(|e| e.definition.id == "kabl.sequenced-part" && e.definition.version == 1)
        .unwrap();
    let mut pkg = composites::read_factory(&entry).unwrap();
    let c = pkg.patch.composites.get_mut(&pkg.root).unwrap();
    c.definition.id = id.into();
    c.name = "Pocket Part".into();
    let dir = root.join("composites").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("v1.json"), serde_json::to_vec(&pkg).unwrap()).unwrap();
}

/// One second of the patch's output, both channels.
fn render(p: &kabl_core::PatchState) -> Vec<f32> {
    let mut engine = kabl_engine::compile::compile(p, 48000.0, 8).unwrap();
    let mut audio = Vec::new();
    while audio.len() < 2 * 48000 {
        engine.process_block();
        audio.extend(engine.left().iter().chain(engine.right()).copied());
    }
    audio
}

#[test]
fn delete_removes_the_files_and_the_embedded_instance_still_plays_and_saves() {
    let mut h = H::new();
    let id = "kabl-1-1-1";
    user_part(h.root(), id);
    // Only a clock and an output: the instance is the one thing that can sound.
    let mut e = PatchEditor::new();
    let clock = e.add_module("clock", kabl_core::Vec2 { x: 24.0, y: 20.0 });
    e.set_param(clock, "bpm", 120.0);
    let out = e.add_module("out", kabl_core::Vec2 { x: 1100.0, y: 20.0 });
    h.editor = e;
    h.frame();
    h.open_section();
    h.click(&format!("composite:{id}"));
    h.click("composite-insert");
    let inserted = h.ui.selected_composite().unwrap();
    let port = |e: &PatchEditor, label: &str| {
        e.state().composites[&inserted]
            .ports
            .values()
            .find(|x| x.label == label)
            .unwrap()
            .target
            .clone()
    };
    let jack = |id, port: &str| kabl_core::PortRef::Module {
        id,
        port: port.into(),
    };
    let (c, r, o) = (
        port(&h.editor, "Clock"),
        port(&h.editor, "Reset"),
        port(&h.editor, "Out"),
    );
    h.editor.connect(jack(clock, "gate"), c);
    h.editor.connect(jack(clock, "reset"), r);
    let loud = |a: &[f32]| a.iter().any(|v| v.abs() > 0.001);
    assert!(
        !loud(&render(h.editor.state())),
        "silent until the instance is wired"
    );
    h.editor.connect(o, jack(out, "in"));
    assert!(loud(&render(h.editor.state())), "the instance plays");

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
    assert!(files(h.root(), id).is_empty(), "definition files removed");
    assert!(!h.has(&format!("composite:{id}")));
    assert_eq!(h.editor.state().composites[&inserted].definition.id, id);
    assert!(loud(&render(h.editor.state())), "still plays");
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

#[test]
fn rename_that_cannot_write_one_version_leaves_every_version_unchanged() {
    let h = H::new();
    let id = publish(h.root(), "Pocket Voice");
    let v1 = files(h.root(), &id)[0].clone();
    let mut pkg = composites::decode(&std::fs::read(&v1).unwrap()).unwrap();
    pkg.patch
        .composites
        .get_mut(&pkg.root)
        .unwrap()
        .definition
        .version = 2;
    let v2 = v1.with_file_name("v2.json");
    std::fs::write(&v2, serde_json::to_vec(&pkg).unwrap()).unwrap();
    // v2 is written first (newest first); v1's stage cannot be, as a folder sits in its place.
    std::fs::create_dir(v1.with_extension("json.rename.tmp")).unwrap();
    let before = [std::fs::read(&v1).unwrap(), std::fs::read(&v2).unwrap()];
    let err = composites::rename_definition(h.root(), &id, "Night Voice").unwrap_err();
    assert!(err.contains("every version is unchanged"), "{err}");
    assert_eq!(
        [std::fs::read(&v1).unwrap(), std::fs::read(&v2).unwrap()],
        before
    );
    assert!(
        !v2.with_extension("json.rename.tmp").exists(),
        "the written stage is removed"
    );
}

#[test]
fn composites_section_hides_sound_parts_and_reads_the_folder_on_entry() {
    let mut h = H::new();
    h.open_section();
    assert!(!h.has("category"), "no sound categories");
    assert!(!h.has("folder-header"), "no patch folder");
    // Written outside the browser while the section is open: the cached list holds across
    // frames and a click on the row already selected.
    let id = publish(h.root(), "Pocket Voice");
    h.frame();
    h.frame();
    h.click("filter:composites");
    assert!(
        !h.has(&format!("composite:{id}")),
        "not re-read every frame"
    );
    h.click("filter:all");
    assert!(h.has("category") && h.has("folder-header"));
    h.click("filter:composites");
    assert!(h.has(&format!("composite:{id}")), "re-read on entry");
}
