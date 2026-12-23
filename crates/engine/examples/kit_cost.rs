//! Cost of a drum kit, offline: `process_block` time of 16 drums (kick, snare, hat, tom in turn)
//! in a kit, and of the same pads and drums cabled into mixers without one; idle, and with every
//! drum hit each 1/16 s. Not an audio-device measurement.
//!
//!     taskset -c 2 cargo run --release -p kabl-engine --example kit_cost

use std::collections::BTreeMap;
use std::time::Instant;

use basedrop::Collector;
use kabl_core::sound_ref::{Linker, SoundRef, KIT_KIND, SLOT_KIND};
use kabl_core::{
    CableState, ModuleState, Op, PatchLog, PatchState, PortRef, Source as Author, Vec2,
};
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::{KeyEvent, MidiEvent, Source};
use kabl_engine::patch_engine::PatchEngine;
use kabl_engine::sound_ref::expand;

const SR: f32 = 48000.0;
const RUNS: usize = 9;
const BLOCKS: usize = 7500;
const DRUMS: usize = 16;
/// 1/16 s.
const GAP: usize = 3000;
const KINDS: [&str; 4] = ["kick", "snare", "hat", "tom"];

fn add(p: &mut PatchState, id: u64, kind: &str, params: &[(&str, f32)]) {
    let module = ModuleState {
        kind: kind.into(),
        pos: Vec2::default(),
        params: params.iter().map(|&(k, v)| (k.into(), v)).collect(),
    };
    p.modules.insert(id, module);
}

fn wire(p: &mut PatchState, from: (u64, &str), to: (u64, &str)) {
    let jack = |(id, port): (u64, &str)| PortRef::Module {
        id,
        port: port.into(),
    };
    let cable = CableState {
        from: jack(from),
        to: jack(to),
        params: BTreeMap::new(),
        steps: Vec::new(),
    };
    p.cables.insert(p.cables.len() as u64 + 1, cable);
}

/// A pad on `note` as module `id`, into a drum as `id + 1`.
fn drum(p: &mut PatchState, id: u64, kind: &str, note: f32) {
    add(p, id, "drum.pad", &[("note", note)]);
    add(p, id + 1, &format!("drum.{kind}"), &[]);
    let gate = if kind == "hat" { "closed" } else { "gate" };
    wire(p, (id, "gate"), (id + 1, gate));
    wire(p, (id, "velocity"), (id + 1, "velocity"));
}

fn save_hit(root: &std::path::Path, kind: &str) {
    let mut hit = PatchState::new();
    drum(&mut hit, 1, kind, -1.0);
    add(&mut hit, 3, "out", &[]);
    wire(&mut hit, (2, "out"), (3, "in"));
    let modules = hit.modules.iter().map(|(&id, m)| Op::AddModule {
        id,
        kind: m.kind.clone(),
        pos: m.pos,
    });
    let cables = hit.cables.iter().map(|(&id, c)| Op::Connect {
        id,
        from: c.from.clone(),
        to: c.to.clone(),
    });
    let ops = modules.chain(cables).collect();
    let mut log = PatchLog::new();
    log.append_new(Op::Group { ops }, 0, Author::User);
    kabl_core::save(&root.join(kind), &log).unwrap();
}

fn kit() -> PatchState {
    let dir = tempfile::tempdir().unwrap();
    KINDS.iter().for_each(|kind| save_hit(dir.path(), kind));
    let mut p = PatchState::new();
    add(&mut p, 1, KIT_KIND, &[]);
    add(&mut p, 2, "out", &[]);
    wire(&mut p, (1, "out"), (2, "in"));
    for i in 0..DRUMS {
        let id = 10 + i as u64;
        add(&mut p, id, SLOT_KIND, &[("note", 36.0 + i as f32)]);
        let sound = SoundRef {
            preset: format!("user:{}", KINDS[i % 4]),
            hash: String::new(),
            name: String::new(),
        };
        p.sounds.insert(id, sound);
        wire(&mut p, (id, "out"), (1, "slots"));
    }
    expand(&p, &Linker::new(None, Some(dir.path().into())))
}

fn cabled() -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, 1, "mixer", &[]);
    add(&mut p, 2, "out", &[]);
    wire(&mut p, (1, "out"), (2, "in"));
    let inputs = ["in1", "in2", "in3", "in4"];
    for i in 0..DRUMS {
        let (id, mixer) = (10 + 2 * i as u64, 3 + i as u64 / 4);
        drum(&mut p, id, KINDS[i % 4], 36.0 + i as f32);
        if i % 4 == 0 {
            add(&mut p, mixer, "mixer", &[]);
            wire(&mut p, (mixer, "out"), (1, inputs[i / 4]));
        }
        wire(&mut p, (id + 1, "out"), (mixer, inputs[i % 4]));
    }
    p
}

/// Fastest of `RUNS` runs of the mean ns/block (least disturbed by other load), and the peak.
fn measure(p: &PatchState, hits: bool) -> (f64, f32) {
    let c = Collector::new();
    let mut e = PatchEngine::new(&c.handle(), p, SR, 8).unwrap();
    let (mut l, mut r) = ([0f32; BLOCK], [0f32; BLOCK]);
    let (mut at, mut next, mut peak, mut best) = (0, 0, 0f32, f64::MAX);
    for _ in 0..RUNS {
        let t = Instant::now();
        for _ in 0..BLOCKS {
            if hits && next < at + BLOCK {
                for i in 0..DRUMS {
                    let on = KeyEvent::On {
                        note: 36 + i as u8,
                        velocity: 100,
                    };
                    e.key_at(MidiEvent::new(Source::Controller, 0, on), next - at);
                }
                next += GAP;
            }
            e.process_block(&mut l, &mut r);
            peak = peak.max(l[0].abs());
            at += BLOCK;
        }
        best = best.min(t.elapsed().as_nanos() as f64 / BLOCKS as f64);
    }
    (best, peak)
}

fn main() {
    println!("{DRUMS} drums, {BLOCKS} blocks x {RUNS} runs, fastest run");
    let patches = [("in a kit", kit()), ("without a kit", cabled())];
    for (state, hits) in [("idle", false), ("each hit every 1/16 s", true)] {
        for (name, p) in &patches {
            let (ns, peak) = measure(p, hits);
            println!(
                "{name:<14} {state:<22} {ns:>7.0} ns/block = {:.2} % of 1333 us  (peak {peak:.2})",
                ns / 1_333_333.0 * 100.0
            );
        }
    }
}
