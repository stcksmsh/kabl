//! The engine feeds every `tempo` module from the patch's clock, else the host, else 120 bpm.
//!
//! Probe: `tempo.beat -> lfo.beat -> out` keeps the tempo module in the graph; the tests read
//! the module itself.

use kabl_core::{CableState, ModuleState, PatchState, PortRef, Vec2};
use kabl_engine::compile::{compile, CompiledPatch};
use kabl_engine::graph::BLOCK;
use kabl_modules::builtins::Tempo;

const SR: f32 = 48000.0;
const CLOCK: u64 = 1;
const TEMPO: u64 = 2;

fn module(kind: &str, params: &[(&str, f32)]) -> ModuleState {
    ModuleState {
        kind: kind.to_string(),
        pos: Vec2 { x: 0.0, y: 0.0 },
        params: params.iter().map(|&(k, v)| (k.to_string(), v)).collect(),
    }
}

fn cable(from: (u64, &str), to: (u64, &str)) -> CableState {
    CableState {
        from: PortRef::Module {
            id: from.0,
            port: from.1.into(),
        },
        to: PortRef::Module {
            id: to.0,
            port: to.1.into(),
        },
        params: Default::default(),
        steps: Vec::new(),
    }
}

/// A tempo probe, with a clock at `bpm` / `swing` when given.
fn patch(clock: Option<(f32, f32)>) -> CompiledPatch {
    let mut p = PatchState::new();
    if let Some((bpm, swing)) = clock {
        p.modules
            .insert(CLOCK, module("clock", &[("bpm", bpm), ("swing", swing)]));
    }
    p.modules.insert(TEMPO, module("tempo", &[]));
    p.modules.insert(3, module("lfo", &[("sync", 3.0)]));
    p.modules.insert(4, module("out", &[]));
    p.cables.insert(1, cable((TEMPO, "beat"), (3, "beat")));
    p.cables.insert(2, cable((3, "out"), (4, "in")));
    compile(&p, SR, 1).unwrap()
}

fn tempo(c: &mut CompiledPatch) -> (f64, f64) {
    let m = c.module_mut(TEMPO, None).unwrap();
    let t = m.as_any().downcast_ref::<Tempo>().unwrap();
    (t.bpm(), t.beats())
}

#[test]
fn bpm_comes_from_the_clock_then_the_host_then_120() {
    let mut c = patch(Some((97.0, 0.0)));
    c.process_block();
    assert_eq!(tempo(&mut c).0, 97.0);

    let mut c = patch(Some((97.0, 0.0)));
    c.host_clock(Some((8.0, 141.0, true)));
    c.process_block();
    assert_eq!(tempo(&mut c).0, 141.0);

    let mut c = patch(None);
    c.host_clock(Some((8.0, 141.0, true)));
    c.process_block();
    assert_eq!(tempo(&mut c).0, 141.0);

    let mut c = patch(None);
    c.process_block();
    assert_eq!(tempo(&mut c).0, 120.0);
}

/// After each block the tempo module's beat count equals the clock's position over four
/// seconds, at two tempos, with and without swing.
#[test]
fn beats_track_the_clock_without_drift() {
    for (bpm, swing) in [(120.0, 0.0), (93.0, 0.0), (120.0, 60.0)] {
        let mut c = patch(Some((bpm, swing)));
        for b in 0..(4 * SR as usize) / BLOCK {
            c.process_block();
            let at = (b + 1) as f64 * BLOCK as f64;
            let want = at * bpm as f64 / 60.0 / SR as f64;
            let got = tempo(&mut c).1;
            assert!(
                (got - want).abs() < 1e-6,
                "bpm {bpm} swing {swing} block {b}: {got} vs {want}"
            );
            let pos = c.clock(CLOCK).unwrap().position();
            if swing == 0.0 {
                assert!((pos / 4.0 - want).abs() < 1e-6, "{pos} vs {want}");
            }
        }
    }
}

#[test]
fn a_host_jump_moves_the_beat() {
    let mut c = patch(Some((120.0, 0.0)));
    c.host_clock(Some((4.0, 120.0, true)));
    c.process_block();
    c.host_clock(Some((33.5, 120.0, true)));
    c.process_block();
    let want = 33.5 + BLOCK as f64 * 2.0 / SR as f64;
    assert!((tempo(&mut c).1 - want).abs() < 1e-9);
}
