//! Expansion of Sound references (`kabl_core::sound_ref`): every linked `sound` module is
//! replaced, for the compiler only, by a copy of the Sound it names. The document and its log
//! never hold the copy. Run [`expand`] on the UI/control thread before `runtime_changes` and
//! `compile`; it reads files through the linker and allocates.
//!
//! Per linked reference R:
//! - The Sound's modules and cables come in under ids `(1 << 62) | (R << 24) | inner`. They are
//!   deterministic, so a recompile carries voices and state over.
//! - The stored values on R (`k.<inner>.<param>` for a pinned knob, `mN` for a named macro)
//!   are written onto the copies; a key the Sound does not expose is ignored.
//! - What fed the Sound's `out` goes through a `gain` (R's `level_db` plus the Sound's own out
//!   level) and, when `pan` is set or modulated, a `pan`, then to wherever R's `out` was cabled.
//!   The gain is exact at 0 dB; the pan is not exact at its centre, hence only when needed.
//! - When R's gate, pitch or velocity is cabled, the Sound's `midi.in` is dropped and its gate,
//!   pitch and velocity consumers read the cabled sources through `attenuverter`s; transpose is
//!   the pitch one's offset and an unpatched velocity is a constant 1. Otherwise the `midi.in`
//!   stays (the keyboard plays it) and only its pitch goes through the transposing attenuverter.
//! - Routes into R's `mN`, `k.*`, `transpose`, `level_db` and `pan` move the inner targets.
//! - R stays, unconnected, so composites that hold it still validate.
//!
//! A reference that cannot be linked (missing file, unsupported Sound) keeps only R, which is
//! silent; routes into its values are dropped so the rest of the patch compiles.

use std::collections::BTreeMap;

use kabl_core::sound_ref::{Linked, Linker, SOUND_KIND};
use kabl_core::{CableId, CableState, ModuleId, ModuleState, Op, PatchState, PortRef};
use kabl_modules::builtins::OUT_INFO;
use kabl_modules::{registry, PortType};

use crate::compile::DEFAULT_ROUTE_AMOUNT;

const NAMESPACE: u64 = 1 << 62;
/// References at or above this id are not expanded: `R << 24` must stay below the namespace bit.
const MAX_REF_ID: ModuleId = 1 << 38;
// Inner ids of what the expansion inserts, above every id a supported Sound uses
// (`sound_ref::MAX_INNER_ID`). Each is used once as a module id and, where named, as a cable id.
const PAN: u64 = (1 << 24) - 1;
const PITCH: u64 = PAN - 1;
const GATE: u64 = PAN - 2;
const VELOCITY: u64 = PAN - 3;
const NOTE_JACKS: [(&str, u64); 3] = [("gate", GATE), ("pitch", PITCH), ("velocity", VELOCITY)];
const TRANSPOSE_RANGE: f32 = 24.0;

/// The id inner module or cable `inner` of reference `r` gets in the expanded patch.
pub fn namespaced(r: ModuleId, inner: u64) -> u64 {
    NAMESPACE | (r << 24) | inner
}

/// `doc` with every linked reference replaced by the Sound it names.
pub fn expand(doc: &PatchState, linker: &Linker) -> PatchState {
    let mut out = doc.clone();
    let fits = doc
        .modules
        .keys()
        .chain(doc.cables.keys())
        .all(|&id| id < NAMESPACE);
    for (&r, m) in &doc.modules {
        if m.kind != SOUND_KIND {
            continue;
        }
        let linked = doc
            .sounds
            .get(&r)
            .filter(|_| fits && r < MAX_REF_ID)
            .and_then(|s| linker.link(&s.preset))
            .filter(|l| l.supported);
        match linked {
            Some(l) => expand_one(&mut out, r, m, &l),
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
    out
}

fn disconnect(p: &mut PatchState, ids: Vec<CableId>) {
    p.apply(&Op::Group {
        ops: ids.into_iter().map(|id| Op::Disconnect { id }).collect(),
    });
}

fn jack(id: ModuleId, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

fn param(id: ModuleId, param: &str) -> PortRef {
    PortRef::Param {
        id,
        param: param.into(),
    }
}

fn module(kind: &str, r: &ModuleState, params: &[(&str, f32)]) -> ModuleState {
    ModuleState {
        kind: kind.into(),
        pos: r.pos,
        params: params.iter().map(|&(k, v)| (k.into(), v)).collect(),
    }
}

fn cable(from: PortRef, to: PortRef) -> CableState {
    CableState {
        from,
        to,
        params: BTreeMap::new(),
        steps: Vec::new(),
    }
}

/// The inner `(module, param)` a stored value or route key on R moves, if the Sound exposes it.
fn exposed(l: &Linked, key: &str) -> Option<(ModuleId, String)> {
    if let Some(rest) = key.strip_prefix("k.") {
        let (id, p) = rest.split_once('.')?;
        let id = id.parse().ok()?;
        l.pins
            .contains(&(id, p.to_string()))
            .then(|| (id, p.to_string()))
    } else {
        l.macros.get(key).map(|&id| (id, key.to_string()))
    }
}

fn expand_one(out: &mut PatchState, r: ModuleId, rm: &ModuleState, l: &Linked) {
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
    let sequenced = midi.is_some() && NOTE_JACKS.iter().any(|(j, _)| cabled(j));
    let velocity_cabled = cabled("velocity");
    let routed = |p: &str| out.cables.values().any(|c| c.to == param(r, p));

    let mut inner = st.modules.clone();
    for (key, &v) in &rm.params {
        if let Some((id, p)) = exposed(l, key) {
            if let Some(m) = inner.get_mut(&id) {
                m.params.insert(p, v);
            }
        }
    }
    let (lo, hi) = (OUT_INFO.params[0].min, OUT_INFO.params[0].max);
    let own_level = inner[&out_id]
        .params
        .get("level_db")
        .copied()
        .unwrap_or(0.0)
        .clamp(lo, hi);
    for (id, m) in inner {
        if id != out_id && !(sequenced && Some(id) == midi) {
            out.modules.insert(ns(id), m);
        }
    }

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

    let transpose = value("transpose")
        .unwrap_or(0.0)
        .clamp(-TRANSPOSE_RANGE, TRANSPOSE_RANGE);
    if let Some(m) = midi {
        if sequenced {
            for (j, id) in NOTE_JACKS {
                let offset = match j {
                    "pitch" => transpose,
                    "velocity" if !velocity_cabled => 1.0,
                    _ => 0.0,
                };
                out.modules
                    .insert(ns(id), module("attenuverter", rm, &[("offset", offset)]));
            }
        } else {
            out.modules.insert(
                ns(PITCH),
                module("attenuverter", rm, &[("offset", transpose)]),
            );
            out.cables.insert(
                ns(PITCH),
                cable(jack(ns(m), "pitch"), jack(ns(PITCH), "in")),
            );
        }
    }

    // The Sound's cables, with the dropped `midi.in` and the removed `out` rewired.
    let pitch_scale = PortType::Pitch.nominal_range().1;
    for (&cid, c) in &st.cables {
        let from = match &c.from {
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
        let mut params = c.params.clone();
        // A route reads its depth against its source's full scale: a pitch (±60) now comes
        // from an attenuverter (±1), so the stored amount is scaled to keep the same depth.
        if c.to.is_route() && midi.is_some_and(|m| c.from == jack(m, "pitch")) {
            let amount = params
                .get("amount")
                .copied()
                .unwrap_or(DEFAULT_ROUTE_AMOUNT);
            params.insert("amount".into(), amount / pitch_scale);
        }
        out.cables.insert(
            ns(cid),
            CableState {
                from,
                to,
                params,
                steps: c.steps.clone(),
            },
        );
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
        let PortRef::Param { id, param: key } = &c.to else {
            continue;
        };
        if *id != r {
            continue;
        }
        let target = match key.as_str() {
            "level_db" => Some((gain, "gain_db".to_string())),
            "pan" => Some((ns(PAN), "pan".to_string())),
            "transpose" => midi.map(|_| (ns(PITCH), "offset".to_string())),
            _ => exposed(l, key).map(|(id, p)| (ns(id), p)),
        };
        // The target must be a copied module that has the param (a pin may name a button).
        let target = target.filter(|(id, p)| {
            out.modules.get(id).is_some_and(|m| {
                registry::info_for(&m.kind).is_some_and(|i| i.params.iter().any(|q| q.name == p))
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
