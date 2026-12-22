//! An inline drum kit: every slot plays the hit it names, from the keys or from its jacks, with
//! its own choke, mute, solo, pan, level and tune.

use std::path::{Path, PathBuf};

use assert_no_alloc::{assert_no_alloc, AllocDisabler};
use basedrop::Collector;
use kabl_core::sound_ref::{Linker, SoundRef, KIT_KIND, SLOT_KIND};
use kabl_core::{Op, ParamTarget, PatchLog, PatchState, PortRef, Source as Author, Vec2};
use kabl_engine::compile::compile;
use kabl_engine::golden::SampleHash;
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::{KeyEvent, MidiEvent, Source};
use kabl_engine::patch_engine::PatchEngine;
use kabl_engine::runtime::{runtime_changes, ParamSet};
use kabl_engine::sound_ref::{expand, expand_for};
use kabl_modules::builtins::{cell_index, make_code, with_code, DRUM_GRID_INFO};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

const SR: f32 = 48000.0;
/// 5 ms.
const FADE: usize = 240;

const KIT: u64 = 1;
const OUT: u64 = 2;

/// The id of slot `i` of [`kit`], and of the cable that puts it there.
fn slot(i: usize) -> u64 {
    10 + i as u64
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
    params.iter().for_each(|&(k, v)| set(p, id, k, v));
}

fn set(p: &mut PatchState, id: u64, param: &str, value: f32) {
    let param = param.into();
    let target = ParamTarget::Module { id, param };
    p.apply(&Op::SetParam { target, value });
}

fn connect(p: &mut PatchState, id: u64, from: PortRef, to: PortRef) {
    p.apply(&Op::Connect { id, from, to });
}

fn wire(p: &mut PatchState, from: (u64, &str), to: (u64, &str)) {
    let id = p.cables.keys().max().map_or(1, |m| m + 1);
    connect(p, id, jack(from.0, from.1), jack(to.0, to.1));
}

/// A hit: pad 1 into drum 2 into out 3.
fn hit(kind: &str, params: &[(&str, f32)]) -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, 1, "drum.pad", &[]);
    add(&mut p, 2, kind, params);
    add(&mut p, 3, "out", &[]);
    if kind == "drum.hat" {
        wire(&mut p, (1, "gate"), (2, "closed"));
        wire(&mut p, (1, "open"), (2, "open"));
    } else {
        wire(&mut p, (1, "gate"), (2, "gate"));
    }
    wire(&mut p, (1, "velocity"), (2, "velocity"));
    wire(&mut p, (1, "accent"), (2, "accent"));
    wire(&mut p, (2, "out"), (3, "in"));
    if kind == "drum.kick" {
        connect(&mut p, 9, jack(1, "pitch"), param(2, "tune_hz"));
        set(&mut p, 2, "pin.decay_ms", 1.0);
        let param = "amount".into();
        p.apply(&Op::SetParam {
            target: ParamTarget::Cable { id: 9, param },
            value: 2.5,
        });
    }
    p
}

fn kick() -> PatchState {
    hit("drum.kick", &[])
}

fn save_sound(root: &Path, name: &str, p: &PatchState) {
    let mut ops = Vec::new();
    for (&id, m) in &p.modules {
        let (kind, pos) = (m.kind.clone(), m.pos);
        ops.push(Op::AddModule { id, kind, pos });
        for (param, &value) in &m.params {
            let param = param.clone();
            let target = ParamTarget::Module { id, param };
            ops.push(Op::SetParam { target, value });
        }
    }
    for (&id, c) in &p.cables {
        let (from, to) = (c.from.clone(), c.to.clone());
        ops.push(Op::Connect { id, from, to });
        for (param, &value) in &c.params {
            let param = param.clone();
            let target = ParamTarget::Cable { id, param };
            ops.push(Op::SetParam { target, value });
        }
    }
    let mut log = PatchLog::new();
    log.append_new(Op::Group { ops }, 0, Author::User);
    kabl_core::save(&root.join(name), &log).unwrap();
    assert_eq!(kabl_core::load(&root.join(name)).unwrap().state(), p);
}

/// A library with the hits `kick`, `snare` and `hat`, and `keys`, a Sound with a `midi.in`.
fn library() -> (tempfile::TempDir, Linker) {
    let dir = tempfile::tempdir().unwrap();
    let root: PathBuf = dir.path().into();
    save_sound(&root, "kick", &kick());
    save_sound(&root, "snare", &hit("drum.snare", &[]));
    save_sound(&root, "hat", &hit("drum.hat", &[]));
    let mut keys = kick();
    add(&mut keys, 4, "midi.in", &[]);
    save_sound(&root, "keys", &keys);
    (dir, Linker::new(None, Some(root)))
}

fn refer(p: &mut PatchState, id: u64, name: &str) {
    let value = Some(SoundRef {
        preset: format!("user:{name}"),
        hash: String::new(),
        name: String::new(),
    });
    p.apply(&Op::SetSound { id, value });
}

/// A kit cabled to the output, with a slot per hit name and its values.
fn kit(slots: &[(&str, &[(&str, f32)])]) -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, KIT, KIT_KIND, &[]);
    add(&mut p, OUT, "out", &[]);
    connect(&mut p, 1, jack(KIT, "out"), jack(OUT, "in"));
    for (i, (name, params)) in slots.iter().enumerate() {
        add(&mut p, slot(i), SLOT_KIND, params);
        refer(&mut p, slot(i), name);
        connect(&mut p, slot(i), jack(slot(i), "out"), jack(KIT, "slots"));
    }
    p
}

/// `doc` with the output on slot `i`'s own out.
fn tapped(doc: &PatchState, i: usize) -> PatchState {
    let mut p = doc.clone();
    p.apply(&Op::Disconnect { id: 1 });
    connect(&mut p, 1, jack(slot(i), "out"), jack(OUT, "in"));
    p
}

/// Left and right of `blocks` blocks of `p`, with a note-on of each `(sample, note, velocity)`.
fn render(p: &PatchState, blocks: usize, notes: &[(usize, u8, u8)]) -> [Vec<f32>; 2] {
    render_edits(p, &[], blocks, notes)
}

/// [`render`], with the patch edited into each `(block, patch)` as the app does it: by runtime
/// values, or by a recompile where that takes one.
fn render_edits(
    p: &PatchState,
    edits: &[(usize, PatchState)],
    blocks: usize,
    notes: &[(usize, u8, u8)],
) -> [Vec<f32>; 2] {
    let c = Collector::new();
    let mut e = PatchEngine::new(&c.handle(), p, SR, 8).unwrap();
    let (mut l, mut r) = ([0f32; BLOCK], [0f32; BLOCK]);
    let mut out = [Vec::new(), Vec::new()];
    let mut now = p;
    for b in 0..blocks {
        for (_, next) in edits.iter().filter(|x| x.0 == b) {
            match runtime_changes(now, next) {
                Some(changes) => {
                    for (target, value) in changes {
                        let rev = u64::MAX;
                        assert!(e.set(&ParamSet { rev, target, value }), "{target:?}");
                    }
                }
                None => {
                    let graph = e.build_swap(&c.handle(), next).unwrap();
                    e.receive_swap(graph);
                }
            }
            now = next;
        }
        for &(t, note, velocity) in notes.iter().filter(|n| n.0 / BLOCK == b) {
            let on = KeyEvent::On { note, velocity };
            e.key_at(MidiEvent::new(Source::Controller, 0, on), t % BLOCK);
        }
        e.process_block(&mut l, &mut r);
        out[0].extend_from_slice(&l);
        out[1].extend_from_slice(&r);
    }
    out
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0f32, |m, v| m.max(v.abs()))
}

fn same(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

fn assert_same(a: &[f32], b: &[f32], what: &str) {
    assert!(peak(a) > 0.01, "{what}: silent");
    assert!(same(a, b), "{what}");
}

fn assert_scaled(a: &[f32], gain: f32, b: &[f32], what: &str) {
    let off = a
        .iter()
        .zip(b)
        .fold(0f32, |m, (x, y)| m.max((x * gain - y).abs()));
    assert!(off < 1e-5, "{what}: off by {off}");
}

#[test]
fn a_slot_plays_its_hit_bit_for_bit() {
    let (dir, linker) = library();
    // The second hit lands on the pulse of the first, the third while the drum rings.
    let notes = [(70, 36, 127), (300, 36, 50), (9000, 36, 90)];
    let own = render(&kick(), 300, &notes);
    let in_kit = render(&expand(&kit(&[("kick", &[])]), &linker), 300, &notes);
    assert_same(&own[0], &in_kit[0], "left");
    assert_same(&own[1], &in_kit[1], "right");

    let mut short = kick();
    set(&mut short, 2, "decay_ms", 90.0);
    let short = render(&short, 300, &notes);
    let stored = kit(&[("kick", &[("k.2.decay_ms", 90.0)])]);
    let stored = render(&expand(&stored, &linker), 300, &notes);
    assert_same(&short[0], &stored[0], "stored decay");
    assert!(!same(&short[0], &own[0]), "the decay changes the kick");

    // A hit tuned on its own pad keeps that tune under the slot's.
    let mut tuned = kick();
    set(&mut tuned, 1, "tune", 3.0);
    save_sound(dir.path(), "tuned", &tuned);
    let in_kit = render(&expand(&kit(&[("tuned", &[])]), &linker), 300, &notes);
    assert_same(&render(&tuned, 300, &notes)[0], &in_kit[0], "own tune");
}

/// A kick on 36, a snare on 38 and a hat on 42, 44 (pedal) and 46 (open).
fn trio() -> PatchState {
    let hat = [("note", 42.0), ("pedal_note", 44.0), ("open_note", 46.0)];
    kit(&[("kick", &[]), ("snare", &[("note", 38.0)]), ("hat", &hat)])
}

/// The own out of each of the first three slots.
fn taps(doc: &PatchState, linker: &Linker, notes: &[(usize, u8, u8)]) -> [Vec<f32>; 3] {
    [0, 1, 2].map(|i| {
        let [l, _] = render(&expand(&tapped(doc, i), linker), 700, notes);
        l
    })
}

#[test]
fn notes_route_to_their_slots() {
    let (_dir, linker) = library();
    let sounds = |note| taps(&trio(), &linker, &[(100, note, 110)]);
    for (note, own) in [
        (36, Some(0)),
        (38, Some(1)),
        (42, Some(2)),
        (44, Some(2)),
        (46, Some(2)),
        (37, None),
    ] {
        for (i, x) in sounds(note).iter().enumerate() {
            if own == Some(i) {
                assert!(peak(x) > 0.01, "note {note}: slot {i} is silent");
            } else {
                assert_eq!(peak(x), 0.0, "note {note}: slot {i} sounds");
            }
        }
        let [l, r] = render(&expand(&trio(), &linker), 700, &[(100, note, 110)]);
        assert_eq!(peak(&l) > 0.01, own.is_some(), "note {note} in the sum");
        assert_eq!(l, r);
    }
    let length = |note| {
        let x = &sounds(note)[2];
        x.iter().rposition(|v| v.abs() > 0.001).unwrap()
    };
    assert!(length(46) > 2 * length(42), "{} {}", length(46), length(42));
}

/// `doc` with a `seq` (31) that plays `steps` (semitones from note 60) on the kit's note jacks.
fn sequenced(doc: &PatchState, steps: &[(&str, f32)]) -> PatchState {
    let mut p = doc.clone();
    add(&mut p, 30, "clock", &[("bpm", 140.0)]);
    add(&mut p, 31, "seq", steps);
    wire(&mut p, (30, "gate"), (31, "clock"));
    for port in ["gate", "pitch", "velocity"] {
        wire(&mut p, (31, port), (KIT, port));
    }
    p
}

/// `p` with a four on the floor (41) of four velocities on the `gate` of module `id`.
fn grid_into(p: &PatchState, id: u64) -> PatchState {
    let mut p = p.clone();
    let row = DRUM_GRID_INFO.params;
    let cells: Vec<(&str, f32)> = (0..4)
        .map(|chunk| {
            let code = with_code(0.0, 0, make_code(chunk, 0));
            (row[cell_index(0, 0, chunk)].name, code)
        })
        .collect();
    add(&mut p, 40, "clock", &[("bpm", 140.0)]);
    add(&mut p, 41, "drum.grid", &cells);
    wire(&mut p, (40, "gate"), (41, "clock"));
    wire(&mut p, (41, "kick"), (id, "gate"));
    p
}

#[test]
fn a_seq_and_a_grid_drive_the_kit() {
    let (_dir, linker) = library();
    let first = |x: &[f32]| x.iter().position(|v| *v != 0.0);
    let steps = [("length", 2.0), ("p1", -24.0), ("p2", -22.0)];
    let doc = sequenced(&trio(), &steps);
    let [kick_out, snare, hat] = taps(&doc, &linker, &[]);
    assert!(peak(&kick_out) > 0.01 && peak(&snare) > 0.01);
    assert!(first(&kick_out) < first(&snare), "step 1 is the kick");
    assert_eq!(peak(&hat), 0.0);
    // The keys do not play a sequenced kit, and the seq's velocity reaches the drum.
    let keyed = taps(&doc, &linker, &[(100, 42, 127), (5000, 36, 127)]);
    assert!(same(&keyed[0], &kick_out) && peak(&keyed[2]) == 0.0);
    let mut soft = doc.clone();
    set(&mut soft, 31, "v1", 30.0);
    assert!(peak(&taps(&soft, &linker, &[])[0]) < 0.9 * peak(&kick_out));

    // The relays run once, not once per voice.
    let count = |voices| {
        let c = compile(&expand(&doc, &linker), SR, voices).unwrap();
        (c.profile_counts().0, c.profile_counts().1)
    };
    assert_eq!(count(1), count(8));
    assert_eq!(count(8).1, 0);

    // The gate alone names note 60.
    let mut unpitched = doc.clone();
    for id in unpitched.cables.keys().copied().collect::<Vec<_>>() {
        if unpitched.cables[&id].to == jack(KIT, "pitch") {
            unpitched.apply(&Op::Disconnect { id });
        }
    }
    assert!(taps(&unpitched, &linker, &[])
        .iter()
        .all(|x| peak(x) == 0.0));
    set(&mut unpitched, slot(1), "note", 60.0);
    assert!(peak(&taps(&unpitched, &linker, &[])[1]) > 0.01);

    // A grid row plays the slot as it plays the hit's own pad, at the row's velocities.
    let [own, _] = render(&grid_into(&kick(), 1), 700, &[]);
    let gridded = grid_into(&trio(), slot(0));
    let [kick_out, snare, _] = taps(&gridded, &linker, &[(100, 38, 127)]);
    assert_same(&own, &kick_out, "grid");
    assert_eq!(
        peak(&snare),
        0.0,
        "a patched slot takes the kit off the keys"
    );
    let mut full = gridded.clone();
    add(&mut full, 42, "macro", &[("m1", 1.0)]);
    wire(&mut full, (42, "m1"), (slot(0), "velocity"));
    let [full, ..] = taps(&full, &linker, &[]);
    assert!(peak(&full) > 0.01 && !same(&full, &kick_out));

    // With both, the grid has its slot and the seq the others.
    let both = taps(&sequenced(&gridded, &steps), &linker, &[]);
    assert_same(&own, &both[0], "grid beside the seq");
    assert!(peak(&both[1]) > 0.01);
}

#[test]
fn a_choke_fades_the_group_in_five_ms() {
    let (_dir, linker) = library();
    let long = |group: f32, note: f32| [("choke", group), ("note", note), ("k.2.decay_ms", 2000.0)];
    let pair = |a: f32, b: f32| {
        let doc = kit(&[("kick", &long(a, 36.0)), ("kick", &long(b, 40.0))]);
        expand(&tapped(&doc, 0), &linker)
    };
    // The other slot hits at `t`, and this one again at `again`.
    let (t, again) = (5000, 12000);
    let notes = [(100, 36, 127), (t, 40, 127), (again, 36, 127)];
    let [free, _] = render(&pair(0.0, 0.0), 300, &notes);
    let alone = [notes[0], notes[2]];
    assert_same(
        &free,
        &render(&pair(1.0, 1.0), 300, &alone)[0],
        "not choked",
    );
    assert_same(
        &free,
        &render(&pair(1.0, 2.0), 300, &notes)[0],
        "two groups",
    );
    assert!(peak(&free[t + FADE..again]) > 0.05, "group 0 rings on");

    let [choked, _] = render(&pair(1.0, 1.0), 300, &notes);
    assert!(same(&choked[..t], &free[..t]));
    assert_eq!(peak(&choked[t + FADE..again]), 0.0);
    let gain = |i: usize| (free[i].abs() > 0.01).then(|| choked[i] / free[i]);
    let mut steps = 0;
    for i in t..t + FADE {
        if let (Some(a), Some(b)) = (gain(i - 1), gain(i)) {
            let step = a - b;
            assert!((0.0..1.01 / FADE as f32).contains(&step), "{step} at {i}");
            steps += 1;
        }
    }
    assert!(steps > FADE / 2, "{steps}");
    // Its next hit brings it back within 0.4 ms.
    assert_same(&free[again + 20..], &choked[again + 20..], "the next hit");

    let together = [(100, 36, 127), (100, 40, 127)];
    let [both, _] = render(&pair(1.0, 1.0), 100, &together);
    let [one, _] = render(&pair(0.0, 0.0), 100, &together);
    assert_same(&one, &both, "hits on one sample both sound");
}

#[test]
fn slot_controls_act_on_their_slot() {
    let (_dir, linker) = library();
    let notes = [(100, 36, 127), (3000, 38, 100), (6000, 42, 100)];
    let base = trio();
    let before = taps(&base, &linker, &notes);
    // The own outs after an edit of the kick slot, which never needs a compile.
    let edit = |params: &[(&str, f32)]| {
        let mut doc = base.clone();
        params
            .iter()
            .for_each(|&(k, v)| set(&mut doc, slot(0), k, v));
        let changes = runtime_changes(&expand(&base, &linker), &expand(&doc, &linker));
        assert!(
            changes.is_some_and(|c| !c.is_empty()),
            "{params:?} recompiles"
        );
        let after = taps(&doc, &linker, &notes);
        (doc, after)
    };
    let others_same = |after: &[Vec<f32>; 3], what: &str| {
        assert_same(&before[1], &after[1], what);
        assert_same(&before[2], &after[2], what);
    };

    let (_, after) = edit(&[("level_db", -6.0)]);
    others_same(&after, "level");
    assert_scaled(&before[0], 10f32.powf(-6.0 / 20.0), &after[0], "-6 dB");

    // Only the kick, so the sum is the kick; its own out is before the pan.
    let sum = |doc: &PatchState| render(&expand(doc, &linker), 700, &notes[..1]);
    let kick_only = taps(&base, &linker, &notes[..1])[0].clone();
    let [l, r] = sum(&base);
    assert_same(&kick_only, &l, "centre, left");
    assert_same(&kick_only, &r, "centre, right");
    for pan in [-1.0f32, 0.5, 1.0] {
        let (doc, after) = edit(&[("pan", pan)]);
        others_same(&after, "pan");
        assert_same(&before[0], &after[0], "the own out is not panned");
        let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
        // The snare stays where it is.
        let snare = &before[1][..];
        assert!(peak(snare) > 0.01);
        let both = render(&expand(&doc, &linker), 700, &notes[..2]);
        for (out, gain) in both.iter().zip([angle.cos(), angle.sin()]) {
            let kick: Vec<f32> = out.iter().zip(snare).map(|(y, s)| y - s).collect();
            assert_scaled(&before[0], 2f32.sqrt() * gain, &kick, "the kick's side");
        }
    }

    let (_, after) = edit(&[("transpose", 12.0)]);
    others_same(&after, "tune");
    let mut octave = kick();
    set(&mut octave, 2, "tune_hz", 100.0);
    let [octave, _] = render(&octave, 700, &notes[..1]);
    assert_scaled(&octave, 1.0, &after[0], "+12 is an octave");
    assert!(!same(&after[0], &before[0]));

    let (_, after) = edit(&[("mute", 1.0)]);
    others_same(&after, "mute");
    assert_eq!(peak(&after[0]), 0.0);

    let (_, after) = edit(&[("solo", 1.0)]);
    assert_same(&before[0], &after[0], "solo");
    assert_eq!(peak(&after[1]) + peak(&after[2]), 0.0);

    edit(&[("choke", 1.0), ("note", 50.0), ("velocity", 0.0)]);

    // A muted slot still chokes.
    let mut doc = base.clone();
    for (i, k) in [(0, "choke"), (1, "choke"), (1, "mute")] {
        set(&mut doc, slot(i), k, 1.0);
    }
    let after = taps(&doc, &linker, &notes);
    assert_eq!(peak(&after[0][3000 + FADE..]), 0.0);

    // The kit's level is on the sum only.
    let mut quiet = base.clone();
    set(&mut quiet, KIT, "level_db", -6.0);
    assert_scaled(&kick_only, 10f32.powf(-6.0 / 20.0), &sum(&quiet)[0], "kit");
    assert_same(&before[0], &taps(&quiet, &linker, &notes)[0], "own out");
}

#[test]
fn a_mix_of_a_kit_renders_as_it_did() {
    let (_dir, linker) = library();
    let mut doc = trio();
    for (id, key, value) in [
        (slot(0), "pan", -0.4),
        (slot(0), "level_db", -3.0),
        (slot(1), "pan", 0.3),
        (slot(2), "pan", 0.8),
        (slot(2), "level_db", -7.5),
        (KIT, "level_db", -2.0),
    ] {
        set(&mut doc, id, key, value);
    }
    // On in the audio callbacks too.
    let _ftz = kabl_engine::ftz::FtzGuard::new();
    let notes = [
        (100, 36, 127),
        (100, 42, 90),
        (3000, 38, 100),
        (6000, 46, 110),
        (9001, 36, 70),
        (9400, 38, 40),
        (12345, 44, 127),
    ];
    let [l, r] = render(&expand(&doc, &linker), 700, &notes);
    let mut h = SampleHash::default();
    h.feed(&l);
    h.feed(&r);
    // Recorded at b6c949d8, where the strips carried the sum. Bit-exact hashes are a Linux
    // reference; libm differs in the last bit elsewhere.
    #[cfg(target_os = "linux")]
    assert_eq!(h.hex(), "264288c20acc58dd");
    #[cfg(not(target_os = "linux"))]
    h.assert_clean("kit mix", 2.0);
}

#[test]
fn ducking_a_slot_keeps_the_kit_in_time() {
    let (_dir, linker) = library();
    for (kick, hat) in [(0, 2), (2, 0)] {
        let mut slots: [(&str, &[(&str, f32)]); 3] = [("snare", &[("note", 38.0)]); 3];
        slots[kick] = ("kick", &[]);
        slots[hat] = ("hat", &[("note", 42.0)]);
        let keyed = kit(&slots);
        // The default beat, the kick's row cabled first.
        let mut gridded = keyed.clone();
        add(&mut gridded, 40, "clock", &[("bpm", 140.0)]);
        add(&mut gridded, 41, "drum.grid", &[]);
        wire(&mut gridded, (40, "gate"), (41, "clock"));
        for (row, i) in [("kick", kick), ("chat", hat), ("snare", 1)] {
            wire(&mut gridded, (41, row), (slot(i), "gate"));
        }
        let hits = [(100, 36, 127), (3000, 42, 100), (6000, 38, 100)];
        for (by, plain, notes) in [("keys", keyed, &hits[..]), ("grid", gridded, &[])] {
            // The kick's own out into a follower, which turns the hat down.
            let mut ducked = plain.clone();
            let follow = [("mode", 1.0), ("rise_ms", 1.0), ("fall_ms", 1000.0)];
            add(&mut ducked, 50, "slew", &follow);
            connect(&mut ducked, 50, jack(slot(kick), "out"), jack(50, "in"));
            let to = param(slot(hat), "level_db");
            connect(&mut ducked, 51, jack(50, "out"), to);
            let param = "amount".into();
            let target = ParamTarget::Cable { id: 51, param };
            ducked.apply(&Op::SetParam {
                target,
                value: -1.0,
            });
            let own = |doc: &PatchState| {
                let [l, _] = render(&expand(&tapped(doc, hat), &linker), 700, notes);
                peak(&l)
            };
            assert!(own(&ducked) < 0.8 * own(&plain), "{by}: not ducked");

            // One slot of the sum at a time: solo leaves the cabling, and so every delay, alone.
            for i in 0..3 {
                let sum = |doc: &PatchState| {
                    let mut doc = doc.clone();
                    set(&mut doc, slot(i), "solo", 1.0);
                    let [l, _] = render(&expand(&doc, &linker), 700, notes);
                    l
                };
                let what = format!("{by}, kick in slot {kick}, hat in slot {hat}: slot {i}");
                assert_same(&sum(&plain), &sum(&ducked), &what);
            }
        }
    }
}

#[test]
fn editing_a_playing_kit_leaves_the_others_alone() {
    let (_dir, linker) = library();
    let mut before = trio();
    set(&mut before, slot(2), "choke", 1.0);
    let mut swapped = before.clone();
    refer(&mut swapped, slot(0), "snare");
    let mut choked = swapped.clone();
    set(&mut choked, slot(0), "choke", 1.0);
    // Both edits land while all three drums ring. In a group from the second on, slot 0 and the
    // hat hit together, which leaves both sounding, until the hat hits alone at `t`.
    let (first, second, t) = (6400 / BLOCK, 12800 / BLOCK, 20000);
    let notes = [
        (5000, 36, 127),
        (5000, 46, 100),
        (5500, 38, 110),
        (12000, 36, 127),
        (12000, 46, 100),
        (12300, 38, 110),
        (19000, 36, 127),
        (19000, 46, 100),
        (19500, 38, 110),
        (t, 46, 127),
    ];
    let play = |edits: &[(usize, &PatchState)], view: &dyn Fn(&PatchState) -> PatchState| {
        let edits: Vec<_> = edits
            .iter()
            .map(|&(b, doc)| (b, expand(&view(doc), &linker)))
            .collect();
        render_edits(&expand(&view(&before), &linker), &edits, 700, &notes)
    };
    let edits = [(first, &swapped), (second, &choked)];
    let recompiles = |a, b| runtime_changes(&expand(a, &linker), &expand(b, &linker)).is_none();
    assert!(recompiles(&before, &swapped) && !recompiles(&swapped, &choked));

    let own = |i, edits: &[_]| {
        let [l, _] = play(edits, &|doc| tapped(doc, i));
        l
    };
    let at = first * BLOCK;
    for i in [1, 2] {
        let (free, edited) = (own(i, &[]), own(i, &edits));
        // The crossfade into the recompiled graph rounds; the state carries over exactly.
        let faded = at + 1024;
        assert_same(&free[..at], &edited[..at], "before the edits");
        assert_scaled(&free[at..faded], 1.0, &edited[at..faded], "the crossfade");
        assert_same(&free[faded..], &edited[faded..], "after it");
    }
    // Both edits did reach slot 0.
    let (free, one, both) = (own(0, &[]), own(0, &edits[..1]), own(0, &edits));
    assert!(same(&free[..at], &one[..at]) && !same(&free[at..], &one[at..]));
    assert!(same(&one[..t], &both[..t]) && peak(&one[t + FADE..]) > 0.01);
    assert_eq!(peak(&both[t + FADE..]), 0.0);

    for side in play(&edits, &|doc| doc.clone()) {
        assert!(peak(&side) > 0.1 && side.iter().all(|y| y.is_finite()));
    }
}

#[test]
fn routes_move_the_controls() {
    let (_dir, linker) = library();
    let notes = [(3000, 36, 127)];
    // A macro at 1 moves a control by `amount` of its travel, as the stored value does.
    let routed = |id: u64, key: &str, amount: f32| {
        let mut doc = kit(&[("kick", &[])]);
        add(&mut doc, 50, "macro", &[("m1", 1.0)]);
        connect(&mut doc, 50, jack(50, "m1"), param(id, key));
        let target = ParamTarget::Cable {
            id: 50,
            param: "amount".into(),
        };
        let value = amount;
        doc.apply(&Op::SetParam { target, value });
        render(&expand(&doc, &linker), 300, &notes)
    };
    let stored = |id: u64, key: &str, v: f32| {
        let mut doc = kit(&[("kick", &[])]);
        set(&mut doc, id, key, v);
        render(&expand(&doc, &linker), 300, &notes)
    };
    for (id, key, value, span) in [
        (slot(0), "level_db", -12.0, 66.0),
        (slot(0), "pan", 0.5, 2.0),
        (slot(0), "transpose", 6.0, 48.0),
        (KIT, "level_db", -12.0, 66.0),
    ] {
        let (got, want) = (routed(id, key, value / span), stored(id, key, value));
        for ch in 0..2 {
            assert!(peak(&want[ch]) > 0.01);
            let off = want[ch].iter().zip(&got[ch]);
            let off = off.fold(0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(off < 1e-3, "{key} of {id}: off by {off}");
        }
    }
}

#[test]
fn a_slot_without_a_hit_is_silent() {
    let (_dir, linker) = library();
    let notes = [(100, 36, 127)];
    let mut doc = kit(&[
        ("kick", &[]),
        ("missing", &[]),
        ("keys", &[]),
        ("kick", &[]),
    ]);
    let id = slot(0);
    doc.apply(&Op::SetSound { id, value: None });
    add(&mut doc, 50, "lfo", &[]);
    for i in 0..3 {
        let to = param(slot(i), ["level_db", "pan", "k.2.decay_ms"][i]);
        connect(&mut doc, 50 + i as u64, jack(50, "out"), to);
        let [l, r] = render(&expand(&tapped(&doc, i), &linker), 100, &notes);
        assert_eq!(peak(&l) + peak(&r), 0.0, "slot {i}");
    }
    let [own, _] = render(&kick(), 100, &notes);
    assert_same(&own, &render(&expand(&doc, &linker), 100, &notes)[0], "sum");

    // Without the last slot nothing plays, and the kit still compiles.
    doc.apply(&Op::RemoveModule { id: slot(3) });
    let [l, r] = render(&expand(&doc, &linker), 100, &notes);
    assert_eq!(peak(&l) + peak(&r), 0.0);
}

#[test]
fn a_kit_takes_its_own_slots_and_keys() {
    let (_dir, linker) = library();
    let notes = [(100, 36, 127)];
    let plays = |doc: &PatchState, keys| {
        let [l, _] = render(&expand_for(doc, &linker, keys), 100, &notes);
        peak(&l) > 0.01
    };
    let doc = kit(&[("kick", &[])]);
    assert!(plays(&doc, None) && plays(&doc, Some(KIT)) && !plays(&doc, Some(99)));

    // A slot in two kits plays in the one with the lower id.
    let mut two = doc.clone();
    add(&mut two, 5, KIT_KIND, &[]);
    connect(&mut two, 5, jack(slot(0), "out"), jack(5, "slots"));
    assert!(plays(&two, None));
    two.apply(&Op::Disconnect { id: 1 });
    connect(&mut two, 1, jack(5, "out"), jack(OUT, "in"));
    assert!(!plays(&two, None));

    // The 25th slot is left out.
    let many = kit(&[("kick", [].as_slice()); 25]);
    assert!(plays(&tapped(&many, 23), None));
    assert!(!plays(&tapped(&many, 24), None));
}

#[test]
fn sixteen_slots_allocate_nothing() {
    let (_dir, linker) = library();
    let params: Vec<_> = (0..16)
        .map(|i| [("note", 36.0 + i as f32), ("choke", (i % 3) as f32)])
        .collect();
    let slots: Vec<(&str, &[(&str, f32)])> = params
        .iter()
        .enumerate()
        .map(|(i, p)| (["kick", "snare", "hat"][i % 3], &p[..]))
        .collect();
    let c = Collector::new();
    let doc = expand(&kit(&slots), &linker);
    let mut e = PatchEngine::new(&c.handle(), &doc, SR, 8).unwrap();
    let (mut l, mut r) = ([0f32; BLOCK], [0f32; BLOCK]);
    let mut loudest = 0f32;
    assert_no_alloc(|| {
        for b in 0..320usize {
            if b % 10 == 0 {
                for note in 36..52 {
                    let on = KeyEvent::On {
                        note,
                        velocity: 100,
                    };
                    let offset = (note as usize * 7) % BLOCK;
                    e.key_at(MidiEvent::new(Source::Controller, 0, on), offset);
                }
            }
            e.process_block(&mut l, &mut r);
            loudest = loudest.max(peak(&l));
        }
    });
    assert!(loudest > 0.1);
}
