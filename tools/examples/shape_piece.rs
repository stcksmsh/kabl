//! The first piece built on Shape: MIDI In, Shape, ADSR, VCA, Reverb, Out, built in code and
//! rendered offline to a sound clip (single notes low to high, a chord, a fast run). Then what
//! one voice of Shape costs, next to `osc.va`.
//!
//!     cargo run --release -p kabl-tools --example shape_piece -- OUT.wav
//!
//! Or writes the piece as a file to open and play in the app (`kabl-ui --patch OUT.kabl`), with
//! its picture side on, or the same modules as a sound-only piece:
//!
//!     cargo run -p kabl-tools --example shape_piece -- --kabl OUT.kabl
//!     cargo run -p kabl-tools --example shape_piece -- --kabl-sound-only OUT.kabl

use basedrop::Collector;
use kabl_core::{CableState, ModuleState, PatchState, PortRef, Vec2};
use kabl_engine::ftz::FtzGuard;
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::KeyEvent;
use kabl_engine::patch_engine::PatchEngine;
use kabl_modules::module::{QualityConfig, QualityTier};
use kabl_modules::{registry, PortDirection, ProcessIo, Signal};
use kabl_ui::{planes, PatchEditor};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

const SR: u32 = 48000;
const CLIP_SECS: f64 = 30.0;

type Module = (u64, &'static str, &'static [(&'static str, f32)]);
const MODULES: [Module; 6] = [
    (1, "midi.in", &[]),
    (2, "shape", &[]),
    (
        3,
        "env.adsr",
        &[
            ("attack_ms", 10.0),
            ("decay_ms", 100.0),
            ("sustain", 1.0),
            ("release_ms", 700.0),
        ],
    ),
    (4, "vca", &[("gain", 0.0)]),
    (
        5,
        "reverb",
        &[
            ("decay_s", 2.6),
            ("damp_hz", 5000.0),
            ("mix", 24.0),
            ("predelay_ms", 15.0),
        ],
    ),
    (6, "out", &[]),
];
type Port = (u64, &'static str);
const CABLES: [(Port, Port); 7] = [
    ((1, "pitch"), (2, "pitch")),
    ((1, "gate"), (2, "gate")),
    ((1, "gate"), (3, "gate")),
    ((2, "out"), (4, "in")),
    ((3, "out"), (4, "cv")),
    ((4, "out"), (5, "in")),
    ((5, "out"), (6, "in")),
];

fn piece() -> PatchState {
    let mut p = PatchState::new();
    for (i, (id, kind, params)) in MODULES.into_iter().enumerate() {
        let module = ModuleState {
            kind: kind.into(),
            pos: Vec2 {
                x: 200.0 * i as f32,
                y: 0.0,
            },
            params: params.iter().map(|&(k, v)| (k.into(), v)).collect(),
        };
        p.modules.insert(id, module);
    }
    let port = |(id, port): Port| PortRef::Module {
        id,
        port: port.into(),
    };
    for (i, (from, to)) in (1..).zip(CABLES) {
        let cable = CableState {
            from: port(from),
            to: port(to),
            params: BTreeMap::new(),
            steps: Vec::new(),
        };
        p.cables.insert(i, cable);
    }
    p
}

/// (time s, length s, note)
fn score() -> Vec<(f64, f64, u8)> {
    let mut score = Vec::new();
    for (k, note) in [33, 40, 45, 52, 57, 64, 69, 76, 81, 88]
        .into_iter()
        .enumerate()
    {
        score.push((0.2 + 1.4 * k as f64, 1.2, note));
    }
    for (k, note) in [45, 52, 57, 60, 64].into_iter().enumerate() {
        score.push((14.6 + 0.07 * k as f64, 5.6, note));
    }
    let run = [57, 60, 62, 64, 67, 69, 72, 74, 76, 79, 81, 84];
    let up_and_down = run.into_iter().chain(run.into_iter().rev().skip(1));
    for (k, note) in up_and_down.chain(run).enumerate() {
        score.push((21.2 + 0.13 * k as f64, 0.12, note));
    }
    score.push((25.9, 1.8, 45));
    score
}

fn render() -> Result<Vec<f32>, String> {
    let collector = Collector::new();
    let mut engine = PatchEngine::new(&collector.handle(), &piece(), SR as f32, 8)
        .map_err(|e| format!("{e:?}"))?;
    let block_of = |t: f64| (t * SR as f64) as usize / BLOCK;
    let mut keys: Vec<(usize, KeyEvent)> = Vec::new();
    for (at, len, note) in score() {
        let velocity = 100;
        keys.push((block_of(at), KeyEvent::On { note, velocity }));
        keys.push((block_of(at + len), KeyEvent::Off { note }));
    }
    let mut audio = Vec::new();
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    for block in 0..block_of(CLIP_SECS) {
        for (_, key) in keys.iter().filter(|k| k.0 == block) {
            engine.key(*key);
        }
        engine.process_block(&mut l, &mut r);
        audio.extend(l.into_iter().zip(r).flat_map(|(l, r)| [l, r]));
    }
    Ok(audio)
}

/// Microseconds per block for one voice of `kind`: before its first note, holding A3, released.
fn cost(kind: &str) -> [f64; 3] {
    let mut m = registry::create(kind).unwrap();
    let tier = QualityTier::Live;
    m.prepare(SR as f32, BLOCK, &QualityConfig { tier });
    let info = m.info();
    let gate_in = info
        .ports
        .iter()
        .filter(|p| p.direction == PortDirection::Input)
        .position(|p| p.name == "gate");
    let params: Vec<Signal> = info
        .params
        .iter()
        .map(|p| Signal::Scalar(p.default))
        .collect();
    let mut outs = vec![[0.0; BLOCK]; info.slots(PortDirection::Output)];
    let (pitch, off, on) = ([-3.0; BLOCK], [0.0; BLOCK], [1.0; BLOCK]);
    [&off, &on, &off].map(|gate| {
        let mut ins = [Signal::Buffer(&pitch), Signal::Buffer(&off)];
        if let Some(i) = gate_in {
            ins[i] = Signal::Buffer(gate);
        }
        const BLOCKS: usize = 40_000;
        let start = Instant::now();
        for _ in 0..BLOCKS {
            let mut outs: Vec<&mut [f32]> = outs.iter_mut().map(|o| &mut o[..]).collect();
            m.process(&mut ProcessIo::new(&ins, &mut outs, &params, BLOCK));
        }
        std::hint::black_box(&outs);
        start.elapsed().as_secs_f64() * 1e6 / BLOCKS as f64
    })
}

/// Writes the piece to `path` and loads it back the way the app does.
fn save(path: &Path, picture_side: bool) -> Result<(), String> {
    let mut editor = PatchEditor::seed_from(&piece());
    planes::set_picture_side(&mut editor, picture_side);
    let written = editor.state().clone();
    kabl_core::format::save_kabl(path, editor.log()).map_err(|e| format!("{e:?}"))?;
    let (log, _, _) = kabl_core::format::load_kabl_full(path).map_err(|e| format!("{e:?}"))?;
    let editor = PatchEditor::from_log(log);
    let state = editor.state();
    let holds = (state.modules.len(), state.cables.len());
    println!(
        "{}: {} modules, {} cables, picture side {}",
        path.display(),
        holds.0,
        holds.1,
        planes::has_picture_side(state)
    );
    if holds != (6, 7) || *state != written || planes::has_picture_side(state) != picture_side {
        return Err("not the piece that was written".into());
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let usage = "usage: shape_piece OUT.wav | --kabl OUT.kabl | --kabl-sound-only OUT.kabl";
    let mut args = std::env::args().skip(1);
    let mut path = args.next().ok_or(usage)?;
    if path == "--kabl" || path == "--kabl-sound-only" {
        let picture_side = path == "--kabl";
        path = args.next().ok_or(usage)?;
        return save(path.as_ref(), picture_side);
    }
    let _ftz = FtzGuard::new();
    let audio = render()?;
    let peak = audio.iter().fold(0f32, |m, y| m.max(y.abs()));
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: SR,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(&path, spec).map_err(|e| format!("{path}: {e}"))?;
    for y in &audio {
        wav.write_sample((y.clamp(-1.0, 1.0) * 8_388_607.0) as i32)
            .map_err(|e| e.to_string())?;
    }
    wav.finalize().map_err(|e| e.to_string())?;
    println!("{path}: peak {:.1} dBFS", 20.0 * peak.log10());

    let block_us = BLOCK as f64 * 1e6 / SR as f64;
    for kind in ["shape", "osc.va"] {
        let [new, held, released] = cost(kind);
        println!(
            "{kind}: one voice, us per block of {BLOCK}: before its first note {new:.2}, held \
             {held:.2} ({:.2} % of a core), released {released:.2}",
            100.0 * held / block_us
        );
    }
    Ok(())
}
