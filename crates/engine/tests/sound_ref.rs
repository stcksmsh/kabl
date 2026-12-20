//! A `sound` module that refers to a Sound plays that Sound once expanded
//! (`kabl_engine::sound_ref::expand`), and stays silent when the Sound cannot be found.

use std::path::{Path, PathBuf};

use kabl_core::sound_ref::{Linker, SoundRef, SOUND_KIND};
use kabl_core::{Op, ParamTarget, PatchLog, PatchState, PortRef, Source, Vec2};
use kabl_engine::compile::compile;
use kabl_engine::sound_ref::{expand, namespaced, PAN, PITCH};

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
    render_at(p, blocks, held, 0.0)
}

/// [`render`] with the keyboard note at `semitones`.
fn render_at(p: &PatchState, blocks: usize, held: Option<usize>, semitones: f32) -> Vec<f32> {
    let mut c = compile(p, 48000.0, 8).unwrap();
    let mut out = Vec::new();
    for b in 0..blocks {
        if held.is_some() && b == 0 {
            c.note_on(0, semitones, 0.8);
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

/// A Sound: a sine at 220 Hz behind `midi.in`, gated by an envelope into `out` (5).
fn tone() -> PatchState {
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
    p
}

/// `tone` plus a named macro (6) whose `m1` routes into the out level by `amount`, and a pinned
/// `base_hz` on the oscillator.
fn tone_with_level_macro(amount: f32) -> PatchState {
    let mut p = tone();
    add(&mut p, 6, "macro", &[]);
    p.apply(&Op::SetLabel {
        id: 6,
        key: "name.m1".into(),
        text: Some("Level".into()),
    });
    p.modules
        .get_mut(&2)
        .unwrap()
        .params
        .insert("pin.base_hz".into(), 1.0);
    connect(&mut p, 6, jack(6, "m1"), param(5, "level_db"));
    set_cable(&mut p, 6, "amount", amount);
    p
}

fn param(id: u64, param: &str) -> PortRef {
    PortRef::Param {
        id,
        param: param.into(),
    }
}

fn set_cable(p: &mut PatchState, id: u64, param: &str, value: f32) {
    p.apply(&Op::SetParam {
        target: ParamTarget::Cable {
            id,
            param: param.into(),
        },
        value,
    });
}

/// Saves `p` as the user Sound `root/name`.
fn save_sound(root: &Path, name: &str, p: &PatchState) {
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
    for (&id, labels) in &p.labels {
        for (key, text) in labels {
            ops.push(Op::SetLabel {
                id,
                key: key.clone(),
                text: Some(text.clone()),
            });
        }
    }
    for (&id, c) in &p.cables {
        ops.push(Op::Connect {
            id,
            from: c.from.clone(),
            to: c.to.clone(),
        });
        for (param, &value) in &c.params {
            ops.push(Op::SetParam {
                target: ParamTarget::Cable {
                    id,
                    param: param.clone(),
                },
                value,
            });
        }
    }
    let mut log = PatchLog::new();
    log.append_new(Op::Group { ops }, 0, Source::User);
    kabl_core::save(&root.join(name), &log).unwrap();
    assert_eq!(kabl_core::load(&root.join(name)).unwrap().state(), p);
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
    save_sound(dir.path(), "tone", &tone());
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

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).fold(0.0, |m, (x, y)| m.max((x - y).abs()))
}

#[test]
fn a_macro_route_into_the_out_level_keeps_its_depth() {
    let dir = tempfile::tempdir().unwrap();
    // Gantry's cable 109: m7 into the out level by -0.7222, -52 dB of out-level travel.
    let mut sound = tone_with_level_macro(-0.7222);
    save_sound(dir.path(), "lvl", &sound);
    let linker = Linker::new(None, Some(dir.path().to_path_buf()));
    sound
        .modules
        .get_mut(&6)
        .unwrap()
        .params
        .insert("m1".into(), 0.8);
    let want = render(&sound, 300, Some(200));
    let quiet = render(&tone(), 300, Some(200));
    // The route takes about 41.6 dB off, so a wrong depth shows well above float rounding.
    assert!(peak(&want) > 1e-4 && peak(&want) < 0.02 * peak(&quiet));
    let got = render(
        &expand(&reference("user:lvl", &[("m1", 0.8)]), &linker),
        300,
        Some(200),
    );
    // The gain reads the depth on its wider range, so the dB value rounds differently.
    let d = max_diff(&got, &want);
    assert!(d < 1e-6, "{d}");
}

#[test]
fn a_stepped_pitch_cable_holds_the_pitch_in_a_reference() {
    let dir = tempfile::tempdir().unwrap();
    let mut sound = tone();
    // One step at 0.6: a pitch passes untouched (held); a scaled cable would play 0.6 x 12 st.
    set_cable(&mut sound, 1, "length", 1.0);
    set_cable(&mut sound, 1, "s1", 0.6);
    // A route from the pitch keeps its depth: the stage that replaces midi.in is pitch-typed.
    connect(&mut sound, 6, jack(1, "pitch"), param(2, "fine"));
    save_sound(dir.path(), "stepped", &sound);
    let linker = Linker::new(None, Some(dir.path().to_path_buf()));
    let want = render_at(&sound, 300, Some(200), 12.0);
    assert!(peak(&want) > 0.1);
    let got = render_at(
        &expand(&reference("user:stepped", &[]), &linker),
        300,
        Some(200),
        12.0,
    );
    assert_eq!(bits(&got), bits(&want));
}

#[test]
fn parent_routes_land_on_the_sound_s_targets() {
    let dir = tempfile::tempdir().unwrap();
    save_sound(dir.path(), "lvl", &tone_with_level_macro(-0.5));
    let linker = Linker::new(None, Some(dir.path().to_path_buf()));
    let mut p = reference("user:lvl", &[]);
    add(&mut p, 3, "macro", &[]);
    let keys = [
        "m1",
        "k.2.base_hz",
        "level_db",
        "pan",
        "transpose",
        "k.2.waveform",
    ];
    for (i, key) in keys.iter().enumerate() {
        let id = 10 + i as u64;
        connect(&mut p, id, jack(3, &format!("m{}", i + 1)), param(1, key));
        set_cable(&mut p, id, "amount", 0.5);
    }
    let e = expand(&p, &linker);
    let ns = |inner| namespaced(1, inner);
    let to = |id: u64| e.cables[&id].to.clone();
    assert_eq!(to(10), param(ns(6), "m1"));
    assert_eq!(to(11), param(ns(2), "base_hz"));
    assert_eq!(to(12), param(ns(5), "gain_db"));
    // Out level spans 72 dB, the gain 84: the same 36 dB of travel.
    assert_eq!(e.cables[&12].params["amount"], 0.5 * 72.0 / 84.0);
    assert_eq!(to(13), param(ns(PAN), "pan"));
    assert_eq!(e.modules[&ns(PAN)].kind, "pan");
    assert_eq!(to(14), param(ns(PITCH), "transpose"));
    assert_eq!(e.modules[&ns(PITCH)].kind, "sound.pitch");
    // `waveform` is not pinned, so the route goes.
    assert!(!e.cables.contains_key(&15));
    // The Sound's own level route is rescaled the same way.
    assert_eq!(e.cables[&ns(6)].params["amount"], -0.5 * 72.0 / 84.0);
    compile(&e, 48000.0, 8).unwrap();
}

#[test]
fn the_pan_stage_comes_in_only_when_panned() {
    let dir = tempfile::tempdir().unwrap();
    save_sound(dir.path(), "tone", &tone());
    let linker = Linker::new(None, Some(dir.path().to_path_buf()));
    let centre = expand(&reference("user:tone", &[]), &linker);
    assert!(!centre.modules.contains_key(&namespaced(1, PAN)));
    let lr = |v: &[f32]| {
        let n = kabl_engine::graph::BLOCK;
        let l: Vec<f32> = v.chunks(2 * n).flat_map(|b| b[..n].to_vec()).collect();
        let r: Vec<f32> = v.chunks(2 * n).flat_map(|b| b[n..].to_vec()).collect();
        (peak(&l), peak(&r))
    };
    let (l, r) = lr(&render(&centre, 100, Some(80)));
    assert!(l > 0.1 && l == r, "{l} {r}");
    let left = expand(&reference("user:tone", &[("pan", -1.0)]), &linker);
    let (l, r) = lr(&render(&left, 100, Some(80)));
    assert!(l > 0.1 && r < 1e-3 * l, "{l} {r}");
}
