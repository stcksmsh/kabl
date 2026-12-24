//! Module and composite names as the rack shows them, never by id: `VCA`, or `VCA (1)`,
//! `VCA (2)` when several in one list share a name, numbered in rack order. A Sound reference
//! goes by its Sound's name, `Afterglow (missing)` when the Sound cannot be found, and a drum
//! kit's slot by its hit's name in the same way.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use kabl_core::sound_ref::{Linked, Linker, SLOT_KIND, SOUND_KIND};
use kabl_core::{CompositeId, Exposure, ModuleId, PatchState, PortRef, Vec2};
use kabl_modules::registry;

/// Module names for one list or path: the rack name, or `VCA (1)`, `VCA (2)` when several
/// modules in the list share it, numbered in the rack's own order (row, then position along
/// the row, then id; see `rack::layout`).
pub type Names = BTreeMap<ModuleId, String>;

pub fn names_of(state: &PatchState, ids: impl IntoIterator<Item = ModuleId>) -> Names {
    names_by(state, ids, |kind| rack_name(kind).to_string())
}

/// [`names_of`] with another name per module kind (the Routing list's short "Seq", "SVF"),
/// numbered by the same rule where several modules in the list share it.
pub fn names_by(
    state: &PatchState,
    ids: impl IntoIterator<Item = ModuleId>,
    name: impl Fn(&str) -> String,
) -> Names {
    let ids: BTreeSet<ModuleId> = ids.into_iter().collect();
    tie_names(ids.into_iter().map(|id| {
        let m = state.modules.get(&id);
        let kind = m.map_or("", |m| m.kind.as_str());
        (
            id,
            title_by(state, id, crate::library::link).unwrap_or_else(|| name(kind)),
            m.map_or(Default::default(), |m| m.pos),
        )
    }))
}

/// The name a Sound reference goes by: the Sound's name stored with the reference (the
/// module's rack name when none was stored), followed by ` (missing)` when `linker` cannot find
/// the Sound. `None` when `id` is not a `sound` or `kit.slot` module holding a reference.
pub fn sound_title(state: &PatchState, id: ModuleId, linker: &Linker) -> Option<String> {
    title_by(state, id, |p| linker.link(p))
}

/// The name of the hit in slot `id` ([`sound_title`]), without a number; `None` when the slot is
/// empty.
pub(crate) fn hit_name(state: &PatchState, id: ModuleId) -> Option<String> {
    title_by(state, id, crate::library::link)
}

/// [`sound_title`] with `link` finding the Sound.
fn title_by(
    state: &PatchState,
    id: ModuleId,
    link: impl Fn(&str) -> Option<Arc<Linked>>,
) -> Option<String> {
    let kind = state.modules.get(&id)?.kind.as_str();
    if !matches!(kind, SOUND_KIND | SLOT_KIND) {
        return None;
    }
    let r = state.sounds.get(&id)?;
    let name = if r.name.is_empty() {
        rack_name(kind)
    } else {
        &r.name
    };
    Some(match link(&r.preset) {
        Some(_) => name.to_string(),
        None => format!("{name} (missing)"),
    })
}

/// [`names_of`] over the whole patch: the name one module carries on its own (a drawer
/// header, a tag, a menu title), numbered when the rack holds several of its kind.
pub fn rack_names(state: &PatchState) -> Names {
    names_of(state, state.modules.keys().copied())
}

/// One module's entry in [`rack_names`].
pub fn rack_title(state: &PatchState, id: ModuleId) -> String {
    rack_names(state)
        .remove(&id)
        .unwrap_or_else(|| rack_name("").to_string())
}

/// Composite instances for one list, named like [`names_of`]: the composite's name, or
/// `Analog Voice (1)`, `Analog Voice (2)` when several in the list share it, in rack order.
pub fn composite_names(
    state: &PatchState,
    ids: impl IntoIterator<Item = CompositeId>,
) -> BTreeMap<CompositeId, String> {
    let ids: BTreeSet<CompositeId> = ids.into_iter().collect();
    tie_names(ids.into_iter().map(|id| {
        let c = state.composites.get(&id);
        (
            id,
            c.map_or_else(|| "Unknown composite".to_string(), |c| c.name.clone()),
            c.map_or(Default::default(), |c| c.pos),
        )
    }))
}

/// One instance's entry in [`composite_names`] over every composite in the patch.
pub fn composite_title(state: &PatchState, id: CompositeId) -> String {
    composite_names(state, state.composites.keys().copied())
        .remove(&id)
        .unwrap_or_else(|| "Unknown composite".to_string())
}

/// The tie rule behind [`names_of`] and [`composite_names`]: a name several items share gets
/// `(1)`, `(2)` in rack order (row, then position along the row, then id).
fn tie_names(items: impl IntoIterator<Item = (u64, String, Vec2)>) -> BTreeMap<u64, String> {
    let mut by_name: BTreeMap<String, Vec<(u64, Vec2)>> = BTreeMap::new();
    for (id, n, pos) in items {
        by_name.entry(n).or_default().push((id, pos));
    }
    let mut out = BTreeMap::new();
    for (n, mut same) in by_name {
        same.sort_by_key(|&(id, pos)| rack_order(pos, id));
        let one = same.len() == 1;
        for (i, (id, _)) in same.into_iter().enumerate() {
            out.insert(
                id,
                if one {
                    n.clone()
                } else {
                    format!("{n} ({})", i + 1)
                },
            );
        }
    }
    out
}

/// The rack's own order (row, then position along the row, then id), as a sort key.
pub fn rack_order(pos: Vec2, id: u64) -> (usize, i64, u64) {
    (
        crate::rack::row_of(pos.y),
        (pos.x / crate::rack::UNIT).round() as i64,
        id,
    )
}

/// An exposure's label as the player reads it. An automatic label (the stored
/// `composites::binding_label`, `cutoff_hz · #4`) reads as the rack does, `Cutoff · SVF Filter`,
/// the module named by [`rack_title`]; a label someone wrote passes through. The stored label
/// is unchanged.
pub fn exposure_label(state: &PatchState, e: &Exposure) -> String {
    exposure_label_in(state, &rack_names(state), e)
}

/// [`exposure_label`] with the patch's [`rack_names`] already at hand, for callers that label
/// many exposures at once.
pub fn exposure_label_in(state: &PatchState, names: &Names, e: &Exposure) -> String {
    if e.label != crate::composites::binding_label(&e.target) {
        return e.label.clone();
    }
    match &e.target {
        PortRef::Module { id, .. } | PortRef::Param { id, .. } => {
            format!("{} · {}", key_text(state, &e.target), module_in(names, *id))
        }
        PortRef::CableParam { .. } => e.label.clone(),
    }
}

/// What an exposure reaches, for a hover: `Cutoff on SVF Filter`, or a cable's amount.
pub fn target_text(state: &PatchState, names: &Names, target: &PortRef) -> String {
    match target {
        PortRef::Module { id, .. } | PortRef::Param { id, .. } => {
            format!("{} on {}", key_text(state, target), module_in(names, *id))
        }
        PortRef::CableParam { param, .. } => format!("a cable's {param}"),
    }
}

/// A target's own name on the rack: `Cutoff`, `Cutoff CV`. The raw key when the registry does
/// not know it.
fn key_text(state: &PatchState, target: &PortRef) -> String {
    let info = |id| registry::info_for(&state.modules.get(id)?.kind);
    match target {
        PortRef::Param { id, param: key } => info(id)
            .and_then(|i| i.params.iter().find(|p| p.name == key))
            .map_or_else(|| key.clone(), crate::routing::target_label),
        PortRef::Module { id, port: key } => info(id)
            .and_then(|i| i.ports.iter().find(|p| p.name == key))
            .map_or_else(|| key.clone(), |p| crate::port_label(p.name)),
        PortRef::CableParam { param, .. } => param.clone(),
    }
}

fn module_in(names: &Names, id: ModuleId) -> &str {
    names.get(&id).map_or_else(|| rack_name(""), String::as_str)
}

/// The name a module kind's face shows.
pub fn rack_name(kind: &str) -> &'static str {
    registry::info_for(kind).map_or("Unknown module", |i| i.name)
}
