//! The sound browser (left panel), the document the editor holds (name, where it came from,
//! the state last saved), audition and piece transport, and the Save / Save As / Rename /
//! unsaved-changes dialogs. Library files: `library.rs`. Rules:
//! docs/find-play-save/README.md.
//!
//! - **Unsaved** means the patch differs from the state last opened or saved
//!   (`PatchState` equality), so undoing back to it is clean again. The audio-rebuild flag
//!   (`PatchEditor::is_dirty`) and runtime state (transport, edit banks) never count.
//! - Browsing never makes sound: a click selects, **Open** (or a double click) loads.
//!   Keyboard sounds sound only from **Play**; pieces open stopped and run from **Start**.
//!   A row's ▶ (or Space) previews the sound and shows its card; leaving the browser stops it.
//! - A failed open or save changes nothing in the editor.

use crate::filebrowser::{self, Mode, Purpose};
use crate::kit::g4::{self, Sev, Size};
use crate::kit::{self, Ic, Tip, Tone};
use crate::sound_preview::ClipLook;
use crate::style::{Role, Style};
use crate::wheel::OwnedScroll;
use egui::{pos2, vec2, Rect, Sense};
use kabl_core::sound_ref::{SoundRef, SOUND_KIND};
use kabl_core::{Op, PatchLog, PatchState, PortRef};
use kabl_engine::patch_engine::{Command, MAX_PREVIEW_NOTES, MAX_PREVIEW_SECS};
use kabl_modules::builtins::Transport;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::library::{Entry, LibError, Library, Meta, Origin, CATEGORIES, SHELVES};
use crate::{PatchEditor, UiState};

/// The Sounds scene: library column, selected-sound column.
const NAV_W: f32 = 230.0;
const DETAIL_W: f32 = 320.0;
/// The list column stops growing here; the detail column takes the rest.
const LIST_MAX_W: f32 = 760.0;
/// Sounds whose macros are read from disk per frame while the list fills in.
const MACROS_PER_FRAME: usize = 8;
pub const INIT_ID: &str = "factory:init-keyboard";

/// Where the open patch lives.
#[derive(Debug, Clone, PartialEq)]
pub enum DocOrigin {
    /// Not saved anywhere yet (a new sound, the built-in start patch).
    New,
    /// A library sound, by id.
    Library(String),
    /// A patch folder opened by path (`--patch`, the advanced folder field).
    Folder(String),
}

/// The open document: what Save writes and what "unsaved" compares against.
#[derive(Debug, Clone)]
pub struct Doc {
    pub name: String,
    pub origin: DocOrigin,
    /// Category, tags and description carried into a Save As.
    pub meta: Meta,
    pub saved: PatchState,
}

impl Doc {
    pub fn new(name: &str, origin: DocOrigin, state: &PatchState) -> Doc {
        let (keys, sequence) = Meta::play_of(state);
        Doc {
            name: name.to_string(),
            origin,
            meta: Meta {
                keys,
                sequence,
                ..Meta::default()
            },
            saved: state.clone(),
        }
    }
}

/// What waits for the unsaved-changes question.
#[derive(Debug, Clone, PartialEq)]
pub enum Pending {
    Open(String),
    OpenFolder(String),
    New,
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    Unsaved {
        then: Pending,
        error: Option<String>,
    },
    SaveAs {
        name: String,
        category: String,
        tags: String,
        /// The user sound that has the name tried last (id, that name), offered for
        /// replacement only while the name field still says that name.
        taken: Option<(String, String)>,
        then: Option<Pending>,
        error: Option<String>,
    },
    Rename {
        id: String,
        name: String,
        error: Option<String>,
    },
    /// Restore the comparison reference over the whole current patch (`compare.rs`).
    Restore,
    /// "This patch contains custom code modules": Open runs `then`, which reads the patch again
    /// now that the answer is remembered; Cancel drops it.
    CodeNotice {
        entries: Vec<crate::code_notice::CodeEntry>,
        then: Pending,
    },
    /// Rename the user composite definition `id` (its display name; the id stays).
    RenameComposite {
        id: String,
        name: String,
        error: Option<String>,
    },
    /// Delete the user composite definition `id` (all its versions) after a confirmation.
    DeleteComposite {
        id: String,
        name: String,
        error: Option<String>,
    },
    /// Delete a user sound and everything using it: the ids in the order they go
    /// ([`Library::delete_order`]), the sound itself last. `open_deleted`: a try that failed
    /// half way already deleted the open patch's file.
    DeleteSound {
        order: Vec<String>,
        error: Option<String>,
        open_deleted: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Favorites,
    Recent,
    Factory,
    User,
    /// The composite library (factory, then Your composites) instead of sounds.
    Composites,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chord {
    Single,
    Major,
    Minor,
}

impl Chord {
    fn intervals(self) -> &'static [u8] {
        match self {
            Chord::Single => &[0],
            Chord::Major => &[0, 4, 7],
            Chord::Minor => &[0, 3, 7],
        }
    }
    fn label(self) -> &'static str {
        match self {
            Chord::Single => "Note",
            Chord::Major => "Major",
            Chord::Minor => "Minor",
        }
    }
}

/// Audition settings (view state, not saved).
#[derive(Debug, Clone)]
pub struct Audition {
    pub note: u8,
    pub chord: Chord,
    pub velocity: u8,
    pub secs: f32,
}

impl Default for Audition {
    fn default() -> Self {
        Audition {
            note: 60,
            chord: Chord::Single,
            velocity: 90,
            secs: 1.5,
        }
    }
}

impl Audition {
    pub fn notes(&self) -> Vec<u8> {
        self.chord
            .intervals()
            .iter()
            .map(|i| self.note.saturating_add(*i).min(127))
            .collect()
    }

    pub fn command(&self, sample_rate: f32) -> Command {
        let mut notes = [0u8; MAX_PREVIEW_NOTES];
        let n = self.notes();
        notes[..n.len()].copy_from_slice(&n);
        Command::Preview {
            notes,
            count: n.len() as u8,
            velocity: self.velocity,
            blocks: (self.secs.min(MAX_PREVIEW_SECS) * sample_rate
                / kabl_engine::graph::BLOCK as f32)
                .ceil() as u32,
        }
    }
}

pub fn note_name(n: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!("{}{}", NAMES[n as usize % 12], n as i32 / 12 - 1)
}

/// Browser view state. Never saved with a patch, never undone.
pub struct Browser {
    pub query: String,
    pub filter: Filter,
    pub category: Option<String>,
    pub selected: Option<String>,
    pub audition: Audition,
    pub dialog: Option<Dialog>,
    /// What the open delete prompt can't delete or see (composites that use a listed sound,
    /// unreadable files), one line each. Read from disk with the prompt's list, not each frame.
    delete_notes: Vec<String>,
    /// A preview was started and may still sound (egui time it ends).
    pub preview_until: Option<f64>,
    /// Rendered sound previews and their player (the Sounds scene's play buttons).
    pub clips: crate::sound_preview::Previews,
    pub folder: String,
    /// The advanced patch-folder disclosure is open.
    pub folder_open: bool,
    /// The window had focus last frame.
    focused: bool,
    /// The standalone app runs file operations on one owned worker. Library-only tests use
    /// the synchronous path so their observable calls remain deterministic.
    pub async_io: bool,
    /// Deterministic worker delay for recovery tests.
    pub io_delay_ms: u64,
    io: Option<IoTask>,
    /// Macro names and positions per sound id, read from the sound's files on first sight.
    macros: HashMap<String, Vec<(String, f32)>>,
    /// The composite library as last read; `None` reads it again (opening the section,
    /// publish, rename, delete).
    pub composites: Option<crate::composites::Shelf>,
    /// The selected composite definition id, or an unreadable file's path.
    pub composite: Option<String>,
    /// The version picked for the selected composite; `None` is the newest.
    pub composite_version: Option<u32>,
}

#[derive(Clone)]
enum IoRequest {
    Perform(Pending),
    Save(Option<Pending>),
    SaveAs {
        name: String,
        category: String,
        tags: String,
        replace: Option<String>,
        then: Option<Pending>,
    },
    SaveFolder(String),
}

struct IoTask {
    handle: std::thread::JoinHandle<IoDone>,
    before: PatchState,
    origin: Option<DocOrigin>,
    request: IoRequest,
    /// The `seq` of the log entry of the re-stamp that preceded this task, if one was applied.
    restamped: Option<u64>,
}

struct IoDone {
    library: Option<Library>,
    doc: Option<Doc>,
    log: Option<PatchLog>,
    /// The code scope of the song the open produced (see `UiState::open_scope`).
    open_scope: Option<kabl_modules::code::CodeScope>,
    load_stopped: bool,
    selected: Option<String>,
    message: Option<String>,
    error: Option<(Option<(String, String)>, String)>,
    /// A dialog the worker wants shown (the custom-code notice).
    dialog: Option<Dialog>,
}

impl Drop for Browser {
    fn drop(&mut self) {
        if let Some(task) = self.io.take() {
            // An in-flight transactional write must not be detached at shutdown.
            let _ = task.handle.join();
        }
    }
}

impl Default for Browser {
    fn default() -> Self {
        Browser {
            query: String::new(),
            filter: Filter::Factory,
            category: None,
            selected: None,
            audition: Audition::default(),
            dialog: None,
            delete_notes: Vec::new(),
            preview_until: None,
            clips: Default::default(),
            folder: "my-patch".into(),
            folder_open: false,
            focused: true,
            async_io: false,
            io_delay_ms: 0,
            io: None,
            macros: HashMap::new(),
            composites: None,
            composite: None,
            composite_version: None,
        }
    }
}

/// Opens the Sounds scene on its Composites section, read afresh.
pub fn show_composites(ui: &mut UiState) {
    ui.browser_open = true;
    ui.browser.filter = Filter::Composites;
    ui.browser.composites = None;
}

/// The composite library: the factory bank and `<user root>/composites`, read when not cached.
pub fn composite_shelf(ui: &mut UiState) -> &crate::composites::Shelf {
    let root = user_root(ui);
    ui.browser.composites.get_or_insert_with(|| {
        crate::composites::shelf(crate::composites::find_factory_bank().as_deref(), &root)
    })
}

/// The user library root, where publish puts composites.
fn user_root(ui: &UiState) -> std::path::PathBuf {
    ui.library
        .as_ref()
        .map_or_else(crate::library::default_user_root, |l| l.user_root.clone())
}

/// Why Insert is unavailable, if it is.
pub fn insert_blocked(ui: &UiState) -> Option<&'static str> {
    if ui.doc.is_none() {
        Some("Open or start a sound first: a composite goes into the open patch.")
    } else if io_busy(ui) {
        Some("Wait for the sound being read or saved.")
    } else {
        None
    }
}

/// Inserts `version` of library definition `id` into the open patch (`composites::insert`),
/// then shows the rack with the new instance selected.
pub fn insert_composite(
    editor: &mut PatchEditor,
    ui: &mut UiState,
    id: &str,
    version: u32,
) -> Result<kabl_core::CompositeId, String> {
    if let Some(why) = insert_blocked(ui) {
        return Err(why.into());
    }
    let path = composite_shelf(ui)
        .defs
        .iter()
        .find(|d| d.id == id)
        .and_then(|d| d.versions.iter().find(|v| v.0 == version))
        .map(|v| v.1.clone())
        .ok_or_else(|| format!("{id} v{version} is no longer in the library"))?;
    let entry = crate::composites::FactoryEntry {
        path,
        definition: kabl_core::Definition {
            id: id.into(),
            version,
        },
    };
    let cid = crate::composites::read_factory(&entry)
        .and_then(|pkg| crate::composites::insert(editor, &pkg))?;
    ui.browser_open = false;
    ui.perform_open = false;
    ui.selected_module = None;
    ui.selected_composite = Some(cid);
    message(
        ui,
        format!("Inserted {id} v{version} as instance {}; it keeps this version when the library changes.", crate::names::composite_title(editor.state(), cid)),
    );
    Ok(cid)
}

/// Why "Add as part" is unavailable for library entry `e`, if it is.
pub fn part_blocked(ui: &UiState, e: &Entry) -> Option<&'static str> {
    insert_blocked(ui).or(if ui.scope.is_some() {
        Some("Leave the composite to add a part")
    } else if e.meta.sequence {
        Some("Loops and pieces can't be parts")
    } else if !crate::library::link(&e.id).is_some_and(|l| l.supported) {
        Some("This Sound uses code or tables, so it can't be a part yet")
    } else {
        None
    })
}

/// Adds library Sound `id` to the open patch as a part: a `sound` module that refers to the
/// Sound (not a copy), at the end of the first row, its Out cabled where it can be heard. One
/// undo step. Then shows the rack with the part selected.
pub fn add_part(
    editor: &mut PatchEditor,
    ui: &mut UiState,
    id: &str,
) -> Result<kabl_core::ModuleId, String> {
    let entry = ui
        .library
        .as_ref()
        .and_then(|l| l.get(id).cloned())
        .ok_or_else(|| format!("{id} is no longer in the library"))?;
    if let Some(why) = part_blocked(ui, &entry) {
        return Err(why.into());
    }
    let linked = crate::library::link(id).ok_or_else(|| format!("{id} could not be read"))?;
    let (part, cable) = editor.reserved_ids();
    let to = part_output(editor.state());
    let mut ops = vec![
        Op::AddModule {
            id: part,
            kind: SOUND_KIND.into(),
            pos: crate::end_of_first_row(editor, ui),
        },
        Op::SetSound {
            id: part,
            value: Some(SoundRef {
                preset: id.into(),
                hash: linked.hash.clone(),
                name: linked.name.clone(),
            }),
        },
    ];
    if let Some(to) = to.clone() {
        ops.push(Op::Connect {
            id: cable,
            from: PortRef::Module {
                id: part,
                port: "out".into(),
            },
            to,
        });
    }
    editor.edit(ops);
    ui.browser_open = false;
    ui.perform_open = false;
    ui.selected_composite = None;
    ui.selected_module = Some(part);
    ui.reveal = Some(part);
    let name = crate::names::rack_title(editor.state(), part);
    message(
        ui,
        match to {
            Some(_) => {
                format!("Added {name} as a part; the keyboard plays the selected part.")
            }
            None => format!("Added {name}; cable its Out to hear it."),
        },
    );
    Ok(part)
}

/// Why Make local is unavailable, if it is: only while a file is read or saved. Unlike
/// [`insert_blocked`] it needs no open document, so it works in the plugin (piece "Untitled").
pub fn make_local_blocked(ui: &UiState) -> Option<&'static str> {
    io_busy(ui).then_some("Wait for the sound being read or saved.")
}

/// The name of a local copy of Sound `sound` made in piece `piece`: "<Sound> (<Piece>)", then
/// " 2", " 3" while `taken` says the name is in use. A copy's own suffix is dropped first, so a
/// copy of "Afterglow (Balcony)" is "Afterglow (Balcony) 2", not nested. The piece is shortened
/// with "…" to keep the name within [`crate::library::MAX_NAME`].
pub fn local_name(sound: &str, piece: &str, taken: impl Fn(&str) -> bool) -> String {
    let piece = match piece.trim() {
        "" => "Untitled",
        p => p,
    };
    let mut base = sound.trim();
    // The piece part of an earlier copy may have been cut with "…" to fit, so a prefix of the
    // piece followed by "…" counts as the piece too.
    let is_piece = |p: &str| {
        p == piece
            || p.strip_suffix('…')
                .is_some_and(|c| !c.is_empty() && piece.starts_with(c))
    };
    for (i, _) in base.rmatch_indices(" (") {
        let mut tail = &base[i + 2..];
        if let Some((head, n)) = tail.rsplit_once(' ') {
            if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && head.ends_with(')') {
                tail = head;
            }
        }
        if tail.strip_suffix(')').is_some_and(is_piece) {
            base = &base[..i];
            break;
        }
    }
    (1..)
        .map(|n| {
            let tail = if n == 1 {
                String::new()
            } else {
                format!(" {n}")
            };
            fit_local_name(base, piece, &tail)
        })
        .find(|name| !taken(name))
        .expect("some number is free")
}

/// "<base> (<piece>)<tail>" in at most `MAX_NAME` characters: the piece is cut first, then the
/// base, each ending in "…"; the parentheses and the tail stay.
fn fit_local_name(base: &str, piece: &str, tail: &str) -> String {
    let max = crate::library::MAX_NAME;
    let len = |s: &str| s.chars().count();
    let cut = |s: &str, n: usize| {
        let kept: String = s.chars().take(n.saturating_sub(1)).collect();
        format!("{}…", kept.trim_end())
    };
    if len(base) + len(piece) + 3 + len(tail) <= max {
        return format!("{base} ({piece}){tail}");
    }
    let room = max.saturating_sub(len(base) + 3 + len(tail));
    if room >= 2 {
        return format!("{base} ({}){tail}", cut(piece, room));
    }
    let base = cut(base, max.saturating_sub(4 + len(tail)));
    format!("{base} (…){tail}")
}

/// Copies part `id`'s Sound to a user Sound named by [`local_name`] after the open piece, and
/// points the part at the copy in one undo step. Undo points it back at the library Sound and
/// keeps the copy. A refusal or a failed copy changes nothing.
pub fn make_local(
    editor: &mut PatchEditor,
    ui: &mut UiState,
    id: kabl_core::ModuleId,
) -> Result<String, String> {
    if let Some(why) = make_local_blocked(ui) {
        return Err(why.into());
    }
    let state = editor.state();
    let r = state
        .sounds
        .get(&id)
        .filter(|_| state.modules.get(&id).is_some_and(|m| m.kind == SOUND_KIND))
        .cloned()
        .ok_or("This module doesn't refer to a Sound")?;
    let linked = crate::library::link(&r.preset)
        .filter(|l| l.supported)
        .ok_or_else(|| format!("\"{}\" can't be found or played as a part", r.name))?;
    let piece = ui.doc.as_ref().map_or("", |d| d.name.as_str()).to_string();
    let lib = ui
        .library
        .as_mut()
        .ok_or("the sound library isn't available")?;
    let failed = |e: String| format!("Couldn't make a local copy: {e}");
    let path = crate::library::linker()
        .path(&r.preset)
        .ok_or_else(|| failed(format!("\"{}\" is no longer on disk", r.name)))?;
    let log = if path.is_file() {
        kabl_core::format::load_kabl_full(&path).map(|(log, _, _)| log)
    } else {
        kabl_core::format::load(&path)
    }
    .map_err(|e| failed(format!("{e:?}")))?;
    let mut meta = lib
        .get(&r.preset)
        .map(|e| e.meta.clone())
        .unwrap_or_default();
    meta.name = local_name(&linked.name, &piece, |n| lib.user_named(n, None).is_some());
    let name = meta.name.clone();
    let copy = lib
        .save(&log, meta, None)
        .map_err(|e| failed(e.to_string()))?;
    let found = crate::library::link(&copy)
        .ok_or_else(|| format!("Saved \"{name}\" but this part can't find it"))?;
    editor.edit(vec![Op::SetSound {
        id,
        value: Some(SoundRef {
            preset: copy.clone(),
            hash: found.hash.clone(),
            name: found.name.clone(),
        }),
    }]);
    message(ui, format!("Made \"{name}\"; this part follows it now."));
    Ok(copy)
}

/// Re-stamps every part whose Sound changed ([`crate::part_card::changed`]), so the saved
/// piece keeps the Sounds as they are now.
pub fn restamp_ops(state: &PatchState) -> Vec<Op> {
    state
        .sounds
        .keys()
        .filter_map(|&id| crate::part_card::restamp(state, id))
        .collect()
}

/// Applies [`restamp_ops`] as one undo step, right before a save writes the piece. Says
/// whether a step was applied, so a failed save can take exactly that step back.
fn restamp(editor: &mut PatchEditor) -> bool {
    let ops = restamp_ops(editor.state());
    let stale = !ops.is_empty();
    editor.edit(ops);
    stale
}

/// Takes back a re-stamp whose save failed at once (a synchronous save): it is still the
/// newest step.
fn unstamp_now(editor: &mut PatchEditor, applied: bool) {
    if applied {
        editor.cancel_gesture();
    }
}

/// Takes back the step [`restamp`] applied when the save it prepared failed, leaving the
/// piece, its history and its Changed marks as they were. `stamped` is the `seq` of the
/// re-stamp's log entry: if an edit made while an async save ran (even after an undo of the
/// re-stamp) is the newest step instead, the re-stamp stays (the piece is modified anyway and
/// the next save re-stamps again).
fn unstamp_async(editor: &mut PatchEditor, stamped: Option<u64>) {
    let newest = editor.log().entries().last().map(|e| e.seq);
    if stamped.is_some() && newest == stamped && !editor.can_redo() {
        editor.cancel_gesture();
    }
}

/// Where a new part's Out goes: the `in` of the lowest-id `out` module when it is free, else
/// the first free input of a `mixer` that feeds that `in`, else nowhere.
fn part_output(p: &PatchState) -> Option<PortRef> {
    let jack = |id, port: &str| PortRef::Module {
        id,
        port: port.into(),
    };
    let free = |to: &PortRef| !p.cables.values().any(|c| &c.to == to);
    let out = p.modules.iter().find(|(_, m)| m.kind == "out")?.0;
    let main = jack(*out, "in");
    if free(&main) {
        return Some(main);
    }
    let feeder = &p.cables.values().find(|c| c.to == main)?.from;
    let PortRef::Module { id: mixer, port } = feeder else {
        return None;
    };
    if port != "out" || p.modules.get(mixer)?.kind != "mixer" {
        return None;
    }
    ["in1", "in2", "in3", "in4"]
        .into_iter()
        .map(|j| jack(*mixer, j))
        .find(free)
}

pub fn io_busy(ui: &UiState) -> bool {
    ui.browser.io.is_some()
}

/// `restamped`: the caller just applied a re-stamp step that [`poll_io`] takes back if the
/// worker reports a failed save.
fn start_io(editor: &PatchEditor, ui: &mut UiState, request: IoRequest, restamped: bool) {
    let restamped = restamped
        .then(|| editor.log().entries().last().map(|e| e.seq))
        .flatten();
    if io_busy(ui) {
        message(ui, "finish the current file operation first".into());
        return;
    }
    let before = editor.state().clone();
    let origin = ui.doc.as_ref().map(|d| d.origin.clone());
    let log = editor.log().clone();
    let library = ui.library.clone();
    let doc = ui.doc.clone();
    let work = request.clone();
    let delay = ui.browser.io_delay_ms.min(5000);
    let handle = std::thread::Builder::new()
        .name("kabl-document-io".into())
        .spawn(move || {
            if delay > 0 {
                std::thread::sleep(std::time::Duration::from_millis(delay));
            }
            let mut scratch = UiState {
                library,
                doc,
                ..UiState::default()
            };
            let mut scratch_editor = PatchEditor::from_log(log);
            let mut error = None;
            match work {
                IoRequest::Perform(p) => perform(&mut scratch_editor, &mut scratch, p),
                IoRequest::Save(_) => {
                    error = save(&mut scratch_editor, &mut scratch, None).map(|e| (None, e));
                }
                IoRequest::SaveAs {
                    name,
                    category,
                    tags,
                    replace,
                    ..
                } => {
                    error = save_as(
                        &mut scratch_editor,
                        &mut scratch,
                        &name,
                        &category,
                        &tags,
                        replace,
                        None,
                    )
                    .err();
                }
                IoRequest::SaveFolder(path) => {
                    match crate::library::save_patch(
                        std::path::Path::new(&path),
                        scratch_editor.log(),
                    ) {
                        Ok(target) => {
                            let t = target.to_string_lossy().into_owned();
                            scratch.doc = Some(Doc::new(
                                &patch_name(&target),
                                DocOrigin::Folder(t.clone()),
                                scratch_editor.state(),
                            ));
                            message(&mut scratch, format!("saved to {t}"));
                        }
                        Err(e) => {
                            let text = save_failed(&e);
                            message(&mut scratch, text.clone());
                            error = Some((None, text));
                        }
                    }
                }
            }
            IoDone {
                library: scratch.library,
                doc: scratch.doc,
                log: scratch.loaded.then(|| scratch_editor.log().clone()),
                open_scope: scratch.open_scope.take(),
                load_stopped: scratch.load_stopped,
                selected: scratch.browser.selected.take(),
                message: scratch.last_message,
                error,
                dialog: scratch.browser.dialog.take(),
            }
        })
        .expect("spawn one document I/O worker");
    ui.browser.io = Some(IoTask {
        handle,
        before,
        origin,
        request,
        restamped,
    });
    message(
        ui,
        "file operation in progress; editing remains available".into(),
    );
}

/// Reconcile one finished transaction without blocking the editor or the CC pump on I/O.
/// A load never replaces an edit accepted while the worker was reading its patch.
pub fn poll_io(editor: &mut PatchEditor, ui: &mut UiState) {
    if !ui
        .browser
        .io
        .as_ref()
        .is_some_and(|t| t.handle.is_finished())
    {
        return;
    }
    let task = ui.browser.io.take().unwrap();
    let Ok(done) = task.handle.join() else {
        unstamp_async(editor, task.restamped);
        message(ui, "file operation failed; working patch kept".into());
        return;
    };
    if done.error.is_some() {
        unstamp_async(editor, task.restamped);
    }
    let same_doc = ui.doc.as_ref().map(|d| &d.origin) == task.origin.as_ref();
    match task.request {
        IoRequest::Perform(p) => {
            if let Some(log) = done.log {
                if same_doc && editor.state() == &task.before {
                    replace_patch(editor, ui, log);
                    ui.doc = done.doc;
                    ui.open_scope = done.open_scope;
                    ui.load_stopped = done.load_stopped;
                    ui.library = done.library;
                    ui.last_message = done.message;
                } else {
                    message(
                        ui,
                        "the patch changed while loading; confirm the new open".into(),
                    );
                    request(editor, ui, p);
                }
            } else {
                ui.last_message = done.message;
                // A failed open can still change the library (a declined code answer cleared).
                ui.library = done.library;
                if let Some(d @ Dialog::CodeNotice { .. }) = done.dialog {
                    ui.browser.dialog = Some(d);
                }
            }
        }
        IoRequest::Save(then) => {
            if let Some((_, e)) = done.error {
                if let Some(p) = then {
                    ui.browser.dialog = Some(Dialog::Unsaved {
                        then: p,
                        error: Some(e),
                    });
                } else {
                    message(ui, e);
                }
            } else if same_doc {
                ui.library = done.library;
                ui.doc = done.doc;
                ui.last_message = done.message;
                if let Some(p) = then {
                    request(editor, ui, p);
                }
            }
        }
        IoRequest::SaveAs {
            name,
            category,
            tags,
            then,
            ..
        } => {
            if let Some((taken, e)) = done.error {
                ui.browser.dialog = Some(Dialog::SaveAs {
                    name,
                    category,
                    tags,
                    taken,
                    then,
                    error: Some(e),
                });
            } else if same_doc {
                ui.library = done.library;
                ui.doc = done.doc;
                ui.browser.query.clear();
                ui.browser.category = None;
                ui.browser.selected = done.selected;
                ui.last_message = done.message;
                if let Some(p) = then {
                    request(editor, ui, p);
                }
            }
        }
        IoRequest::SaveFolder(_) => {
            if done.error.is_none() && same_doc {
                if let (Some(DocOrigin::Folder(p)), Some(l)) =
                    (done.doc.as_ref().map(|d| &d.origin), ui.library.as_mut())
                {
                    let _ = l.touch_patch(std::path::Path::new(p));
                }
                ui.doc = done.doc;
            }
            ui.last_message = done.message;
        }
    }
}

pub fn is_modified(editor: &PatchEditor, ui: &UiState) -> bool {
    ui.doc.as_ref().is_some_and(|d| &d.saved != editor.state())
}

/// Clears everything tied to the old patch and installs `log` as a fresh graph. Runtime
/// state (transport, launches, notes) does not carry into the new sound.
pub fn replace_patch(editor: &mut PatchEditor, ui: &mut UiState, log: PatchLog) {
    ui.launches.push(Command::PreviewStop);
    ui.browser.preview_until = None;
    ui.browser.clips.stop();
    *editor = PatchEditor::from_log(log);
    if editor
        .state()
        .modules
        .keys()
        .any(|&id| editor.state().label(id, "guide").is_some())
    {
        ui.perform_open = true;
    }
    // A Load replaces a live patch; the audio host only rebuilds on `take_dirty`.
    editor.mark_dirty();
    ui.loaded = true;
    ui.delay_status.clear();
    ui.seq_banks.clear();
    ui.seq_steps.clear();
    ui.clock_running.clear();
    ui.clock_pos.clear();
    ui.lfo_status.clear();
    ui.edit_bank.clear();
    ui.edit_page.clear();
    ui.page_pinned.clear();
    ui.selected_module = None;
    ui.inspected = None;
    ui.selected_route = None;
    ui.pending_output = None;
    ui.choose = None;
    ui.learn = None;
    ui.takeover.clear();
    ui.cue_active.clear();
    ui.cue_back.clear();
}

/// Asks before `p` replaces unsaved work; runs it at once when nothing is unsaved.
pub fn request(editor: &mut PatchEditor, ui: &mut UiState, p: Pending) {
    if io_busy(ui) {
        message(ui, "finish the current file operation first".into());
        return;
    }
    if is_modified(editor, ui) {
        ui.browser.dialog = Some(Dialog::Unsaved {
            then: p,
            error: None,
        });
    } else {
        perform(editor, ui, p);
    }
}

/// A library id's kind for the log: the factory id, or just "user" (user ids carry names
/// the user typed, which the log does not record).
fn origin_kind(id: &str) -> &str {
    if id.starts_with("factory:") {
        id
    } else {
        "user"
    }
}

fn doc_kind(o: &DocOrigin) -> &str {
    match o {
        DocOrigin::New => "new",
        DocOrigin::Library(id) => origin_kind(id),
        DocOrigin::Folder(_) => "folder",
    }
}

fn message(ui: &mut UiState, text: String) {
    ui.last_message = Some(text);
}

/// Does `p` without asking. A failure leaves the editor as it was and says why.
pub fn perform(editor: &mut PatchEditor, ui: &mut UiState, p: Pending) {
    if ui.browser.async_io && p != Pending::Quit {
        start_io(editor, ui, IoRequest::Perform(p), false);
        return;
    }
    match p {
        Pending::Quit => ui.quit_now = true,
        Pending::Open(id) => {
            let Some(lib) = ui.library.as_mut() else {
                return;
            };
            match lib.read_for_open(&id) {
                Ok((log, scope)) => {
                    ui.open_scope = Some(scope);
                    let e = lib.get(&id).cloned();
                    let note = lib.touch(&id);
                    let Some(e) = e else { return };
                    replace_patch(editor, ui, log);
                    log::info!(target: "doc", "open ok origin={} editor={}", origin_kind(&id), editor.instance());
                    ui.load_stopped = Meta::play_of(editor.state()).1;
                    ui.doc = Some(Doc {
                        name: e.meta.name.clone(),
                        origin: DocOrigin::Library(id),
                        meta: e.meta.clone(),
                        saved: editor.state().clone(),
                    });
                    message(
                        ui,
                        note.unwrap_or_else(|| {
                            format!(
                                "opened \"{}\"{}",
                                e.meta.name,
                                if e.meta.sequence {
                                    " (stopped: press Start)"
                                } else {
                                    ""
                                }
                            )
                        }),
                    );
                    stand_in_warning(editor, ui);
                }
                Err(LibError::CodeNotice(entries)) => {
                    ui.browser.dialog = Some(Dialog::CodeNotice {
                        entries,
                        then: Pending::Open(id),
                    });
                }
                Err(LibError::CodeDeclined(entries)) => {
                    let note = lib.forget_code_trust(&entries);
                    message(
                        ui,
                        note.unwrap_or_else(|| LibError::CodeDeclined(entries).to_string()),
                    );
                }
                Err(err) => {
                    log::warn!(target: "doc", "open failed origin={} error={}; working patch kept", origin_kind(&id), err.log_text());
                    message(
                        ui,
                        format!("couldn't open: {err}. Your sound is unchanged."),
                    )
                }
            }
        }
        Pending::OpenFolder(path) => {
            let trust = ui
                .library
                .as_ref()
                .map(|l| l.prefs.code_trust.clone())
                .unwrap_or_default();
            match crate::library::read_patch_scoped(std::path::Path::new(&path), &trust) {
                Ok((log, declined, scope)) => {
                    ui.open_scope = Some(scope);
                    if !declined.is_empty() {
                        // Opened with stand-ins; the next open asks again.
                        if let Some(l) = ui.library.as_mut() {
                            l.forget_code_trust(&declined);
                        }
                    }
                    replace_patch(editor, ui, log);
                    log::info!(target: "doc", "open ok origin=folder editor={}", editor.instance());
                    let name = patch_name(std::path::Path::new(&path));
                    ui.doc = Some(Doc::new(
                        &name,
                        DocOrigin::Folder(path.clone()),
                        editor.state(),
                    ));
                    message(ui, format!("loaded {path}"));
                    stand_in_warning(editor, ui);
                }
                Err(LibError::CodeNotice(entries)) => {
                    ui.browser.dialog = Some(Dialog::CodeNotice {
                        entries,
                        then: Pending::OpenFolder(path),
                    });
                }
                Err(LibError::CodeDeclined(entries)) => {
                    let note = ui
                        .library
                        .as_mut()
                        .and_then(|l| l.forget_code_trust(&entries));
                    message(
                        ui,
                        note.unwrap_or_else(|| LibError::CodeDeclined(entries).to_string()),
                    );
                }
                Err(err) => message(ui, {
                    log::warn!(target: "doc", "open failed origin=folder error={}; working patch kept", err.log_text());
                    format!("load failed: {err}. Your sound is unchanged.")
                }),
            }
        }
        Pending::New => {
            ui.open_scope = Some(kabl_modules::code::CodeScope::new());
            let log = ui
                .library
                .as_ref()
                .and_then(|l| l.read(INIT_ID).ok())
                .unwrap_or_else(|| {
                    PatchEditor::seed_from(&kabl_standalone::default_patch())
                        .log()
                        .clone()
                });
            replace_patch(editor, ui, log);
            let mut doc = Doc::new("Untitled", DocOrigin::New, editor.state());
            doc.meta.category = "Basic".into();
            ui.doc = Some(doc);
            log::info!(target: "doc", "new editor={}", editor.instance());
            message(ui, "new sound from Init Keyboard".into());
        }
    }
}

/// Save to where the document lives, or ask for a name (factory, new). `then` runs after a
/// successful save. Returns an error message when the save failed (the dialog shows it).
pub fn save(editor: &mut PatchEditor, ui: &mut UiState, then: Option<Pending>) -> Option<String> {
    let doc = ui.doc.clone()?;
    let writable = match &doc.origin {
        DocOrigin::Library(id) => ui
            .library
            .as_ref()
            .and_then(|l| l.get(id))
            .is_some_and(|e| e.origin == Origin::User),
        DocOrigin::Folder(path) => !ui
            .library
            .as_ref()
            .is_some_and(|l| l.is_factory_path(std::path::Path::new(path))),
        DocOrigin::New => false,
    };
    let stamped = writable && !io_busy(ui) && restamp(editor);
    if ui.browser.async_io {
        if writable {
            start_io(editor, ui, IoRequest::Save(then), stamped);
        } else {
            open_save_as(ui, then);
        }
        return None;
    }
    // Where a patch file went when the save wrote a `.kabl` (a legacy folder saves beside it).
    let mut moved: Option<String> = None;
    let result = match &doc.origin {
        DocOrigin::Library(id)
            if ui
                .library
                .as_ref()
                .and_then(|l| l.get(id))
                .is_some_and(|e| e.origin == Origin::User) =>
        {
            // The sound keeps its library name and metadata; only the patch is new.
            let lib = ui.library.as_mut().unwrap();
            let meta = lib.get(id).unwrap().meta.clone();
            lib.save(editor.log(), meta, Some(id)).map(|_| ())
        }
        DocOrigin::Folder(path)
            if !ui
                .library
                .as_ref()
                .is_some_and(|l| l.is_factory_path(std::path::Path::new(path))) =>
        {
            crate::library::save_patch(std::path::Path::new(path), editor.log()).map(|t| {
                moved = Some(t.to_string_lossy().into_owned());
            })
        }
        _ => {
            open_save_as(ui, then);
            return None;
        }
    };
    match result {
        Ok(()) => {
            // The library's name for the sound is the one on disk (an outside edit may differ).
            let name = match &doc.origin {
                DocOrigin::Library(id) => ui
                    .library
                    .as_ref()
                    .and_then(|l| l.get(id))
                    .map_or(doc.name.clone(), |e| e.meta.name.clone()),
                _ => doc.name.clone(),
            };
            if let Some(d) = ui.doc.as_mut() {
                d.saved = editor.state().clone();
                d.name = name.clone();
                if let Some(p) = &moved {
                    d.origin = DocOrigin::Folder(p.clone());
                    d.name = patch_name(std::path::Path::new(p));
                }
            }
            if let (Some(p), Some(l)) = (&moved, ui.library.as_mut()) {
                let _ = l.touch_patch(std::path::Path::new(p));
            }
            log::info!(target: "doc", "save ok origin={}", doc_kind(&doc.origin));
            message(ui, format!("saved \"{name}\""));
            if let Some(p) = then {
                perform(editor, ui, p);
            }
            None
        }
        Err(e) => {
            unstamp_now(editor, stamped);
            log::warn!(target: "doc", "save failed origin={} error={}; edits kept", doc_kind(&doc.origin), e.log_text());
            let text = save_failed(&e);
            message(ui, text.clone());
            Some(text)
        }
    }
}

/// What a failed save tells the user: the saved copy on disk is unchanged (every save path
/// restores it on failure) unless restoring itself failed.
/// Saves the patch to the folder `p` (not a factory sound), and says what happened.
fn save_to_folder(editor: &mut PatchEditor, ui_state: &mut UiState, p: String) {
    let path = std::path::Path::new(&p);
    let text = if ui_state
        .library
        .as_ref()
        .is_some_and(|l| l.is_factory_path(path))
    {
        "that folder is a factory sound: choose another folder, or Save As".into()
    } else if ui_state.browser.async_io {
        let stamped = !io_busy(ui_state) && restamp(editor);
        start_io(editor, ui_state, IoRequest::SaveFolder(p.clone()), stamped);
        "saving folder in background".into()
    } else {
        let stamped = restamp(editor);
        match crate::library::save_patch(path, editor.log()) {
            Ok(target) => {
                let t = target.to_string_lossy().into_owned();
                ui_state.doc = Some(Doc::new(
                    &patch_name(&target),
                    DocOrigin::Folder(t.clone()),
                    editor.state(),
                ));
                if let Some(l) = ui_state.library.as_mut() {
                    let _ = l.touch_patch(&target);
                }
                format!("saved to {t}")
            }
            Err(err) => {
                unstamp_now(editor, stamped);
                save_failed(&err)
            }
        }
    };
    message(ui_state, text);
}

/// The name a patch file or folder goes by: a `.kabl` file without the extension.
fn patch_name(p: &std::path::Path) -> String {
    let n = if crate::library::is_kabl_path(p) && p.is_file() {
        p.file_stem()
    } else {
        p.file_name()
    };
    n.map_or_else(
        || p.to_string_lossy().into_owned(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn save_failed(e: &LibError) -> String {
    match e {
        LibError::Interrupted(_) => format!("save failed: {e}. Your edits are still here."),
        _ => format!("save failed: {e}. Nothing was overwritten; your edits are still here."),
    }
}

fn open_save_as(ui: &mut UiState, then: Option<Pending>) {
    let (name, category, tags) = match &ui.doc {
        Some(d) => (
            match &d.origin {
                DocOrigin::Library(id) if id.starts_with("factory:") => format!("My {}", d.name),
                _ => d.name.clone(),
            },
            if d.meta.category.is_empty() {
                "Basic".into()
            } else {
                d.meta.category.clone()
            },
            d.meta.tags.join(", "),
        ),
        None => ("Untitled".into(), "Basic".into(), String::new()),
    };
    ui.browser.dialog = Some(Dialog::SaveAs {
        name,
        category,
        tags,
        taken: None,
        then,
        error: None,
    });
}

/// Save As with the dialog's fields. `replace`: the user agreed to overwrite that sound.
fn save_as(
    editor: &mut PatchEditor,
    ui: &mut UiState,
    name: &str,
    category: &str,
    tags: &str,
    replace: Option<String>,
    then: Option<Pending>,
) -> Result<(), (Option<(String, String)>, String)> {
    if ui.browser.async_io {
        let stamped = !io_busy(ui) && restamp(editor);
        start_io(
            editor,
            ui,
            IoRequest::SaveAs {
                name: name.into(),
                category: category.into(),
                tags: tags.into(),
                replace,
                then,
            },
            stamped,
        );
        return Ok(());
    }
    let Some(lib) = ui.library.as_mut() else {
        return Err((None, "the sound library isn't available".into()));
    };
    let stamped = restamp(editor);
    let meta = Meta {
        name: name.trim().to_string(),
        category: category.to_string(),
        tags: tags
            .split(',')
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect(),
        description: ui
            .doc
            .as_ref()
            .map(|d| d.meta.description.clone())
            .unwrap_or_default(),
        ..Meta::default()
    };
    match lib.save(editor.log(), meta, replace.as_deref()) {
        Ok(id) => {
            let e = lib.get(&id).cloned();
            if let Some(e) = e {
                ui.doc = Some(Doc {
                    name: e.meta.name.clone(),
                    origin: DocOrigin::Library(id.clone()),
                    meta: e.meta.clone(),
                    saved: editor.state().clone(),
                });
                // Show the new sound in the list, whatever was searched before.
                ui.browser.query.clear();
                ui.browser.category = None;
                ui.browser.selected = Some(id);
                log::info!(target: "doc", "save-as ok origin=user");
                message(ui, format!("saved \"{}\" in Your Sounds", e.meta.name));
            }
            if let Some(p) = then {
                perform(editor, ui, p);
            }
            Ok(())
        }
        Err(LibError::NameTaken(id)) => {
            unstamp_now(editor, stamped);
            Err((
                Some((id, name.trim().to_string())),
                format!("\"{}\" is already in Your Sounds.", name.trim()),
            ))
        }
        Err(e) => {
            unstamp_now(editor, stamped);
            log::warn!(target: "doc", "save-as failed error={}; edits kept", e.log_text());
            let text = save_failed(&e);
            message(ui, text.clone());
            Err((None, text))
        }
    }
}

fn hit(ui_state: &mut UiState, key: &str, r: &egui::Response) {
    ui_state.record(key.to_string(), r.rect);
}

/// Every frame, before drawing: focus loss stops a preview; Ctrl+S saves.
pub fn frame_input(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &egui::Ui) {
    if ui_state.doc.is_none() {
        ui_state.doc = Some(Doc::new("Untitled", DocOrigin::New, editor.state()));
    }
    let focused = ui.input(|i| i.focused);
    if ui_state.browser.focused && !focused && ui_state.browser.preview_until.is_some() {
        ui_state.launches.push(Command::PreviewStop);
        ui_state.browser.preview_until = None;
    }
    if (ui_state.browser.focused && !focused) || !ui_state.browser_open {
        ui_state.browser.clips.stop();
    }
    ui_state.browser.clips.poll();
    ui_state.browser.focused = focused;
    let now = ui.input(|i| i.time);
    if ui_state.browser.preview_until.is_some_and(|t| now > t) {
        ui_state.browser.preview_until = None;
    }
    if !io_busy(ui_state)
        && ui_state.browser.dialog.is_none()
        && ui.input_mut(|i| {
            i.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::S,
            ))
        })
    {
        save(editor, ui_state, None);
    }
}

/// The open sound as a dropdown: category kicker, name, unsaved dot, chevron. Its menu holds
/// Save and Save As.
pub fn doc_field(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui, st: &Style) {
    let modified = is_modified(editor, ui_state);
    let name = ui_state
        .doc
        .as_ref()
        .map_or("Untitled", |d| d.name.as_str())
        .to_string();
    let cat = ui_state
        .doc
        .as_ref()
        .map_or("", |d| d.meta.category.as_str())
        .to_uppercase();
    let factory = matches!(
        ui_state.doc.as_ref().map(|d| &d.origin),
        Some(DocOrigin::Library(id)) if id.starts_with("factory:")
    );
    let tip = if modified {
        format!("{name}: unsaved changes")
    } else if factory {
        format!("{name}: factory sound (Save makes your own copy)")
    } else {
        name.clone()
    };
    // Mockup: kicker mono 10 px, name 13 px medium.
    let kick = ui.painter().layout_no_wrap(
        cat,
        egui::FontId::new(10.0, egui::FontFamily::Monospace),
        st.roles.text3,
    );
    let nm_font = egui::FontId::new(13.0, crate::style::Font::SansMedium.family(st.fonts_ready));
    let nm = ui
        .painter()
        .layout_no_wrap(name, nm_font.clone(), st.roles.text);
    let pad = st.sp(2);
    let gap = st.sp(2);
    let dot = if modified { 3.0 * 2.0 + gap } else { 0.0 };
    let kick_w = if kick.size().x > 0.0 {
        kick.size().x + gap
    } else {
        0.0
    };
    let w = if ui.max_rect().width() >= 330.0 {
        210.0
    } else {
        170.0
    };
    let (rect, r) = ui.allocate_exact_size(vec2(w, st.metrics.control_h), Sense::click());
    let radius = st.shape_radius(st.slots.controls.field, rect.height());
    let hover = ui.ctx().animate_bool_with_time(
        r.id.with("hover"),
        r.hovered(),
        Style::secs(st.motion.hover),
    );
    let p = ui.painter();
    p.rect_filled(rect, radius, st.roles.surface);
    p.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(1.0, crate::style::mix(st.roles.line, st.roles.text3, hover)),
        egui::StrokeKind::Inside,
    );
    let cy = rect.center().y;
    let mut x = rect.left() + pad;
    if kick_w > 0.0 {
        p.galley(
            egui::pos2(x, cy - kick.size().y / 2.0),
            kick.clone(),
            st.roles.text3,
        );
        x += kick_w;
    }
    let max_name = rect.right() - 12.0 - gap - dot - st.sp(2) - x;
    let shown = if nm.size().x > max_name {
        let full = nm.job.text.clone();
        kit::fit_text(ui, st, &full, max_name)
    } else {
        nm.job.text.clone()
    };
    let nm = ui.painter().layout_no_wrap(shown, nm_font, st.roles.text);
    let nx = nm.size().x;
    ui.painter()
        .galley(egui::pos2(x, cy - nm.size().y / 2.0), nm, st.roles.text);
    x += nx + gap;
    if modified {
        ui.painter()
            .circle_filled(egui::pos2(x + 3.0, cy), 3.0, st.roles.accent);
    }
    kit::icon(
        ui.painter(),
        Ic::Down,
        egui::pos2(rect.right() - st.sp(2) - 5.0, cy),
        st.metrics.icon,
        st.roles.text2,
    );
    let r = r.tip(st, &tip);
    hit(ui_state, "doc-name", &r);
    ui_state.record("sound-menu".into(), r.rect);
    egui::Popup::menu(&r)
        .frame(kit::popover_frame(st))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .width(180.0)
        .show(|ui| {
            let busy = io_busy(ui_state);
            let s = kit::menu_item(ui, st, "Save", false);
            hit(ui_state, "save-menu", &s);
            if s.clicked() && !busy {
                save(editor, ui_state, None);
            }
            let a = kit::menu_item(ui, st, "Save As...", false);
            hit(ui_state, "save-as", &a);
            if a.clicked() {
                open_save_as(ui_state, None);
            }
            let o = kit::menu_item(ui, st, "Browse sounds", ui_state.browser_open);
            hit(ui_state, "browse-sounds", &o);
            if o.clicked() {
                ui_state.browser_open = true;
            }
        });
}

/// The primary Save button, at the right end of the toolbar: 13 px semibold, 28 px tall,
/// text width + 28 px (mockup metrics).
pub fn save_button(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    st: &Style,
) {
    let enabled = !io_busy(ui_state);
    let font = egui::FontId::new(
        13.0,
        crate::style::Font::SansSemibold.family(st.fonts_ready),
    );
    let g = ui
        .painter()
        .layout_no_wrap("Save".into(), font, st.roles.on_accent);
    let (rect, r) = ui.allocate_exact_size(
        vec2(g.size().x + 28.0, st.metrics.control_h),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover = ui.ctx().animate_bool_with_time(
        r.id.with("hover"),
        enabled && r.hovered(),
        Style::secs(st.motion.hover),
    );
    let fill = crate::style::mix(st.roles.accent, egui::Color32::BLACK, 0.10 * hover);
    let radius = st.shape_radius(st.slots.controls.button, rect.height());
    ui.painter().rect_filled(rect, radius, fill);
    ui.painter()
        .galley(rect.center() - g.size() / 2.0, g, st.roles.on_accent);
    let r = r.tip(st, "Ctrl+S");
    hit(ui_state, "save", &r);
    if r.clicked() && enabled {
        save(editor, ui_state, None);
    }
}

/// An entry's name with its kind, when it has one: "Rope Walk (Loop)".
fn name_and_kind(e: &Entry) -> String {
    match e.meta.kind() {
        Some(kind) => format!("{} ({kind})", e.meta.name),
        None => e.meta.name.clone(),
    }
}

/// The "Used by" list of the detail column: nothing at all for a Sound no patch refers to.
fn used_by(ui_state: &mut UiState, ui: &mut egui::Ui, st: &Style, id: &str) {
    const SHOWN: usize = 3;
    let mut uses: Vec<(String, String)> = ui_state
        .library
        .iter()
        .flat_map(|l| l.used_by(id))
        .map(|d| (d.id.clone(), name_and_kind(d)))
        .collect();
    if uses.is_empty() {
        return;
    }
    let rest: Vec<String> = uses
        .split_off(uses.len().min(SHOWN))
        .into_iter()
        .map(|(_, line)| line)
        .collect();
    kit::gap(ui, st, 1);
    kit::section(ui, st, "Used by");
    for (dependant, line) in uses {
        let r = kit::label_truncated(ui, st, Role::Caption, Tone::Text2, line);
        ui_state.record(format!("used-by:{dependant}"), r.rect);
    }
    if !rest.is_empty() {
        let more = format!("... {} more", rest.len());
        let r = kit::label_truncated(ui, st, Role::Caption, Tone::Text3, more)
            .tip(st, &rest.join("\n"));
        hit(ui_state, "used-by-more", &r);
    }
}

fn badge(ui: &mut egui::Ui, st: &Style, e: &Meta) {
    let (text, c) = match (e.keys, e.sequence) {
        (true, true) => ("Seq + Keys", st.sections.fx.base),
        (false, true) => ("Sequence", st.sections.timing.base),
        (true, false) => ("Keys", st.sections.osc.base),
        (false, false) => ("—", st.roles.text3),
    };
    kit::tag(ui, st, text, c);
}

/// The named macros of the sound file `dir`: (name, position 0..1). Empty when it has none.
fn macros_of(dir: &std::path::Path) -> Vec<(String, f32)> {
    let Ok(log) = kabl_core::format::load_kabl(dir) else {
        return Vec::new();
    };
    let state = log.state();
    let Some((&id, m)) = state.modules.iter().find(|(_, m)| m.kind == "macro") else {
        return Vec::new();
    };
    (1..=8)
        .filter_map(|k| {
            let key = format!("m{k}");
            let name = state.label(id, &format!("name.{key}"))?;
            Some((name.to_string(), m.params.get(&key).copied().unwrap_or(0.0)))
        })
        .collect()
}

/// The macros of `e`, loaded now when `budget` allows (a few sounds per frame, so a long list
/// never stalls one), else what is known so far.
fn macros_cached<'a>(b: &'a mut Browser, e: &Entry, budget: &mut usize) -> &'a [(String, f32)] {
    if !b.macros.contains_key(&e.id) && *budget > 0 {
        *budget -= 1;
        b.macros.insert(e.id.clone(), macros_of(&e.dir));
    }
    b.macros.get(&e.id).map_or(&[], |v| v.as_slice())
}

/// Column x positions of a list row: (name, macros, tags).
fn sound_cols(rect: Rect, st: &Style) -> [f32; 3] {
    let name = rect.left() + st.sp(3) + 4.0 + st.metrics.control_h / 2.0 + st.sp(1);
    let w = rect.right() - name;
    [name, name + w * 0.34, name + w * 0.72]
}

/// A read-only macro knob: skirt, accent value arc, pointer, name below.
fn macro_knob(ui: &mut egui::Ui, st: &Style, name: &str, v: f32, w: f32, compact: bool) {
    // The mockup's detail knobs: a disc of r 22 (18 compact) inside a 4 px accent arc.
    let r = if compact { 18.0 } else { 22.0 };
    let ring = r + 5.0;
    let h = 2.0 * ring + st.sp(4) + st.sp(1);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let c = pos2(rect.center().x, rect.top() + ring + 2.0);
    let v = v.clamp(0.0, 1.0);
    let at = |t: f32, rad: f32| {
        let a = (135.0 + 270.0 * t).to_radians();
        c + vec2(a.cos(), a.sin()) * rad
    };
    let arc =
        |t: f32| -> Vec<egui::Pos2> { (0..=32).map(|i| at(t * i as f32 / 32.0, ring)).collect() };
    let p = ui.painter();
    let track = egui::Stroke::new(4.0, st.roles.inset);
    p.add(egui::Shape::line(arc(1.0), track));
    if v > 0.0 {
        p.add(egui::Shape::line(
            arc(v),
            egui::Stroke::new(4.0, st.roles.accent),
        ));
    }
    p.circle_filled(c, r, st.roles.raised);
    p.circle_stroke(c, r, egui::Stroke::new(1.0, st.roles.line2));
    p.line_segment(
        [at(v, r * 0.3), at(v, r * 0.8)],
        egui::Stroke::new(2.2, st.roles.text),
    );
    p.text(
        pos2(rect.center().x, rect.bottom() - 1.0),
        egui::Align2::CENTER_BOTTOM,
        name,
        st.font(Role::Label),
        st.roles.text,
    );
}

/// What a row's play button shows.
#[derive(Clone, Copy, Default)]
struct PlayView {
    /// Sounding now: level bars in the button and a progress line.
    playing: bool,
    /// Asked, waiting for the clip to render.
    waiting: bool,
    /// The sound has no preview (it failed to render, or there is no output here).
    off: bool,
    /// Show a pause icon while playing (the detail pane) instead of level bars (the rows).
    pause: bool,
    level: f32,
    progress: f32,
}

/// The play button: a disc with a triangle, or level bars while it sounds. `now` is egui time,
/// for the waiting pulse.
fn play_button(ui: &egui::Ui, st: &Style, rect: Rect, v: PlayView, hovered: bool, now: f64) {
    let c = rect.center();
    let r = rect.height().min(rect.width()) / 2.0 - 1.0;
    let p = ui.painter();
    let fill = if v.playing {
        st.roles.accent
    } else if hovered && !v.off {
        st.roles.line
    } else {
        st.roles.raised
    };
    p.circle_filled(c, r, fill);
    if !v.playing {
        p.circle_stroke(c, r, egui::Stroke::new(1.0, st.roles.line2));
    }
    if v.playing && v.pause {
        for dx in [-0.3f32, 0.3] {
            let x = c.x + dx * r * 1.1;
            p.line_segment(
                [pos2(x, c.y - r * 0.4), pos2(x, c.y + r * 0.4)],
                egui::Stroke::new(2.6, st.roles.on_accent),
            );
        }
    } else if v.playing {
        // Three bars that follow the level, dark on the accent.
        for (k, w) in [0.55f32, 1.0, 0.75].into_iter().enumerate() {
            let h = (3.0 + (r * 1.1) * (v.level.sqrt() * w).clamp(0.0, 1.0)).min(r * 1.5);
            let x = c.x + (k as f32 - 1.0) * 4.0;
            p.line_segment(
                [pos2(x, c.y - h / 2.0), pos2(x, c.y + h / 2.0)],
                egui::Stroke::new(2.2, st.roles.on_accent),
            );
        }
    } else {
        let ink = if v.off {
            st.roles.text3
        } else if v.waiting {
            let k = (0.5 + 0.5 * (now * 6.0).sin()) as f32;
            st.roles.text.gamma_multiply(0.5 + 0.5 * k)
        } else {
            st.roles.text
        };
        let s = r * 0.5;
        p.add(egui::Shape::convex_polygon(
            vec![
                pos2(c.x - s * 0.7, c.y - s),
                pos2(c.x + s, c.y),
                pos2(c.x - s * 0.7, c.y + s),
            ],
            ink,
            egui::Stroke::NONE,
        ));
    }
}

/// One sound as a row: play button, name, macro names, tags, star.
fn sound_row(
    ui: &mut egui::Ui,
    st: &Style,
    e: &Entry,
    macros: &str,
    fav: bool,
    sel: bool,
    play: PlayView,
) -> (egui::Response, egui::Response, egui::Response) {
    let w = ui.available_width();
    let (rect, row) =
        ui.allocate_exact_size(vec2(w, st.metrics.control_h + st.sp(2)), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        row.id.with("hover"),
        row.hovered(),
        Style::secs(st.motion.hover),
    );
    // A selected row is the accent outline below; the others get the hover fill.
    kit::row_bg(ui, st, rect, false, if sel { 0.0 } else { hover });
    if sel {
        // The mockup's selected row: an accent outline.
        ui.painter().rect_stroke(
            rect,
            6.0,
            egui::Stroke::new(1.5, st.roles.accent),
            egui::StrokeKind::Inside,
        );
    }
    let play_rect = egui::Rect::from_center_size(
        rect.left_center() + vec2(st.sp(3) + 4.0, 0.0),
        vec2(st.metrics.control_h, st.metrics.control_h),
    );
    let play_r = ui.interact(play_rect, row.id.with("play"), Sense::click());
    let now = ui.input(|i| i.time);
    play_button(
        ui,
        st,
        play_rect.shrink(2.0),
        play,
        play_r.hovered() || sel,
        now,
    );
    if play.playing {
        // The progress line along the foot of the row.
        let y = rect.bottom() - 2.0;
        ui.painter().line_segment(
            [
                pos2(rect.left() + 8.0, y),
                pos2(rect.left() + 8.0 + (rect.width() - 16.0) * play.progress, y),
            ],
            egui::Stroke::new(2.0, st.roles.accent),
        );
    }
    let star_rect = egui::Rect::from_center_size(
        rect.right_center() - vec2(st.sp(3) + 4.0, 0.0),
        vec2(st.metrics.control_h, st.metrics.control_h),
    );
    let star = ui.interact(star_rect, row.id.with("star"), Sense::click());
    let ink = if fav {
        st.roles.warn
    } else if star.hovered() {
        st.roles.text
    } else {
        st.roles.text3
    };
    kit::icon(
        ui.painter(),
        if fav { Ic::StarFill } else { Ic::Star },
        star_rect.center(),
        st.metrics.icon + 2.0,
        ink,
    );
    let [x, x_macros, x_tags] = sound_cols(rect, st);
    let mid = rect.center().y;
    let name = kit::fit_text(ui, st, &e.meta.name, x_macros - x - st.sp(2));
    let p = ui.painter();
    p.text(
        pos2(x, mid),
        egui::Align2::LEFT_CENTER,
        name,
        st.font(Role::Body),
        st.roles.text,
    );
    let macros = kit::fit_text(ui, st, macros, x_tags - x_macros - st.sp(2));
    let tags = e
        .meta
        .tags
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ");
    let tags = kit::fit_text(ui, st, &tags, star_rect.left() - x_tags - st.sp(1));
    let p = ui.painter();
    p.text(
        pos2(x_macros, mid),
        egui::Align2::LEFT_CENTER,
        macros,
        st.font(Role::Body),
        st.roles.text2,
    );
    p.text(
        pos2(x_tags, mid),
        egui::Align2::LEFT_CENTER,
        tags,
        st.font(Role::Caption),
        st.roles.text3,
    );
    (row, star, play_r)
}

/// An accent pill with the active category's name; clicking it clears the category.
fn category_chip(ui: &mut egui::Ui, st: &Style, label: &str) -> egui::Response {
    let font = st.font(Role::Caption);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, st.roles.on_accent);
    let size = vec2(galley.size().x + 24.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 12.0, st.roles.accent);
    p.galley(
        pos2(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0),
        galley,
        st.roles.on_accent,
    );
    resp.on_hover_text("Click to show every category")
}

/// The left panel.
pub fn panel(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui) {
    let st = ui_state.style.clone();
    let st = &*st;
    if io_busy(ui_state) {
        kit::paragraph(
            ui,
            st,
            Role::Body,
            Tone::Text2,
            "Reading or saving a sound… editing remains available.",
        );
        return;
    }
    if ui_state.library.is_none() {
        kit::label(
            ui,
            st,
            Role::Body,
            Tone::Text2,
            "The sound library isn't available.",
        );
        return;
    }
    // Three columns: the library (filters, categories), the list, the selected sound.
    let area = ui.available_rect_before_wrap();
    let gap = st.sp(3);
    // The library column runs to the panel edge, as in the mockup (230 px wide).
    let nav = Rect::from_min_size(
        pos2(area.left() - st.sp(3), area.top() + 7.0),
        vec2(NAV_W, area.height() - 7.0),
    );
    let mid_w = (area.width() - NAV_W - DETAIL_W - 2.0 * gap).clamp(300.0, LIST_MAX_W);
    let side_w = (area.width() - NAV_W - mid_w - 2.0 * gap).max(0.0);
    // A little in from the edge: the right-aligned buttons stay inside the scroll body.
    let side = Rect::from_min_max(
        pos2(area.right() - side_w, area.top()),
        area.max - vec2(st.sp(1), 0.0),
    );
    let mid = Rect::from_min_size(
        pos2(nav.right() + gap - st.sp(3), area.top()),
        vec2(mid_w, area.height()),
    );
    let col = |r: Rect| egui::UiBuilder::new().max_rect(r);
    let mut open = None;
    follow_selection(ui_state);
    preview_keys(ui_state, ui, &mut open);
    ui.scope_builder(col(nav), |ui| nav_column(editor, ui_state, ui, st));
    ui.scope_builder(col(mid), |ui| list_column(ui_state, ui, st, &mut open));
    ui.scope_builder(col(side), |ui| {
        detail_column(editor, ui_state, ui, st, &mut open)
    });
    if let Some(id) = open {
        request(editor, ui_state, Pending::Open(id));
    }
}

/// Makes sure the clip of sound `id` is rendering or rendered.
fn prepare_clip(ui_state: &mut UiState, id: &str) {
    let Some(e) = ui_state.library.as_ref().and_then(|l| l.get(id)).cloned() else {
        return;
    };
    let rate = ui_state.sample_rate.max(8000.0);
    ui_state.browser.clips.ensure(id, &e.dir, &e.meta, rate);
}

/// The selected sound's clip renders in the background; a new selection ends the preview of the
/// old one and starts nothing (only ▶ or Space plays).
fn follow_selection(ui_state: &mut UiState) {
    let sel = ui_state.browser.selected.clone();
    if let Some(id) = &sel {
        prepare_clip(ui_state, id);
    }
    if ui_state.browser.clips.seen == sel {
        return;
    }
    ui_state.browser.clips.seen = sel;
    ui_state.browser.clips.stop();
}

/// Space plays or stops the selected sound's preview; Enter loads it.
fn preview_keys(ui_state: &mut UiState, ui: &egui::Ui, open: &mut Option<String>) {
    // The composite section has no sound selection to play or load.
    let free = ui_state.browser.dialog.is_none()
        && ui_state.browser.filter != Filter::Composites
        && !ui.ctx().egui_wants_keyboard_input()
        && ui.memory(|m| m.focused().is_none());
    let Some(sel) = ui_state.browser.selected.clone().filter(|_| free) else {
        return;
    };
    // While the host's transport runs there is no preview, and Space is left for the host.
    if !ui_state.host_playing
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space))
    {
        if ui_state.browser.clips.busy(&sel) {
            ui_state.browser.clips.stop();
        } else {
            ui_state.browser.clips.stop();
            ui_state.browser.clips.play(&sel);
        }
    }
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
        *open = Some(sel);
    }
}

/// The detail pane's preview: a waveform well with a playhead, the play button, and the facts.
fn preview_well(ui_state: &mut UiState, ui: &mut egui::Ui, st: &Style, id: &str) {
    let now = ui.input(|i| i.time);
    let host_playing = ui_state.host_playing;
    let clips = &ui_state.browser.clips;
    let playing = clips.playing() == Some(id);
    let waiting = !playing && clips.busy(id);
    let progress = if playing { clips.progress() } else { 0.0 };
    let level = if playing { clips.level() } else { 0.0 };
    let w = ui.available_width();
    let (rect, well) = ui.allocate_exact_size(vec2(w, 76.0), Sense::click());
    ui.painter().rect_filled(rect, 8.0, st.roles.inset);
    ui.painter().rect_stroke(
        rect,
        8.0,
        egui::Stroke::new(1.0, st.roles.line),
        egui::StrokeKind::Inside,
    );
    let mut note = None;
    let mut length: Option<String> = None;
    let mut ready = false;
    match clips.look(id) {
        ClipLook::Ready(c) => {
            ready = true;
            length = Some(c.length_text());
            let inner = rect.shrink2(vec2(10.0, 8.0));
            let n = c.wave.len().max(1);
            let step = inner.width() / n as f32;
            let p = ui.painter();
            for (i, v) in c.wave.iter().enumerate() {
                let x = inner.left() + (i as f32 + 0.5) * step;
                let h = (v * inner.height()).max(2.0);
                let past = playing && (i as f32 / n as f32) < progress;
                let ink = if past {
                    st.roles.accent
                } else {
                    st.roles.text3
                };
                p.line_segment(
                    [
                        pos2(x, inner.center().y - h / 2.0),
                        pos2(x, inner.center().y + h / 2.0),
                    ],
                    egui::Stroke::new((step * 0.6).clamp(1.0, 3.0), ink),
                );
            }
            if playing {
                let x = inner.left() + inner.width() * progress;
                p.line_segment(
                    [pos2(x, rect.top() + 4.0), pos2(x, rect.bottom() - 4.0)],
                    egui::Stroke::new(1.5, st.roles.text),
                );
            }
        }
        ClipLook::Rendering => note = Some("Rendering the preview…"),
        ClipLook::Failed(why) => note = Some(why),
        ClipLook::NoOutput => note = Some("Previews need an audio output."),
        ClipLook::Idle => {}
    }
    if let Some(t) = note {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            t,
            st.font(Role::Caption),
            st.roles.text3,
        );
    }
    if matches!(clips.look(id), ClipLook::Rendering) || playing || waiting {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
    }
    ui.add_space(st.sp(1));
    let btn = st.metrics.control_h;
    let row = ui.horizontal(|ui| {
        let (b, r) = ui.allocate_exact_size(vec2(btn, btn), Sense::click());
        play_button(
            ui,
            st,
            b,
            PlayView {
                playing,
                waiting,
                off: !ready || host_playing,
                pause: true,
                level,
                progress,
            },
            r.hovered(),
            now,
        );
        ui.vertical(|ui| {
            kit::label(ui, st, Role::Body, Tone::Text, "Preview");
            kit::label(
                ui,
                st,
                Role::Caption,
                Tone::Text3,
                match &length {
                    Some(t) => format!("{t} · matched loudness"),
                    None => "matched loudness".to_string(),
                },
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            kit::label(ui, st, Role::Caption, Tone::Text3, "Space");
        });
        r
    });
    let r = row.inner.tip(st, "Play or stop the preview (Space)");
    ui_state.record("preview-play".to_string(), r.rect);
    ui_state.record("preview-well".to_string(), well.rect);
    if (r.clicked() || well.clicked()) && ready && !host_playing {
        let clips = &mut ui_state.browser.clips;
        let was = clips.playing() == Some(id);
        clips.stop();
        if !was {
            clips.play(id);
        }
    }
}

/// Row geometry of the Sounds scene's left column, from the mockup: library rows are 28 px
/// tall on a 32 px pitch, category rows 30 px.
const LIB_ROW: f32 = 28.0;
const LIB_PITCH: f32 = 32.0;
const CAT_PITCH: f32 = 30.0;

/// A section kicker, 16 px in from the column edge.
fn kicker(ui: &mut egui::Ui, st: &Style, text: &str) -> egui::Response {
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        kit::section(ui, st, text)
    })
    .inner
}

/// A library row: a filled card when selected, the count right-aligned and muted.
fn nav_row(ui: &mut egui::Ui, st: &Style, label: &str, count: usize, on: bool) -> egui::Response {
    let (cell, r) = ui.allocate_exact_size(vec2(ui.available_width(), LIB_PITCH), Sense::click());
    let rect = egui::Rect::from_min_size(
        cell.min + vec2(8.0, 0.0),
        vec2(cell.width() - 16.0, LIB_ROW),
    );
    let hover = ui.ctx().animate_bool_with_time(
        r.id.with("hover"),
        r.hovered(),
        Style::secs(st.motion.hover),
    );
    if on {
        let radius = st.shape_radius(st.slots.controls.button, rect.height());
        ui.painter().rect_filled(rect, radius, st.roles.raised);
        ui.painter().rect_stroke(
            rect,
            radius,
            egui::Stroke::new(1.0, st.roles.line),
            egui::StrokeKind::Inside,
        );
    } else {
        kit::row_bg(ui, st, rect, false, hover);
    }
    nav_text(
        ui,
        st,
        rect,
        cell.left() + 18.0,
        cell.right() - 18.0,
        label,
        count,
        on,
    );
    r
}

/// A category row: a radio dot (accent when selected), the name, a muted count.
fn cat_row(ui: &mut egui::Ui, st: &Style, label: &str, count: usize, on: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), CAT_PITCH), Sense::click());
    let c = egui::pos2(rect.left() + 22.0, rect.center().y);
    let (fill, line) = if on {
        (st.roles.accent, st.roles.accent)
    } else {
        (egui::Color32::TRANSPARENT, st.roles.line2)
    };
    ui.painter()
        .circle(c, 4.0, fill, egui::Stroke::new(1.3, line));
    nav_text(
        ui,
        st,
        rect,
        rect.left() + 36.0,
        rect.right() - 18.0,
        label,
        count,
        on,
    );
    r
}

#[allow(clippy::too_many_arguments)]
fn nav_text(
    ui: &egui::Ui,
    st: &Style,
    rect: egui::Rect,
    x: f32,
    right: f32,
    label: &str,
    count: usize,
    on: bool,
) {
    let p = ui.painter();
    let ink = if on { Tone::Text } else { Tone::Text2 };
    p.text(
        egui::pos2(x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        if on {
            egui::FontId::new(
                st.font(Role::Body).size,
                crate::style::Font::SansSemibold.family(st.fonts_ready),
            )
        } else {
            st.font(Role::Body)
        },
        kit::tone(st, ink),
    );
    p.text(
        egui::pos2(right, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        count.to_string(),
        st.font(Role::Caption),
        kit::tone(st, Tone::Text3),
    );
}

/// The library column scrolls when the window is short.
fn nav_column(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui, st: &Style) {
    egui::ScrollArea::vertical()
        .id_salt("kabl-browser-nav")
        .auto_shrink([false, false])
        .show_owned(ui, |ui| {
            nav_rows(ui_state, ui, st);
            nav_foot(editor, ui_state, ui, st);
        });
}

/// The library filters and the category list, each with the number of sounds it holds.
fn nav_rows(ui_state: &mut UiState, ui: &mut egui::Ui, st: &Style) {
    let composites = composite_shelf(ui_state).defs.len();
    let Some(lib) = ui_state.library.as_ref() else {
        return;
    };
    let count = |f: Filter| match f {
        Filter::Composites => composites,
        Filter::All => lib.entries.len(),
        Filter::Favorites => lib.prefs.favorites.len(),
        Filter::Recent => lib.prefs.recents.len(),
        Filter::Factory => lib
            .entries
            .iter()
            .filter(|e| e.origin == Origin::Factory)
            .count(),
        Filter::User => lib
            .entries
            .iter()
            .filter(|e| e.origin == Origin::User)
            .count(),
    };
    let filters = [
        (Filter::All, "all", "All sounds"),
        (Filter::Recent, "recent", "Recent"),
        (Filter::Factory, "factory", "Factory"),
        (Filter::User, "user", "My sounds"),
        (Filter::Favorites, "favorites", "Favourites"),
        (Filter::Composites, "composites", "Composites"),
    ]
    .map(|(f, k, l)| (f, k, l, count(f)));
    let cats: Vec<(&str, usize)> = SHELVES
        .iter()
        .map(|c| {
            (
                *c,
                lib.entries
                    .iter()
                    .filter(|e| e.meta.shelf() == Some(*c))
                    .count(),
            )
        })
        .collect();
    let all = lib.entries.len();
    ui.spacing_mut().item_spacing.y = 0.0;
    kicker(ui, st, "Library");
    ui.add_space(7.0);
    for (f, key, label, n) in filters {
        let r = nav_row(ui, st, label, n, ui_state.browser.filter == f);
        hit(ui_state, &format!("filter:{key}"), &r);
        if r.clicked() && ui_state.browser.filter != f {
            if f == Filter::Composites {
                // Re-read on entry: the folder may have changed outside kabl.
                show_composites(ui_state);
            } else {
                ui_state.browser.filter = f;
            }
        }
    }
    // Categories are shelves of sounds; composites have none.
    if ui_state.browser.filter == Filter::Composites {
        return;
    }
    ui.add_space(13.0);
    let head = kicker(ui, st, "Category");
    hit(ui_state, "category", &head);
    ui.add_space(6.0);
    let r = cat_row(ui, st, "All", all, ui_state.browser.category.is_none());
    hit(ui_state, "category:Any", &r);
    if r.clicked() {
        ui_state.browser.category = None;
    }
    for (c, n) in cats {
        let r = cat_row(
            ui,
            st,
            c,
            n,
            ui_state.browser.category.as_deref() == Some(c),
        );
        hit(ui_state, &format!("category:{c}"), &r);
        if r.clicked() {
            ui_state.browser.category = Some(c.to_string());
        }
    }
}

/// "New" and the way back to the rack, under the library column.
fn nav_foot(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui, st: &Style) {
    ui.add_space(st.sp(3));
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        let r = ui
            .add(kit::Button::new(st, "New sound").icon(Ic::Plus))
            .tip(st, "Start a new sound from Init Keyboard");
        hit(ui_state, "new", &r);
        if r.clicked() {
            request(editor, ui_state, Pending::New);
        }
    });
}

/// Search and the list of sounds; a double-click on a row sets `open`.
fn list_column(ui_state: &mut UiState, ui: &mut egui::Ui, st: &Style, open: &mut Option<String>) {
    if ui_state.browser.filter == Filter::Composites {
        return composite_list(ui_state, ui, st);
    }
    // "Search 64 sounds": the sounds of the library filter being shown.
    let in_filter = ui_state.library.as_ref().map_or(0, |lib| {
        let of = |o: Origin| lib.entries.iter().filter(|e| e.origin == o).count();
        match ui_state.browser.filter {
            Filter::All => lib.entries.len(),
            Filter::Recent => lib.prefs.recents.len(),
            Filter::Favorites => lib.prefs.favorites.len(),
            Filter::Factory => of(Origin::Factory),
            Filter::User => of(Origin::User),
            Filter::Composites => 0,
        }
    });
    let r = kit::field(
        ui,
        st,
        &mut ui_state.browser.query,
        &format!("Search {in_filter} sounds"),
        Some(Ic::Search),
        None,
    );
    hit(ui_state, "search", &r);
    kit::gap(ui, st, 1);
    // The active category as a chip (a click drops it).
    let cat = ui_state.browser.category.clone();
    let mut chip = None;
    ui.horizontal(|ui| {
        if let Some(cat) = &cat {
            chip = Some(category_chip(ui, st, cat));
        }
    });
    if let Some(r) = chip {
        hit(ui_state, "category-chip", &r);
        if r.clicked() {
            ui_state.browser.category = None;
        }
    }
    kit::gap(ui, st, 1);
    {
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), st.sp(4)), Sense::hover());
        let [x, x_macros, x_tags] = sound_cols(rect, st);
        for (x, label) in [(x, "NAME"), (x_macros, "MACROS"), (x_tags, "TAGS")] {
            ui.painter().text(
                pos2(x, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                st.font(Role::Caption),
                st.roles.text3,
            );
        }
    }
    let lib = ui_state.library.as_ref().unwrap();
    let b = &ui_state.browser;
    let visible = |e: &&Entry| {
        e.matches(&b.query)
            && b.category
                .as_deref()
                .is_none_or(|c| e.meta.shelf() == Some(c))
            && match b.filter {
                Filter::All | Filter::Recent => true,
                Filter::Favorites => lib.prefs.favorites.contains(&e.id),
                Filter::Factory => e.origin == Origin::Factory,
                Filter::User => e.origin == Origin::User,
                Filter::Composites => false,
            }
    };
    // Recent lists in recency order, including sounds that have gone missing.
    let rows: Vec<Result<Entry, String>> = match b.filter {
        Filter::Recent => lib
            .prefs
            .recents
            .iter()
            .filter_map(|id| match lib.get(id) {
                Some(e) => visible(&e).then(|| Ok(e.clone())),
                None => Some(Err(id.clone())),
            })
            .collect(),
        Filter::Favorites => {
            let mut v: Vec<_> = lib
                .entries
                .iter()
                .filter(visible)
                .cloned()
                .map(Ok)
                .collect();
            v.extend(
                lib.prefs
                    .favorites
                    .iter()
                    .filter(|id| lib.get(id).is_none())
                    .map(|id| Err(id.clone())),
            );
            v
        }
        _ => lib
            .entries
            .iter()
            .filter(visible)
            .cloned()
            .map(Ok)
            .collect(),
    };
    let favorites = lib.prefs.favorites.clone();
    let has_user = lib.entries.iter().any(|e| e.origin == Origin::User);
    let filter = b.filter;
    // Up and Down move the selection through the rows shown.
    let moved_to = {
        let ids: Vec<&str> = rows
            .iter()
            .filter_map(|r| r.as_ref().ok().map(|e| e.id.as_str()))
            .collect();
        let keys_free = ui_state.browser.dialog.is_none()
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.memory(|m| m.focused().is_none());
        let step = if keys_free {
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    1isize
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    -1
                } else {
                    0
                }
            })
        } else {
            0
        };
        if step == 0 || ids.is_empty() {
            None
        } else {
            let at = ui_state
                .browser
                .selected
                .as_deref()
                .and_then(|s| ids.iter().position(|i| *i == s));
            let to = match at {
                Some(a) => (a as isize + step).clamp(0, ids.len() as isize - 1) as usize,
                None if step > 0 => 0,
                None => ids.len() - 1,
            };
            Some(ids[to].to_string())
        }
    };
    if let Some(id) = &moved_to {
        ui_state.browser.selected = Some(id.clone());
    }

    // The panel body scrolls, so the list takes the room and the audition block sits
    // below it, reached by scrolling when the window is short.
    let list_h = ui.available_height();
    let mut budget = MACROS_PER_FRAME;
    let mut toggle = None;
    let mut forget = None;
    egui::ScrollArea::vertical()
        .max_height(list_h)
        .auto_shrink([false, false])
        .show_owned(ui, |ui| {
            let mut last_origin = None;
            let narrowed =
                !ui_state.browser.query.trim().is_empty() || ui_state.browser.category.is_some();
            if rows.is_empty() && narrowed {
                kit::label(
                    ui,
                    st,
                    Role::Body,
                    Tone::Text3,
                    "No sound matches the search or category.",
                );
            } else if rows.is_empty() {
                kit::paragraph(
                    ui,
                    st,
                    Role::Body,
                    Tone::Text3,
                    match filter {
                        Filter::Favorites => "No favorites yet: click the star next to a sound.",
                        Filter::Recent => "Nothing opened yet.",
                        Filter::User => "No sounds of yours yet: Save As puts them here.",
                        _ => "No sound matches.",
                    },
                );
            }
            for row in &rows {
                match row {
                    Ok(e) => {
                        if filter != Filter::Recent && last_origin != Some(e.origin) {
                            last_origin = Some(e.origin);
                            kit::gap(ui, st, 1);
                            kit::section(
                                ui,
                                st,
                                match e.origin {
                                    Origin::Factory => "Factory",
                                    Origin::User => "Your Sounds",
                                },
                            );
                        }
                        let fav = favorites.contains(&e.id);
                        let sel = ui_state.browser.selected.as_deref() == Some(&e.id);
                        let macros = macros_cached(&mut ui_state.browser, e, &mut budget)
                            .iter()
                            .map(|(n, _)| n.as_str())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        let host_playing = ui_state.host_playing;
                        let clips = &ui_state.browser.clips;
                        let playing = clips.playing() == Some(e.id.as_str());
                        let pv = PlayView {
                            playing,
                            waiting: !playing && clips.busy(&e.id),
                            off: !clips.available()
                                || host_playing
                                || matches!(clips.look(&e.id), ClipLook::Failed(_)),
                            level: if playing { clips.level() } else { 0.0 },
                            progress: if playing { clips.progress() } else { 0.0 },
                            pause: false,
                        };
                        let (row, star, play) = sound_row(ui, st, e, &macros, fav, sel, pv);
                        if moved_to.as_deref() == Some(e.id.as_str()) {
                            ui.scroll_to_rect(row.rect.expand(8.0), None);
                        }
                        let play = play.tip(
                            st,
                            if playing {
                                "Stop the preview"
                            } else if host_playing {
                                "Stop the host transport to preview"
                            } else if pv.off {
                                "No preview for this sound: load it to hear it"
                            } else {
                                "Play a preview"
                            },
                        );
                        ui_state.record(format!("play:{}", e.id), play.rect);
                        let star = star.tip(
                            st,
                            if fav {
                                "Remove from favorites"
                            } else {
                                "Add to favorites"
                            },
                        );
                        ui_state.record(format!("fav:{}", e.id), star.rect);
                        ui_state.record(format!("sound:{}", e.id), row.rect);
                        if play.clicked() {
                            ui_state.browser.selected = Some(e.id.clone());
                            // This selection is already handled: it must not stop the play.
                            ui_state.browser.clips.seen = Some(e.id.clone());
                            // A clip still rendering counts as playing: a second ▶ cancels it.
                            if playing || pv.waiting {
                                ui_state.browser.clips.stop();
                            } else if !pv.off {
                                ui_state.browser.clips.stop();
                                prepare_clip(ui_state, &e.id);
                                ui_state.browser.clips.play(&e.id);
                            }
                        } else if star.clicked() {
                            toggle = Some(e.id.clone());
                        } else if row.clicked() {
                            ui_state.browser.selected = Some(e.id.clone());
                        }
                        if row.double_clicked() {
                            *open = Some(e.id.clone());
                        }
                    }
                    Err(id) => {
                        ui.horizontal(|ui| {
                            kit::label(ui, st, Role::Body, Tone::Text3, format!("{id}: not found"))
                                .tip(
                                    st,
                                    "Removed or renamed outside kabl. Forget drops it from \
                         favorites and recents.",
                                );
                            let r = ui.add(kit::Button::new(st, "Forget").small());
                            ui_state.record(format!("forget:{id}"), r.rect);
                            if r.clicked() {
                                forget = Some(id.clone());
                            }
                        });
                    }
                }
            }
            if filter == Filter::All && !has_user && ui_state.browser.query.is_empty() {
                kit::section(ui, st, "Your Sounds");
                kit::label(
                    ui,
                    st,
                    Role::Body,
                    Tone::Text3,
                    "None yet: Save As puts your sounds here.",
                );
            }
        });
    if let Some(id) = toggle {
        let note = ui_state.library.as_mut().unwrap().toggle_favorite(&id);
        if let Some(n) = note {
            message(ui_state, n);
        }
    }
    if let Some(id) = forget {
        let note = ui_state.library.as_mut().unwrap().forget(&id);
        if let Some(n) = note {
            message(ui_state, n);
        }
    }
}

/// The selected sound: name, description, Open, the audition block and the folder tools.
fn detail_column(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    st: &Style,
    open: &mut Option<String>,
) {
    let body = egui::ScrollArea::vertical()
        .id_salt("kabl-browser-body")
        .auto_shrink([false, false])
        .show_owned(ui, |ui| {
            ui.set_max_width(ui.available_width() - st.sp(1));
            // The selected sound.
            let selected = ui_state
                .browser
                .selected
                .clone()
                .and_then(|id| ui_state.library.as_ref().unwrap().get(&id).cloned());
            if ui_state.browser.filter == Filter::Composites {
                // The rack's play controls and the patch folder are about sounds.
                return composite_detail(editor, ui_state, ui, st);
            } else {
                match &selected {
                    Some(e) => {
                        let kicker = format!(
                            "{} · {}",
                            if e.meta.category.is_empty() {
                                "Uncategorized"
                            } else {
                                &e.meta.category
                            },
                            match e.origin {
                                Origin::Factory => "Factory",
                                Origin::User => "Your Sounds",
                            }
                        );
                        kit::section(ui, st, kicker);
                        let r =
                            kit::label_truncated(ui, st, Role::Display, Tone::Text, &e.meta.name);
                        ui_state.record(format!("card:{}", e.id), r.rect);
                        if !e.meta.description.is_empty() {
                            kit::paragraph(ui, st, Role::Body, Tone::Text2, &e.meta.description);
                        }
                        preview_well(ui_state, ui, st, &e.id);
                        kit::gap(ui, st, 1);
                        let compact = ui.available_width() < 330.0;
                        let mut one = 1;
                        let macros = macros_cached(&mut ui_state.browser, e, &mut one).to_vec();
                        if !macros.is_empty() {
                            kit::gap(ui, st, 1);
                            kit::section(ui, st, "Macros");
                            for chunk in macros.chunks(4) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    let w = ui.available_width() / 4.0;
                                    for (name, v) in chunk {
                                        macro_knob(ui, st, name, *v, w, compact);
                                    }
                                });
                            }
                        }
                        kit::gap(ui, st, 1);
                        let r = ui
                            .add(
                                kit::Button::new(st, "Load sound")
                                    .primary()
                                    .min_width(ui.available_width()),
                            )
                            .tip(st, "Load into the rack");
                        hit(ui_state, "open", &r);
                        // The mockup's key hint, right-aligned in the button.
                        ui.painter().text(
                            pos2(r.rect.right() - 12.0, r.rect.center().y),
                            egui::Align2::RIGHT_CENTER,
                            "Enter",
                            st.font(Role::Caption),
                            st.roles.on_accent.gamma_multiply(0.7),
                        );
                        if r.clicked() {
                            *open = Some(e.id.clone());
                        }
                        let r = ui
                            .add(
                                kit::Button::new(st, "Open in rack")
                                    .min_width(ui.available_width()),
                            )
                            .tip(st, "Load into the rack and show the rack");
                        hit(ui_state, "open-rack", &r);
                        if r.clicked() {
                            *open = Some(e.id.clone());
                            ui_state.browser_open = false;
                            ui_state.perform_open = false;
                        }
                        let blocked = part_blocked(ui_state, e);
                        let r = ui
                            .add_enabled(
                                blocked.is_none(),
                                kit::Button::new(st, "Add as part").min_width(ui.available_width()),
                            )
                            .tip(
                                st,
                                blocked.unwrap_or(
                                    "Add this Sound to the open patch as a part that follows \
                                     the library Sound",
                                ),
                            );
                        hit(ui_state, "add-part", &r);
                        if r.clicked() {
                            if let Err(why) = add_part(editor, ui_state, &e.id) {
                                message(ui_state, why);
                            }
                        }
                        // Quiet facts below the buttons.
                        kit::gap(ui, st, 1);
                        ui.horizontal(|ui| {
                            badge(ui, st, &e.meta);
                            if e.origin == Origin::User {
                                let r = ui.add(kit::Button::new(st, "Rename").small().ghost());
                                hit(ui_state, "rename", &r);
                                if r.clicked() {
                                    ui_state.browser.dialog = Some(Dialog::Rename {
                                        id: e.id.clone(),
                                        name: e.meta.name.clone(),
                                        error: None,
                                    });
                                }
                                let blocked = make_local_blocked(ui_state);
                                let r = ui
                                    .add_enabled(
                                        blocked.is_none(),
                                        kit::Button::new(st, "Delete")
                                            .small()
                                            .ghost()
                                            .tone(Tone::Bad),
                                    )
                                    .tip(st, blocked.unwrap_or("Delete from Your Sounds"));
                                hit(ui_state, "delete", &r);
                                if r.clicked() {
                                    ui_state.browser.dialog =
                                        delete_prompt(ui_state, &e.id, &e.meta.name, None, false);
                                }
                            }
                        });
                        if !e.meta.tags.is_empty() {
                            let tags = format!("tags: {}", e.meta.tags.join(", "));
                            kit::label_truncated(ui, st, Role::Caption, Tone::Text3, &tags)
                                .tip(st, &tags);
                        }
                        used_by(ui_state, ui, st, &e.id);
                    }
                    None => {
                        kit::paragraph(
                            ui,
                            st,
                            Role::Body,
                            Tone::Text3,
                            "Click a sound to see it; Load sound (or double-click) loads it.",
                        );
                    }
                }
            }
            // The sound in the rack, when it can be played (a note, a chord, Start/Stop): the
            // selected sound's own preview is above.
            let (rack_keys, rack_seq) = Meta::play_of(editor.state());
            if rack_keys || rack_seq {
                kit::gap(ui, st, 1);
                kit::rule(ui, st);
                kit::gap(ui, st, 1);
                play_section(editor, ui_state, ui);
            }

            kit::gap(ui, st, 1);
            kit::rule(ui, st);
            kit::gap(ui, st, 1);
            if let Some(p) = filebrowser::take(ui_state, Purpose::PatchLoad) {
                let p = p.to_string_lossy().into_owned();
                ui_state.browser.folder.clone_from(&p);
                request(editor, ui_state, Pending::OpenFolder(p));
            }
            if let Some(p) = filebrowser::take(ui_state, Purpose::PatchSave) {
                let p = p.to_string_lossy().into_owned();
                ui_state.browser.folder.clone_from(&p);
                save_to_folder(editor, ui_state, p);
            }
            let open_f = ui_state.browser.folder_open;
            let header = ui.add(
                kit::Button::new(st, "Patch folder (advanced)")
                    .ghost()
                    .icon(if open_f { Ic::Down } else { Ic::Right }),
            );
            if header.clicked() {
                ui_state.browser.folder_open = !open_f;
            }
            hit(ui_state, "folder-header", &header);
            if open_f {
                {
                    let r = kit::field(ui, st, &mut ui_state.browser.folder, "", None, None);
                    hit(ui_state, "patch-path", &r);
                    ui.horizontal(|ui| {
                        let r = ui.add(kit::Button::new(st, "Load folder"));
                        hit(ui_state, "load", &r);
                        if r.clicked() {
                            let p = ui_state.browser.folder.clone();
                            request(editor, ui_state, Pending::OpenFolder(p));
                        }
                        let r = ui.add(kit::Button::new(st, "Save to folder"));
                        hit(ui_state, "save-folder", &r);
                        if r.clicked() {
                            let p = ui_state.browser.folder.clone();
                            save_to_folder(editor, ui_state, p);
                        }
                    });
                    ui.horizontal(|ui| {
                        let r = ui.add(kit::Button::new(st, "Browse to open"));
                        hit(ui_state, "browse-load", &r);
                        if r.clicked() {
                            let hint = ui_state.browser.folder.clone();
                            filebrowser::open(
                                ui_state,
                                Purpose::PatchLoad,
                                "Open a patch folder",
                                Mode::Open,
                                filebrowser::PATCHES,
                                "",
                                &hint,
                            );
                        }
                        let r = ui.add(kit::Button::new(st, "Browse to save"));
                        hit(ui_state, "browse-save", &r);
                        if r.clicked() {
                            let hint = ui_state.browser.folder.clone();
                            let name = ui_state
                                .doc
                                .as_ref()
                                .map_or(String::new(), |d| d.name.clone());
                            filebrowser::open(
                                ui_state,
                                Purpose::PatchSave,
                                "Save the patch to a folder",
                                Mode::Save,
                                filebrowser::PATCHES,
                                &name,
                                &hint,
                            );
                        }
                    });
                    let lib = ui_state.library.as_ref().unwrap();
                    kit::paragraph(
                        ui,
                        st,
                        Role::Caption,
                        Tone::Text3,
                        format!(
                            "Your sounds: {}\nFactory: {}",
                            lib.sounds_dir().display(),
                            lib.factory_dir
                                .as_ref()
                                .map_or("not found".into(), |d| d.display().to_string())
                        ),
                    );
                }
            }
            let notes = ui_state.library.as_ref().unwrap().notes.clone();
            for n in notes {
                kit::paragraph(ui, st, Role::Caption, Tone::Warn, n);
            }
        });
    ui_state.record("browser-body".into(), body.inner_rect);
}

/// Search and the composite library: Factory, then Your composites, then unreadable files.
fn composite_list(ui_state: &mut UiState, ui: &mut egui::Ui, st: &Style) {
    let shelf = composite_shelf(ui_state).clone();
    let r = kit::field(
        ui,
        st,
        &mut ui_state.browser.query,
        &format!("Search {} composites", shelf.defs.len()),
        Some(Ic::Search),
        None,
    );
    hit(ui_state, "search", &r);
    kit::gap(ui, st, 1);
    let query = ui_state.browser.query.clone();
    egui::ScrollArea::vertical()
        .id_salt("kabl-browser-composites")
        .auto_shrink([false, false])
        .show_owned(ui, |ui| {
            for (factory, title, key) in [
                (true, "Factory", "composites:factory"),
                (false, "Your composites", "composites:user"),
            ] {
                kit::gap(ui, st, 1);
                let r = kit::section(ui, st, title);
                hit(ui_state, key, &r);
                let defs: Vec<_> = shelf
                    .defs
                    .iter()
                    .filter(|d| d.factory == factory && d.matches(&query))
                    .collect();
                if defs.is_empty() {
                    let hint = if !query.trim().is_empty() {
                        "No composite matches the search."
                    } else if factory {
                        "The factory composite bank wasn't found."
                    } else {
                        "None yet: in the rack, open a composite's tools and choose \
                         \u{201c}Publish a new immutable version\u{201d}."
                    };
                    kit::paragraph(ui, st, Role::Body, Tone::Text3, hint);
                }
                for d in defs {
                    let on = ui_state.browser.composite.as_deref() == Some(d.id.as_str());
                    let r = composite_row(ui, st, d, on);
                    ui_state.record(format!("composite:{}", d.id), r.rect);
                    if r.clicked() {
                        ui_state.browser.composite = Some(d.id.clone());
                        ui_state.browser.composite_version = None;
                    }
                }
            }
            if !shelf.unreadable.is_empty() {
                kit::gap(ui, st, 1);
                kit::section(ui, st, "Unreadable");
                for (path, e) in &shelf.unreadable {
                    let r = kit::paragraph(
                        ui,
                        st,
                        Role::Caption,
                        Tone::Warn,
                        format!("{}: {e}", path.display()),
                    );
                    ui_state.record(format!("composite-unreadable:{}", path.display()), r.rect);
                }
            }
        });
}

/// A composite row: the name, then the newest version, its control count and module kinds.
fn composite_row(
    ui: &mut egui::Ui,
    st: &Style,
    d: &crate::composites::Listed,
    on: bool,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        r.id.with("hover"),
        r.hovered(),
        Style::secs(st.motion.hover),
    );
    kit::row_bg(ui, st, rect, on, hover);
    let p = ui.painter_at(rect);
    p.text(
        pos2(rect.left() + 12.0, rect.top() + 14.0),
        egui::Align2::LEFT_CENTER,
        &d.name,
        st.font(Role::Body),
        kit::tone(st, Tone::Text),
    );
    let facts = format!(
        "v{} · {} controls · {}",
        d.versions[0].0,
        d.controls.len(),
        d.kinds.join(", ")
    );
    let ink = kit::tone(st, Tone::Text3);
    let line = crate::jack_label(&p, &facts, st.font(Role::Caption), ink, rect.width() - 24.0);
    let elided = line.elided;
    let at = pos2(rect.left() + 12.0, rect.top() + 32.0 - line.size().y / 2.0);
    p.galley(at, line, ink);
    if elided {
        return r.on_hover_text(facts);
    }
    r
}

/// The selected composite: name, description, exposed controls, the version to insert,
/// Insert, and Rename and Delete for a user definition.
fn composite_detail(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    st: &Style,
) {
    let sel = ui_state.browser.composite.clone();
    let Some(d) = sel.and_then(|id| {
        composite_shelf(ui_state)
            .defs
            .iter()
            .find(|d| d.id == id)
            .cloned()
    }) else {
        kit::paragraph(
            ui,
            st,
            Role::Body,
            Tone::Text3,
            "Click a composite to see it; Insert puts a copy into the open patch.",
        );
        return;
    };
    let version = ui_state
        .browser
        .composite_version
        .filter(|v| d.versions.iter().any(|x| x.0 == *v))
        .unwrap_or(d.versions[0].0);
    kit::section(
        ui,
        st,
        if d.factory {
            "Composite · Factory"
        } else {
            "Composite · Your composites"
        },
    );
    let r = kit::label_truncated(ui, st, Role::Display, Tone::Text, &d.name);
    ui_state.record(format!("composite-card:{}", d.id), r.rect);
    if !d.help.is_empty() {
        kit::paragraph(ui, st, Role::Body, Tone::Text2, &d.help);
    }
    kit::gap(ui, st, 1);
    kit::section(ui, st, "Controls");
    let controls = if d.controls.is_empty() {
        "No exposed controls.".to_string()
    } else {
        d.controls.join(" · ")
    };
    let r = kit::paragraph(ui, st, Role::Body, Tone::Text2, controls);
    hit(ui_state, "composite-controls", &r);
    kit::gap(ui, st, 1);
    kit::section(ui, st, "Version");
    ui.horizontal_wrapped(|ui| {
        for (v, _) in &d.versions {
            let b = kit::Button::new(st, format!("v{v}")).small();
            let r = ui.add(if *v == version { b.primary() } else { b });
            ui_state.record(format!("composite-version:v{v}"), r.rect);
            if r.clicked() {
                ui_state.browser.composite_version = Some(*v);
            }
        }
    });
    if version != d.versions[0].0 {
        kit::paragraph(
            ui,
            st,
            Role::Caption,
            Tone::Text3,
            format!(
                "Name and controls above are v{}'s; Insert uses v{version}.",
                d.versions[0].0
            ),
        );
    }
    kit::gap(ui, st, 1);
    let blocked = insert_blocked(ui_state);
    let r = ui
        .add_enabled(
            blocked.is_none(),
            kit::Button::new(st, format!("Insert v{version}"))
                .primary()
                .min_width(ui.available_width()),
        )
        .tip(
            st,
            "Insert an independent copy into the open patch and show the rack",
        );
    hit(ui_state, "composite-insert", &r);
    if let Some(why) = blocked {
        kit::paragraph(ui, st, Role::Caption, Tone::Text3, why);
    }
    if r.clicked() {
        if let Err(e) = insert_composite(editor, ui_state, &d.id, version) {
            message(ui_state, e);
        }
    }
    if !d.factory {
        ui.horizontal(|ui| {
            let r = ui.add(kit::Button::new(st, "Rename").small().ghost());
            hit(ui_state, "composite-rename", &r);
            if r.clicked() {
                ui_state.browser.dialog = Some(Dialog::RenameComposite {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    error: None,
                });
            }
            let r = ui.add(
                kit::Button::new(st, "Delete")
                    .small()
                    .ghost()
                    .tone(Tone::Bad),
            );
            hit(ui_state, "composite-delete", &r);
            if r.clicked() {
                ui_state.browser.dialog = Some(Dialog::DeleteComposite {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    error: None,
                });
            }
        });
    }
    kit::paragraph(
        ui,
        st,
        Role::Caption,
        Tone::Text3,
        format!(
            "{} · {} version(s) · inside: {}",
            d.id,
            d.versions.len(),
            d.kinds.join(", ")
        ),
    );
}

/// Notes and chords for keyboard sounds, Start/Stop for pieces: always the sound in the rack
/// (a selected sound's own preview is `preview_well`). Drawn only when the rack sound plays.
fn play_section(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui) {
    let st = ui_state.style.clone();
    let st = &*st;
    let name = ui_state
        .doc
        .as_ref()
        .map_or(String::new(), |d| d.name.clone());
    kit::section(ui, st, "Play the rack sound");
    kit::label_truncated(
        ui,
        st,
        Role::Body,
        Tone::Text,
        format!("In the rack: {name}"),
    );
    let (keys, sequence) = Meta::play_of(editor.state());
    if keys {
        let mut chord_hits = Vec::new();
        let a = &mut ui_state.browser.audition;
        ui.horizontal(|ui| {
            let r = ui
                .add(kit::Button::new(st, "−8").small())
                .tip(st, "An octave down");
            chord_hits.push(("note-down".to_string(), r.rect));
            if r.clicked() {
                a.note = a.note.saturating_sub(12).max(24);
            }
            let r = kit::dropdown(ui, st, "audition-note", &note_name(a.note), 64.0, |ui| {
                for n in 36..=84 {
                    if kit::menu_item(ui, st, &note_name(n), a.note == n).clicked() {
                        a.note = n;
                    }
                }
            });
            chord_hits.push(("note".to_string(), r.rect));
            let r = ui
                .add(kit::Button::new(st, "+8").small())
                .tip(st, "An octave up");
            chord_hits.push(("note-up".to_string(), r.rect));
            if r.clicked() {
                a.note = (a.note + 12).min(96);
            }
        });
        ui.horizontal(|ui| {
            for c in [Chord::Single, Chord::Major, Chord::Minor] {
                let r = ui.add(
                    kit::Button::new(st, c.label())
                        .small()
                        .selected(a.chord == c),
                );
                chord_hits.push((format!("chord:{}", c.label()), r.rect));
                if r.clicked() {
                    a.chord = c;
                }
            }
        });
        ui.horizontal(|ui| {
            kit::label(ui, st, Role::Label, Tone::Text2, "Velocity");
            let mut v = f64::from(a.velocity);
            let txt = format!("{}", v as u8);
            let r = kit::slider(ui, st, &mut v, 1.0..=127.0, Some(1.0), &txt);
            a.velocity = v as u8;
            chord_hits.push(("velocity".to_string(), r.rect));
        });
        ui.horizontal(|ui| {
            kit::label(ui, st, Role::Label, Tone::Text2, "Length");
            let mut v = f64::from(a.secs);
            let txt = format!("{v:.2} s");
            let r = kit::slider(ui, st, &mut v, 0.25..=4.0, Some(0.25), &txt);
            a.secs = v as f32;
            chord_hits.push(("length".to_string(), r.rect));
        });
        let label = format!(
            "Play {}{}",
            note_name(a.note),
            match a.chord {
                Chord::Single => "",
                Chord::Major => " major",
                Chord::Minor => " minor",
            }
        );
        let help = format!(
            "Plays {} at velocity {} for {:.2} s into this sound's keyboard, like keys \
             held that long. One preview can't show a sound's whole range: try other notes.",
            a.notes()
                .iter()
                .map(|n| note_name(*n))
                .collect::<Vec<_>>()
                .join(" "),
            a.velocity,
            a.secs
        );
        let secs = a.secs as f64;
        let cmd = a.command(ui_state.sample_rate);
        for (k, r) in chord_hits {
            ui_state.record(k, r);
        }
        ui.horizontal(|ui| {
            let r = ui
                .add(kit::Button::new(st, label).icon(Ic::Play))
                .tip(st, &help);
            hit(ui_state, "play", &r);
            if r.clicked() {
                ui_state.launches.push(cmd);
                let now = ui.input(|i| i.time);
                ui_state.browser.preview_until = Some(now + secs);
            }
            let r = ui.add(
                kit::Button::new(st, "Stop")
                    .icon(Ic::Stop)
                    .enabled(ui_state.browser.preview_until.is_some()),
            );
            hit(ui_state, "stop-preview", &r);
            if r.clicked() {
                ui_state.launches.push(Command::PreviewStop);
                ui_state.browser.preview_until = None;
            }
            if ui_state.browser.preview_until.is_some() {
                kit::label(ui, st, Role::Caption, Tone::Accent, "sounding");
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100));
            }
        });
    }
    if sequence {
        let clocks: Vec<_> = editor
            .state()
            .modules
            .iter()
            .filter(|(_, m)| m.kind == "clock")
            .map(|(&id, _)| id)
            .collect();
        let running = clocks
            .iter()
            .any(|id| ui_state.clock_running.get(id).copied().unwrap_or(true));
        ui.horizontal(|ui| {
            let r = ui.add(
                kit::Button::new(st, "Start")
                    .icon(Ic::Play)
                    .primary()
                    .enabled(!running),
            );
            hit(ui_state, "start", &r);
            if r.clicked() {
                ui_state
                    .transport
                    .extend(clocks.iter().map(|&id| (id, Transport::Run)));
            }
            let r = ui.add(kit::Button::new(st, "Stop").icon(Ic::Stop).enabled(running));
            hit(ui_state, "stop", &r);
            if r.clicked() {
                ui_state
                    .transport
                    .extend(clocks.iter().map(|&id| (id, Transport::Stop)));
            }
            kit::label(
                ui,
                st,
                Role::Caption,
                if running { Tone::Accent } else { Tone::Text2 },
                if running {
                    "sequence running"
                } else {
                    "sequence stopped"
                },
            );
        });
        kit::paragraph(
            ui,
            st,
            Role::Caption,
            Tone::Text3,
            "Start and Stop run every clock in the sound (the clock's own buttons do the same).",
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Plain,
    Primary,
    Danger,
}

/// Focuses a dialog's first field once, when the dialog opens (`dialogs` clears the flag).
fn first_focus(ui: &egui::Ui, r: &egui::Response) {
    let id = egui::Id::new("dlg-focused");
    if !ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        // Asked for until the field reports it has it (the first frame of a modal is a sizing pass).
        if ui.memory(|m| m.has_focus(r.id)) {
            ui.data_mut(|d| d.insert_temp(id, true));
        } else {
            r.request_focus();
        }
    }
}

/// A 32 px dialog footer button (G4-SPEC §3); records its rect under `key` for the tests.
fn dialog_button(
    ui: &mut egui::Ui,
    st: &Style,
    hits: &mut Vec<(&'static str, Rect)>,
    key: &'static str,
    label: &str,
    look: Look,
) -> bool {
    let b = kit::Button::new(st, label).g4(32.0);
    let b = match look {
        Look::Plain => b,
        Look::Primary => b.primary(),
        // The mockup: a red label with no outline.
        Look::Danger => b.ghost().tone(Tone::Bad),
    };
    let r = ui.add(b);
    hits.push((key, r.rect));
    r.clicked()
}

/// A small modal whose footer is one action (`key`, `label`, `look`) and Cancel; `body` records
/// its own hit rects in the list it gets. Returns (action clicked, Cancel clicked or closed).
fn action_modal(
    ctx: &egui::Context,
    st: &Style,
    ui_state: &mut UiState,
    (id, title): (&str, &str),
    body: impl FnOnce(&mut egui::Ui, &mut Vec<(&'static str, Rect)>),
    (key, label, look): (&'static str, &str, Look),
) -> (bool, bool) {
    let (mut bh, mut fh) = (Vec::new(), Vec::new());
    let (mut ok, mut cancel) = (false, false);
    let closed = g4::modal_framed(
        ctx,
        st,
        id,
        Size::S,
        title,
        |ui| body(ui, &mut bh),
        |_| {},
        |ui| {
            ok = dialog_button(ui, st, &mut fh, key, label, look);
            cancel = dialog_button(ui, st, &mut fh, "dlg:cancel", "Cancel", Look::Plain);
        },
    );
    for (k, r) in bh.into_iter().chain(fh) {
        ui_state.record(k.into(), r);
    }
    (ok, cancel || closed)
}

/// The open dialog, if any (modal). Escape cancels it.
pub fn dialogs(editor: &mut PatchEditor, ui_state: &mut UiState, ctx: &egui::Context) {
    // The pick of "Choose folder…" in the Save as dialog (the dialog closed to make room).
    let choose_id = egui::Id::new("dlg-choose-folder");
    if ctx.data(|d| d.get_temp::<bool>(choose_id)).unwrap_or(false) {
        if let Some(p) = filebrowser::take(ui_state, Purpose::PatchSave) {
            ctx.data_mut(|d| d.remove::<bool>(choose_id));
            let p = p.to_string_lossy().into_owned();
            ui_state.browser.folder.clone_from(&p);
            save_to_folder(editor, ui_state, p);
        } else if !filebrowser::is_open(ui_state, Purpose::PatchSave) {
            ctx.data_mut(|d| d.remove::<bool>(choose_id));
        }
    }
    if io_busy(ui_state) {
        return;
    }
    let Some(dialog) = ui_state.browser.dialog.take() else {
        return;
    };
    let st = ui_state.style.clone();
    let st = &*st;
    // The dialog for the next frame, unless an action opened another (Save As from Save).
    let next = match dialog {
        Dialog::Unsaved { then, error } => {
            let name = ui_state
                .doc
                .as_ref()
                .map_or(String::new(), |d| d.name.clone());
            let what = match &then {
                Pending::Quit => "quitting",
                Pending::New => "starting a new sound",
                _ => "opening another sound",
            };
            let mut next = Some(Dialog::Unsaved {
                then: then.clone(),
                error: error.clone(),
            });
            let (mut fh, mut lh) = (Vec::new(), Vec::new());
            let (mut save_it, mut discard, mut cancel) = (false, false, false);
            let closed = g4::modal_framed(
                ctx,
                st,
                "dlg-unsaved",
                Size::S,
                "Unsaved changes",
                |ui| {
                    kit::paragraph(
                        ui,
                        st,
                        Role::Body,
                        Tone::Text,
                        format!("\u{201c}{name}\u{201d} has changes you haven\u{2019}t saved."),
                    );
                    kit::paragraph(
                        ui,
                        st,
                        Role::Body,
                        Tone::Text2,
                        format!("Save them before {what}?"),
                    );
                    if let Some(e) = &error {
                        kit::gap(ui, st, 1);
                        g4::banner(ui, st, Sev::Bad, "Could not save", Some(e));
                    }
                },
                |ui| {
                    discard =
                        dialog_button(ui, st, &mut lh, "dlg:discard", "Don't save", Look::Danger)
                },
                |ui| {
                    save_it = dialog_button(ui, st, &mut fh, "dlg:save", "Save", Look::Primary);
                    cancel = dialog_button(ui, st, &mut fh, "dlg:cancel", "Cancel", Look::Plain);
                },
            );
            for (k, r) in lh.into_iter().chain(fh) {
                ui_state.record(k.into(), r);
            }
            if save_it {
                next = save(editor, ui_state, Some(then.clone())).map(|e| Dialog::Unsaved {
                    then: then.clone(),
                    error: Some(e),
                });
            } else if discard {
                next = None;
                perform(editor, ui_state, then.clone());
            } else if cancel || closed {
                next = None;
            }
            next
        }
        Dialog::CodeNotice { entries, then } => match crate::code_notice::show(ctx, st, &entries) {
            None => Some(Dialog::CodeNotice { entries, then }),
            Some(open) => {
                let note = ui_state
                    .library
                    .as_mut()
                    .and_then(|l| l.remember_code_trust(&entries, open));
                if open {
                    perform(editor, ui_state, then);
                    if let Some(n) = note {
                        message(ui_state, n);
                    }
                } else {
                    message(
                        ui_state,
                        note.unwrap_or_else(|| "not opened: its code was not run".into()),
                    );
                }
                None
            }
        },
        Dialog::SaveAs {
            mut name,
            mut category,
            mut tags,
            mut taken,
            then,
            mut error,
        } => {
            // A confirmation belongs to the name it was offered for: editing the name drops it
            // (and its message), so Replace it can never send an old target with a new name.
            let stale = |taken: &Option<(String, String)>, name: &str| {
                taken
                    .as_ref()
                    .is_some_and(|(_, n)| n.to_lowercase() != name.trim().to_lowercase())
            };
            if stale(&taken, &name) {
                taken = None;
                error = None;
            }
            let replace_id = taken.as_ref().map(|(id, _)| id.clone());
            let retry = error.is_some() && taken.is_none();
            let is_taken = taken.is_some();
            let mut enter = false;
            let (mut bh, mut fh) = (Vec::new(), Vec::new());
            let (mut ok, mut replace, mut cancel, mut choose) = (false, false, false, false);
            let add_id = egui::Id::new("dlg-add-tag");
            let closed = g4::modal_framed(
                ctx,
                st,
                "dlg-save-as",
                Size::M,
                "Save as",
                |ui| {
                    if let Some(e) = &error {
                        let (sev, title) = if is_taken {
                            (Sev::Warn, "Name already in use")
                        } else {
                            (Sev::Bad, "Could not write the sound")
                        };
                        g4::banner(ui, st, sev, title, Some(e));
                        kit::gap(ui, st, 2);
                    } else {
                        kit::paragraph(
                            ui,
                            st,
                            Role::Body,
                            Tone::Text2,
                            "Saves a copy in Your Sounds. Factory sounds stay as they are.",
                        );
                        kit::gap(ui, st, 2);
                    }
                    let label = |ui: &mut egui::Ui, t: &str| {
                        ui.allocate_ui_with_layout(
                            vec2(96.0, st.metrics.field_h),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(kit::rich(st, Role::Body, Tone::Text2, t))
                                        .selectable(false),
                                )
                            },
                        );
                    };
                    ui.horizontal(|ui| {
                        label(ui, "Name");
                        let w = ui.available_width();
                        let r = kit::field(ui, st, &mut name, "", None, Some(w));
                        bh.push(("dlg:name", r.rect));
                        first_focus(ui, &r);
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            enter = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        label(ui, "Category");
                        let cur = category.clone();
                        kit::dropdown(ui, st, "dlg-category", &cur, 200.0, |ui| {
                            for c in CATEGORIES {
                                if kit::menu_item(ui, st, c, category == *c).clicked() {
                                    category = c.to_string();
                                }
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        label(ui, "Tags");
                        let mut list: Vec<String> = tags
                            .split(',')
                            .map(|t| t.trim().to_string())
                            .filter(|t| !t.is_empty())
                            .collect();
                        let mut gone = None;
                        for (i, t) in list.iter().enumerate() {
                            let r = g4::chip_label(ui, st, &format!("{t}  \u{d7}"), false, None);
                            let r = ui.interact(r.rect, add_id.with(i), Sense::click());
                            if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                gone = Some(i);
                            }
                        }
                        let mut add = ui
                            .data(|d| d.get_temp::<String>(add_id))
                            .unwrap_or_default();
                        let r = kit::field(ui, st, &mut add, "Add tag", None, Some(120.0));
                        let commit = (r.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                            || add.ends_with(',');
                        if commit {
                            let t = add.trim().trim_end_matches(',').trim().to_string();
                            if !t.is_empty() && !list.contains(&t) {
                                list.push(t);
                            }
                            add.clear();
                            r.request_focus();
                        }
                        if let Some(i) = gone {
                            list.remove(i);
                        }
                        ui.data_mut(|d| d.insert_temp(add_id, add));
                        tags = list.join(", ");
                    });
                },
                |_| {},
                |ui| {
                    let label = if retry { "Try again" } else { "Save" };
                    ok = dialog_button(ui, st, &mut fh, "dlg:save", label, Look::Primary);
                    if retry {
                        choose = dialog_button(
                            ui,
                            st,
                            &mut fh,
                            "dlg:choose-folder",
                            "Choose folder\u{2026}",
                            Look::Plain,
                        );
                    }
                    if replace_id.is_some() {
                        replace = dialog_button(
                            ui,
                            st,
                            &mut fh,
                            "dlg:replace",
                            "Replace it",
                            Look::Plain,
                        );
                    }
                    cancel = dialog_button(ui, st, &mut fh, "dlg:cancel", "Cancel", Look::Plain);
                },
            );
            for (k, r) in bh.into_iter().chain(fh) {
                ui_state.record(k.into(), r);
            }
            // The name may have been edited this frame: a Replace for the old name is void.
            let replace_ok = replace && !stale(&taken, &name);
            if choose {
                // The save goes to a folder picked in the file browser; the dialog closes.
                let hint = ui_state.browser.folder.clone();
                filebrowser::open(
                    ui_state,
                    Purpose::PatchSave,
                    "Save the patch to a folder",
                    Mode::Save,
                    filebrowser::FOLDERS,
                    name.trim(),
                    &hint,
                );
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("dlg-choose-folder"), true));
                None
            } else if cancel || closed {
                None
            } else if ok || enter || replace_ok {
                let target = if replace_ok { replace_id } else { None };
                save_as(
                    editor,
                    ui_state,
                    &name,
                    &category,
                    &tags,
                    target,
                    then.clone(),
                )
                .err()
                .map(|(taken, e)| Dialog::SaveAs {
                    name: name.clone(),
                    category: category.clone(),
                    tags: tags.clone(),
                    taken,
                    then: then.clone(),
                    error: Some(e),
                })
            } else {
                Some(Dialog::SaveAs {
                    name,
                    category,
                    tags,
                    taken,
                    then,
                    error,
                })
            }
        }
        Dialog::Rename {
            id,
            mut name,
            error,
        } => {
            let mut enter = false;
            let (mut bh, mut fh) = (Vec::new(), Vec::new());
            let (mut ok, mut cancel) = (false, false);
            let closed = g4::modal_framed(
                ctx,
                st,
                "dlg-rename",
                Size::S,
                "Rename sound",
                |ui| {
                    if let Some(e) = &error {
                        g4::banner(ui, st, Sev::Bad, "Not renamed", Some(e));
                        kit::gap(ui, st, 2);
                    }
                    let r = kit::field(ui, st, &mut name, "", None, None);
                    bh.push(("dlg:name", r.rect));
                    first_focus(ui, &r);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        enter = true;
                    }
                },
                |_| {},
                |ui| {
                    ok = dialog_button(ui, st, &mut fh, "dlg:save", "Rename", Look::Primary);
                    cancel = dialog_button(ui, st, &mut fh, "dlg:cancel", "Cancel", Look::Plain);
                },
            );
            for (k, r) in bh.into_iter().chain(fh) {
                ui_state.record(k.into(), r);
            }
            if cancel || closed {
                None
            } else if ok || enter {
                rename(ui_state, &id, &name).err().map(|e| Dialog::Rename {
                    id,
                    name,
                    error: Some(e),
                })
            } else {
                Some(Dialog::Rename { id, name, error })
            }
        }
        Dialog::RenameComposite {
            id,
            mut name,
            error,
        } => {
            let mut enter = false;
            let (ok, dismissed) = action_modal(
                ctx,
                st,
                ui_state,
                ("dlg-rename-composite", "Rename composite"),
                |ui, hits| {
                    if let Some(e) = &error {
                        g4::banner(ui, st, Sev::Bad, "Not renamed", Some(e));
                        kit::gap(ui, st, 2);
                    }
                    let r = kit::field(ui, st, &mut name, "", None, None);
                    hits.push(("dlg:name", r.rect));
                    first_focus(ui, &r);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        enter = true;
                    }
                    kit::paragraph(
                        ui,
                        st,
                        Role::Caption,
                        Tone::Text3,
                        "Changes the name shown in the library. Instances already in patches \
                         keep their own name.",
                    );
                },
                ("dlg:save", "Rename", Look::Primary),
            );
            // Ok(true): the dialog is done; Ok(false): it stays; Err: it stays with the reason.
            let done = if dismissed {
                Ok(true)
            } else if ok || enter {
                let root = user_root(ui_state);
                crate::composites::rename_definition(&root, &id, &name).map(|()| {
                    ui_state.browser.composites = None;
                    message(ui_state, format!("renamed to \"{}\"", name.trim()));
                    true
                })
            } else {
                Ok(false)
            };
            match done {
                Ok(true) => None,
                Ok(false) => Some(Dialog::RenameComposite { id, name, error }),
                Err(e) => Some(Dialog::RenameComposite {
                    id,
                    name,
                    error: Some(e),
                }),
            }
        }
        Dialog::DeleteComposite { id, name, error } => {
            let embedded = editor
                .state()
                .composites
                .values()
                .any(|c| c.definition.id == id);
            let (ok, dismissed) = action_modal(
                ctx,
                st,
                ui_state,
                ("dlg-delete-composite", "Delete composite?"),
                |ui, _| {
                    if let Some(e) = &error {
                        g4::banner(ui, st, Sev::Bad, "Not deleted", Some(e));
                        kit::gap(ui, st, 2);
                    }
                    kit::paragraph(
                        ui,
                        st,
                        Role::Body,
                        Tone::Text,
                        format!(
                            "\u{201c}{name}\u{201d} and all its versions are removed from Your \
                             composites."
                        ),
                    );
                    kit::paragraph(
                        ui,
                        st,
                        Role::Body,
                        Tone::Text2,
                        if embedded {
                            "The open patch has an instance of it. That instance, and any in \
                             other patches, keeps working and saving: each patch embeds its \
                             own copy."
                        } else {
                            "Instances already in patches keep working and saving: each patch \
                             embeds its own copy."
                        },
                    );
                },
                ("dlg:delete", "Delete", Look::Danger),
            );
            let done = if dismissed {
                Ok(true)
            } else if ok {
                let root = user_root(ui_state);
                crate::composites::delete_definition(&root, &id).map(|_| {
                    ui_state.browser.composites = None;
                    ui_state.browser.composite = None;
                    message(ui_state, format!("deleted \"{name}\" from Your composites"));
                    true
                })
            } else {
                Ok(false)
            };
            match done {
                Ok(true) => None,
                Ok(false) => Some(Dialog::DeleteComposite { id, name, error }),
                Err(e) => Some(Dialog::DeleteComposite {
                    id,
                    name,
                    error: Some(e),
                }),
            }
        }
        Dialog::DeleteSound {
            order,
            error,
            open_deleted,
        } => delete_dialog(editor, ui_state, ctx, st, order, error, open_deleted),
        Dialog::Restore => {
            let mut next = Some(Dialog::Restore);
            let redo = editor.can_redo();
            let at = ui_state
                .compare
                .reference
                .as_ref()
                .map_or(String::new(), |r| r.at.clone());
            let mut fh = Vec::new();
            let (mut ok, mut cancel) = (false, false);
            let closed = g4::modal_framed(
                ctx,
                st,
                "dlg-restore",
                Size::M,
                "Restore the reference?",
                |ui| {
                    kit::paragraph(
                        ui,
                        st,
                        Role::Body,
                        Tone::Text,
                        format!(
                            "Replaces the whole patch: values, cables, routes, labels, Perform \
                             pins and MIDI mappings, with the reference captured {at}."
                        ),
                    );
                    kit::gap(ui, st, 1);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        kit::icon(ui.painter(), Ic::Undo, r.center(), 16.0, st.roles.text3);
                        kit::paragraph(
                            ui,
                            st,
                            Role::Body,
                            Tone::Text2,
                            "One undo step brings your version back.",
                        );
                    });
                    if redo {
                        kit::paragraph(
                            ui,
                            st,
                            Role::Caption,
                            Tone::Bad,
                            "Like any edit, it replaces the steps you could Redo right now.",
                        );
                    }
                },
                |_| {},
                |ui| {
                    ok = dialog_button(ui, st, &mut fh, "dlg:restore", "Restore", Look::Primary);
                    cancel = dialog_button(ui, st, &mut fh, "dlg:cancel", "Cancel", Look::Plain);
                },
            );
            for (k, r) in fh {
                ui_state.record(k.into(), r);
            }
            if ok {
                let m = crate::compare::restore(editor, ui_state);
                message(ui_state, m);
                next = None;
            } else if cancel || closed {
                next = None;
            }
            next
        }
    };
    if next.is_none() {
        ctx.data_mut(|d| d.remove::<bool>(egui::Id::new("dlg-focused")));
    }
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    if ui_state.browser.dialog.is_none() && !escape {
        ui_state.browser.dialog = next;
    }
}

/// The name of library sound `id`; of one that is gone, its file's.
fn sound_name(ui: &UiState, id: &str) -> String {
    ui.library.as_ref().and_then(|l| l.get(id)).map_or_else(
        || id.strip_prefix("user:").unwrap_or(id).to_string(),
        |e| e.meta.name.clone(),
    )
}

/// Whether the open patch is library sound `id`, opened from the list or by its path. Holds
/// after the file is gone, when only its folder can still be resolved.
fn is_open(ui: &UiState, id: &str) -> bool {
    use std::path::Path;
    let abs = |p: &Path| {
        let gone = || Some(p.parent()?.canonicalize().ok()?.join(p.file_name()?));
        (p.canonicalize().ok().or_else(gone)).unwrap_or_else(|| p.to_path_buf())
    };
    match (ui.doc.as_ref().map(|d| &d.origin), &ui.library) {
        (Some(DocOrigin::Library(open)), _) => open == id,
        (Some(DocOrigin::Folder(path)), Some(lib)) => {
            let path = abs(Path::new(path));
            match (lib.get(id), id.strip_prefix("user:")) {
                (Some(e), _) => path == abs(&e.dir),
                (None, Some(stem)) => {
                    crate::library::is_kabl_path(&path)
                        && path.with_extension("") == abs(&lib.sounds_dir().join(stem))
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// What the message after a delete says: `text`, that the rack holds a deleted patch, and that
/// `library.json` could not be written.
fn delete_message(ui: &mut UiState, mut text: String, open_deleted: bool, note: Option<String>) {
    if open_deleted {
        text += "; the open patch is still in the rack, not saved anywhere";
    }
    if let Some(note) = note {
        text += &format!("; {note}");
    }
    message(ui, text);
}

/// The delete prompt for user sound `id` (called `name`), from what is on disk now. `None`,
/// with a message, when its file is gone and nothing refers to it.
fn delete_prompt(
    ui: &mut UiState,
    id: &str,
    name: &str,
    error: Option<String>,
    open_deleted: bool,
) -> Option<Dialog> {
    let lib = ui.library.as_mut()?;
    lib.rescan();
    let order = lib.delete_order(id);
    if lib.get(id).is_none() && order.len() == 1 {
        // Nothing is left to remove: this lets go of the sound as any delete does.
        match delete_sound(ui, id) {
            Ok((open, note)) => {
                let text = format!("\"{name}\" is already gone");
                delete_message(ui, text, open || open_deleted, note);
            }
            Err(e) => message(ui, e.to_string()),
        }
        return None;
    }
    ui.browser.delete_notes = delete_notes(ui, &order, name);
    let error = error.map(|e| match open_deleted {
        true => format!("{e} The open patch is still in the rack, not saved anywhere."),
        false => e,
    });
    Some(Dialog::DeleteSound {
        order,
        error,
        open_deleted,
    })
}

/// The lines of `Browser::delete_notes` for a delete of `order`, whose last sound is `name`.
fn delete_notes(ui: &UiState, order: &[String], name: &str) -> Vec<String> {
    let mut unreadable: Vec<String> = ui
        .library
        .iter()
        .flat_map(|l| &l.entries)
        .filter(|e| e.unreadable && e.origin == Origin::User && order.last() != Some(&e.id))
        .map(|e| {
            e.dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    // Per composite: its newest version's name, and the listed sounds any version uses.
    let mut composites: BTreeMap<String, (u32, String, BTreeSet<String>)> = BTreeMap::new();
    let root = user_root(ui);
    for file in crate::composites::entries(&root) {
        let Ok(pkg) = crate::panels::read_package(&file) else {
            let rel = file.strip_prefix(&root).unwrap_or(&file);
            unreadable.push(rel.display().to_string());
            continue;
        };
        let instance = &pkg.patch.composites[&pkg.root];
        let c = composites
            .entry(instance.definition.id.clone())
            .or_default();
        if instance.definition.version >= c.0 {
            (c.0, c.1) = (instance.definition.version, instance.name.clone());
        }
        let used = pkg.patch.sounds.values().map(|s| &s.preset);
        c.2.extend(used.filter(|p| order.contains(p)).cloned());
    }
    composites.retain(|_, c| !c.2.is_empty());
    let mut notes = Vec::new();
    let quoted = |names: Vec<&str>| {
        let q: Vec<_> = names
            .iter()
            .map(|n| format!("\u{201c}{n}\u{201d}"))
            .collect();
        q.join(", ")
    };
    let names = quoted(composites.values().map(|c| c.1.as_str()).collect());
    let used: BTreeSet<&String> = composites.values().flat_map(|c| &c.2).collect();
    match (composites.len(), used.first()) {
        (1, Some(sound)) if used.len() == 1 => notes.push(format!(
            "Your composite {names} uses {}. It stays, and that part will be missing when you \
             insert it.",
            quoted(vec![&sound_name(ui, sound)])
        )),
        (1, _) => notes.push(format!(
            "Your composite {names} uses Sounds listed here. It stays, and those parts will be \
             missing when you insert it."
        )),
        (2.., _) => notes.push(format!(
            "Your composites {names} use Sounds listed here. They stay, and those parts will be \
             missing when you insert them."
        )),
        (0, _) => {}
    }
    if !unreadable.is_empty() {
        notes.push(format!(
            "Couldn't read {}, so {} may use {}.",
            unreadable.join(", "),
            if unreadable.len() == 1 { "it" } else { "they" },
            quoted(vec![name])
        ));
    }
    notes
}

/// Deletes user sound `id` and drops what the app remembers of it: a new sound may take its
/// id. Returns whether it was the open patch, and the note of [`Library::forget`].
fn delete_sound(ui: &mut UiState, id: &str) -> Result<(bool, Option<String>), LibError> {
    let open = is_open(ui, id);
    let note = match ui.library.as_mut() {
        Some(lib) => lib.delete(id)?,
        None => None,
    };
    let b = &mut ui.browser;
    if b.clips.busy(id) {
        b.clips.stop();
    }
    b.clips.forget(id);
    b.macros.remove(id);
    if b.selected.as_deref() == Some(id) {
        b.selected = None;
    }
    if let Some(d) = ui.doc.as_mut().filter(|_| open) {
        // Save would otherwise write the deleted file again, or over a new sound with its id.
        d.origin = DocOrigin::New;
    }
    Ok((open, note))
}

/// Deletes the sounds the prompt showed. Returns the prompt again when what is on disk no
/// longer matches it (nothing is deleted) or a file could not be removed (the rest stays).
fn delete_sounds(ui: &mut UiState, shown: &[String], mut open_deleted: bool) -> Option<Dialog> {
    let id = shown.last()?;
    let names: Vec<String> = shown.iter().map(|id| sound_name(ui, id)).collect();
    let name = names.last()?;
    let changed = "What uses it has changed. Check the list.";
    let prompt = delete_prompt(ui, id, name, Some(changed.into()), open_deleted);
    if !matches!(&prompt, Some(Dialog::DeleteSound { order, .. }) if order == shown) {
        return prompt;
    }
    // What can never be removed is found out before anything is.
    let lib = ui.library.as_ref()?;
    let mut failed =
        (shown.iter().enumerate()).find_map(|(at, id)| lib.check_delete(id).err().map(|e| (at, e)));
    let mut done = 0;
    let mut note = None;
    while failed.is_none() && done < shown.len() {
        match delete_sound(ui, &shown[done]) {
            Ok((open, n)) => {
                open_deleted |= open;
                // Each delete writes the whole file, so the last note is the one that holds.
                note = n;
                done += 1;
            }
            Err(e) => failed = Some((done, e)),
        }
    }
    if let Some((at, e)) = failed {
        log::warn!(target: "library", "delete failed deleted={done} of={} error={}", shown.len(), e.log_text());
        let mut text = format!("Couldn't delete {}: {e}.", names[at]);
        if done > 0 {
            text = format!("Deleted: {}. {text}", names[..done].join(", "));
        }
        if let Some(n) = note {
            message(ui, n);
        }
        return delete_prompt(ui, id, name, Some(text), open_deleted);
    }
    log::info!(target: "library", "delete ok deleted={done}");
    ui.library.as_mut()?.rescan();
    let mut text = format!("deleted \"{name}\"");
    if done > 1 {
        text += &format!(" and {} more", done - 1);
    }
    delete_message(ui, text, open_deleted, note);
    None
}

/// The delete prompt: one row per dependant, direct ones first, and what the delete can't
/// cover. Returns the dialog for the next frame.
fn delete_dialog(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ctx: &egui::Context,
    st: &Style,
    order: Vec<String>,
    error: Option<String>,
    open_deleted: bool,
) -> Option<Dialog> {
    let name = order
        .last()
        .map_or(String::new(), |id| sound_name(ui_state, id));
    // Breadth first from the sound: a row names the first listed sound its entry refers to, so
    // no row comes before the one it names.
    let mut rows: Vec<(&Entry, String)> = Vec::new();
    let mut listed: Vec<&str> = order.last().map(String::as_str).into_iter().collect();
    let mut at = 0;
    while let (Some(&id), Some(lib)) = (listed.get(at), &ui_state.library) {
        for e in lib.used_by(id) {
            if !listed.contains(&e.id.as_str()) {
                listed.push(&e.id);
                let used = sound_name(ui_state, id);
                rows.push((e, format!("{used} is used in {}", name_and_kind(e))));
            }
        }
        at += 1;
    }
    // The delete never leaves the rack with a part whose sound it removed.
    let in_rack = (editor.state().sounds.values())
        .find(|s| order.contains(&s.preset))
        .map(|s| sound_name(ui_state, &s.preset));
    let mut hits: Vec<(String, Rect)> = Vec::new();
    let mut fh = Vec::new();
    let mut edit = None;
    let (mut ok, mut cancel) = (false, false);
    let closed = g4::modal_framed(
        ctx,
        st,
        "dlg-delete-sound",
        Size::M,
        if rows.is_empty() {
            "Delete sound?"
        } else {
            "Delete sound in use?"
        },
        |ui| {
            // Each part that grows with the library scrolls, so the footer stays on screen.
            if let Some(e) = &error {
                egui::ScrollArea::vertical()
                    .id_salt(("dlg-delete-error", e))
                    .max_height(110.0)
                    .show_owned(ui, |ui| {
                        g4::banner(ui, st, Sev::Bad, "Not deleted", Some(e));
                    });
                kit::gap(ui, st, 2);
            }
            if !rows.is_empty() {
                egui::ScrollArea::vertical()
                    .id_salt("dlg-delete-rows")
                    .max_height(240.0)
                    .show_owned(ui, |ui| {
                        for (e, text) in &rows {
                            ui.horizontal(|ui| {
                                let edit_w = 56.0;
                                ui.vertical(|ui| {
                                    ui.set_width(ui.available_width() - edit_w);
                                    // Puts the first line level with the button's label.
                                    kit::gap(ui, st, 1);
                                    kit::paragraph(ui, st, Role::Body, Tone::Text, text);
                                });
                                let r = ui
                                    .add(kit::Button::new(st, "Edit").small())
                                    .tip(st, &format!("Open {}", e.meta.name));
                                hits.push((format!("dlg:edit:{}", e.id), r.rect));
                                if r.clicked() {
                                    edit = Some(e.id.clone());
                                }
                            });
                        }
                    });
                kit::gap(ui, st, 1);
            }
            let text = match &in_rack {
                Some(used) => format!(
                    "The open patch uses \u{201c}{used}\u{201d}. Make that part local, remove it, or \
                     open another patch first."
                ),
                None if rows.is_empty() => format!(
                    "\u{201c}{name}\u{201d} is removed from Your Sounds. This can't be undone."
                ),
                None => format!(
                    "Delete all removes these {} sounds. This can't be undone.",
                    order.len()
                ),
            };
            kit::paragraph(ui, st, Role::Body, Tone::Text, text);
            if !ui_state.browser.delete_notes.is_empty() {
                egui::ScrollArea::vertical()
                    .id_salt("dlg-delete-notes")
                    .max_height(110.0)
                    .show_owned(ui, |ui| {
                        for note in &ui_state.browser.delete_notes {
                            kit::gap(ui, st, 1);
                            kit::paragraph(ui, st, Role::Body, Tone::Warn, note);
                        }
                    });
            }
            kit::gap(ui, st, 1);
            kit::paragraph(
                ui,
                st,
                Role::Caption,
                Tone::Text3,
                "Patches saved outside Your Sounds and DAW projects are not checked.",
            );
        },
        |_| {},
        |ui| {
            if in_rack.is_none() {
                let label = if rows.is_empty() {
                    "Delete"
                } else {
                    "Delete all"
                };
                ok = dialog_button(ui, st, &mut fh, "dlg:delete", label, Look::Danger);
            }
            cancel = dialog_button(ui, st, &mut fh, "dlg:cancel", "Cancel", Look::Plain);
        },
    );
    for (k, r) in hits {
        ui_state.record(k, r);
    }
    for (k, r) in fh {
        ui_state.record(k.into(), r);
    }
    if let Some(id) = edit {
        ui_state.browser_open = false;
        ui_state.perform_open = false;
        // Loading the open patch again would drop its unsaved edits.
        if !is_open(ui_state, &id) {
            request(editor, ui_state, Pending::Open(id));
        }
        None
    } else if cancel || closed {
        None
    } else if ok {
        delete_sounds(ui_state, &order, open_deleted)
    } else {
        Some(Dialog::DeleteSound {
            order,
            error,
            open_deleted,
        })
    }
}

fn rename(ui_state: &mut UiState, id: &str, name: &str) -> Result<(), String> {
    let lib = ui_state
        .library
        .as_mut()
        .ok_or("the sound library isn't available")?;
    let meta = lib.get(id).map(|e| e.meta.clone()).unwrap_or_default();
    let name = name.trim().to_string();
    match lib.set_meta(
        id,
        Meta {
            name: name.clone(),
            ..meta
        },
    ) {
        Ok(()) => {
            if let Some(d) = ui_state
                .doc
                .as_mut()
                .filter(|d| d.origin == DocOrigin::Library(id.to_string()))
            {
                d.name = name.clone();
            }
            message(ui_state, format!("renamed to \"{name}\""));
            Ok(())
        }
        Err(LibError::NameTaken(_)) => Err(format!("\"{name}\" is already in Your Sounds.")),
        Err(e) => Err(format!("Not renamed: {e}")),
    }
}

/// Library for `Library::open` with the default locations.
pub fn open_library() -> Library {
    Library::open(
        crate::library::find_factory_dir(),
        crate::library::default_user_root(),
    )
}

/// After opening a patch whose code could not run: one toast naming each module's id, version
/// and cause (it replaces the "opened ..." note, which would hide the warning).
fn stand_in_warning(editor: &PatchEditor, ui: &mut UiState) {
    let mut w = crate::code_notice::warnings(editor.state());
    w.extend(crate::module_install::missing_report(editor.state()));
    if !w.is_empty() {
        message(ui, w.join(" | "));
    }
}
