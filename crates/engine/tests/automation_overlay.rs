//! Host automation sent once: `PatchEngine` keeps each lane's value and applies it again to
//! graphs it receives later and after a reset, until the lane is released. The host (the
//! plugin) calls `automate` only when a lane changes. Audio-thread calls run under
//! `assert_no_alloc`.

use assert_no_alloc::{assert_no_alloc, AllocDisabler};
use basedrop::Collector;
use kabl_core::{ModuleState, PatchState, Vec2};
use kabl_engine::graph::BLOCK;
use kabl_engine::patch_engine::{PatchEngine, AUTOMATION_SLOTS};
use kabl_engine::runtime::{ParamSet, RuntimeTarget};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

const MACRO: u64 = 2;

fn patch(m1: f32) -> PatchState {
    let mut p = PatchState::new();
    p.modules.insert(
        MACRO,
        ModuleState {
            kind: "macro".into(),
            pos: Vec2::default(),
            params: [("m1".to_string(), m1)].into_iter().collect(),
        },
    );
    p
}

fn m1() -> RuntimeTarget {
    RuntimeTarget::Param {
        id: MACRO,
        kind: "macro",
        index: 0,
    }
}

fn run(e: &mut PatchEngine, blocks: usize) {
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    for _ in 0..blocks {
        assert_no_alloc(|| e.process_block(&mut l, &mut r));
    }
}

fn value(e: &mut PatchEngine) -> f32 {
    e.active_mut().runtime_value(m1()).unwrap()
}

#[test]
fn a_value_sent_once_holds_across_new_graphs_and_resets() {
    let c = Collector::new();
    let h = c.handle();
    let mut e = PatchEngine::new(&h, &patch(0.2), 48000.0, 8).unwrap();
    run(&mut e, 10);
    let last = AUTOMATION_SLOTS - 1;
    assert_no_alloc(|| e.automate(last, m1(), 0.7));
    run(&mut e, 200);
    assert_eq!(value(&mut e), 0.7);

    // An edit of another value compiles a new graph with the document's 0.2; the host does not
    // send 0.7 again.
    let g = e.build_swap(&h, &patch(0.2)).unwrap();
    assert_no_alloc(|| e.receive_swap(g));
    run(&mut e, 400);
    assert_eq!(value(&mut e), 0.7);

    assert_no_alloc(|| e.reset());
    run(&mut e, 10);
    assert_eq!(value(&mut e), 0.7);

    // A hand on the knob is overridden by the lane again, as when the host sent every block.
    let s = ParamSet {
        rev: u64::MAX,
        target: m1(),
        value: 0.1,
    };
    assert_no_alloc(|| e.set(&s));
    run(&mut e, 200);
    assert_eq!(value(&mut e), 0.7);

    // A released lane is not re-applied: the next graph plays its document value.
    assert_no_alloc(|| e.release_slot(last));
    let g = e.build_swap(&h, &patch(0.2)).unwrap();
    assert_no_alloc(|| e.receive_swap(g));
    run(&mut e, 400);
    assert_eq!(value(&mut e), 0.2);
}

#[test]
fn slots_past_the_last_are_ignored() {
    let c = Collector::new();
    let mut e = PatchEngine::new(&c.handle(), &patch(0.2), 48000.0, 8).unwrap();
    assert_no_alloc(|| e.automate(AUTOMATION_SLOTS, m1(), 0.9));
    run(&mut e, 200);
    assert_eq!(value(&mut e), 0.2);
}

#[test]
fn released_lanes_in_any_order_leave_the_others_playing() {
    let c = Collector::new();
    let h = c.handle();
    let mut e = PatchEngine::new(&h, &patch(0.2), 48000.0, 8).unwrap();
    let macro_param = |index: usize| RuntimeTarget::Param {
        id: MACRO,
        kind: "macro",
        index: index as u16,
    };
    // Lane `slots[i]` drives macro knob i; the patch has m1 at 0.2 and the rest at 0.
    let slots = [0, 5, 9, AUTOMATION_SLOTS - 1];
    for (index, &slot) in slots.iter().enumerate() {
        assert_no_alloc(|| e.automate(slot, macro_param(index), 0.9));
    }
    let mut released = vec![];
    for slot in [5, 0, AUTOMATION_SLOTS - 1, 9] {
        assert_no_alloc(|| e.release_slot(slot));
        released.push(slot);
        let g = e.build_swap(&h, &patch(0.2)).unwrap();
        assert_no_alloc(|| e.receive_swap(g));
        run(&mut e, 400);
        for (index, &lane) in slots.iter().enumerate() {
            let document = if index == 0 { 0.2 } else { 0.0 };
            let want = if released.contains(&lane) {
                document
            } else {
                0.9
            };
            let got = e.active_mut().runtime_value(macro_param(index)).unwrap();
            assert_eq!(got, want, "slot {lane} after releasing {released:?}");
        }
    }
}
