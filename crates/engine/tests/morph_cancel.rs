//! `Command::CancelMacro`: the pending morph of one macro output is dropped, every other
//! pending morph still starts at its boundary, a running morph goes on, and a pending recall
//! morph on the target lands. The audio-thread calls run under `assert_no_alloc`.

use assert_no_alloc::{assert_no_alloc, AllocDisabler};
use basedrop::Collector;
use kabl_core::{ModuleId, ModuleState, PatchState, Vec2};
use kabl_engine::graph::BLOCK;
use kabl_engine::morph::{MacroTarget, MorphPart, MorphTarget, PART_TARGETS};
use kabl_engine::patch_engine::{Command, Launch, PatchEngine, Timing};
use kabl_engine::runtime::RuntimeTarget;

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

const SR: f32 = 48000.0;
const CLOCK: ModuleId = 1;
const MA: ModuleId = 2;
const OUT: ModuleId = 3;
const MB: ModuleId = 4;
/// 120 bpm: a bar (16 pulses) is 96000 samples = 1500 blocks.
const BAR_BLOCKS: usize = 1500;

fn module(kind: &str, params: &[(&str, f32)]) -> ModuleState {
    ModuleState {
        kind: kind.into(),
        pos: Vec2::default(),
        params: params.iter().map(|&(k, v)| (k.to_string(), v)).collect(),
    }
}

/// A clock, two macro modules and an out.
fn patch() -> PatchState {
    let mut p = PatchState::new();
    p.modules.insert(CLOCK, module("clock", &[("bpm", 120.0)]));
    p.modules
        .insert(MA, module("macro", &[("m1", 0.2), ("m2", 0.7)]));
    p.modules.insert(MB, module("macro", &[("m1", 0.3)]));
    p.modules.insert(OUT, module("out", &[]));
    p
}

fn mac(id: ModuleId, index: u16) -> RuntimeTarget {
    RuntimeTarget::Param {
        id,
        kind: "macro",
        index,
    }
}

struct Rig {
    e: PatchEngine,
    _c: Collector,
}

impl Rig {
    fn new() -> Self {
        let c = Collector::new();
        let e = PatchEngine::new(&c.handle(), &patch(), SR, 8).unwrap();
        let mut r = Rig { e, _c: c };
        r.run(50);
        r
    }

    fn run(&mut self, blocks: usize) {
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        for _ in 0..blocks {
            assert_no_alloc(|| self.e.process_block(&mut l, &mut r));
        }
    }

    fn send(&mut self, c: Command) {
        assert_no_alloc(|| self.e.command(&c));
    }

    fn launch(&mut self, to: &[(ModuleId, u8, f32)], pulses: f32, timing: Timing) {
        let ms: Vec<_> = to
            .iter()
            .map(|&(id, index, value)| MacroTarget { id, index, value })
            .collect();
        self.send(Command::Launch(
            Launch::new(CLOCK, timing, &[]).with_macros(&ms, pulses),
        ));
    }

    fn value(&mut self, t: RuntimeTarget) -> f32 {
        self.e.active_mut().runtime_value(t).unwrap()
    }

    /// Targets the engine is driving.
    fn driven(&self) -> Vec<RuntimeTarget> {
        let mut v = Vec::new();
        self.e.param_morphs(|t, _, _, _| v.push(t));
        v
    }
}

fn close(a: f32, b: f32) -> bool {
    let ok = (a - b).abs() < 1e-5;
    if !ok {
        eprintln!("{a} != {b}");
    }
    ok
}

#[test]
fn only_the_named_pending_morph_is_dropped() {
    let mut r = Rig::new();
    r.launch(
        &[(MA, 0, 0.9), (MA, 1, 0.1), (MB, 0, 0.6)],
        0.0,
        Timing::NextBar,
    );
    r.send(Command::CancelMacro { id: MA, index: 0 });
    r.run(BAR_BLOCKS / 2);
    // The others still wait for their boundary.
    assert!(close(r.value(mac(MA, 1)), 0.7));
    assert!(close(r.value(mac(MB, 0)), 0.3));
    r.run(BAR_BLOCKS);
    assert!(close(r.value(mac(MA, 0)), 0.2), "the cancelled morph ran");
    assert!(
        close(r.value(mac(MA, 1)), 0.1),
        "another target's morph was dropped"
    );
    assert!(
        close(r.value(mac(MB, 0)), 0.6),
        "another module's morph was dropped"
    );
}

#[test]
fn a_target_with_nothing_pending_is_a_no_op() {
    let mut r = Rig::new();
    r.launch(&[(MA, 1, 0.1)], 0.0, Timing::NextBar);
    r.send(Command::CancelMacro { id: MB, index: 3 });
    r.send(Command::CancelMacro { id: 99, index: 7 });
    r.run(BAR_BLOCKS + 10);
    assert!(close(r.value(mac(MA, 1)), 0.1));
}

#[test]
fn a_running_morph_goes_on() {
    let mut r = Rig::new();
    r.launch(&[(MA, 0, 0.9)], 16.0, Timing::Now);
    r.run(10);
    assert_eq!(r.driven(), vec![mac(MA, 0)]);
    r.send(Command::CancelMacro { id: MA, index: 0 });
    r.run(1);
    assert_eq!(r.driven(), vec![mac(MA, 0)]);
    r.run(BAR_BLOCKS + 10);
    assert!(close(r.value(mac(MA, 0)), 0.9));
}

#[test]
fn a_pending_recall_on_the_target_lands() {
    let mut r = Rig::new();
    let t = MorphTarget {
        target: mac(MA, 0),
        from: 0.2,
        to: 0.5,
    };
    r.send(Command::Morph(MorphPart {
        seq: 1,
        last: true,
        clock: CLOCK,
        pulses: 16.0,
        count: 1,
        targets: [t; PART_TARGETS],
    }));
    r.send(Command::CancelMacro { id: MA, index: 0 });
    r.run(1);
    assert!(close(r.value(mac(MA, 0)), 0.5));
    assert!(r.driven().is_empty());
}
