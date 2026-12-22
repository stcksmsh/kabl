//! `drum.pad` in the real engine: notes and the mod wheel reach it through `PatchEngine`, also
//! while an edit fades in, and a voice behind it plays exactly what it plays without the pad.

use std::collections::BTreeMap;

use basedrop::Collector;
use kabl_core::{CableState, ModuleState, PatchState, PortRef, Vec2};
use kabl_engine::compile::compile;
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::{KeyEvent, MidiEvent, Source};
use kabl_engine::patch_engine::PatchEngine;
use kabl_modules::builtins::{cell_index, make_code, with_code, DRUM_GRID_INFO};

const SR: f32 = 48000.0;

fn module(kind: &str, params: &[(&str, f32)]) -> ModuleState {
    ModuleState {
        kind: kind.to_string(),
        pos: Vec2 { x: 0.0, y: 0.0 },
        params: params.iter().map(|&(k, v)| (k.to_string(), v)).collect(),
    }
}

fn wire(p: &mut PatchState, a: (u64, &str), b: (u64, &str)) {
    let id = p.cables.len() as u64 + 1;
    let port = |(id, port): (u64, &str)| PortRef::Module {
        id,
        port: port.into(),
    };
    p.cables.insert(
        id,
        CableState {
            from: port(a),
            to: port(b),
            params: BTreeMap::new(),
            steps: Vec::new(),
        },
    );
}

/// The samples of `blocks` blocks, left and right, after `before(e, block)` each.
fn render(
    e: &mut PatchEngine,
    blocks: usize,
    mut before: impl FnMut(&mut PatchEngine, usize),
) -> [Vec<f32>; 2] {
    let (mut l, mut r) = ([0f32; BLOCK], [0f32; BLOCK]);
    let mut out = [Vec::new(), Vec::new()];
    for b in 0..blocks {
        before(e, b);
        e.process_block(&mut l, &mut r);
        out[0].extend_from_slice(&l);
        out[1].extend_from_slice(&r);
    }
    out
}

fn key(e: &mut PatchEngine, event: KeyEvent, offset: usize) {
    e.key_at(MidiEvent::new(Source::Controller, 0, event), offset);
}

fn note(e: &mut PatchEngine, note: u8, velocity: u8, offset: usize) {
    key(e, KeyEvent::On { note, velocity }, offset);
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0f32, |m, v| m.max(v.abs()))
}

fn assert_same(a: &[f32], b: &[f32], what: &str) {
    assert!(peak(a) > 0.01, "{what}: silent");
    let first = a
        .iter()
        .zip(b)
        .position(|(x, y)| x.to_bits() != y.to_bits());
    assert_eq!((first, a.len()), (None, b.len()), "{what}");
}

#[test]
fn a_pad_plays_a_kick_like_midi_note() {
    let kick = |source: &str, hits: &[(usize, u8)]| {
        let mut p = PatchState::default();
        p.modules.insert(1, module(source, &[("note", 36.0)]));
        p.modules.insert(2, module("drum.kick", &[]));
        p.modules.insert(3, module("out", &[]));
        wire(&mut p, (1, "gate"), (2, "gate"));
        wire(&mut p, (1, "velocity"), (2, "velocity"));
        wire(&mut p, (2, "out"), (3, "in"));
        let c = Collector::new();
        let mut e = PatchEngine::new(&c.handle(), &p, SR, 8).unwrap();
        let [l, _] = render(&mut e, 200, |e, b| {
            for &(t, velocity) in hits.iter().filter(|h| h.0 / BLOCK == b) {
                note(e, 36, velocity, t % BLOCK);
                note(e, 37, 127, t % BLOCK);
            }
        });
        l
    };
    let cases: [(&str, &[(usize, u8)]); 5] = [
        ("loud", &[(21, 127)]),
        ("soft", &[(21, 12)]),
        ("far apart", &[(150, 127), (5000, 40), (9000, 90)]),
        // 300 samples: the second hit lands on the 480-sample pulse of the first.
        ("inside the pulse", &[(150, 60), (450, 127), (451, 30)]),
        ("one block", &[(130, 60), (140, 127), (191, 30)]),
    ];
    for (what, hits) in cases {
        assert_same(&kick("midi.note", hits), &kick("drum.pad", hits), what);
    }
    assert!(peak(&kick("drum.pad", &[(21, 12)])) < peak(&kick("drum.pad", &[(21, 127)])));
}

/// A pad that takes any key: `gate` plays a kick on the left, `open` a snare on the right.
fn any_key() -> PatchState {
    let mut p = PatchState::default();
    p.modules.insert(1, module("drum.pad", &[]));
    p.modules.insert(2, module("drum.kick", &[]));
    p.modules.insert(3, module("drum.snare", &[]));
    p.modules.insert(4, module("join", &[]));
    p.modules.insert(5, module("out", &[]));
    wire(&mut p, (1, "gate"), (2, "gate"));
    wire(&mut p, (1, "open"), (3, "gate"));
    wire(&mut p, (2, "out"), (4, "left"));
    wire(&mut p, (3, "out"), (4, "right"));
    wire(&mut p, (4, "out"), (5, "in"));
    p
}

/// Which of the closed and open voices sound.
fn sounds([l, r]: &[Vec<f32>; 2]) -> (bool, bool) {
    (peak(l) > 0.01, peak(r) > 0.01)
}

#[test]
fn the_wheel_picks_open_when_any_key_plays() {
    let play = |controls: &[KeyEvent], n: u8| {
        let c = Collector::new();
        let mut e = PatchEngine::new(&c.handle(), &any_key(), SR, 8).unwrap();
        sounds(&render(&mut e, 40, |e, b| {
            if b == 2 {
                controls.iter().for_each(|&w| key(e, w, 0));
                note(e, n, 110, 9);
            }
        }))
    };
    let (closed, open) = ((true, false), (false, true));
    for n in [0, 36, 60, 127] {
        assert_eq!(play(&[], n), closed, "note {n}, wheel at rest");
        assert_eq!(play(&[KeyEvent::Wheel(63)], n), closed, "note {n}");
        assert_eq!(play(&[KeyEvent::Wheel(64)], n), open, "note {n}");
    }
    let reset = [KeyEvent::Wheel(127), KeyEvent::ResetControllers];
    assert_eq!(play(&reset, 60), closed);
}

/// The voices a hit sounds after the controller turned the wheel up and `after` came in, and the
/// peak of a noise the pad's `wheel` output opens.
fn hit_and_wheel(after: &[MidiEvent]) -> ((bool, bool), f32) {
    let c = Collector::new();
    let mut e = PatchEngine::new(&c.handle(), &any_key(), SR, 8).unwrap();
    let events = |e: &mut PatchEngine| {
        key(e, KeyEvent::Wheel(127), 0);
        after.iter().for_each(|&x| e.key_at(x, 0));
    };
    events(&mut e);
    let hit = render(&mut e, 40, |e, b| {
        if b == 2 {
            note(e, 60, 110, 9);
        }
    });

    let mut p = PatchState::default();
    p.modules.insert(1, module("drum.pad", &[]));
    p.modules.insert(2, module("noise", &[]));
    p.modules.insert(3, module("vca", &[("gain", 0.0)]));
    p.modules.insert(4, module("out", &[]));
    wire(&mut p, (2, "out"), (3, "in"));
    wire(&mut p, (1, "wheel"), (3, "cv"));
    wire(&mut p, (3, "out"), (4, "in"));
    let mut e = PatchEngine::new(&c.handle(), &p, SR, 8).unwrap();
    events(&mut e);
    render(&mut e, 40, |_, _| {});
    (sounds(&hit), peak(&render(&mut e, 40, |_, _| {})[0]))
}

#[test]
fn losing_the_source_that_set_the_wheel_brings_it_to_rest() {
    let lost = |source| MidiEvent::new(source, 0, KeyEvent::SourceLost);
    let (voices, wheel) = hit_and_wheel(&[lost(Source::Controller)]);
    assert_eq!(voices, (true, false));
    assert!(wheel < 1e-6, "{wheel}");
    // The host moved it last, so the controller's loss is not its end; the host's is.
    let host = MidiEvent::new(Source::Host, 3, KeyEvent::Wheel(100));
    let (voices, wheel) = hit_and_wheel(&[host, lost(Source::Controller)]);
    assert_eq!(voices, (false, true));
    assert!(wheel > 0.01, "{wheel}");
    let (voices, wheel) = hit_and_wheel(&[host, lost(Source::Host)]);
    assert_eq!(voices, (true, false));
    assert!(wheel < 1e-6, "{wheel}");
}

#[test]
fn losing_another_source_leaves_the_wheel() {
    let (_, up) = hit_and_wheel(&[]);
    assert!(up > 0.01, "{up}");
    for source in [Source::Preview, Source::Host] {
        let lost = MidiEvent::new(source, 0, KeyEvent::SourceLost);
        assert_eq!(hit_and_wheel(&[lost]), ((false, true), up), "{source:?}");
    }
}

#[test]
fn a_note_and_the_wheel_reach_the_graph_that_fades_in() {
    let patch = any_key();
    let c = Collector::new();
    let mut e = PatchEngine::new(&c.handle(), &patch, SR, 8).unwrap();
    render(&mut e, 4, |_, _| {});
    e.finish_swap(&c.handle(), compile(&patch, SR, 8).unwrap());
    key(&mut e, KeyEvent::Wheel(127), 0);
    let fading = render(&mut e, 1, |e, _| note(e, 60, 110, 0));
    assert!(e.is_swapping());
    assert_eq!(sounds(&fading), (false, true));
    while e.is_swapping() {
        render(&mut e, 1, |_, _| {});
    }
    // The old graph is gone: this is the new one's snare, still ringing, then a new open hit.
    assert!(peak(&render(&mut e, 1, |_, _| {})[1]) > 0.001);
    render(&mut e, 2000, |_, _| {});
    let after = render(&mut e, 10, |e, b| {
        if b == 0 {
            note(e, 60, 110, 0);
        }
    });
    assert_eq!(sounds(&after), (false, true));
}

#[test]
fn a_gate_edge_carries_its_velocity() {
    // Four on the floor at four velocities (0.3 to 1), so the grid's gate levels differ.
    let row = DRUM_GRID_INFO.params;
    let cells: Vec<(&str, f32)> = (0..4)
        .map(|chunk| {
            let code = with_code(0.0, 0, make_code(chunk, 0));
            (row[cell_index(0, 0, chunk)].name, code)
        })
        .collect();
    let render_kick = |pad: bool, velocity: Option<f32>| {
        let mut p = PatchState::default();
        p.modules.insert(1, module("clock", &[("bpm", 140.0)]));
        p.modules.insert(2, module("drum.grid", &cells));
        p.modules.insert(3, module("drum.kick", &[]));
        p.modules.insert(4, module("out", &[]));
        wire(&mut p, (1, "gate"), (2, "clock"));
        wire(&mut p, (3, "out"), (4, "in"));
        // The pad is the kick's whole input side, or the grid is cabled straight to it.
        let entry = if pad { 5 } else { 3 };
        if pad {
            p.modules.insert(5, module("drum.pad", &[]));
            wire(&mut p, (5, "gate"), (3, "gate"));
            wire(&mut p, (5, "velocity"), (3, "velocity"));
        }
        wire(&mut p, (2, "kick"), (entry, "gate"));
        if let Some(v) = velocity {
            p.modules.insert(6, module("macro", &[("m1", v)]));
            wire(&mut p, (6, "m1"), (entry, "velocity"));
        }
        let c = Collector::new();
        let mut e = PatchEngine::new(&c.handle(), &p, SR, 8).unwrap();
        let [l, _] = render(&mut e, 2000, |_, _| {});
        l
    };
    let level = render_kick(true, None);
    assert_same(&render_kick(false, None), &level, "gate level");
    let jack = render_kick(true, Some(0.4));
    assert_same(&render_kick(false, Some(0.4)), &jack, "velocity jack");
    assert!(jack != level, "the velocity jack must win over the level");
}
