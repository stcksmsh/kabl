//! A Sound's FX partition (docs/presets/ORGANISATION.md 5.1.1): the check
//! (`kabl_engine::sound_ref::partition`) and a reference played dry.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use kabl_core::sound_ref::{Linker, SoundRef, DRY, FX_LABEL, SOUND_KIND};
use kabl_core::{Op, ParamTarget, PatchLog, PatchState, PortRef, Source, Vec2};
use kabl_engine::compile::compile;
use kabl_engine::graph::BLOCK;
use kabl_engine::sound_ref::{expand, namespaced, partition, Partition, PartitionError};

fn factory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches")
}

fn jack(id: u64, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

fn param(id: u64, param: &str) -> PortRef {
    PortRef::Param {
        id,
        param: param.into(),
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

fn mark_fx(p: &mut PatchState, id: u64) {
    p.apply(&Op::SetLabel {
        id,
        key: FX_LABEL.into(),
        text: Some("FX".into()),
    });
}

/// A Sound: a sine at 220 Hz behind `midi.in`, gated by a short-release envelope through a vca
/// (4) into `out` (5) by cable 5.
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
        &[("attack_ms", 1.0), ("sustain", 1.0), ("release_ms", 2.0)],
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

/// `tone` with the vca into a delay (6, marked FX, `feedback` pinned) by cable 5, the delay
/// into the out by cable 6, and an lfo (7) outside the partition routed into the delay's tone
/// by cable 7.
fn tone_with_fx() -> PatchState {
    let mut p = tone();
    p.apply(&Op::Disconnect { id: 5 });
    add(
        &mut p,
        6,
        "delay",
        &[
            ("sync", 0.0),
            ("time_ms", 250.0),
            ("feedback", 70.0),
            ("mix", 60.0),
            ("pin.feedback", 1.0),
        ],
    );
    mark_fx(&mut p, 6);
    add(&mut p, 7, "lfo", &[("rate_hz", 0.5)]);
    connect(&mut p, 5, jack(4, "out"), jack(6, "in"));
    connect(&mut p, 6, jack(6, "out"), jack(5, "in"));
    connect(&mut p, 7, jack(7, "out"), param(6, "tone_hz"));
    p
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

/// A linker whose user root holds `sounds`, in a temp dir that lives as long as the result.
fn linker(sounds: &[(&str, PatchState)]) -> (tempfile::TempDir, Linker) {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    for (name, p) in sounds {
        save_sound(dir.path(), name, p);
    }
    let linker = Linker::new(None, Some(dir.path().to_path_buf()));
    (dir, linker)
}

/// Left then right of each block, with a keyboard note on voice 0 released at block `off`.
fn render(p: &PatchState, blocks: usize, off: usize) -> Vec<f32> {
    let mut c = compile(p, 48000.0, 8).unwrap();
    let mut out = Vec::new();
    for b in 0..blocks {
        if b == 0 {
            c.note_on(0, 0.0, 0.8);
        }
        if b == off {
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

/// Samples of blocks `from..` of a [`render`].
fn after(v: &[f32], from: usize) -> &[f32] {
    &v[from * 2 * BLOCK..]
}

fn sides(v: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for b in v.chunks(2 * BLOCK) {
        l.extend_from_slice(&b[..BLOCK]);
        r.extend_from_slice(&b[BLOCK..]);
    }
    (l, r)
}

#[test]
fn a_marked_partition_finds_its_dry_point() {
    assert_eq!(
        partition(&tone_with_fx()),
        Ok(Some(Partition {
            modules: BTreeSet::from([6]),
            dry: (4, "out".into()),
        }))
    );
    assert_eq!(partition(&tone()), Ok(None));
}

#[test]
fn the_check_refuses_a_partition_that_breaks_the_rules() {
    let mut two = tone_with_fx();
    connect(&mut two, 8, jack(2, "out"), jack(6, "in"));
    assert_eq!(
        partition(&two),
        Err(PartitionError::DryPoints(vec![
            (2, "out".into()),
            (4, "out".into())
        ]))
    );

    let mut leaves = tone_with_fx();
    add(&mut leaves, 8, "filter.svf", &[]);
    connect(&mut leaves, 8, jack(6, "out"), jack(8, "in"));
    assert_eq!(partition(&leaves), Err(PartitionError::Leaves(8)));

    let mut bypass = tone_with_fx();
    connect(&mut bypass, 8, jack(4, "out"), jack(5, "in"));
    assert_eq!(partition(&bypass), Err(PartitionError::Bypasses(8)));

    let mut out_marked = tone_with_fx();
    mark_fx(&mut out_marked, 5);
    assert_eq!(partition(&out_marked), Err(PartitionError::Marked(5)));

    let mut nothing = tone_with_fx();
    nothing.apply(&Op::Disconnect { id: 5 });
    assert_eq!(partition(&nothing), Err(PartitionError::NoDryPoint));

    // Parallel sends from one jack: one dry point.
    let mut parallel = tone_with_fx();
    add(&mut parallel, 8, "reverb", &[]);
    mark_fx(&mut parallel, 8);
    connect(&mut parallel, 8, jack(4, "out"), jack(8, "in"));
    connect(&mut parallel, 9, jack(8, "out"), jack(5, "in"));
    assert_eq!(
        partition(&parallel),
        Ok(Some(Partition {
            modules: BTreeSet::from([6, 8]),
            dry: (4, "out".into()),
        }))
    );
}

#[test]
fn every_factory_sound_with_a_partition_passes_the_check() {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        if dir.join("checkpoint.json").is_file() {
            out.push(dir.to_path_buf());
        }
        let mut subs: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        subs.sort();
        for s in subs {
            walk(&s, out);
        }
    }
    let mut dirs = Vec::new();
    walk(&factory(), &mut dirs);
    assert!(dirs.len() >= 100, "walked {} dirs", dirs.len());
    for dir in dirs {
        let log = kabl_core::load(&dir).unwrap();
        let state = log.state();
        if kabl_core::sound_ref::fx_modules(state).is_empty() {
            continue;
        }
        let got = partition(state);
        assert!(matches!(got, Ok(Some(_))), "{}: {got:?}", dir.display());
    }
}

#[test]
fn full_mode_plays_the_sound_as_it_is() {
    let (_dir, linker) = linker(&[("fx", tone_with_fx())]);
    let want = render(&tone_with_fx(), 400, 100);
    assert!(
        peak(after(&want, 200)) > 0.01,
        "the fixture has a delay tail"
    );
    let full = render(&expand(&reference("user:fx", &[]), &linker), 400, 100);
    assert_eq!(bits(&full), bits(&want));
    let zero = render(
        &expand(&reference("user:fx", &[(DRY, 0.0)]), &linker),
        400,
        100,
    );
    assert_eq!(bits(&zero), bits(&want));
}

#[test]
fn dry_mode_sends_the_dry_point_to_the_out_on_both_sides() {
    let (_dir, linker) = linker(&[("fx", tone_with_fx())]);
    let doc = expand(&reference("user:fx", &[(DRY, 1.0)]), &linker);
    let delay = namespaced(1, 6);
    assert!(!doc.modules.contains_key(&delay));
    let at_delay = |p: &PortRef| matches!(p, PortRef::Module { id, .. } | PortRef::Param { id, .. } if *id == delay);
    assert!(
        doc.cables
            .values()
            .all(|c| !at_delay(&c.from) && !at_delay(&c.to)),
        "a cable still reaches the delay"
    );

    let mut want = tone_with_fx();
    want.apply(&Op::RemoveModule { id: 6 });
    connect(&mut want, 8, jack(4, "out"), jack(5, "in"));
    let want = render(&want, 400, 100);
    assert!(peak(&want) > 0.01);
    let got = render(&doc, 400, 100);
    assert_eq!(bits(&got), bits(&want));
    let (l, r) = sides(&got);
    assert_eq!(bits(&l), bits(&r), "the mono dry point reaches both sides");
}

#[test]
fn dry_mode_has_no_fx_tail() {
    let (_dir, linker) = linker(&[("fx", tone_with_fx())]);
    let full = render(&expand(&reference("user:fx", &[]), &linker), 500, 100);
    let dry = render(
        &expand(&reference("user:fx", &[(DRY, 1.0)]), &linker),
        500,
        100,
    );
    assert!(peak(&dry[..100 * 2 * BLOCK]) > 0.01, "dry plays the note");
    // The release is 2 ms; 50 blocks later only the echoes remain.
    assert!(peak(after(&full, 150)) > 0.01, "full has a tail");
    assert!(peak(after(&dry, 150)) < 1e-6, "dry has no tail");
}

#[test]
fn dry_mode_without_a_valid_partition_plays_full() {
    let mut bypass = tone_with_fx();
    connect(&mut bypass, 8, jack(4, "out"), jack(5, "in"));
    let (_dir, linker) = linker(&[("tone", tone()), ("bypass", bypass)]);
    for name in ["tone", "bypass"] {
        let preset = format!("user:{name}");
        let full = render(&expand(&reference(&preset, &[]), &linker), 300, 100);
        assert!(peak(&full) > 0.01, "{name} is silent");
        let dry = render(
            &expand(&reference(&preset, &[(DRY, 1.0)]), &linker),
            300,
            100,
        );
        assert_eq!(bits(&dry), bits(&full), "{name}");
    }
}

#[test]
fn a_route_into_a_partition_knob_is_dropped_in_dry_mode() {
    let (_dir, linker) = linker(&[("fx", tone_with_fx())]);
    let doc = |dry: f32| {
        let mut p = reference("user:fx", &[(DRY, dry)]);
        add(&mut p, 3, "lfo", &[]);
        connect(&mut p, 2, jack(3, "out"), param(1, "k.6.feedback"));
        expand(&p, &linker)
    };
    let full = doc(0.0);
    assert_eq!(
        full.cables[&2].to,
        param(namespaced(1, 6), "feedback"),
        "full mode moves the route onto the delay"
    );
    let dry = doc(1.0);
    assert!(!dry.cables.contains_key(&2), "the route is dropped");
    assert!(dry.cables.values().all(
        |c| !matches!(&c.to, PortRef::Param { id, .. } if *id == 1 || *id == namespaced(1, 6))
    ));
    compile(&dry, 48000.0, 8).unwrap();
}
