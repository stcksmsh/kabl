//! KeyLab pad banks per patch: `pads.a` / `pads.b` on the cues module say whether bank A or B
//! launches cues or plays notes. Unset, bank A launches and bank B does only with part groups.
//! Each combination routes as stated, the modes save and load, a change is one undo step, and
//! factory patches carry no mode (their byte-for-byte round trip is `cg2_model`).

use std::path::{Path, PathBuf};

use kabl_core::{format, ModuleId, Vec2};
use kabl_ui::{cues, perform, PatchEditor, UiState};

const PORT: &str = "KL Essential 49 mk3 MIDI 24:0";
/// Bank A pad 1 and bank B pad 1, as the KeyLab sends them on channel 10 (manual 1.0.0, 4.5).
const A1: u8 = 40;
const B1: u8 = 48;

struct Rig {
    editor: PatchEditor,
    ui: UiState,
    last: perform::LastTap,
    id: ModuleId,
    section: usize,
    part: usize,
    now: f64,
}

/// A clock, a sequencer and a cues module with part group 1, one section and one cue in the
/// group, so bank A pad 1 is the section and bank B pad 1 the group's cue.
fn rig() -> Rig {
    let mut editor = PatchEditor::new();
    let at = Vec2 { x: 0.0, y: 0.0 };
    editor.add_module("clock", at);
    editor.add_module("seq", at);
    let id = editor.add_module("cues", at);
    cues::add_group(&mut editor, id).unwrap();
    let section = cues::add(&mut editor, id, &|_| 0).unwrap();
    let part = cues::add(&mut editor, id, &|_| 0).unwrap();
    cues::set_group(&mut editor, id, part, 1);
    Rig {
        editor,
        ui: UiState::default(),
        last: None,
        id,
        section,
        part,
        now: 0.0,
    }
}

/// What a press of the pad sending `note` does: `Err(())` it plays the patch as a note,
/// `Ok(cue)` it is taken as a pad and launches `cue`, if any.
type Press = Result<Option<usize>, ()>;

impl Rig {
    fn press(&mut self, note: u8) -> Press {
        let Some(pad) = perform::cue_pads(self.editor.state(), Some(PORT))
            .and_then(|p| p.cue(&[0x99, note, 100]))
        else {
            return Err(());
        };
        self.now += 1.0;
        self.ui.last_cue.clear();
        perform::tap_cue(&self.editor, &mut self.ui, &mut self.last, pad, self.now);
        assert_eq!(self.ui.last_message, None);
        Ok(self.ui.last_cue.get(&self.id).copied())
    }

    fn modes(&self) -> [bool; 2] {
        [0, 1].map(|b| cues::pads_launch(self.editor.state(), self.id, b))
    }
}

/// With part groups and no stored mode, both banks launch: A the section, B the group's cue.
#[test]
fn a_grouped_patch_launches_on_both_banks_by_default() {
    let mut r = rig();
    assert_eq!(r.modes(), [true, true]);
    assert_eq!(r.press(A1), Ok(Some(r.section)));
    assert_eq!(r.press(B1), Ok(Some(r.part)));
}

/// Each of the four combinations on a grouped patch: a bank in Cues launches its cue, a bank in
/// Notes plays.
#[test]
fn each_combination_routes_each_bank() {
    for a in [true, false] {
        for b in [true, false] {
            let mut r = rig();
            cues::set_pads_launch(&mut r.editor, r.id, 0, a);
            cues::set_pads_launch(&mut r.editor, r.id, 1, b);
            assert_eq!(r.modes(), [a, b]);
            let want = |launch: bool, n: usize| if launch { Ok(Some(n)) } else { Err(()) };
            assert_eq!(r.press(A1), want(a, r.section), "A cues {a}, B cues {b}");
            assert_eq!(r.press(B1), want(b, r.part), "A cues {a}, B cues {b}");
            // Note-offs always play, whatever the bank does.
            let pads = perform::cue_pads(r.editor.state(), Some(PORT)).unwrap();
            assert_eq!(pads.cue(&[0x89, A1, 0]), None);
            assert_eq!(pads.cue(&[0x89, B1, 0]), None);
        }
    }
}

/// A flat patch: unset, bank B plays and bank A launches; bank B set to Cues is taken as a pad
/// and launches nothing.
#[test]
fn a_flat_patch_plays_bank_b_unless_set_to_cues() {
    let mut editor = PatchEditor::new();
    let at = Vec2 { x: 0.0, y: 0.0 };
    editor.add_module("clock", at);
    editor.add_module("seq", at);
    let id = editor.add_module("cues", at);
    let n = cues::add(&mut editor, id, &|_| 0).unwrap();
    let mut r = Rig {
        editor,
        ui: UiState::default(),
        last: None,
        id,
        section: n,
        part: 0,
        now: 0.0,
    };
    assert_eq!(r.modes(), [true, false]);
    assert_eq!(r.press(A1), Ok(Some(n)));
    assert_eq!(r.press(B1), Err(()));
    cues::set_pads_launch(&mut r.editor, id, 1, true);
    assert_eq!(r.press(B1), Ok(None));
}

/// No KeyLab port: no default pads, whatever the modes.
#[test]
fn another_port_has_no_pads() {
    let mut r = rig();
    cues::set_pads_launch(&mut r.editor, r.id, 1, true);
    assert_eq!(
        perform::cue_pads(r.editor.state(), Some("Some Synth MIDI 1")),
        None
    );
    assert_eq!(perform::cue_pads(r.editor.state(), None), None);
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("pad_modes")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Set, save, reload: the same modes, stored under `pads.a` = 1 (Notes) and `pads.b` = 0
/// (Cues), on a flat patch where both differ from the defaults.
#[test]
fn modes_save_and_load_per_patch() {
    let mut editor = PatchEditor::new();
    let id = editor.add_module("cues", Vec2 { x: 0.0, y: 0.0 });
    cues::set_pads_launch(&mut editor, id, 0, false);
    cues::set_pads_launch(&mut editor, id, 1, true);
    let params = &editor.state().modules[&id].params;
    assert_eq!(params.get("pads.a"), Some(&1.0));
    assert_eq!(params.get("pads.b"), Some(&0.0));
    let dir = scratch("save");
    format::save(&dir, editor.log()).unwrap();
    let loaded = PatchEditor::from_log(format::load(&dir).unwrap());
    assert_eq!(loaded.state(), editor.state());
    let modes = [0, 1].map(|b| cues::pads_launch(loaded.state(), id, b));
    assert_eq!(modes, [false, true]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A mode change is one undo step; undo restores the routing, redo reapplies it.
#[test]
fn a_mode_change_is_one_undo_step() {
    let mut r = rig();
    let entries = r.editor.log().entries().len();
    cues::set_pads_launch(&mut r.editor, r.id, 1, false);
    assert_eq!(r.editor.log().entries().len(), entries + 1);
    assert_eq!(r.press(B1), Err(()));
    assert!(r.editor.undo());
    assert_eq!(r.modes(), [true, true]);
    assert_eq!(r.press(B1), Ok(Some(r.part)));
    assert!(r.editor.redo());
    assert_eq!(r.press(B1), Err(()));
}

/// Factory patches with cues store no mode: bank A launches, bank B as their groups say.
#[test]
fn factory_cue_patches_store_no_mode() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches");
    for name in ["cue-macros", "grid-cues"] {
        let editor = PatchEditor::from_log(format::load(&root.join(name)).unwrap());
        let state = editor.state();
        let (&id, m) = (state.modules.iter())
            .find(|(_, m)| m.kind == "cues")
            .unwrap();
        assert!(!m.params.keys().any(|k| k.starts_with("pads.")), "{name}");
        assert!(cues::pads_launch(state, id, 0));
        let grouped = !cues::groups(state, id).is_empty();
        assert_eq!(cues::pads_launch(state, id, 1), grouped, "{name}");
    }
}
