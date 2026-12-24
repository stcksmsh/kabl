//! Expansion of Sound references (`kabl_core::sound_ref`): every linked `sound` module is
//! replaced, for the compiler only, by a copy of the Sound it names. The document and its log
//! never hold the copy. Run [`expand`] on the UI/control thread before `runtime_changes` and
//! `compile`; it reads files through the linker and allocates.
//!
//! Per linked reference R:
//! - The Sound's modules and cables come in under ids of R and their own ([`namespaced`]). They
//!   are deterministic, so a recompile carries voices and state over.
//! - The stored values on R (`k.<inner>.<param>` for a pinned knob, `mN` for a named macro)
//!   are written onto the copies; a key the Sound does not expose is ignored.
//! - What fed the Sound's `out` goes through a `gain` (R's `level_db` plus the Sound's own out
//!   level) and, when `pan` is set or modulated, a `pan`, then to wherever R's `out` was cabled.
//!   The gain is exact at 0 dB; the pan is not exact at its centre, hence only when needed.
//! - When R's gate, pitch or velocity is cabled, the Sound's `midi.in` is dropped and its gate
//!   and velocity consumers read the cabled sources through `attenuverter`s (an unpatched
//!   velocity is a constant 1), its pitch consumers through a `sound.pitch` that adds
//!   `transpose`. Otherwise the `midi.in` stays (the keyboard plays it) and only its pitch goes
//!   through the `sound.pitch`. A pitch-typed stage keeps a stepped pitch cable holding its steps.
//! - Routes into R's `mN`, `k.*`, `transpose`, `level_db` and `pan` move the inner targets.
//!   R's `level_db` reads like the Sound's out level, `transpose` and `pan` like the inserted
//!   stages' params. A route acts in normalised knob travel, so one that lands on a param with
//!   another range has its amount rescaled to keep its depth in dB.
//! - R stays, unconnected, so composites that hold it still validate.
//! - With R's `dry` param set (5.1.1) and a Sound whose FX partition passes [`partition`], the
//!   partition's modules and every cable at them are left out, and the dry point is cabled
//!   straight to the gain at unity. A mono dry point reaches both sides of the stereo stage.
//!   An unmarked Sound or a partition that breaks the rules plays full.
//! - A drum kit preset (`Linked::kit`) brings its kit and slots, with the hits they name, for
//!   `kit.rs` to expand next. R's note jacks are the kit's, and `gate.S`, `open.S`, `velocity.S`,
//!   `accent.S` and `out.S` are the jacks of slot S. The values `k.S.level_db`, `.pan`,
//!   `.transpose`, `.mute` and `.solo` need no pin.
//!
//! A reference that cannot be linked (missing file, unsupported Sound) keeps only R, which is
//! silent; routes into its values are dropped so the rest of the patch compiles. So is every
//! cable left at a jack no `sound` has, say of a slot the preset does not have.
//!
//! Drum kits, a part's included, are expanded in a second stage (`kit.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use kabl_core::sound_ref::{fx_modules, Linked, Linker, DRY, KIT_KIND, SLOT_KIND, SOUND_KIND};
use kabl_core::{CableId, CableState, ModuleId, ModuleState, Op, PatchState, PortRef};
use kabl_modules::builtins::{GAIN_INFO, KIT_SLOT_INFO, OUT_INFO, SOUND_INFO, SOUND_PITCH_INFO};
use kabl_modules::{registry, ParamInfo, PortDirection, PortType};

use crate::compile::DEFAULT_ROUTE_AMOUNT;
use crate::kit::{self, expand_kits};

pub use crate::kit::members;

// The ids of the expanded patch, which never meet:
// - A document's own are below bit 62 ([`fits`]).
// - A copy in reference R is `NAMESPACE | R << 24 | inner`: bit 62 set, and bit 63 clear since R
//   is below `MAX_REF_ID`.
// - What a kit or slot S of a part R brings in is `NESTED | R << 40 | S << 24 | inner`: bit 63 set,
//   and bit 62 clear since R is below `MAX_KIT_PART_ID`.
// `inner` is below `1 << 24` and S below `MAX_KIT_ID`, so the fields do not overlap either.
const NAMESPACE: u64 = 1 << 62;
const NESTED: u64 = 1 << 63;
/// References at or above this id are not expanded: `R << 24` must stay below the namespace bit.
const MAX_REF_ID: ModuleId = 1 << 38;
/// Nor are parts on a drum kit preset at or above this id: `R << 40` must stay below it too.
const MAX_KIT_PART_ID: ModuleId = 1 << 22;
// Inner ids of what the expansion inserts, above every id a supported Sound uses
// (`sound_ref::MAX_INNER_ID`). Each is used once as a module id and, where named, as a cable id.
/// Inner id of the inserted `pan`.
pub const PAN: u64 = (1 << 24) - 1;
/// Inner id of the inserted `sound.pitch`.
pub const PITCH: u64 = PAN - 1;
const GATE: u64 = PAN - 2;
const VELOCITY: u64 = PAN - 3;
/// Inner id of the cable from the dry point to the gain in dry mode.
pub(crate) const DRY_CABLE: u64 = PAN - 4;
pub(crate) const NOTE_JACKS: [(&str, u64); 3] =
    [("gate", GATE), ("pitch", PITCH), ("velocity", VELOCITY)];

/// The id inner module or cable `inner` of reference `r` gets in the expanded patch. `r` can be
/// the copy of a kit or slot in a part.
pub fn namespaced(r: ModuleId, inner: u64) -> u64 {
    match part_of(r) {
        Some(part) => NESTED | (part << 40) | ((r & 0xFF_FFFF) << 24) | inner,
        None => NAMESPACE | (r << 24) | inner,
    }
}

/// The part whose Sound brought module `id` in, `None` for a module of the document.
pub(crate) fn part_of(id: ModuleId) -> Option<ModuleId> {
    (id >= NAMESPACE).then_some((id & !NAMESPACE) >> 24)
}

/// Whether the engine expands a reference or kit with this id, in a document that [`fits`]: a
/// part's kits and slots have the part's id checked already.
pub(crate) fn in_range(r: ModuleId) -> bool {
    r < MAX_REF_ID || part_of(r).is_some()
}

/// `doc` with every linked reference replaced by the Sound it names.
pub fn expand(doc: &PatchState, linker: &Linker) -> PatchState {
    expand_for(doc, linker, None)
}

/// [`expand`], with the keyboard given to one part: with `Some(k)`, every reference other than
/// `k` whose note jacks are uncabled is expanded as if sequenced with nothing cabled in, so it
/// drops its `midi.in` and stays gated off. `None` leaves every uncabled reference on the keys.
/// A drum kit hears them when `k` is its own id, or that of the part it is in.
pub fn expand_for(doc: &PatchState, linker: &Linker, keys: Option<ModuleId>) -> PatchState {
    let mut out = doc.clone();
    let fits = fits(doc);
    for (&r, m) in &doc.modules {
        if m.kind != SOUND_KIND {
            continue;
        }
        match linked(doc, linker, r, fits) {
            Some(l) => expand_one(&mut out, r, m, &l, keys.is_some_and(|k| k != r)),
            None => {
                let routes: Vec<CableId> = out
                    .cables
                    .iter()
                    .filter(|(_, c)| matches!(c.to, PortRef::Param { id, .. } if id == r))
                    .map(|(&id, _)| id)
                    .collect();
                disconnect(&mut out, routes);
            }
        }
    }
    // A cable at a slot jack no part took: the compiler would refuse the patch for it.
    let astray = |p: &PortRef| match p {
        PortRef::Module { id, port } => {
            out.modules.get(id).is_some_and(|m| m.kind == SOUND_KIND)
                && !SOUND_INFO.ports.iter().any(|q| q.name == port)
        }
        _ => false,
    };
    let cables = out.cables.iter();
    let cables = cables.filter(|(_, c)| astray(&c.from) || astray(&c.to));
    let cables = cables.map(|(&id, _)| id).collect();
    disconnect(&mut out, cables);
    expand_kits(&mut out, linker, keys, fits);
    out
}

/// Whether [`expand`] replaces reference `r` by its Sound (linked, supported, ids in range).
pub fn expands(doc: &PatchState, linker: &Linker, r: ModuleId) -> bool {
    doc.modules.get(&r).is_some_and(|m| m.kind == SOUND_KIND)
        && linked(doc, linker, r, fits(doc)).is_some()
}

/// Whether [`expand`] replaces `r`, a reference or an inline drum kit, by something that plays:
/// a kit, inline or a part's, needs a slot with a hit.
pub fn plays(doc: &PatchState, linker: &Linker, r: ModuleId) -> bool {
    match doc.modules.get(&r).map(|m| m.kind.as_str()) {
        Some(SOUND_KIND) => linked(doc, linker, r, fits(doc))
            .is_some_and(|l| l.kit.is_none_or(|k| kit::plays(&l.state, linker, k))),
        Some(KIT_KIND) => fits(doc) && in_range(r) && kit::plays(doc, linker, r),
        _ => false,
    }
}

/// Every id in `doc` is below the namespace the expansion uses.
pub(crate) fn fits(doc: &PatchState) -> bool {
    doc.modules
        .keys()
        .chain(doc.cables.keys())
        .all(|&id| id < NAMESPACE)
}

pub(crate) fn linked(
    doc: &PatchState,
    linker: &Linker,
    r: ModuleId,
    fits: bool,
) -> Option<Arc<Linked>> {
    doc.sounds
        .get(&r)
        .filter(|_| fits && in_range(r))
        .and_then(|s| linker.link(&s.preset))
        .filter(|l| l.supported && (l.kit.is_none() || r < MAX_KIT_PART_ID))
}

/// A Sound's FX partition that passes the rules of 5.1.1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partition {
    /// The modules marked FX.
    pub modules: BTreeSet<ModuleId>,
    /// The output jack every audio cable into the partition comes from.
    pub dry: (ModuleId, String),
}

/// Why a marked FX partition breaks the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartitionError {
    /// The module is an `out`, `midi.in`, `sound`, `kit`, `kit.slot`, an unknown kind, or not in
    /// the Sound.
    Marked(ModuleId),
    /// No audio cable enters the partition.
    NoDryPoint,
    /// Audio enters the partition from more than one output jack.
    DryPoints(Vec<(ModuleId, String)>),
    /// The cable goes from a partition module to a module outside it other than the out.
    Leaves(CableId),
    /// The cable takes audio from outside the partition into the out.
    Bypasses(CableId),
}

/// Whether a cable into `to` carries audio: an input jack typed audio, or one the module does
/// not list. Params and cable params are modulation.
fn audio_into(state: &PatchState, to: &PortRef) -> bool {
    let PortRef::Module { id, port } = to else {
        return false;
    };
    state
        .modules
        .get(id)
        .and_then(|m| registry::info_for(&m.kind))
        .and_then(|i| {
            i.ports
                .iter()
                .find(|p| p.direction == PortDirection::Input && p.name == port)
        })
        .is_none_or(|p| p.port_type == PortType::Audio)
}

/// The module a cable ends at: a jack's or param's module, or for a cable param the module the
/// modulated cable ends at.
fn target_module(state: &PatchState, to: &PortRef) -> Option<ModuleId> {
    match to {
        PortRef::Module { id, .. } | PortRef::Param { id, .. } => Some(*id),
        PortRef::CableParam { cable, .. } => target_module(state, &state.cables.get(cable)?.to),
    }
}

/// The FX partition `state` marks, checked: `Ok(None)` when nothing is marked.
pub fn partition(state: &PatchState) -> Result<Option<Partition>, PartitionError> {
    let modules = fx_modules(state);
    if modules.is_empty() {
        return Ok(None);
    }
    for &id in &modules {
        let kind = state.modules.get(&id).map(|m| m.kind.as_str());
        if !kind.is_some_and(|k| {
            !matches!(k, "out" | "midi.in" | SOUND_KIND | KIT_KIND | SLOT_KIND)
                && registry::KNOWN_KINDS.contains(&k)
        }) {
            return Err(PartitionError::Marked(id));
        }
    }
    let inside = |id: Option<ModuleId>| id.is_some_and(|id| modules.contains(&id));
    let is_out = |id: Option<ModuleId>| {
        id.and_then(|id| state.modules.get(&id))
            .is_some_and(|m| m.kind == "out")
    };
    let from_module = |c: &CableState| match &c.from {
        PortRef::Module { id, port } => Some((*id, port.clone())),
        _ => None,
    };
    let mut sources = BTreeSet::new();
    for c in state.cables.values() {
        let from = from_module(c);
        if !inside(from.as_ref().map(|f| f.0))
            && inside(target_module(state, &c.to))
            && audio_into(state, &c.to)
        {
            sources.extend(from);
        }
    }
    let dry = match sources.len() {
        0 => return Err(PartitionError::NoDryPoint),
        1 => sources.pop_first().expect("one source"),
        _ => return Err(PartitionError::DryPoints(sources.into_iter().collect())),
    };
    for (&cid, c) in &state.cables {
        let from = from_module(c).map(|f| f.0);
        let to = target_module(state, &c.to);
        if inside(from) && !inside(to) && !is_out(to) {
            return Err(PartitionError::Leaves(cid));
        }
    }
    for (&cid, c) in &state.cables {
        let from = from_module(c).map(|f| f.0);
        let to = target_module(state, &c.to);
        if !inside(from) && is_out(to) && audio_into(state, &c.to) {
            return Err(PartitionError::Bypasses(cid));
        }
    }
    Ok(Some(Partition { modules, dry }))
}

/// Whether the Sound has an FX partition that passes [`partition`].
pub fn has_partition(l: &Linked) -> bool {
    matches!(partition(&l.state), Ok(Some(_)))
}

pub(crate) fn disconnect(p: &mut PatchState, ids: Vec<CableId>) {
    p.apply(&Op::Group {
        ops: ids.into_iter().map(|id| Op::Disconnect { id }).collect(),
    });
}

pub(crate) fn jack(id: ModuleId, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

pub(crate) fn param(id: ModuleId, param: &str) -> PortRef {
    PortRef::Param {
        id,
        param: param.into(),
    }
}

pub(crate) fn module(kind: &str, r: &ModuleState, params: &[(&str, f32)]) -> ModuleState {
    ModuleState {
        kind: kind.into(),
        pos: r.pos,
        params: params.iter().map(|&(k, v)| (k.into(), v)).collect(),
    }
}

pub(crate) fn cable(from: PortRef, to: PortRef) -> CableState {
    CableState {
        from,
        to,
        params: BTreeMap::new(),
        steps: Vec::new(),
    }
}

/// Keeps a route's depth in the target's units when it moves from a `from` param to a `to`
/// param (both linear): routes add normalised travel, so the amount scales by the span ratio.
pub(crate) fn rescale(c: &mut CableState, from: &ParamInfo, to: &ParamInfo) {
    let amount = c
        .params
        .get("amount")
        .copied()
        .unwrap_or(DEFAULT_ROUTE_AMOUNT);
    c.params.insert(
        "amount".into(),
        amount * (from.max - from.min) / (to.max - to.min),
    );
}

/// The inner `(module, param)` a stored value or route key on R moves, if the Sound exposes it.
fn exposed(l: &Linked, key: &str) -> Option<(ModuleId, String)> {
    if let Some(rest) = key.strip_prefix("k.") {
        let (id, p) = rest.split_once('.')?;
        let id = id.parse().ok()?;
        let unpinned = matches!(p, "level_db" | "pan" | "transpose" | "mute" | "solo");
        ((unpinned && has_slot(l, id)) || l.pins.contains(&(id, p.to_string())))
            .then(|| (id, p.to_string()))
    } else {
        l.macros.get(key).map(|&id| (id, key.to_string()))
    }
}

fn has_slot(l: &Linked, id: ModuleId) -> bool {
    let m = l.state.modules.get(&id);
    m.is_some_and(|m| m.kind == SLOT_KIND)
}

/// The inner jack that jack `port` of a part on a drum kit preset stands for: a note jack of the
/// kit, or `<jack>.<slot>`.
fn kit_jack(l: &Linked, port: &str, direction: PortDirection) -> Option<(ModuleId, String)> {
    let kit = l.kit?;
    if direction == PortDirection::Input && NOTE_JACKS.iter().any(|(j, _)| *j == port) {
        return Some((kit, port.to_string()));
    }
    let (name, slot) = port.split_once('.')?;
    let slot = slot.parse().ok().filter(|&s| has_slot(l, s))?;
    let mut jacks = KIT_SLOT_INFO.ports.iter();
    jacks
        .any(|p| p.direction == direction && p.name == name)
        .then(|| (slot, name.to_string()))
}

pub(crate) fn expand_one(
    out: &mut PatchState,
    r: ModuleId,
    rm: &ModuleState,
    l: &Linked,
    keyless: bool,
) {
    let ns = |inner: u64| namespaced(r, inner);
    let st = &l.state;
    let value = |k: &str| rm.params.get(k).copied();
    let Some(out_id) = st
        .modules
        .iter()
        .find(|(_, m)| m.kind == "out")
        .map(|(&id, _)| id)
    else {
        return;
    };
    let midi = st
        .modules
        .iter()
        .find(|(_, m)| m.kind == "midi.in")
        .map(|(&id, _)| id);
    let into_r = |c: &CableState, port: &str| c.to == jack(r, port);
    let cabled = |port: &str| out.cables.values().any(|c| into_r(c, port));
    let sequenced = midi.is_some() && (keyless || NOTE_JACKS.iter().any(|(j, _)| cabled(j)));
    let velocity_cabled = cabled("velocity");
    let routed = |p: &str| out.cables.values().any(|c| c.to == param(r, p));
    let dry = value(DRY)
        .is_some_and(|v| v >= 0.5)
        .then(|| partition(st).ok().flatten())
        .flatten();
    let fx = |id: &ModuleId| dry.as_ref().is_some_and(|d| d.modules.contains(id));

    let mut inner = st.modules.clone();
    for (key, &v) in &rm.params {
        if let Some((id, p)) = exposed(l, key) {
            if let Some(m) = inner.get_mut(&id) {
                m.params.insert(p, v);
            }
        }
    }
    let level_info = &OUT_INFO.params[0];
    let gain_info = &GAIN_INFO.params[0];
    let (lo, hi) = (level_info.min, level_info.max);
    let own_level = inner[&out_id]
        .params
        .get("level_db")
        .copied()
        .unwrap_or(0.0)
        .clamp(lo, hi);
    for (id, m) in inner {
        if id != out_id && !(sequenced && Some(id) == midi) && !fx(&id) {
            out.modules.insert(ns(id), m);
        }
    }
    let hits = st.sounds.iter().map(|(&id, s)| (ns(id), s.clone()));
    out.sounds.extend(hits);

    let gain = ns(out_id);
    let level = own_level + value("level_db").unwrap_or(0.0);
    out.modules
        .insert(gain, module("gain", rm, &[("gain_db", level)]));
    let pan = value("pan").unwrap_or(0.0);
    let output = if pan != 0.0 || routed("pan") {
        out.modules
            .insert(ns(PAN), module("pan", rm, &[("pan", pan)]));
        out.cables
            .insert(ns(PAN), cable(jack(gain, "out"), jack(ns(PAN), "in")));
        jack(ns(PAN), "out")
    } else {
        jack(gain, "out")
    };

    let transpose_info = &SOUND_PITCH_INFO.params[0];
    let transpose = value("transpose")
        .unwrap_or(0.0)
        .clamp(transpose_info.min, transpose_info.max);
    if let Some(m) = midi {
        out.modules.insert(
            ns(PITCH),
            module(SOUND_PITCH_INFO.kind, rm, &[("transpose", transpose)]),
        );
        if sequenced {
            let velocity = if velocity_cabled { 0.0 } else { 1.0 };
            for (id, offset) in [(GATE, 0.0), (VELOCITY, velocity)] {
                out.modules
                    .insert(ns(id), module("attenuverter", rm, &[("offset", offset)]));
            }
        } else {
            out.cables.insert(
                ns(PITCH),
                cable(jack(ns(m), "pitch"), jack(ns(PITCH), "in")),
            );
        }
    }

    // The Sound's cables, with the dropped `midi.in` and the removed `out` rewired.
    let map_from = |from: &PortRef| match from {
        PortRef::Module { id, port } if Some(*id) == midi => {
            match NOTE_JACKS.iter().find(|(j, _)| j == port) {
                Some(&(_, a)) if sequenced || port == "pitch" => Some(jack(ns(a), "out")),
                _ if sequenced => None,
                _ => Some(jack(ns(*id), port)),
            }
        }
        PortRef::Module { id, port } if *id != out_id => Some(jack(ns(*id), port)),
        _ => None,
    };
    for (&cid, c) in &st.cables {
        // A cable param target whose cable is dropped goes in the cleanup below.
        let at_fx = |p: &PortRef| match p {
            PortRef::Module { id, .. } | PortRef::Param { id, .. } => fx(id),
            PortRef::CableParam { .. } => false,
        };
        if at_fx(&c.from) || at_fx(&c.to) {
            continue;
        }
        let from = map_from(&c.from);
        let to = match &c.to {
            PortRef::Module { id, port } if *id == out_id => {
                (port == "in").then(|| jack(gain, "in"))
            }
            PortRef::Param { id, param: p } if *id == out_id => {
                (p == "level_db").then(|| param(gain, "gain_db"))
            }
            PortRef::Module { id, .. } | PortRef::Param { id, .. }
                if sequenced && Some(*id) == midi =>
            {
                None
            }
            PortRef::Module { id, port } => Some(jack(ns(*id), port)),
            PortRef::Param { id, param: p } => Some(param(ns(*id), p)),
            PortRef::CableParam { cable, param } => Some(PortRef::CableParam {
                cable: ns(*cable),
                param: param.clone(),
            }),
        };
        let (Some(from), Some(to)) = (from, to) else {
            continue;
        };
        let mut copy = CableState {
            from,
            to,
            params: c.params.clone(),
            steps: c.steps.clone(),
        };
        if copy.to == param(gain, "gain_db") {
            rescale(&mut copy, level_info, gain_info);
        }
        out.cables.insert(ns(cid), copy);
    }
    if let Some(from) = dry.and_then(|d| map_from(&jack(d.dry.0, &d.dry.1))) {
        out.cables
            .insert(ns(DRY_CABLE), cable(from, jack(gain, "in")));
    }

    // The parent's cables at R move to the expansion.
    let mut dropped = Vec::new();
    for (&cid, c) in out.cables.iter_mut() {
        if c.from == jack(r, "out") {
            c.from = output.clone();
        }
        if sequenced {
            if let Some(&(_, a)) = NOTE_JACKS.iter().find(|(j, _)| into_r(c, j)) {
                c.to = jack(ns(a), "in");
            }
        }
        for (end, direction) in [
            (&mut c.from, PortDirection::Output),
            (&mut c.to, PortDirection::Input),
        ] {
            let inner = match end {
                PortRef::Module { id, port } if *id == r => kit_jack(l, port, direction),
                _ => None,
            };
            if let Some((id, port)) = inner {
                *end = jack(ns(id), &port);
            }
        }
        let PortRef::Param { id, param: key } = c.to.clone() else {
            continue;
        };
        if id != r {
            continue;
        }
        if key == "level_db" {
            rescale(c, level_info, gain_info);
        }
        let target = match key.as_str() {
            "level_db" => Some((gain, "gain_db".to_string())),
            "pan" => Some((ns(PAN), "pan".to_string())),
            "transpose" => midi.map(|_| (ns(PITCH), "transpose".to_string())),
            _ => exposed(l, &key).map(|(id, p)| (ns(id), p)),
        };
        // The target must be a copied module that has the param (a pin may name a button). A kit
        // and its slots declare none; `kit.rs` moves or drops the routes into them.
        let target = target.filter(|(id, p)| {
            out.modules.get(id).is_some_and(|m| {
                matches!(m.kind.as_str(), KIT_KIND | SLOT_KIND)
                    || registry::info_for(&m.kind)
                        .is_some_and(|i| i.params.iter().any(|q| q.name == p))
            })
        });
        match target {
            Some((id, p)) => c.to = param(id, &p),
            None => dropped.push(cid),
        }
    }
    disconnect(out, dropped);

    // A Sound route into a cable that was not copied goes with it.
    loop {
        let gone: Vec<CableId> = out
            .cables
            .iter()
            .filter(|(_, c)| {
                matches!(&c.to, PortRef::CableParam { cable, .. } if !out.cables.contains_key(cable))
            })
            .map(|(&id, _)| id)
            .collect();
        if gone.is_empty() {
            break;
        }
        for id in gone {
            out.cables.remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kabl_core::sound_ref::MAX_KIT_ID;

    #[test]
    fn nested_ids_do_not_collide() {
        let inners = [0, 1, PAN - 1, PAN];
        let mut ids = vec![0, 1, MAX_REF_ID - 1, MAX_REF_ID, NAMESPACE - 1];
        for r in [0, 1, MAX_KIT_PART_ID - 1, MAX_KIT_PART_ID, MAX_REF_ID - 1] {
            for inner in inners.into_iter().chain([MAX_KIT_ID - 1, MAX_KIT_ID]) {
                let id = namespaced(r, inner);
                assert_eq!(id >> 62, 0b01, "{id:#x}");
                assert_eq!(part_of(id), Some(r));
                ids.push(id);
            }
        }
        for r in [0, 1, MAX_KIT_PART_ID - 1] {
            for s in [0, 1, MAX_KIT_ID - 1] {
                for inner in inners {
                    let id = namespaced(namespaced(r, s), inner);
                    assert_eq!(id >> 62, 0b10, "part {r}, slot {s}, inner {inner}: {id:#x}");
                    ids.push(id);
                }
            }
        }
        let unique: BTreeSet<u64> = ids.iter().copied().collect();
        assert_eq!(unique.len(), ids.len());
        assert!(!unique.contains(&u64::MAX));
    }
}
