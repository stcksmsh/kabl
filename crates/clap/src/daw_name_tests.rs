//! "Rename for DAW…": a control's custom name is saved with the patch, names its slot for the
//! host, and never moves a binding.
use super::*;
use automation::{Lane, Target};
use kabl_ui::daw_name;

/// The slot the instrument's lanes give `(module, param)`.
fn slot_of(c: &Control, module: u64, param: &str) -> usize {
    c.lanes
        .iter()
        .position(|l| {
            l.target
                .as_ref()
                .is_some_and(|t| t.module == module && t.param == param)
        })
        .expect("bound")
}

#[test]
fn a_custom_name_survives_save_and_load() {
    let p = tests::instrument();
    let mut c = p.shared.control.lock().unwrap();
    assert!(daw_name::rename(
        &mut c.editor,
        3,
        "cutoff_hz",
        "  Bass cut "
    ));
    assert!(c.pump());
    drop(c);
    let (saved, _) = p.shared.snapshot_for_save();
    let bytes = serde_json::to_vec(&saved).unwrap();

    let q = tests::instrument();
    q.shared.load(SoundState::decode(&bytes).unwrap()).unwrap();
    let c = q.shared.control.lock().unwrap();
    assert_eq!(
        daw_name::name(c.editor.state(), 3, "cutoff_hz"),
        Some("Bass cut")
    );
    let slot = slot_of(&c, 3, "cutoff_hz");
    assert_eq!(
        q.shared.slot_names.name(slot),
        format!("Slot {}: Bass cut", slot + 1)
    );
}

/// A state saved before custom names (`no-daw-names.json`, written by the build before them)
/// loads as it was: the same patch and lanes, every slot under its automatic name.
#[test]
fn a_state_without_custom_names_loads_unchanged() {
    let bytes = include_bytes!("no-daw-names.json");
    let fixture = SoundState::decode(bytes).unwrap();
    let (patch, lanes) = (fixture.patch.clone(), fixture.lanes.clone());
    let p = tests::instrument();
    p.shared.load(fixture).unwrap();
    let c = p.shared.control.lock().unwrap();
    assert_eq!(c.patch, patch);
    assert_eq!(c.lanes, lanes);
    assert!(c.lanes.iter().any(|l| l.target.is_some()));
    for (i, lane) in c.lanes.iter().enumerate() {
        assert_eq!(
            p.shared.slot_names.name(i),
            automation::slot_name(&c.patch, i, lane.target.as_ref())
        );
    }
}

#[test]
fn the_host_name_is_the_custom_name_when_set_else_the_automatic_one() {
    let t = Target {
        module: 3,
        kind: "filter.svf".into(),
        param: "cutoff_hz".into(),
    };
    let patch = kabl_core::PatchState::default();
    let auto = automation::slot_name(&patch, 2, Some(&t));
    assert!(auto.starts_with("Slot 3: "), "{auto}");
    assert_eq!(
        automation::host_name(&patch, 2, Some(&t), Some("Bass cut")),
        "Slot 3: Bass cut"
    );
    assert_eq!(automation::host_name(&patch, 2, Some(&t), Some("")), auto);
    assert_eq!(automation::host_name(&patch, 2, Some(&t), None), auto);
    assert_eq!(
        automation::host_name(&patch, 2, None, Some("Bass cut")),
        "Slot 3"
    );
}

/// A rename publishes the new slot name, so the worker asks the host for the main-thread
/// callback that rescans parameter info, and it moves no binding. Clearing the name gives the
/// automatic one back.
#[test]
fn a_rename_asks_for_a_rescan_and_keeps_every_binding() {
    let p = tests::instrument();
    let mut c = p.shared.control.lock().unwrap();
    p.shared.slot_names.sync_all(&c.patch, &c.lanes, &c.expose);
    p.shared.slot_names.changed.store(false, Ordering::Relaxed);
    let before = c.lanes.clone();
    let slot = slot_of(&c, 3, "cutoff_hz");

    assert!(daw_name::rename(&mut c.editor, 3, "cutoff_hz", "Bass cut"));
    assert!(c.pump());
    assert_eq!(c.lanes, before);
    assert!(p.shared.slot_names.sync_all(&c.patch, &c.lanes, &c.expose));
    assert!(p.shared.slot_names.changed.load(Ordering::Acquire));
    assert_eq!(
        p.shared.slot_names.name(slot),
        format!("Slot {}: Bass cut", slot + 1)
    );

    p.shared.slot_names.changed.store(false, Ordering::Relaxed);
    assert!(daw_name::rename(&mut c.editor, 3, "cutoff_hz", ""));
    assert!(c.pump());
    assert_eq!(c.lanes, before);
    assert!(p.shared.slot_names.sync_all(&c.patch, &c.lanes, &c.expose));
    assert!(p.shared.slot_names.changed.load(Ordering::Acquire));
    assert_eq!(
        p.shared.slot_names.name(slot),
        automation::slot_name(&c.patch, slot, before[slot].target.as_ref())
    );
    assert_eq!(daw_name::name(c.editor.state(), 3, "cutoff_hz"), None);
}

/// Two controls with one custom name: the later slot shows ` (2)`, the next ` (3)`, in the host
/// only; the patch keeps the names as typed. A hidden slot takes no number.
#[test]
fn duplicate_custom_names_get_numbered_in_the_host_only() {
    let p = tests::instrument();
    let c = p.shared.control.lock().unwrap();
    let mut patch = c.patch.clone();
    let targets: Vec<Target> = automation::candidates(&patch).into_iter().take(4).collect();
    assert_eq!(targets.len(), 4);
    for t in &targets {
        patch
            .labels
            .entry(t.module)
            .or_default()
            .insert(daw_name::key(&t.param), "Cut".into());
    }
    let mut lanes = automation::per_slot(|_| Lane::default());
    for (slot, t) in [1, 4, 6, 9].into_iter().zip(&targets) {
        lanes[slot].target = Some(t.clone());
    }
    let mut hidden = automation::Mask::all();
    for slot in [1, 4, 9] {
        hidden.clear(slot);
    }
    let names = automation::custom_names(&patch, &lanes, hidden);
    assert_eq!(names[1].as_deref(), Some("Cut"));
    assert_eq!(names[4].as_deref(), Some("Cut (2)"));
    assert_eq!(names[6], None);
    assert_eq!(names[9].as_deref(), Some("Cut (3)"));
    for t in &targets {
        assert_eq!(daw_name::name(&patch, t.module, &t.param), Some("Cut"));
    }
}

/// The patch validation a save runs accepts the longest custom name.
#[test]
fn the_longest_custom_name_saves() {
    let p = tests::instrument();
    let mut c = p.shared.control.lock().unwrap();
    let long = "n".repeat(daw_name::MAX);
    assert!(daw_name::rename(&mut c.editor, 3, "cutoff_hz", &long));
    assert!(!daw_name::rename(
        &mut c.editor,
        3,
        "cutoff_hz",
        &format!("{long}n")
    ));
    assert!(c.pump());
    drop(c);
    let (saved, scope) = p.shared.snapshot_for_save();
    assert!(saved.validate_in(&scope).is_ok());
    assert_eq!(
        daw_name::name(&saved.patch, 3, "cutoff_hz"),
        Some(long.as_str())
    );
}
