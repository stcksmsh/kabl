//! "Exposed to DAW": slots keep their numbers, new targets take never-used slots, states from
//! the 16-slot builds load as they were, and "Free hidden slots" waits for its confirmation.
use super::*;
use automation::{Category, Lane, Target, SLOTS};

const CATEGORIES: [Category; 4] = [
    Category::Pinned,
    Category::Face,
    Category::Advanced,
    Category::Sequencer,
];

/// Adds a macro and a sequencer, so the patch has targets of every category.
fn add_macro_and_seq(patch: &mut kabl_core::PatchState) {
    for kind in ["macro", "seq"] {
        let id = patch.modules.keys().max().unwrap() + 1;
        patch.modules.insert(
            id,
            kabl_core::ModuleState {
                kind: kind.into(),
                pos: Default::default(),
                params: Default::default(),
            },
        );
    }
}

/// The test instrument with every category in its patch, exposed and filled.
fn all_exposed() -> Instrument {
    let p = tests::instrument();
    let mut state = p.shared.snapshot();
    add_macro_and_seq(&mut state.patch);
    state.lanes = automation::per_slot_serde::empty();
    state.expose = Some(automation::Expose {
        pinned: true,
        face: true,
        advanced: true,
        sequencer: true,
    });
    p.shared.load(state).unwrap();
    p.shared.control.lock().unwrap().fill_with(|_| true);
    p
}

fn slots_of(c: &Control, category: Category) -> Vec<usize> {
    (0..SLOTS)
        .filter(|&i| {
            c.lanes[i]
                .target
                .as_ref()
                .is_some_and(|t| automation::category(&c.patch, t) == category)
        })
        .collect()
}

/// One candidate of `category` with no slot.
fn unbound(c: &Control, category: Category, skip: usize) -> Target {
    automation::candidates(&c.patch)
        .into_iter()
        .filter(|t| automation::category(&c.patch, t) == category)
        .filter(|t| c.lanes.iter().all(|l| l.target.as_ref() != Some(t)))
        .nth(skip)
        .unwrap()
}

#[test]
fn a_category_turned_off_then_on_keeps_its_slot_numbers() {
    let p = all_exposed();
    let mut c = p.shared.control.lock().unwrap();
    let before = c.lanes.clone();
    for category in CATEGORIES {
        let slots = slots_of(&c, category);
        assert!(!slots.is_empty(), "{category:?}");

        c.set_exposed(category, false);
        assert_eq!(c.lanes, before, "{category:?}");
        let hidden = automation::hidden(&c.patch, &c.lanes, &c.expose);
        let bank = automation::bank(&c.patch, &c.lanes, &c.expose);
        for &i in &slots {
            assert!(hidden.has(i) && bank[i].is_none(), "{category:?} {i}");
        }

        c.set_exposed(category, true);
        assert_eq!(c.lanes, before, "{category:?}");
        assert_eq!(slots_of(&c, category), slots);
        let hidden = automation::hidden(&c.patch, &c.lanes, &c.expose);
        let bank = automation::bank(&c.patch, &c.lanes, &c.expose);
        for &i in &slots {
            assert!(!hidden.has(i) && bank[i].is_some(), "{category:?} {i}");
        }
    }
}

#[test]
fn a_new_target_takes_the_first_never_used_slot_and_never_a_retired_or_hidden_one() {
    let p = tests::instrument();
    let mut c = p.shared.control.lock().unwrap();
    let advanced = unbound(&c, Category::Advanced, 0);
    c.lanes = automation::per_slot_serde::empty();
    let face: Vec<Target> = (0..3).map(|n| unbound(&c, Category::Face, n)).collect();
    c.lanes[0].retired = true;
    // Advanced controls are not exposed by default: slot 2 is bound and hidden.
    c.lanes[1].target = Some(advanced.clone());
    c.fresh = automation::Mask::default();
    let hidden = automation::hidden(&c.patch, &c.lanes, &c.expose);
    assert!(hidden.has(0) && hidden.has(1));

    c.fill_with(|t| *t == face[0]);
    c.fill_with(|t| *t == face[1]);
    assert_eq!(c.lanes[2].target.as_ref(), Some(&face[0]));
    assert_eq!(c.lanes[3].target.as_ref(), Some(&face[1]));
    assert_eq!(
        c.lanes[0],
        Lane {
            target: None,
            retired: true
        }
    );
    assert_eq!(c.lanes[1].target.as_ref(), Some(&advanced));
    assert_eq!(c.fresh.ones().collect::<Vec<_>>(), [2, 3]);

    // No never-used slot left: the target is recorded, not exposed.
    for lane in c.lanes[4..].iter_mut() {
        lane.retired = true;
    }
    let lanes = c.lanes.clone();
    c.fill_with(|t| *t == face[2]);
    assert_eq!(c.lanes, lanes);
    let unexposed = c.unexposed();
    assert!(unexposed.contains(&face[2]));
    assert!(!unexposed.contains(&face[0]) && !unexposed.contains(&face[1]));
    assert!(!unexposed.contains(&advanced));
}

#[test]
fn a_control_moved_into_an_exposed_category_takes_a_slot_or_is_recorded() {
    let p = tests::instrument();
    let mut c = p.shared.control.lock().unwrap();
    let pin = |c: &mut Control, t: &Target| {
        kabl_ui::perform::toggle_pin(&mut c.editor, t.module, &t.param);
        c.pump();
        assert_eq!(automation::category(&c.patch, t), Category::Pinned);
    };
    let first = unbound(&c, Category::Advanced, 0);
    let second = unbound(&c, Category::Advanced, 1);
    let lanes = c.lanes.clone();
    let slot = lanes.iter().position(|l| *l == Lane::default()).unwrap();

    pin(&mut c, &first);
    assert_eq!(c.lanes[slot].target.as_ref(), Some(&first));
    assert!((0..SLOTS)
        .filter(|&i| i != slot)
        .all(|i| c.lanes[i] == lanes[i]));

    // No never-used slot left: the pinned control is recorded as having none.
    for lane in c.lanes.iter_mut().filter(|l| l.target.is_none()) {
        lane.retired = true;
    }
    let lanes = c.lanes.clone();
    pin(&mut c, &second);
    assert_eq!(c.lanes, lanes);
    assert_eq!(c.unexposed(), [second]);
}

#[test]
fn the_controls_with_no_slot_are_the_same_after_a_reopen() {
    let p = tests::instrument();
    let mut c = p.shared.control.lock().unwrap();
    for lane in c.lanes.iter_mut().filter(|l| l.target.is_none()) {
        lane.retired = true;
    }
    c.set_exposed(Category::Advanced, true);
    let waiting = c.unexposed();
    assert!(!waiting.is_empty());
    drop(c);
    let saved = SoundState::decode(&serde_json::to_vec(&p.shared.snapshot()).unwrap()).unwrap();

    let reopened = tests::instrument();
    reopened.shared.load(saved).unwrap();
    assert_eq!(reopened.shared.control.lock().unwrap().unexposed(), waiting);
}

#[test]
fn a_16_lane_state_from_before_the_setting_loads_with_the_same_bindings() {
    let p = tests::instrument();
    let mut state = p.shared.snapshot();
    add_macro_and_seq(&mut state.patch);
    let first = |category| {
        automation::candidates(&state.patch)
            .into_iter()
            .find(|t| automation::category(&state.patch, t) == category)
            .unwrap()
    };
    let (face, advanced, pinned) = (
        first(Category::Face),
        first(Category::Advanced),
        first(Category::Pinned),
    );
    state.lanes = automation::per_slot_serde::empty();
    state.lanes[0].target = Some(face);
    state.lanes[3].target = Some(advanced);
    state.lanes[15].target = Some(pinned);
    state.lanes[5].retired = true;
    state.slot_values = automation::per_slot(|i| i as f32 / 32.0);
    let mut json = serde_json::to_value(&state).unwrap();
    json["lanes"] = (0..16)
        .map(|i| serde_json::to_value(&state.lanes[i]).unwrap())
        .collect();
    json["slot_values"] = state.slot_values[..16].to_vec().into();
    json.as_object_mut().unwrap().remove("expose");
    let legacy = SoundState::decode(&serde_json::to_vec(&json).unwrap()).unwrap();
    assert!(legacy.expose.is_none());

    p.shared.load(legacy).unwrap();
    let loaded = p.shared.snapshot();
    assert_eq!(loaded.slot_values[..16], state.slot_values[..16]);
    let c = p.shared.control.lock().unwrap();
    for i in 0..16 {
        assert_eq!(c.lanes[i].target, state.lanes[i].target, "{i}");
    }
    // Every lane it had keeps playing, the advanced one included.
    let bank = automation::bank(&c.patch, &c.lanes, &c.expose);
    assert!(bank[0].is_some() && bank[3].is_some() && bank[15].is_some());
    // Every other slot is empty, and the old unbound ones are out of reach of new targets.
    assert!((16..SLOTS).all(|i| c.lanes[i] == Lane::default()));
    assert!(c.lanes[1].retired && c.lanes[5].retired);
    assert!(!c.unexposed().is_empty());
}

#[test]
fn free_hidden_slots_changes_nothing_until_confirmed() {
    let p = tests::instrument();
    let mut c = p.shared.control.lock().unwrap();
    let face = slots_of(&c, Category::Face);
    assert!(!face.is_empty());
    // No never-used slot left, so advanced controls turned on wait for one.
    for lane in c.lanes.iter_mut().filter(|l| l.target.is_none()) {
        lane.retired = true;
    }
    c.set_exposed(Category::Advanced, true);
    let waiting = c.unexposed();
    assert!(!waiting.is_empty());
    c.set_exposed(Category::Face, false);
    let lanes = c.lanes.clone();

    assert_eq!(c.confirm_free(), 0);
    c.ask_free();
    c.cancel_free();
    assert_eq!(c.confirm_free(), 0);
    assert_eq!(c.lanes, lanes);
    assert_eq!(c.unexposed(), waiting);

    c.ask_free();
    assert_eq!(c.lanes, lanes);
    let hidden = automation::hidden(&c.patch, &c.lanes, &c.expose);
    assert!(c.confirm_free() >= face.len());
    // The waiting targets took freed slots; slots of exposed lanes did not move.
    assert!(c.unexposed().is_empty());
    for target in &waiting {
        let i = c
            .lanes
            .iter()
            .position(|l| l.target.as_ref() == Some(target));
        assert!(i.is_some_and(|i| hidden.has(i)), "{target:?}");
    }
    for i in (0..SLOTS).filter(|&i| !hidden.has(i)) {
        assert_eq!(c.lanes[i], lanes[i], "{i}");
    }
    // The confirmation is spent.
    let lanes = c.lanes.clone();
    assert_eq!(c.confirm_free(), 0);
    assert_eq!(c.lanes, lanes);
}

/// A loaded state's slot names and hidden flags reach `get_info` with the load itself, not
/// once the control worker (stopped here) runs again.
#[test]
fn a_load_publishes_its_slot_names_and_hidden_slots() {
    let p = all_exposed();
    let mut state = p.shared.snapshot();
    let bound: Vec<usize> = (0..SLOTS)
        .filter(|&i| state.lanes[i].target.is_some())
        .collect();
    assert!(bound.len() >= 2);
    state.lanes[bound[0]].target = None;
    state.lanes[bound[0]].retired = true;
    p.shared.load(state).unwrap();
    let c = p.shared.control.lock().unwrap();
    let hidden = automation::hidden(&c.patch, &c.lanes, &c.expose);
    assert!(hidden.has(bound[0]) && !hidden.has(bound[1]));
    for i in 0..SLOTS {
        assert_eq!(
            p.shared.slot_names.hidden(i),
            hidden.has(i),
            "slot {}",
            i + 1
        );
        let target = c.lanes[i].target.as_ref();
        assert_eq!(
            p.shared.slot_names.name(i),
            automation::slot_name(&c.patch, i, target)
        );
    }
}

#[test]
fn the_hint_names_why_an_inspected_control_is_not_exposed_and_is_absent_when_it_is() {
    use automation::Unexposed;
    let p = tests::instrument();
    let mut c = p.shared.control.lock().unwrap();
    let advanced = unbound(&c, Category::Advanced, 0);
    c.lanes = automation::per_slot_serde::empty();
    let face: Vec<Target> = (0..2).map(|n| unbound(&c, Category::Face, n)).collect();
    c.lanes[0].target = Some(face[0].clone());
    c.lanes[1].target = Some(advanced.clone());
    let why = |c: &Control, t: &Target| {
        automation::why_unexposed(&c.patch, &c.lanes, &c.expose, t.module, &t.param)
    };
    let hint = |c: &mut Control, t: &Target| {
        c.view.inspected = Some((t.module, t.param.clone()));
        c.not_exposed()
    };

    assert_eq!(why(&c, &face[0]), None);
    assert_eq!(hint(&mut c, &face[0]), None);
    // Bound, but its category is off: hidden from the host.
    assert_eq!(why(&c, &advanced), Some(Unexposed::Off(Category::Advanced)));
    assert_eq!(
        hint(&mut c, &advanced),
        Some((
            (advanced.module, advanced.param.clone()),
            "advanced controls are off"
        ))
    );
    assert_eq!(why(&c, &face[1]), Some(Unexposed::NoSlot));
    for lane in c.lanes[2..].iter_mut() {
        lane.retired = true;
    }
    assert_eq!(why(&c, &face[1]), Some(Unexposed::Full));
    assert_eq!(hint(&mut c, &face[1]).unwrap().1, "all slots are used");

    // Turned on, the bound advanced control is exposed: the hint goes with it.
    c.set_exposed(Category::Advanced, true);
    assert_eq!(hint(&mut c, &advanced), None);
    // A param the host could never automate, and no inspected control: no hint.
    let missing = Target {
        param: "no such param".into(),
        ..face[0].clone()
    };
    assert_eq!(why(&c, &missing), None);
    c.view.inspected = None;
    assert_eq!(c.not_exposed(), None);
}
