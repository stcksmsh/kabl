//! Cue groups data model: 32 cues, `cue<N>.group`, `group<G>.on` and the `group<G>` label
//! survive save, load and undo; deleting a group or the cues module leaves nothing behind; and
//! every factory patch saves back byte for byte.

use std::path::{Path, PathBuf};

use kabl_core::{format, ModuleId, Op, ParamTarget, PatchState, Vec2};
use kabl_ui::{cues, PatchEditor};

struct Rig {
    editor: PatchEditor,
    cues: ModuleId,
}

fn rig() -> Rig {
    let mut editor = PatchEditor::new();
    let at = Vec2 { x: 0.0, y: 0.0 };
    editor.add_module("clock", at);
    editor.add_module("seq", at);
    editor.add_module("seq", at);
    editor.add_module("macro", at);
    let cues = editor.add_module("cues", at);
    Rig { editor, cues }
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("cg2_model")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn reload(editor: &PatchEditor, name: &str) -> PatchState {
    let dir = scratch(name);
    format::save(&dir, editor.log()).unwrap();
    format::load(&dir).unwrap().state().clone()
}

fn raw(editor: &mut PatchEditor, id: ModuleId, param: &str, value: f32) {
    editor.edit(vec![Op::SetParam {
        target: ParamTarget::Module {
            id,
            param: param.into(),
        },
        value,
    }]);
}

#[test]
fn thirty_two_dense_cues_load_save_and_reload_identically() {
    let Rig {
        mut editor,
        cues: id,
    } = rig();
    let macro_id = editor
        .state()
        .modules
        .iter()
        .find(|(_, m)| m.kind == "macro")
        .map(|(&i, _)| i)
        .unwrap();
    for n in 1..=32 {
        assert_eq!(
            cues::add(&mut editor, id, &|s| (s as usize + n) % 4),
            Some(n)
        );
        cues::store_macros(&mut editor, id, n, &|_, k| (n as f32 + k as f32) / 64.0);
        cues::set_morph(&mut editor, id, n, 2.0);
        cues::set_timing(
            &mut editor,
            id,
            n,
            kabl_engine::patch_engine::Timing::NextStep,
        );
        cues::rename(&mut editor, id, n, &format!("Part {n}"));
        cues::set_macro(&mut editor, id, n, macro_id, 0, Some(0.5));
    }
    assert_eq!(cues::add(&mut editor, id, &|_| 0), None);
    let before = cues::cues(editor.state(), id);
    assert_eq!(
        before.iter().map(|c| c.n).collect::<Vec<_>>(),
        (1..=32).collect::<Vec<_>>()
    );
    assert!(before
        .iter()
        .all(|c| !c.macros.is_empty() && c.targets.len() == 2));

    let back = reload(&editor, "thirty_two");
    assert_eq!(&back, editor.state());
    assert_eq!(cues::cues(&back, id), before);
    assert!(back.modules[&id].params.len() <= kabl_core::MAX_MODULE_PARAMS);
}

#[test]
fn group_keys_and_names_save_load_and_undo() {
    let Rig {
        mut editor,
        cues: id,
    } = rig();
    for _ in 0..3 {
        cues::add(&mut editor, id, &|_| 0);
    }
    let start = editor.state().clone();
    assert_eq!(cues::add_group(&mut editor, id), Some(1));
    assert_eq!(cues::add_group(&mut editor, id), Some(2));
    cues::rename_group(&mut editor, id, 1, "Drums");
    cues::set_group(&mut editor, id, 2, 1);
    cues::set_group(&mut editor, id, 3, 2);
    let full = editor.state().clone();

    let back = reload(&editor, "groups");
    assert_eq!(back, full);
    let params = &back.modules[&id].params;
    assert_eq!(params.get("group1.on"), Some(&1.0));
    assert_eq!(params.get("group2.on"), Some(&1.0));
    assert_eq!(params.get("cue2.group"), Some(&1.0));
    assert_eq!(params.get("cue3.group"), Some(&2.0));
    assert_eq!(back.label(id, "group1"), Some("Drums"));
    assert_eq!(back.label(id, "group2"), Some("Group 2"));
    assert_eq!(
        cues::groups(&back, id),
        vec![
            cues::Group {
                g: 1,
                name: "Drums".into()
            },
            cues::Group {
                g: 2,
                name: "Group 2".into()
            },
        ]
    );
    assert_eq!(
        (1..=3)
            .map(|n| cues::group_of(&back, id, n))
            .collect::<Vec<_>>(),
        vec![0, 1, 2]
    );

    assert!(editor.undo());
    assert_eq!(cues::group_of(editor.state(), id, 3), 0);
    assert!(editor.undo());
    assert_eq!(cues::group_of(editor.state(), id, 2), 0);
    assert!(editor.undo());
    assert_eq!(editor.state().label(id, "group1"), Some("Group 1"));
    assert!(editor.undo());
    assert!(editor.undo());
    assert_eq!(editor.state(), &start);
    assert!(cues::groups(editor.state(), id).is_empty());
    for _ in 0..5 {
        assert!(editor.redo());
    }
    assert_eq!(editor.state(), &full);
}

#[test]
fn deleting_a_group_moves_its_cues_to_sections_in_one_undo_step() {
    let Rig {
        mut editor,
        cues: id,
    } = rig();
    for _ in 0..4 {
        cues::add(&mut editor, id, &|_| 0);
    }
    cues::add_group(&mut editor, id);
    cues::add_group(&mut editor, id);
    cues::rename_group(&mut editor, id, 1, "Stab");
    cues::set_group(&mut editor, id, 1, 1);
    cues::set_group(&mut editor, id, 2, 1);
    cues::set_group(&mut editor, id, 3, 2);
    let before = editor.state().clone();

    cues::delete_group(&mut editor, id, 1);
    let s = editor.state();
    assert_eq!(
        (1..=4)
            .map(|n| cues::group_of(s, id, n))
            .collect::<Vec<_>>(),
        vec![0, 0, 2, 0]
    );
    let params = &s.modules[&id].params;
    assert!(!params.contains_key("group1.on"));
    assert!(!params.contains_key("cue1.group") && !params.contains_key("cue2.group"));
    assert_eq!(s.label(id, "group1"), None);
    assert_eq!(
        cues::groups(s, id).iter().map(|g| g.g).collect::<Vec<_>>(),
        vec![2]
    );

    assert!(editor.undo());
    assert_eq!(editor.state(), &before);
}

#[test]
fn group_values_out_of_range_or_naming_a_missing_group_read_as_sections_and_are_kept() {
    let Rig {
        mut editor,
        cues: id,
    } = rig();
    for _ in 0..3 {
        cues::add(&mut editor, id, &|_| 0);
    }
    raw(&mut editor, id, "cue1.group", 3.0);
    raw(&mut editor, id, "cue2.group", 7.0);
    raw(&mut editor, id, "cue3.group", -1.0);
    raw(&mut editor, id, "cue33.on", 1.0);
    raw(&mut editor, id, "group9.on", 1.0);
    let s = editor.state();
    assert_eq!(
        (1..=3)
            .map(|n| cues::group_of(s, id, n))
            .collect::<Vec<_>>(),
        vec![0, 0, 0]
    );
    assert!(cues::groups(s, id).is_empty());
    assert_eq!(cues::cues(s, id).len(), 3);

    let back = reload(&editor, "missing_group");
    assert_eq!(&back, editor.state());
    assert_eq!(back.modules[&id].params.get("cue1.group"), Some(&3.0));
}

#[test]
fn deleting_the_cues_module_leaves_no_group_keys_and_undo_restores_them() {
    let Rig {
        mut editor,
        cues: id,
    } = rig();
    cues::add(&mut editor, id, &|_| 0);
    cues::add_group(&mut editor, id);
    cues::set_group(&mut editor, id, 1, 1);
    let before = editor.state().clone();

    editor.remove_module(id);
    let s = editor.state();
    assert!(!s.modules.contains_key(&id) && !s.labels.contains_key(&id));
    assert!(s
        .modules
        .values()
        .flat_map(|m| m.params.keys())
        .all(|k| !k.starts_with("group") && !k.ends_with(".group")));

    assert!(editor.undo());
    assert_eq!(editor.state(), &before);
}

fn patch_dirs(dir: &Path, out: &mut Vec<PathBuf>) {
    if dir.join("meta.toml").exists() {
        out.push(dir.to_path_buf());
    }
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() {
            patch_dirs(&e.path(), out);
        }
    }
}

#[test]
fn every_factory_patch_saves_back_byte_identical() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches");
    let mut dirs = Vec::new();
    patch_dirs(&root, &mut dirs);
    assert!(dirs.len() > 100, "factory patches not found");
    let out = scratch("factory");
    for dir in dirs {
        let editor = PatchEditor::from_log(format::load(&dir).unwrap());
        for (&id, m) in &editor.state().modules {
            if m.kind == "cues" {
                cues::cues(editor.state(), id);
                cues::groups(editor.state(), id);
            }
        }
        let to = out.join(dir.strip_prefix(&root).unwrap());
        format::save(&to, editor.log()).unwrap();
        for f in ["log.jsonl", "checkpoint.json", "meta.toml"] {
            assert!(
                std::fs::read(dir.join(f)).unwrap() == std::fs::read(to.join(f)).unwrap(),
                "{} {f} differs after load and save",
                dir.display()
            );
        }
    }
}
