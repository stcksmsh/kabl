//! Gantry's parts as song-local composites (docs/composites/MIGRATION.md, "Gantry"). Gantry has
//! no group that matches a factory definition (its stab is a 29-module voice, its pads have no
//! filter, its drum mix has three level routes), so it does not reuse the bank: each part becomes
//! its own composite, defined in this song only (`gantry-<part>` version 0, like a group made in
//! the app). As for the factory migrations, only `SetComposite` entries and moves of the
//! top-level modules are appended: no module, cable, id or value changes, so the sound is
//! bit-identical.
//!
//! The parts are found from the build, not from ids. Each part starts at its source: the drum
//! grid, the rumble's, the stab's and the pads' sequencers (the lines in `gantry()`'s order) and
//! the MIDI input's voice. A part holds what its source alone reaches through cables, plus the
//! modules that only feed it (dividers, LFOs, the stab's noise); where two parts meet is the Mix.
//! The noise riser feeds only the Mix but no part reaches it, so it is a part of its own. The
//! macros, cues, clock, MIDI input and output stay at the top level, where Perform and the cues
//! address them.
use super::migrate::fed;
use kabl_core::panel::{Kind, Panel, Placement};
use kabl_core::{Definition, Exposure, ModuleId, PatchLog, PatchState, PortRef, Vec2};
use kabl_ui::{composites, PatchEditor};
use std::collections::{BTreeMap, BTreeSet};

/// The kinds every part uses, kept at the top level.
const SHARED: [&str; 5] = ["macro", "cues", "clock", "midi.in", "out"];

struct Part {
    name: &'static str,
    help: &'static str,
    members: BTreeSet<ModuleId>,
}

/// The modules `id`'s cables reach: plain cables and routes into a parameter.
fn outs(p: &PatchState, id: ModuleId) -> Vec<ModuleId> {
    p.cables
        .iter()
        .filter(|(_, c)| c.from.module_id() == Some(id))
        .filter_map(|(&cid, _)| p.end_module(cid))
        .collect()
}

fn one(p: &PatchState, members: &BTreeSet<ModuleId>, kind: &str) -> ModuleId {
    match members
        .iter()
        .copied()
        .filter(|m| p.modules[m].kind == kind)
        .collect::<Vec<_>>()[..]
    {
        [one] => one,
        ref many => panic!("Gantry: {many:?} are {kind}, not one"),
    }
}

fn param(id: ModuleId, param: &str) -> PortRef {
    PortRef::Param {
        id,
        param: param.into(),
    }
}

/// The parts, in the order they are wrapped.
fn parts(p: &PatchState) -> Vec<Part> {
    let of = |kind: &str| -> Vec<ModuleId> {
        p.modules
            .iter()
            .filter(|(_, m)| m.kind == kind)
            .map(|(&id, _)| id)
            .collect()
    };
    let shared: BTreeSet<ModuleId> = p
        .modules
        .iter()
        .filter(|(_, m)| SHARED.contains(&m.kind.as_str()))
        .map(|(&id, _)| id)
        .collect();
    let seqs = of("seq");
    assert_eq!(seqs.len(), 4, "Gantry's lines: rumble, stab, two pads");
    let [midi] = of("midi.in")[..] else {
        panic!("Gantry has one MIDI input")
    };
    let keys: Vec<ModuleId> = outs(p, midi)
        .into_iter()
        .filter(|m| !shared.contains(m))
        .collect();
    let sources: [(&str, &str, Vec<ModuleId>); 5] = [
        (
            "Drums",
            "The drum grid and its kick, snare, clap, hats and tom, the hats' filter and the drum \
             mix. Kick level, Top level and Toms level bring parts in from the Parts macros; \
             Kick out keys the Mix's ducking.",
            of("drum.grid"),
        ),
        (
            "Rumble",
            "The off-beat bass between the kicks: its sequencer, oscillator, envelope and \
             low-pass. The Rumble macro raises it and lengthens its notes.",
            vec![seqs[0]],
        ),
        (
            "Stab",
            "The acid stab: two detuned saws and a noise layer through a ladder filter with its \
             own envelope, drive and limiter. Acid grows the pluck into the punch; Vary moves \
             the line's direction and the filter.",
            vec![seqs[1]],
        ),
        (
            "Keys",
            "The voice you play: the MIDI input's oscillator, envelope, filter and level.",
            keys,
        ),
        (
            "Pads",
            "The two slow pad lines, a bar per step, with their clock dividers.",
            vec![seqs[2], seqs[3]],
        ),
    ];
    // What each source reaches without passing a shared module.
    let mut reached: BTreeMap<ModuleId, BTreeSet<usize>> = BTreeMap::new();
    for (i, (_, _, start)) in sources.iter().enumerate() {
        let mut todo = start.clone();
        while let Some(m) = todo.pop() {
            if shared.contains(&m) || !reached.entry(m).or_default().insert(i) {
                continue;
            }
            todo.extend(outs(p, m));
        }
    }
    const MIX: usize = 5;
    const RISER: usize = 6;
    let mut owner: BTreeMap<ModuleId, usize> = reached
        .iter()
        .map(|(&m, by)| match by.iter().collect::<Vec<_>>()[..] {
            [&one] => (m, one),
            _ => (m, MIX),
        })
        .collect();
    // Modules no source reaches join the part they alone feed; those that feed the Mix are the
    // riser.
    loop {
        let mut changed = false;
        for &m in p.modules.keys() {
            if shared.contains(&m) || owner.contains_key(&m) {
                continue;
            }
            let to: BTreeSet<Option<usize>> =
                outs(p, m).iter().map(|o| owner.get(o).copied()).collect();
            if let [Some(part)] = to.iter().copied().collect::<Vec<_>>()[..] {
                owner.insert(m, if part == MIX { RISER } else { part });
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let left: Vec<ModuleId> = p
        .modules
        .keys()
        .filter(|m| !shared.contains(m) && !owner.contains_key(m))
        .copied()
        .collect();
    assert!(left.is_empty(), "Gantry: no part for {left:?}");
    let named = sources
        .into_iter()
        .map(|(name, help, _)| (name, help))
        .chain([
        (
            "Mix",
            "Where the parts meet: the keys and pads sum and drive, the master filter (Climb), \
             the stab and riser, the glue compressor, the ducking from the kick (Pump), the \
             drums and rumble in stereo, and the final limiter.",
        ),
        (
            "Riser",
            "The noise riser into the Mix. Climb brings it in and Pump keeps it out of the duck.",
        ),
    ]);
    named
        .enumerate()
        .map(|(i, (name, help))| Part {
            name,
            help,
            members: owner
                .iter()
                .filter(|(_, &o)| o == i)
                .map(|(&m, _)| m)
                .collect(),
        })
        .collect()
}

/// What a cable carries out of or into a part: the outside source, or the part's own output.
#[derive(Clone, PartialEq)]
enum Edge {
    In { from: PortRef, to: PortRef },
    Out(PortRef),
}

fn crossings(p: &PatchState, inside: &BTreeSet<ModuleId>) -> Vec<Edge> {
    let mut out = Vec::new();
    for (&cid, c) in &p.cables {
        let a = c.from.module_id().is_some_and(|m| inside.contains(&m));
        let b = p.end_module(cid).is_some_and(|m| inside.contains(&m));
        match (a, b) {
            (true, false) if !out.contains(&Edge::Out(c.from.clone())) => {
                out.push(Edge::Out(c.from.clone()))
            }
            (false, true) => out.push(Edge::In {
                from: c.from.clone(),
                to: c.to.clone(),
            }),
            _ => {}
        }
    }
    out
}

/// Output labels: "Out", a drum's name, or "Out 1", "Out 2" in cable order.
fn out_labels(p: &PatchState, part: &Part) -> Vec<(PortRef, String)> {
    let outs: Vec<PortRef> = crossings(p, &part.members)
        .into_iter()
        .filter_map(|e| match e {
            Edge::Out(r) => Some(r),
            _ => None,
        })
        .collect();
    let plain: Vec<&PortRef> = outs
        .iter()
        .filter(|r| !p.modules[&r.module_id().unwrap()].kind.starts_with("drum."))
        .collect();
    outs.iter()
        .map(|r| {
            let kind = &p.modules[&r.module_id().unwrap()].kind;
            let label = match kind.strip_prefix("drum.") {
                Some(drum) => drum[..1].to_uppercase() + &drum[1..],
                None if plain.len() == 1 => "Out".into(),
                None => format!("Out {}", 1 + plain.iter().position(|x| *x == r).unwrap()),
            };
            (r.clone(), label)
        })
        .collect()
}

/// The ports, inputs in cable order then outputs. One port per outside source (fan-in); a
/// target that several sources move is a port of its own, named for the target.
fn ports(p: &PatchState, part: &Part, outputs: &[(PortRef, &str, String)]) -> Vec<Exposure> {
    let edges = crossings(p, &part.members);
    let ins: Vec<(PortRef, PortRef)> = edges
        .iter()
        .filter_map(|e| match e {
            Edge::In { from, to } => Some((from.clone(), to.clone())),
            _ => None,
        })
        .collect();
    let sources_of = |t: &PortRef| -> BTreeSet<String> {
        ins.iter()
            .filter(|(_, to)| to == t)
            .map(|(f, _)| format!("{f:?}"))
            .collect()
    };
    let source_label = |from: &PortRef, targets: &[PortRef]| -> String {
        let PortRef::Module { id, port } = from else {
            panic!("Gantry: a route from {from:?}")
        };
        let m = &p.modules[id];
        match m.kind.as_str() {
            "macro" => {
                let name = p.labels[id][&format!("name.{port}")].clone();
                let levels = targets.iter().all(
                    |t| matches!(t, PortRef::Param { param, .. } if param.starts_with("level")),
                );
                if levels {
                    format!("{name} level")
                } else {
                    name
                }
            }
            "clock" => match port.as_str() {
                "gate" => "Clock".into(),
                "reset" => "Reset".into(),
                other => panic!("Gantry: clock port {other}"),
            },
            "midi.in" => port[..1].to_uppercase() + &port[1..],
            _ => {
                let (_, part, label) = outputs
                    .iter()
                    .find(|(r, _, _)| r == from)
                    .unwrap_or_else(|| panic!("Gantry: {from:?} is no part's output"));
                match label.strip_prefix("Out") {
                    Some("") => part.to_string(),
                    Some(n) => format!("{part}{n}"),
                    None => label.clone(),
                }
            }
        }
    };
    let mut list: Vec<Exposure> = Vec::new();
    let mut taken: Vec<PortRef> = Vec::new();
    for (from, to) in &ins {
        if taken.contains(to) {
            continue;
        }
        let targets: Vec<PortRef> = if sources_of(to).len() > 1 {
            vec![to.clone()]
        } else {
            ins.iter()
                .filter(|(f, t)| f == from && !taken.contains(t) && sources_of(t).len() == 1)
                .map(|(_, t)| t.clone())
                .fold(Vec::new(), |mut v, t| {
                    if !v.contains(&t) {
                        v.push(t);
                    }
                    v
                })
        };
        let label = if sources_of(to).len() > 1 {
            match to {
                PortRef::Param { id, param } if p.modules[id].kind == "vca" && param == "gain" => {
                    "Level".to_string()
                }
                other => panic!("Gantry: no name for the shared target {other:?}"),
            }
        } else {
            source_label(from, &targets)
        };
        taken.extend(targets.iter().cloned());
        list.push(Exposure {
            label,
            target: targets[0].clone(),
            also: targets[1..].to_vec(),
            mapping: None,
        });
    }
    for (r, _, label) in outputs.iter().filter(|(_, n, _)| *n == part.name) {
        list.push(Exposure {
            label: label.clone(),
            target: r.clone(),
            also: Vec::new(),
            mapping: None,
        });
    }
    list
}

/// The knobs each part shows: the few a player reaches for.
fn controls(p: &PatchState, part: &Part) -> Vec<(PortRef, &'static str)> {
    let m = &part.members;
    match part.name {
        "Drums" => {
            let kick = one(p, m, "drum.kick");
            vec![
                (param(kick, "tune_hz"), "Tune"),
                (param(kick, "decay_ms"), "Decay"),
                (param(kick, "drive_db"), "Drive"),
                (param(one(p, m, "filter.ladder"), "cutoff_hz"), "Hat tone"),
            ]
        }
        "Rumble" => vec![
            (param(one(p, m, "seq"), "gate_len"), "Gate"),
            (param(one(p, m, "filter.svf"), "cutoff_hz"), "Cutoff"),
            (param(one(p, m, "gain"), "gain_db"), "Level"),
        ],
        "Stab" => {
            let ladder = one(p, m, "filter.ladder");
            // The gain into the stab's limiter.
            let level = *m
                .iter()
                .find(|&&g| {
                    p.modules[&g].kind == "gain"
                        && fed(p, g, "out")
                            .iter()
                            .any(|o| p.modules[o].kind == "limiter")
                })
                .expect("the stab's last gain");
            vec![
                (param(ladder, "cutoff_hz"), "Cutoff"),
                (param(ladder, "resonance"), "Resonance"),
                (param(one(p, m, "drive"), "drive_db"), "Drive"),
                (param(level, "gain_db"), "Level"),
            ]
        }
        "Keys" => vec![
            (param(one(p, m, "filter.ladder"), "cutoff_hz"), "Cutoff"),
            (param(one(p, m, "gain"), "gain_db"), "Level"),
        ],
        "Pads" => m
            .iter()
            .filter(|&&g| p.modules[&g].kind == "gain")
            .zip(["Level 1", "Level 2"])
            .map(|(&g, l)| (param(g, "gain_db"), l))
            .collect(),
        "Mix" => vec![
            (param(one(p, m, "filter.ladder"), "cutoff_hz"), "Filter"),
            (param(one(p, m, "drive"), "drive_db"), "Drive"),
            (param(one(p, m, "limiter"), "ceiling_db"), "Ceiling"),
        ],
        _ => Vec::new(),
    }
}

/// A face for a part: its knobs along the top, its ports as jacks along the bottom edge (one
/// row, or two when there are more than four), as wide as the wider of the two. `ports` and
/// `knobs` are the interface keys' counts: ports 1..=ports, then the knobs.
fn panel(ports: u64, knobs: u64) -> Panel {
    const PITCH: f32 = 90.0;
    const JACK_W: f32 = 70.0;
    let element = |kind, x, y, width, height| Placement {
        kind,
        x,
        y,
        width,
        height,
        source: None,
        label: None,
        icons: Vec::new(),
    };
    let per_row = if ports > 4 { ports.div_ceil(2) } else { ports };
    let rows = ports.div_ceil(per_row);
    let cols = per_row.max(knobs) as f32;
    let mut panel = Panel {
        width: (((cols * PITCH + 16.0) / 30.0).ceil() * 30.0).max(180.0),
        ..Panel::default()
    };
    for k in 0..knobs {
        let x = 13.0 + PITCH * k as f32;
        panel
            .placements
            .insert(ports + 1 + k, element(Kind::Knob, x, 64.0, 80.0, 110.0));
    }
    for k in 0..ports {
        let (row, col) = (k / per_row, k % per_row);
        let y = 248.0 - 64.0 * (rows - 1 - row) as f32;
        // The jack's name is drawn across its whole box on a filled strip: a box much narrower
        // than the pitch keeps neighbouring names a visible gap apart at the lowest zoom.
        let x = 8.0 + (PITCH - JACK_W) / 2.0 + PITCH * col as f32;
        panel
            .placements
            .insert(1 + k, element(Kind::Jack, x, y, JACK_W, 58.0));
    }
    panel
}

/// Rows of the grouped rack (objects pack left to right in this order): the controls, then the
/// parts that play the song, the voice and pads, and the Mix into the output.
const ROWS: [&[&str]; 4] = [
    &["macro", "cues", "clock", "Parts", "midi.in"],
    &["Drums", "Rumble", "Stab"],
    &["Keys", "Pads"],
    &["Riser", "Mix", "out"],
];

/// How far each row of `ROWS` starts in from the rack's left edge, in rack units. The macros'
/// cables fan down and right across the drums' face; with the drums at the edge one of them runs
/// through the "Hat tone" label, and two units in clears it at every window width.
const INDENT: [f32; 4] = [0.0, 2.0, 0.0, 0.0];

pub(crate) fn gantry_composites(log: &mut PatchLog) {
    let p = log.state().clone();
    let parts = parts(&p);
    let outputs: Vec<(PortRef, &str, String)> = parts
        .iter()
        .flat_map(|part| {
            out_labels(&p, part)
                .into_iter()
                .map(|(r, label)| (r, part.name, label))
        })
        .collect();
    let mut ids = BTreeMap::new();
    for part in &parts {
        let controls: Vec<Exposure> = controls(&p, part)
            .into_iter()
            .map(|(target, label)| Exposure {
                label: label.into(),
                target,
                also: Vec::new(),
                mapping: None,
            })
            .collect();
        let ports = ports(&p, part, &outputs);
        let face = panel(ports.len() as u64, controls.len() as u64);
        let id = composites::encapsulate_with(
            log,
            part.name,
            Definition {
                id: format!("gantry-{}", part.name.to_lowercase()),
                version: 0,
            },
            part.members.clone(),
            &ports,
            &controls,
            Some(face),
        )
        .unwrap_or_else(|e| panic!("Gantry {}: {e}", part.name));
        ids.insert(part.name, (id, part.help));
    }
    // Lay the rack out in rows and give each part its help. Composites take their first leaf's
    // place, which leaves gaps where the parts were; the top-level modules move, which no sound
    // depends on. Each row is `rack::row_y`, so `rack::row_of` reads it back, and each object
    // starts where the one before it ends (a part is its face's width, a module the rack's), so
    // the stored places are the drawn ones and no two overlap.
    let mut e = PatchEditor::from_log(log.clone());
    let owned: BTreeSet<ModuleId> = e
        .state()
        .composites
        .values()
        .flat_map(|c| c.members.iter().copied())
        .collect();
    let mut top = e.state().clone();
    top.modules.retain(|m, _| !owned.contains(m));
    let widths: BTreeMap<ModuleId, f32> =
        kabl_ui::rack::layout(&top, &kabl_ui::rack::View::default())
            .mods
            .iter()
            .map(|m| (m.id, m.face.width()))
            .collect();
    for (row, names) in ROWS.iter().enumerate() {
        let mut x = kabl_ui::rack::RACK_X + INDENT[row] * kabl_ui::rack::UNIT;
        for name in names.iter() {
            let pos = Vec2 {
                x,
                y: kabl_ui::rack::row_y(row),
            };
            match ids.get(name) {
                Some(&(id, help)) => {
                    let mut c = e.state().composites[&id].clone();
                    c.pos = pos;
                    c.help = help.into();
                    x += c.panel.as_ref().expect("a part's face").width;
                    composites::set(&mut e, id, c).expect("move a part");
                }
                None => {
                    // The Parts macro is the second macro; the others are one each.
                    let kind = if *name == "Parts" { "macro" } else { name };
                    let all: Vec<ModuleId> = e
                        .state()
                        .modules
                        .iter()
                        .filter(|(_, m)| m.kind == kind)
                        .map(|(&id, _)| id)
                        .collect();
                    let id = match (*name, &all[..]) {
                        ("Parts", [_, parts]) => *parts,
                        ("macro", [first, _]) => *first,
                        (_, [one]) => *one,
                        _ => panic!("Gantry: {all:?} for {name}"),
                    };
                    x += widths[&id];
                    e.move_module(id, pos);
                }
            }
        }
    }
    *log = e.log().clone();
}
