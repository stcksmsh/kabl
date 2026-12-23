//! A part (a `sound` module) keeps the Sound it refers to when the composite around it is
//! duplicated, or saved and inserted.

use std::collections::BTreeSet;

use kabl_core::sound_ref::{SoundRef, DRY, SOUND_KIND};
use kabl_core::{CompositeId, ModuleId, Op, ParamTarget, PatchState, PortRef, Vec2};
use kabl_ui::{composites, PatchEditor};

fn sound(preset: &str, name: &str) -> SoundRef {
    SoundRef {
        preset: preset.into(),
        // Not the Sound's hash now: a part whose Sound has changed must still say so in the copy.
        hash: "ab".repeat(32),
        name: name.into(),
    }
}

fn afterglow() -> SoundRef {
    sound("factory:presets/afterglow", "Afterglow")
}

fn missing() -> SoundRef {
    sound("user:no-such-sound", "Gone")
}

fn jack(id: ModuleId, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

/// Parts 1, 2, ... on `sounds`, dry and with their own `m1`, mixed into an output.
fn parts(sounds: &[SoundRef]) -> PatchEditor {
    let mut e = PatchEditor::seed_from(&PatchState::new());
    let ids: Vec<ModuleId> = sounds
        .iter()
        .map(|_| e.add_module(SOUND_KIND, Vec2::default()))
        .collect();
    let mixer = e.add_module("mixer", Vec2::default());
    let out = e.add_module("out", Vec2::default());
    e.connect(jack(mixer, "out"), jack(out, "in"));
    for (n, (&id, r)) in ids.iter().zip(sounds).enumerate() {
        e.connect(jack(id, "out"), jack(mixer, &format!("in{}", n + 1)));
        let set = |param: &str, value| Op::SetParam {
            target: ParamTarget::Module {
                id,
                param: param.into(),
            },
            value,
        };
        e.edit(vec![
            Op::SetSound {
                id,
                value: Some(r.clone()),
            },
            set(DRY, 1.0),
            set("m1", id as f32 / 10.0),
        ]);
    }
    e
}

fn wrap(e: &mut PatchEditor, members: &[ModuleId]) -> CompositeId {
    let members: BTreeSet<ModuleId> = members.iter().copied().collect();
    composites::encapsulate(e, members, BTreeSet::new(), "Parts").unwrap()
}

/// The part in composite `id` of `p` copied from part `original` of [`parts`], by its `m1`.
fn copy_of(p: &PatchState, id: CompositeId, original: ModuleId) -> ModuleId {
    *p.composites[&id]
        .members
        .iter()
        .find(|m| p.modules[m].params.get("m1") == Some(&(original as f32 / 10.0)))
        .expect("the part's params are copied")
}

#[test]
fn duplicating_a_composite_keeps_its_parts_sounds() {
    let mut e = parts(&[afterglow()]);
    let id = wrap(&mut e, &[1]);
    let before = e.state().clone();

    let copy = composites::duplicate(&mut e, id).unwrap();
    let part = copy_of(e.state(), copy, 1);
    assert_ne!(part, 1);
    assert_eq!(e.state().sounds.get(&part), Some(&afterglow()));
    assert_eq!(e.state().sounds.get(&1), Some(&afterglow()));
    assert_eq!(e.state().modules[&part].params[DRY], 1.0);

    e.undo();
    assert_eq!(e.state(), &before);
    e.redo();
    assert_eq!(e.state().sounds.get(&part), Some(&afterglow()));
}

#[test]
fn a_saved_composite_brings_its_parts_sounds() {
    // Part 2 stays outside the composite, so its reference is not the file's to carry.
    let mut e = parts(&[afterglow(), missing()]);
    let id = wrap(&mut e, &[1]);
    let root = tempfile::tempdir().unwrap();
    let file = composites::publish(e.state(), id, root.path()).unwrap();
    let pkg = composites::decode(&std::fs::read(file).unwrap()).unwrap();

    let mut into = PatchEditor::seed_from(&PatchState::new());
    let copy = composites::insert(&mut into, &pkg).unwrap();
    let part = copy_of(into.state(), copy, 1);
    assert_eq!(into.state().sounds.get(&part), Some(&afterglow()));
    assert_eq!(into.state().sounds.len(), 1);
    assert_eq!(into.state().modules[&part].params[DRY], 1.0);
    into.undo();
    assert_eq!(into.state(), &PatchState::new());

    assert_eq!(pkg.patch.sounds.keys().copied().collect::<Vec<_>>(), [1]);
}

#[test]
fn each_part_keeps_its_own_sound() {
    let mut e = parts(&[afterglow(), missing()]);
    let id = wrap(&mut e, &[1, 2]);
    let pkg = composites::package(e.state(), id).unwrap();

    let duplicate = composites::duplicate(&mut e, id).unwrap();
    let inserted = composites::insert(&mut e, &pkg).unwrap();
    for copy in [duplicate, inserted] {
        for (original, want) in [(1, afterglow()), (2, missing())] {
            let part = copy_of(e.state(), copy, original);
            assert_eq!(
                e.state().sounds.get(&part),
                Some(&want),
                "part {original} in composite {copy}"
            );
        }
    }
    assert_eq!(e.state().sounds.len(), 6);
}

#[test]
fn slot_jacks_do_not_stop_a_composite_edit() {
    let mut e = parts(&[missing()]);
    let lfo = e.add_module("lfo", Vec2::default());
    let vca = e.add_module("vca", Vec2::default());
    let cable = e.connect(jack(lfo, "out"), jack(1, "gate.2"));
    let id = wrap(&mut e, &[vca]);
    let copy = composites::duplicate(&mut e, id).unwrap();
    assert_ne!(copy, id);
    assert_eq!(e.state().composites.len(), 2);
    let kept = &e.state().cables[&cable];
    assert_eq!(
        (&kept.from, &kept.to),
        (&jack(lfo, "out"), &jack(1, "gate.2"))
    );
}
