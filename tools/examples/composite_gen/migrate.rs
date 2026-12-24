//! Migrating a generated factory patch to factory composites (`docs/composites/MIGRATION.md`):
//! groups of the generator's own leaf modules become instances of definitions in the bank. Each
//! instance appends entries after the generator's, so no module, cable, id or id order changes
//! and the sound is bit-identical.
use kabl_core::composite::owner;
use kabl_core::panel::Source;
use kabl_core::{Composite, CompositeId, Exposure, ModuleId, PatchLog, PatchState, PortRef};
use kabl_ui::{composites, PatchEditor};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// `kabl.<name>` v1 from the source checkout's bank (`composites/` at the workspace root, found
/// from the tools crate or from a test that includes the generator).
fn package(name: &str) -> composites::Package {
    let bank = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .map(|p| p.join("composites"))
        .find(|p| p.join("space/v1.json").is_file())
        .expect("the factory bank in the source checkout");
    let def = format!("kabl.{name}");
    let entry = composites::factory_entries(&bank)
        .into_iter()
        .find(|f| f.definition.id == def && f.definition.version == 1)
        .unwrap_or_else(|| panic!("{def} v1 is not in the bank"));
    composites::read_factory(&entry).expect("read the definition")
}

/// The modules `id.port` feeds through plain cables (routes into parameters left out), in cable
/// order.
pub(crate) fn fed(p: &PatchState, id: ModuleId, port: &str) -> Vec<ModuleId> {
    let from = PortRef::Module {
        id,
        port: port.into(),
    };
    p.cables
        .values()
        .filter(|c| c.from == from)
        .filter_map(|c| match &c.to {
            PortRef::Module { id, .. } => Some(*id),
            _ => None,
        })
        .collect()
}

/// The one module `id.port` feeds through a plain cable.
pub(crate) fn next(p: &PatchState, id: ModuleId, port: &str) -> ModuleId {
    match fed(p, id, port)[..] {
        [one] => one,
        ref many => panic!("#{id}.{port} feeds {many:?}, not one module"),
    }
}

/// Wraps `leaves` as an instance of `kabl.<name>` v1, appended to `log`. `leaves[i]` stands for
/// the definition's i-th module in id order. Kinds and the cables between the leaves must be the
/// definition's exactly, and every cable that crosses the boundary must land on one of its
/// ports; otherwise this panics naming the difference, and the group has to stay flat. The
/// instance's interface, panel and help are the definition's, so it equals an Insert from the
/// bank apart from its leaves and their stored values, which are never touched.
pub(crate) fn wrap(log: &mut PatchLog, name: &str, leaves: &[ModuleId]) -> CompositeId {
    let pkg = package(name);
    let def = &pkg.patch;
    let root = &def.composites[&pkg.root];
    let p = log.state();
    assert_eq!(def.modules.len(), leaves.len(), "{name}: module count");
    let map: BTreeMap<ModuleId, ModuleId> = def
        .modules
        .keys()
        .copied()
        .zip(leaves.iter().copied())
        .collect();
    for (d, l) in &map {
        let kind = p.modules.get(l).map(|m| m.kind.as_str());
        assert_eq!(
            kind,
            Some(def.modules[d].kind.as_str()),
            "{name}: #{l} stands for the definition's #{d}"
        );
    }
    let remap = |t: &PortRef| match t {
        PortRef::Module { id, port } => PortRef::Module {
            id: map[id],
            port: port.clone(),
        },
        PortRef::Param { id, param } => PortRef::Param {
            id: map[id],
            param: param.clone(),
        },
        PortRef::CableParam { .. } => panic!("{name}: a cable-parameter binding is not migrated"),
    };
    let members: BTreeSet<ModuleId> = leaves.iter().copied().collect();
    let inside = |t: &PortRef| owner(p, t).is_some_and(|m| members.contains(&m));
    let mut want: Vec<String> = def
        .cables
        .values()
        .map(|c| format!("{:?} -> {:?}", remap(&c.from), remap(&c.to)))
        .collect();
    let mut have: Vec<String> = p
        .cables
        .values()
        .filter(|c| inside(&c.from) && inside(&c.to))
        .map(|c| format!("{:?} -> {:?}", c.from, c.to))
        .collect();
    want.sort();
    have.sort();
    assert_eq!(have, want, "{name}: cables between {leaves:?}");
    let ex = |x: &Exposure| Exposure {
        label: x.label.clone(),
        target: remap(&x.target),
        also: x.also.iter().map(remap).collect(),
        mapping: x.mapping.clone(),
    };
    let ports: BTreeMap<u64, Exposure> = root.ports.iter().map(|(&k, x)| (k, ex(x))).collect();
    let controls: BTreeMap<u64, Exposure> =
        root.controls.iter().map(|(&k, x)| (k, ex(x))).collect();
    // The face's display and button sources name leaves too.
    let mut panel = root.panel.as_deref().cloned();
    for x in panel.iter_mut().flat_map(|f| f.placements.values_mut()) {
        match &mut x.source {
            Some(Source::Module { id, .. }) => *id = map[id],
            Some(Source::Face { .. }) => panic!("{name}: a nested face is not migrated"),
            _ => {}
        }
    }
    // `encapsulate_with` takes one target per control and no mapping, and a face of interface
    // elements only: wrap with those, then set the definition's full record if it differs.
    let mut face = panel.clone();
    if let Some(f) = &mut face {
        f.placements
            .retain(|k, _| ports.contains_key(k) || controls.contains_key(k));
    }
    let first: Vec<Exposure> = controls
        .values()
        .map(|x| Exposure {
            also: Vec::new(),
            mapping: None,
            ..x.clone()
        })
        .collect();
    let ports_list: Vec<Exposure> = ports.values().cloned().collect();
    let id = composites::encapsulate_with(
        log,
        &root.name,
        root.definition.clone(),
        members,
        &ports_list,
        &first,
        face,
    )
    .unwrap_or_else(|e| panic!("{name} over {leaves:?}: {e}"));
    let made = &log.state().composites[&id];
    let full = Composite {
        pos: made.pos,
        members: made.members.clone(),
        ports,
        controls,
        panel: panel.map(Box::new),
        ..root.clone()
    };
    if *made != full {
        let mut e = PatchEditor::from_log(log.clone());
        composites::set(&mut e, id, full).unwrap_or_else(|e| panic!("{name}: {e}"));
        *log = e.log().clone();
    }
    id
}

/// Packs the top level of `log`'s rack left, appended as one `Group` of `MoveModule` and
/// `SetComposite` entries; members inside a composite keep their stored positions. A wrapped
/// group's card takes its first member's slot, and the rest of the group's slots stay empty, so
/// the rack draws gaps there. Each row's items (modules outside every composite and top-level
/// composite cards, in the order the rack draws them) are put edge to edge from the rack's left
/// edge, at the widths the rack draws. `lift` moves the items stored at a height onto the end of
/// another rack row: `(y, row)`, in the lifted items' drawn order. Positions never reach the
/// engine, so the sound is unchanged.
pub(crate) fn repack(log: &mut PatchLog, lift: &[(f32, usize)]) {
    use kabl_core::{Op, Vec2};
    use kabl_ui::rack;
    /// A top-level item: a module (`card` false) or a composite card.
    struct Slot {
        row: usize,
        lifted: bool,
        /// Where the rack draws it, before the repack.
        x: f32,
        card: bool,
        id: u64,
        pos: Vec2,
        width: f32,
    }
    let p = log.state();
    let inside: BTreeSet<ModuleId> = p
        .composites
        .values()
        .flat_map(|c| c.members.iter().copied())
        .collect();
    let mut visible = PatchState {
        modules: p.modules.clone(),
        ..Default::default()
    };
    visible.modules.retain(|id, _| !inside.contains(id));
    // The widths `show` draws: the default view, skins on.
    let view = rack::View {
        expanded: None,
        float: true,
        skins: true,
        choose: None,
        moving: None,
        edit_banks: None,
        edit_pages: None,
        kit_levels: None,
    };
    let mut slots: Vec<Slot> = rack::layout(&visible, &view)
        .mods
        .iter()
        .map(|m| (m.id, visible.modules[&m.id].pos, m.face.width(), false))
        .chain(
            p.composites
                .iter()
                .filter(|(_, c)| c.parent.is_none())
                .map(|(&id, c)| {
                    let w = c.panel.as_ref().map_or(240., |f| f.shown_width(false));
                    (id, c.pos, w, true)
                }),
        )
        .map(|(id, pos, width, card)| Slot {
            row: rack::row_of(pos.y),
            lifted: false,
            x: pos.x,
            card,
            id,
            pos,
            width,
        })
        .collect();
    // The rack's draw order: by row, stored x, modules before cards, id; each item pushed right
    // of the one before it.
    slots.sort_by(|a, b| {
        (a.row, a.x, a.card, a.id)
            .partial_cmp(&(b.row, b.x, b.card, b.id))
            .unwrap()
    });
    let mut right = BTreeMap::<usize, f32>::new();
    for s in &mut slots {
        s.x = s.x.max(*right.get(&s.row).unwrap_or(&rack::RACK_X));
        right.insert(s.row, s.x + s.width);
    }
    // A lifted item goes after the row's own items and takes the height of its first item.
    let mut heights = BTreeMap::<usize, f32>::new();
    for s in &slots {
        heights.entry(s.row).or_insert(s.pos.y);
    }
    for s in &mut slots {
        if let Some(&(_, row)) = lift.iter().find(|(y, _)| *y == s.pos.y) {
            (s.row, s.lifted) = (row, true);
        }
    }
    slots.sort_by(|a, b| {
        (a.row, a.lifted, a.x)
            .partial_cmp(&(b.row, b.lifted, b.x))
            .unwrap()
    });
    let mut ops = Vec::new();
    let mut next = BTreeMap::<usize, f32>::new();
    for s in slots {
        let x = next.get(&s.row).copied().unwrap_or(rack::RACK_X);
        next.insert(s.row, x + s.width);
        let y = if s.lifted { heights[&s.row] } else { s.pos.y };
        let to = Vec2 { x, y };
        if to == s.pos {
            continue;
        }
        if s.card {
            let mut value = p.composites[&s.id].clone();
            value.pos = to;
            ops.push(Op::SetComposite {
                id: s.id,
                value: Some(value),
            });
        } else {
            ops.push(Op::MoveModule { id: s.id, pos: to });
        }
    }
    let mut e = PatchEditor::from_log(log.clone());
    e.edit(ops);
    *log = e.log().clone();
}

/// `log.jsonl` for `log`, every entry stamped at t = 0: the editor stamps the wall clock, which
/// would make each run's bytes differ. Only undo coalescing reads the time.
pub(crate) fn log_jsonl(log: &kabl_core::PatchLog) -> String {
    log.entries()
        .iter()
        .map(|e| {
            let e = kabl_core::Entry {
                t_ms: 0,
                ..e.clone()
            };
            serde_json::to_string(&e).expect("serialise an entry") + "\n"
        })
        .collect()
}

/// Wraps a piece's (or a groove's) groups that match a factory definition exactly: every
/// sequenced line (with its sub oscillator, if any) and every envelope with its VCA, then
/// `groups` in order. "space" is a send's split → delay →
/// reverb with its stereo return, if it goes into a split, summed with the dry signal;
/// "stereo-sum" is a bare split summed with a dry signal; "drum-kit" is the grid, its drums,
/// mixers and ladder; "tone-stage" is each drive into a ladder into a gain.
pub(crate) fn piece_composites(log: &mut kabl_core::PatchLog, groups: &[&str]) {
    let p = log.state().clone();
    let of = |kind: &str| -> Vec<ModuleId> {
        p.modules
            .iter()
            .filter(|(_, m)| m.kind == kind)
            .map(|(&id, _)| id)
            .collect()
    };
    // The sequenced lines, with a sub oscillator when the pitch feeds two; clock dividers stay
    // outside.
    for seq in of("seq") {
        let env = next(&p, seq, "gate");
        let vca = next(&p, env, "out");
        let gain = next(&p, vca, "out");
        let tone = next(&p, gain, "out");
        match fed(&p, seq, "pitch")[..] {
            [osc, sub] => {
                let mix = next(&p, osc, "out");
                wrap(
                    log,
                    "sequenced-part-sub",
                    &[seq, osc, sub, env, mix, vca, gain, tone],
                );
            }
            _ => {
                let osc = next(&p, seq, "pitch");
                wrap(log, "sequenced-part", &[seq, osc, env, vca, gain, tone]);
            }
        }
    }
    // The other voices' envelope and VCA. A filter envelope only routes into a parameter, so
    // it feeds no cable and stays flat.
    for env in of("env.adsr") {
        if !fed(&p, env, "out").is_empty()
            && !log
                .state()
                .composites
                .values()
                .any(|c| c.members.contains(&env))
        {
            wrap(log, "amp-env", &[env, next(&p, env, "out")]);
        }
    }
    let sum = |log: &mut kabl_core::PatchLog, split: ModuleId| {
        let (l, r) = (next(&p, split, "left"), next(&p, split, "right"));
        wrap(log, "stereo-sum", &[split, l, r, next(&p, l, "out")]);
    };
    for &group in groups {
        match group {
            // The kick also keys a duck's sidechain through the Kick port, and a macro may move
            // the hats' ladder through Tone mod.
            "drum-kit" => {
                for grid in of("drum.grid") {
                    let [kick, snare, clap, hat, tom] =
                        ["kick", "snare", "clap", "chat", "tom"].map(|port| next(&p, grid, port));
                    let kick_mix = fed(&p, kick, "out")
                        .into_iter()
                        .find(|&m| p.modules[&m].kind == "mixer")
                        .expect("the kick's mixer");
                    let top = next(&p, clap, "out");
                    let lad = next(&p, top, "out");
                    let leaves = [
                        grid,
                        kick,
                        snare,
                        clap,
                        hat,
                        tom,
                        kick_mix,
                        top,
                        lad,
                        next(&p, kick_mix, "out"),
                    ];
                    wrap(log, "drum-kit", &leaves);
                }
            }
            "space" => {
                for split in of("split") {
                    let delay = next(&p, split, "left");
                    if p.modules[&delay].kind != "delay" {
                        continue;
                    }
                    let reverb = next(&p, delay, "out");
                    wrap(log, "space", &[split, delay, reverb]);
                    let ret = next(&p, reverb, "out");
                    if p.modules[&ret].kind == "split" {
                        sum(log, ret);
                    }
                }
            }
            "tone-stage" => {
                for drive in of("drive") {
                    let lad = next(&p, drive, "out");
                    wrap(log, "tone-stage", &[drive, lad, next(&p, lad, "out")]);
                }
            }
            "stereo-sum" => {
                for split in of("split") {
                    sum(log, split);
                }
            }
            _ => panic!("no migration for group {group}"),
        }
    }
}
