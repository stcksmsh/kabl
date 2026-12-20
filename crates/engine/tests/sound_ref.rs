//! A `sound` module that refers to a Sound plays that Sound once expanded
//! (`kabl_engine::sound_ref::expand`), and stays silent when the Sound cannot be found.

use std::path::{Path, PathBuf};

use kabl_core::sound_ref::{Linker, SoundRef, SOUND_KIND};
use kabl_core::{Op, ParamTarget, PatchLog, PatchState, PortRef, Source, Vec2};
use kabl_engine::compile::compile;
use kabl_engine::sound_ref::expand;

fn factory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches")
}

fn jack(id: u64, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

fn add(p: &mut PatchState, id: u64, kind: &str, params: &[(&str, f32)]) {
    p.apply(&Op::AddModule {
        id,
        kind: kind.into(),
        pos: Vec2::default(),
    });
    for &(param, value) in params {
        p.apply(&Op::SetParam {
            target: ParamTarget::Module {
                id,
                param: param.into(),
            },
            value,
        });
    }
}

fn connect(p: &mut PatchState, id: u64, from: PortRef, to: PortRef) {
    p.apply(&Op::Connect { id, from, to });
}

/// A doc holding reference 1 to `preset` with `params`, cabled to output 2.
fn reference(preset: &str, params: &[(&str, f32)]) -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, 1, SOUND_KIND, params);
    p.apply(&Op::SetSound {
        id: 1,
        value: Some(SoundRef {
            preset: preset.into(),
            hash: String::new(),
            name: String::new(),
        }),
    });
    add(&mut p, 2, "out", &[]);
    connect(&mut p, 1, jack(1, "out"), jack(2, "in"));
    p
}

/// Both channels of `blocks` blocks, with a keyboard note on voice 0 for the first `held`.
fn render(p: &PatchState, blocks: usize, held: Option<usize>) -> Vec<f32> {
    let mut c = compile(p, 48000.0, 8).unwrap();
    let mut out = Vec::new();
    for b in 0..blocks {
        if held.is_some() && b == 0 {
            c.note_on(0, 0.0, 0.8);
        }
        if held == Some(b) {
            c.note_off(0);
        }
        c.process_block();
        out.extend_from_slice(c.left());
        out.extend_from_slice(c.right());
    }
    out
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|s| s.to_bits()).collect()
}

fn peak(v: &[f32]) -> f32 {
    v.iter().fold(0.0, |m, s| m.max(s.abs()))
}

#[test]
fn an_unsequenced_reference_plays_like_the_sound() {
    let linker = Linker::new(Some(factory()), None);
    let doc = reference("factory:presets/afterglow", &[("m1", 0.9)]);
    let mut glow = kabl_core::load(&factory().join("presets/afterglow"))
        .unwrap()
        .state()
        .clone();
    glow.modules
        .get_mut(&1)
        .unwrap()
        .params
        .insert("m1".into(), 0.9);

    let want = render(&glow, 600, Some(400));
    assert!(peak(&want) > 0.01, "Afterglow is silent");
    let got = render(&expand(&doc, &linker), 600, Some(400));
    assert_eq!(bits(&got), bits(&want));
    // The reference alone, not expanded, is the silent stub.
    assert_eq!(peak(&render(&doc, 600, Some(400))), 0.0);
    // A different m1 renders differently, so the stored value is what made them match.
    let other = reference("factory:presets/afterglow", &[("m1", 0.1)]);
    assert_ne!(
        bits(&render(&expand(&other, &linker), 600, Some(400))),
        bits(&want)
    );
}

/// A user Sound `tone`: a sine at 220 Hz behind `midi.in`, gated by an envelope.
fn tone(root: &Path) {
    let mut log = PatchLog::new();
    let mut p = PatchState::new();
    add(&mut p, 1, "midi.in", &[]);
    add(
        &mut p,
        2,
        "osc.va",
        &[("waveform", 0.0), ("base_hz", 220.0)],
    );
    add(
        &mut p,
        3,
        "env.adsr",
        &[("attack_ms", 1.0), ("sustain", 1.0)],
    );
    add(&mut p, 4, "vca", &[("gain", 0.0)]);
    add(&mut p, 5, "out", &[]);
    connect(&mut p, 1, jack(1, "pitch"), jack(2, "pitch"));
    connect(&mut p, 2, jack(1, "gate"), jack(3, "gate"));
    connect(&mut p, 3, jack(2, "out"), jack(4, "in"));
    connect(&mut p, 4, jack(3, "out"), jack(4, "cv"));
    connect(&mut p, 5, jack(4, "out"), jack(5, "in"));
    let mut ops = Vec::new();
    for (&id, m) in &p.modules {
        ops.push(Op::AddModule {
            id,
            kind: m.kind.clone(),
            pos: m.pos,
        });
        for (param, &value) in &m.params {
            ops.push(Op::SetParam {
                target: ParamTarget::Module {
                    id,
                    param: param.clone(),
                },
                value,
            });
        }
    }
    for (&id, c) in &p.cables {
        ops.push(Op::Connect {
            id,
            from: c.from.clone(),
            to: c.to.clone(),
        });
    }
    log.append_new(Op::Group { ops }, 0, Source::User);
    kabl_core::save(&root.join("tone"), &log).unwrap();
}

/// Rising zero crossings per second over the second half of the left channel.
fn frequency(v: &[f32]) -> f32 {
    let left: Vec<f32> = v
        .chunks(2 * kabl_engine::graph::BLOCK)
        .flat_map(|b| b[..kabl_engine::graph::BLOCK].to_vec())
        .collect();
    let tail = &left[left.len() / 2..];
    let rises = tail
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count();
    rises as f32 * 48000.0 / tail.len() as f32
}

#[test]
fn a_sequenced_reference_follows_gate_and_pitch() {
    let dir = tempfile::tempdir().unwrap();
    tone(dir.path());
    let linker = Linker::new(None, Some(dir.path().to_path_buf()));
    // Gate and pitch come from constant attenuverters, not the keyboard.
    let doc = |gate: f32, pitch: f32, transpose: f32| {
        let mut p = reference("user:tone", &[("transpose", transpose)]);
        add(&mut p, 3, "attenuverter", &[("offset", gate)]);
        add(&mut p, 4, "attenuverter", &[("offset", pitch)]);
        connect(&mut p, 2, jack(3, "out"), jack(1, "gate"));
        connect(&mut p, 3, jack(4, "out"), jack(1, "pitch"));
        render(&expand(&p, &linker), 400, None)
    };
    assert_eq!(peak(&doc(0.0, 0.0, 0.0)), 0.0, "no gate, no sound");
    let base = doc(1.0, 0.0, 0.0);
    assert!(peak(&base) > 0.1, "the gate opens it");
    let f = frequency(&base);
    assert!((f - 220.0).abs() < 2.0, "{f}");
    let up = frequency(&doc(1.0, 12.0, 0.0));
    assert!((up / f - 2.0).abs() < 0.02, "pitch +12: {up} vs {f}");
    let transposed = frequency(&doc(1.0, 0.0, 12.0));
    assert!(
        (transposed / f - 2.0).abs() < 0.02,
        "transpose +12: {transposed} vs {f}"
    );
}

#[test]
fn a_missing_sound_compiles_silent() {
    let linker = Linker::new(Some(factory()), None);
    let mut p = reference("factory:presets/no-such-sound", &[("m1", 0.5)]);
    // A route into the missing Sound's macro must not stop the rest of the patch compiling.
    add(&mut p, 3, "macro", &[("m1", 0.7)]);
    connect(
        &mut p,
        2,
        jack(3, "m1"),
        PortRef::Param {
            id: 1,
            param: "m1".into(),
        },
    );
    let expanded = expand(&p, &linker);
    assert!(expanded.modules.contains_key(&1));
    assert_eq!(peak(&render(&expanded, 100, Some(50))), 0.0);
}
