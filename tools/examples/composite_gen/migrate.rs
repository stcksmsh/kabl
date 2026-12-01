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
