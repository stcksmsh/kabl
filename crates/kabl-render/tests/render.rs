//! Score parsing and the three event types through the real compiler and `PatchEngine`.

use std::collections::BTreeMap;

use kabl_core::composite::Definition;
use kabl_core::{CableState, Composite, Exposure, ModuleId, ModuleState, PatchState, PortRef};
use kabl_core::{Snapshot, Vec2};
use kabl_modules::builtins::seq::{param_index, BANKS};
use kabl_render::{parse_score, render, Rendered};

const SR: u32 = 48000;
const CLOCK: ModuleId = 1;
const MACRO: ModuleId = 2;
const SEQ: ModuleId = 4;
const CUES: ModuleId = 5;
const OUT: ModuleId = 3;
const JOIN: ModuleId = 90;

fn module(kind: &str, params: &[(&str, f32)]) -> ModuleState {
    ModuleState {
        kind: kind.into(),
        pos: Vec2::default(),
        params: params.iter().map(|&(k, v)| (k.to_string(), v)).collect(),
    }
}

/// A cable end: module and port.
type Jack<'a> = (ModuleId, &'a str);

fn connect(p: &mut PatchState, cables: &[(Jack, Jack)]) {
    let m = |(id, port): (ModuleId, &str)| PortRef::Module {
        id,
        port: port.into(),
    };
    let first = p.cables.len() as u64 + 1;
    for (i, &(from, to)) in cables.iter().enumerate() {
        p.cables.insert(
            first + i as u64,
            CableState {
                from: m(from),
                to: m(to),
                params: Default::default(),
                steps: Vec::new(),
            },
        );
    }
}

/// clock, macro (m1 = 0.2, m2 = 0.7) with m1 on the left output and m2 on the right.
fn macro_patch(bpm: f32) -> PatchState {
    let mut p = PatchState::new();
    p.modules.insert(CLOCK, module("clock", &[("bpm", bpm)]));
    p.modules
        .insert(MACRO, module("macro", &[("m1", 0.2), ("m2", 0.7)]));
    p.modules.insert(OUT, module("out", &[]));
    p.modules.insert(JOIN, module("join", &[]));
    connect(
        &mut p,
        &[
            ((MACRO, "m1"), (JOIN, "left")),
            ((MACRO, "m2"), (JOIN, "right")),
            ((JOIN, "out"), (OUT, "in")),
        ],
    );
    p
}

/// clock → seq whose bank b step k plays 10b + k on the left output; cue 1 picks bank 1 and
/// cue 2 bank 2 on that seq. 131 bpm puts the bar lines mid-block.
fn seq_patch() -> PatchState {
    let mut p = PatchState::new();
    let mut seq = module("seq", &[]);
    for b in 0..BANKS {
        for k in 0..8 {
            let name = kabl_modules::builtins::SEQ_INFO.params[param_index(b, k)].name;
            seq.params.insert(name.into(), (10 * b + k) as f32);
        }
    }
    p.modules.insert(CLOCK, module("clock", &[("bpm", 131.0)]));
    p.modules.insert(SEQ, seq);
    p.modules.insert(OUT, module("out", &[]));
    p.modules.insert(JOIN, module("join", &[]));
    let seq_key = format!("seq.{SEQ}");
    p.modules.insert(
        CUES,
        module(
            "cues",
            &[
                ("cue1.on", 1.0),
                ("cue1.clock", CLOCK as f32),
                (&format!("cue1.{seq_key}"), 1.0),
                ("cue2.on", 1.0),
                ("cue2.clock", CLOCK as f32),
                (&format!("cue2.{seq_key}"), 2.0),
            ],
        ),
    );
    connect(
        &mut p,
        &[
            ((CLOCK, "gate"), (SEQ, "clock")),
            ((CLOCK, "reset"), (SEQ, "reset")),
            ((SEQ, "pitch"), (JOIN, "left")),
            ((JOIN, "out"), (OUT, "in")),
        ],
    );
    p
}

const SEQ2: ModuleId = 6;

/// `seq_patch` plus a second seq on the right output and part group 1 holding cue 4 (seq 2 to
/// bank 2, macro 8 m1 to 0.5). Cue 3 is a section (seq 1 to bank 3) picking cue 4. Cue 5 is a
/// section setting 16 macros on modules 2 and 7, so picking cue 4's macro is over the limit.
fn group_patch() -> PatchState {
    let mut p = seq_patch();
    p.modules.insert(SEQ2, p.modules[&SEQ].clone());
    for id in [MACRO, 7, 8] {
        p.modules.insert(id, module("macro", &[]));
    }
    let cues = p.modules.get_mut(&CUES).unwrap();
    let mut set = |k: String, v: f32| {
        cues.params.insert(k, v);
    };
    set("group1.on".into(), 1.0);
    for n in [3, 4, 5] {
        set(format!("cue{n}.on"), 1.0);
        set(format!("cue{n}.clock"), CLOCK as f32);
    }
    set(format!("cue3.seq.{SEQ}"), 3.0);
    set("cue3.pick.1".into(), 4.0);
    set("cue4.group".into(), 1.0);
    set(format!("cue4.seq.{SEQ2}"), 2.0);
    set("cue4.macro.8.0".into(), 0.5);
    set(format!("cue5.seq.{SEQ}"), 1.0);
    for id in [MACRO, 7] {
        for k in 0..8 {
            set(format!("cue5.macro.{id}.{k}"), 0.5);
        }
    }
    set("cue5.pick.1".into(), 4.0);
    connect(
        &mut p,
        &[
            ((CLOCK, "gate"), (SEQ2, "clock")),
            ((CLOCK, "reset"), (SEQ2, "reset")),
            ((SEQ2, "pitch"), (JOIN, "right")),
        ],
    );
    p
}

fn score(bpm: f64, bars: u64, events: &str) -> String {
    format!(
        r#"{{"schema": "kabl-score/1", "tempo_bpm": {bpm}, "meter": [4, 4], "total_bars": {bars},
            "seed": 7, "sections": [{{"name": "a", "start_bar": 0, "bars": {bars}}}],
            "events": [{events}]}}"#
    )
}

fn run(p: &PatchState, text: &str) -> Result<Rendered, String> {
    let s = parse_score(text, 7)?;
    render(p, &s, SR)
}

fn bar(bpm: f64, b: f64) -> usize {
    (b * 240.0 * SR as f64 / bpm).round() as usize
}

fn err(r: Result<impl Sized, String>) -> String {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e,
    }
}

#[test]
fn parse_errors_name_the_problem() {
    let e = err(parse_score(
        &score(120.0, 4, r#"{"bar": 1, "type": "fade"}"#),
        7,
    ));
    assert!(
        e.contains("event 0 (bar 1, fade)") && e.contains("unknown event type"),
        "{e}"
    );

    let three = score(120.0, 4, "").replace("[4, 4]", "[3, 4]");
    assert!(err(parse_score(&three, 7)).contains("only [4, 4]"));

    let e = err(parse_score(&score(120.0, 4, ""), 8));
    assert!(e.contains("seed 7 does not match --seed 8"), "{e}");

    let e = err(parse_score(
        &score(120.0, 4, r#"{"bar": 4, "type": "cue", "cue": 1}"#),
        7,
    ));
    assert!(e.contains("past the end"), "{e}");

    let ramp =
        r#"{"bar": 2, "type": "macro", "macro": 1, "from": 0, "to": 1, "bars": 3, "curve": "lin"}"#;
    assert!(err(parse_score(&score(120.0, 4, ramp), 7)).contains("past the end"));

    let s = parse_score(&score(120.0, 4, ""), 7).unwrap();
    assert_eq!((s.seed, s.sections, s.total_bars), (7, 1, 4));
}

#[test]
fn overlapping_ramps_on_one_macro_are_an_error_touching_ones_are_not() {
    let ramp = |b: u64, n: u64, m: u8| {
        format!(
            r#"{{"bar": {b}, "type": "macro", "macro": {m}, "from": 0, "to": 1, "bars": {n}, "curve": "lin"}}"#
        )
    };
    let p = macro_patch(120.0);
    let e = err(run(
        &p,
        &score(120.0, 8, &[ramp(0, 4, 1), ramp(3, 2, 1)].join(",")),
    ));
    assert!(
        e.contains("event 1 (bar 3, macro)") && e.contains("overlaps"),
        "{e}"
    );
    run(
        &p,
        &score(120.0, 8, &[ramp(0, 4, 1), ramp(4, 2, 1)].join(",")),
    )
    .unwrap();
    run(
        &p,
        &score(120.0, 8, &[ramp(0, 4, 1), ramp(3, 2, 2)].join(",")),
    )
    .unwrap();
}

#[test]
fn patch_problems_are_errors() {
    let p = macro_patch(120.0);
    let e = err(run(&p, &score(124.0, 2, "")));
    assert!(e.contains("tempo mismatch"), "{e}");
    let mut none = p.clone();
    none.modules.remove(&CLOCK);
    assert_eq!(
        err(run(&none, &score(120.0, 2, ""))),
        "patch has no clock; the score needs one"
    );
    let e = err(run(
        &p,
        &score(120.0, 2, r#"{"bar": 1, "type": "cue", "cue": 3}"#),
    ));
    assert!(
        e.contains("event 0 (bar 1, cue)") && e.contains("no cues module"),
        "{e}"
    );
    let e = err(run(
        &seq_patch(),
        &score(131.0, 2, r#"{"bar": 1, "type": "cue", "cue": 3}"#),
    ));
    assert!(e.contains("unknown cue 3"), "{e}");
    let e = err(run(
        &p,
        &score(
            120.0,
            2,
            r#"{"bar": 0, "type": "morph", "composite": "9", "snapshot": 1, "beats": 1}"#,
        ),
    ));
    assert!(e.contains("unknown composite instance 9"), "{e}");
    let s = parse_score(&score(120.0, 2, ""), 7).unwrap();
    assert!(err(render(&p, &s, 22050)).contains("22050"));
}

#[test]
fn an_empty_score_renders_exactly_its_bars() {
    let r = run(&macro_patch(131.0), &score(131.0, 3, "")).unwrap();
    assert_eq!(r.left.len(), bar(131.0, 3.0));
    assert_eq!(r.report.frames, r.left.len());
    assert!((r.left[r.left.len() - 1] - 0.2).abs() < 1e-4);
}

#[test]
fn a_cue_lands_on_its_bar_downbeat() {
    let events = r#"{"bar": 0, "type": "cue", "cue": 1}, {"bar": 2, "type": "cue", "cue": 2}"#;
    let r = run(&seq_patch(), &score(131.0, 4, events)).unwrap();
    assert_eq!((r.report.cues, r.left.len()), (2, bar(131.0, 4.0)));
    // Bank 1 from the first step: the cue at bar 0 was armed before the transport ran.
    assert_eq!(r.left[1], 10.0);
    let two = bar(131.0, 2.0);
    assert!(r.left[..two - BLOCK]
        .iter()
        .all(|v| (10.0..20.0).contains(v)));
    let first = r.left.iter().position(|&v| v >= 20.0).unwrap();
    assert!(
        first.abs_diff(two) <= BLOCK,
        "bank 2 at {first}, bar 2 at {two}"
    );
    assert_eq!(r.left[first], 20.0);
}

const BLOCK: usize = kabl_engine::graph::BLOCK;

#[test]
fn a_lin_ramp_reaches_to_at_its_end_bar_and_holds() {
    let ramp = r#"{"bar": 1, "type": "macro", "macro": 1, "from": 0.0, "to": 1.0, "bars": 2, "curve": "lin"}"#;
    let r = run(&macro_patch(120.0), &score(120.0, 4, ramp)).unwrap();
    assert_eq!(r.report.macros, 1);
    assert!((r.left[bar(120.0, 1.0) - BLOCK] - 0.2).abs() < 1e-4);
    // Halfway, behind by the 20 ms glide at most.
    let mid = r.left[bar(120.0, 2.0)];
    assert!((0.48..=0.5).contains(&mid), "{mid}");
    // The ramp's last write is `to`; the glide settles on it within 100 ms.
    let end = r.left[bar(120.0, 3.0) + 5 * SR as usize / 50];
    assert!((end - 1.0).abs() < 1e-3, "{end}");
    assert!((r.left[r.left.len() - 1] - 1.0).abs() < 1e-6);
    // The other macro is untouched.
    assert!((r.right[r.right.len() - 1] - 0.7).abs() < 1e-4);
}

#[test]
fn curves_shape_the_ramp() {
    let mid = |curve: &str| {
        let ramp = format!(
            r#"{{"bar": 0, "type": "macro", "macro": 1, "from": 0.0, "to": 1.0, "bars": 2, "curve": "{curve}"}}"#
        );
        run(&macro_patch(120.0), &score(120.0, 2, &ramp))
            .unwrap()
            .left[bar(120.0, 1.0)]
    };
    let (lin, exp, log, smooth) = (mid("lin"), mid("exp"), mid("log"), mid("smooth"));
    assert!(
        exp < 0.27 && log > 0.73 && (lin - smooth).abs() < 0.02,
        "{exp} {log} {lin} {smooth}"
    );
}

/// A composite over the macro module exposing m2 (control 1), with snapshot 3 holding 0.9.
fn with_composite(mut p: PatchState) -> PatchState {
    p.composites.insert(
        6,
        Composite {
            name: "Macros".into(),
            help: String::new(),
            definition: Definition {
                id: "macros".into(),
                version: 1,
            },
            parent: None,
            members: [MACRO].into(),
            pos: Vec2::default(),
            ports: BTreeMap::new(),
            controls: [(
                1,
                Exposure {
                    label: "two".into(),
                    target: PortRef::Param {
                        id: MACRO,
                        param: "m2".into(),
                    },
                    also: Vec::new(),
                    mapping: None,
                },
            )]
            .into(),
            next_interface: 4,
            panel: None,
            snapshots: vec![Snapshot {
                id: 3,
                name: "up".into(),
                values: [(1, 0.9)].into(),
                morph_beats: 0.0,
                clock: Some(CLOCK),
            }],
        },
    );
    p
}

#[test]
fn a_morph_reaches_the_snapshot_values_over_its_beats() {
    let p = with_composite(macro_patch(120.0));
    let morph = r#"{"bar": 1, "type": "morph", "composite": "6", "snapshot": "3", "beats": 2}"#;
    let r = run(&p, &score(120.0, 3, morph)).unwrap();
    assert_eq!(r.report.morphs, 1);
    assert!(r.report.warnings.is_empty(), "{:?}", r.report.warnings);
    let one = bar(120.0, 1.0);
    assert!((r.right[one - BLOCK] - 0.7).abs() < 1e-4);
    // Two beats is half a bar: moving at a quarter bar, there after half.
    let quarter = r.right[one + bar(120.0, 0.25)];
    assert!(quarter > 0.72 && quarter < 0.88, "{quarter}");
    let glide = SR as usize * 30 / 1000;
    let done = r.right[one + bar(120.0, 0.5) + glide];
    assert!((done - 0.9).abs() < 1e-3, "{done}");
    assert!((r.right[r.right.len() - 1] - 0.9).abs() < 1e-4);
    assert!((r.left[r.left.len() - 1] - 0.2).abs() < 1e-4);

    let e = err(run(
        &p,
        &score(
            120.0,
            3,
            r#"{"bar": 1, "type": "morph", "composite": 6, "snapshot": 4, "beats": 2}"#,
        ),
    ));
    assert!(
        e.contains("event 0 (bar 1, morph)") && e.contains("no snapshot 4"),
        "{e}"
    );
}

#[test]
fn renders_are_bit_identical() {
    let events = r#"{"bar": 0, "type": "cue", "cue": 1}, {"bar": 1, "type": "cue", "cue": 2},
        {"bar": 1, "type": "macro", "macro": 1, "from": 0.0, "to": 1.0, "bars": 1, "curve": "exp"}"#;
    let mut p = seq_patch();
    p.modules.insert(MACRO, module("macro", &[("m1", 0.2)]));
    let a = run(&p, &score(131.0, 3, events)).unwrap();
    let b = run(&p, &score(131.0, 3, events)).unwrap();
    assert!(a
        .left
        .iter()
        .zip(&b.left)
        .all(|(x, y)| x.to_bits() == y.to_bits()));
    assert_eq!((a.report.cues, a.report.macros), (2, 1));
}

#[test]
fn a_section_launches_its_group_picks_unless_they_exceed_the_launch() {
    let p = group_patch();
    let r = run(
        &p,
        &score(131.0, 1, r#"{"bar": 0, "type": "cue", "cue": 3}"#),
    )
    .unwrap();
    assert!(r.report.warnings.is_empty(), "{:?}", r.report.warnings);
    // The section's own bank, and the pick's on the other seq.
    assert_eq!((r.left[1], r.right[1]), (30.0, 20.0));

    let r = run(
        &p,
        &score(131.0, 1, r#"{"bar": 0, "type": "cue", "cue": 5}"#),
    )
    .unwrap();
    let w = &r.report.warnings;
    assert!(
        w.len() == 1 && w[0].contains("picks of groups [1] left out"),
        "{w:?}"
    );
    // Left out whole: not even the pick's seq, which would have fit.
    assert_eq!((r.left[1], r.right[1]), (10.0, 0.0));

    // A pick naming a cue outside that group is no pick.
    let mut p = p;
    p.modules
        .get_mut(&CUES)
        .unwrap()
        .params
        .insert("cue4.group".into(), 0.0);
    let r = run(
        &p,
        &score(131.0, 1, r#"{"bar": 0, "type": "cue", "cue": 3}"#),
    )
    .unwrap();
    assert_eq!((r.left[1], r.right[1]), (30.0, 0.0));
}

#[test]
fn a_ramp_ending_on_the_last_bar_ends_on_to() {
    // 79.4 bpm: 2 bars are 290176.32 samples, rendered as 290176, a whole number of blocks.
    let ramp = r#"{"bar": 0, "type": "macro", "macro": 1, "from": 0.0, "to": 1.0, "bars": 2, "curve": "lin"}"#;
    let r = run(&macro_patch(79.4), &score(79.4, 2, ramp)).unwrap();
    assert_eq!(r.left.len(), 290176);
    assert_eq!(r.left.len() % BLOCK, 0);
    assert_eq!(r.report.macros, 1);
}
