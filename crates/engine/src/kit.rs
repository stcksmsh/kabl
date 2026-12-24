//! Expansion of drum kits, the second stage of [`crate::sound_ref::expand_for`]: the document's own
//! and those that parts on a drum kit preset brought in. A `kit.slot` cabled from its `out` to a
//! `kit`'s `slots` belongs to that kit, and its side-table entry names the hit it plays
//! (`Linked::hit`). Slots go by module id.
//!
//! Per kit K and slot S with a hit:
//! - The hit comes in under S's ids as a Sound does (`expand_one`): S's stored values, and its
//!   `level_db` on the inserted `gain`.
//! - S's notes, `transpose` (on top of the hit's own tune), `velocity` and place in the kit go
//!   into the hit's `drum.pad`, and S's jacks to the pad's.
//! - The gain feeds a `kit.strip` for choke, mute, solo and pan. Every other cable from S's `out`
//!   reads the strip, before the pan.
//! - The pads' `mask` jacks form a chain, and its end feeds every strip. The strips' `bus` jacks
//!   go two by two into a chain of `kit.sum`, and that through a `gain` for K's `level_db` to
//!   wherever K's `out` was cabled. Both are always wired, so an edit of a slot's values never
//!   needs a compile.
//! - No strip reads another strip, so a cable from one slot's `out` that ducks or pans another
//!   closes no loop. One into another slot's pad (its jacks and `transpose`) does close one,
//!   through the chain of the pads, and chokes can then come a block late.
//! - With K's `gate` cabled, K's note jacks go through one `attenuverter` or `sound.pitch` each to
//!   every slot whose own `gate` and `open` are uncabled. The pads hear the keys only when nothing
//!   is cabled to K's note jacks or a slot's `gate` or `open`.
//!
//! K and S stay, unconnected. A slot whose hit is empty, missing or not a hit is silent, and the
//! routes into its values are dropped.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use kabl_core::sound_ref::{Linked, Linker, DRY, KIT_KIND, MAX_INNER_ID, PAD_KIND, SLOT_KIND};
use kabl_core::{CableId, CableState, ModuleId, ModuleState, PatchState, PortRef};
use kabl_modules::builtins::{
    GAIN_INFO, KIT_SLOTS, KIT_STRIP_INFO, KIT_SUM_INFO, OUT_INFO, SLOT_PARAMS, SOUND_PITCH_INFO,
};
use kabl_modules::ParamInfo;

use crate::sound_ref::{
    cable, disconnect, expand_one, in_range, jack, linked, module, namespaced, param, part_of,
    rescale, DRY_CABLE, NOTE_JACKS, PITCH,
};

// Inner ids next to the ones `sound_ref` inserts. Under a slot: the strip and the cable into it,
// then cables, and under every other slot a sum and the cable into it from the sum before. Under a
// kit: its gain and the cable into it. The relays' ids are a kit's modules and a slot's cables from
// them.
const STRIP: u64 = DRY_CABLE - 1;
const PAD_MASK: u64 = DRY_CABLE - 2;
const STRIP_MASK: u64 = DRY_CABLE - 3;
const BUS: u64 = DRY_CABLE - 4;
const SUM: u64 = DRY_CABLE - 5;
const KIT_GAIN: u64 = DRY_CABLE - 6;
const _: () = assert!(KIT_GAIN >= MAX_INNER_ID);

fn slot_param(name: &str) -> &'static ParamInfo {
    SLOT_PARAMS
        .iter()
        .find(|p| p.name == name)
        .expect("a slot param")
}

/// The value a slot stores for `name`, or a kit for `level_db`: in range, else the default.
fn stored(m: &ModuleState, name: &str) -> f32 {
    let info = slot_param(name);
    let v = m.params.get(name).copied().filter(|v| v.is_finite());
    v.unwrap_or(info.default).clamp(info.min, info.max)
}

fn cabled(p: &PatchState, id: ModuleId, port: &str) -> bool {
    p.cables.values().any(|c| c.to == jack(id, port))
}

/// Cables `from` to the input `to` in place of whatever fed it.
fn feed(p: &mut PatchState, id: CableId, from: PortRef, to: PortRef) {
    let old = p.cables.iter().filter(|(_, c)| c.to == to);
    let old = old.map(|(&id, _)| id).collect();
    disconnect(p, old);
    p.cables.insert(id, cable(from, to));
}

/// Moves the routes into `key` of module `r` to the `to` param of module `id`.
fn move_routes(
    p: &mut PatchState,
    (r, key): (ModuleId, &str),
    (id, to): (ModuleId, &str),
    scale: impl Fn(&mut CableState),
) {
    let from = param(r, key);
    for c in p.cables.values_mut().filter(|c| c.to == from) {
        scale(c);
        c.to = param(id, to);
    }
}

/// The slots of each kit, by id. A slot cabled to two kits is in the one with the lower id.
pub fn members(doc: &PatchState) -> BTreeMap<ModuleId, BTreeSet<ModuleId>> {
    let mut by_slot: BTreeMap<ModuleId, ModuleId> = BTreeMap::new();
    for (s, k) in doc.cables.values().filter_map(|c| membership(doc, c)) {
        by_slot.entry(s).and_modify(|x| *x = k.min(*x)).or_insert(k);
    }
    let mut kits: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for (s, k) in by_slot {
        kits.entry(k).or_default().insert(s);
    }
    kits
}

/// The slot and the kit a cable from a slot's `out` to a kit's `slots` ties together.
fn membership(doc: &PatchState, c: &CableState) -> Option<(ModuleId, ModuleId)> {
    let is = |id: &ModuleId, kind: &str| doc.modules.get(id).is_some_and(|m| m.kind == kind);
    match (&c.from, &c.to) {
        (PortRef::Module { id: s, port: a }, PortRef::Module { id: k, port: b }) => {
            (a == "out" && b == "slots" && is(s, SLOT_KIND) && is(k, KIT_KIND)).then_some((*s, *k))
        }
        _ => None,
    }
}

/// The hit slot `s` of `doc` plays, `None` when it is empty, missing or not a hit.
fn hit(doc: &PatchState, linker: &Linker, s: ModuleId) -> Option<Arc<Linked>> {
    linked(doc, linker, s, true).filter(|l| l.hit)
}

/// Whether kit `k` of `doc`, a piece or a drum kit preset, has a slot that plays.
pub(crate) fn plays(doc: &PatchState, linker: &Linker, k: ModuleId) -> bool {
    members(doc)
        .get(&k)
        .is_some_and(|slots| slots.iter().any(|&s| hit(doc, linker, s).is_some()))
}

/// Replaces every kit of `out`, a document with its parts expanded, by the hits of its slots.
/// `keys` as in [`crate::sound_ref::expand_for`]: a part's kit goes by the part's id. `fits` is
/// that of the document before the parts were expanded. Without a kit or slot nothing changes.
pub(crate) fn expand_kits(
    out: &mut PatchState,
    linker: &Linker,
    keys: Option<ModuleId>,
    fits: bool,
) {
    let is_stub = |m: &ModuleState| m.kind == KIT_KIND || m.kind == SLOT_KIND;
    if !out.modules.values().any(is_stub) {
        return;
    }
    let doc = &out.clone();
    let stub = |id: &ModuleId| doc.modules.get(id).is_some_and(is_stub);
    let ties = doc.cables.iter();
    let ties = ties.filter(|(_, c)| membership(doc, c).is_some());
    disconnect(out, ties.map(|(&id, _)| id).collect());
    for (k, slots) in members(doc) {
        if fits && in_range(k) {
            let keyed = keys.is_none_or(|x| x == part_of(k).unwrap_or(k));
            expand_kit(out, doc, linker, k, &slots, keyed);
        }
    }
    let routes = out
        .cables
        .iter()
        .filter(|(_, c)| matches!(&c.to, PortRef::Param { id, .. } if stub(id)))
        .map(|(&id, _)| id)
        .collect();
    disconnect(out, routes);
}

fn expand_kit(
    out: &mut PatchState,
    doc: &PatchState,
    linker: &Linker,
    k: ModuleId,
    slots: &BTreeSet<ModuleId>,
    keyed: bool,
) {
    let kit = &doc.modules[&k];
    let own_gate = |out: &PatchState, s| cabled(out, s, "gate") || cabled(out, s, "open");
    let listen = keyed
        && !NOTE_JACKS.iter().any(|(j, _)| cabled(out, k, j))
        && !slots.iter().any(|&s| own_gate(out, s));
    let on = |s: &ModuleId, name| stored(&doc.modules[s], name) >= 0.5;
    let soloed = slots.iter().any(|s| on(s, "solo"));
    let playing: Vec<(ModuleId, Arc<Linked>)> = slots
        .iter()
        .filter_map(|&s| Some((s, hit(doc, linker, s)?)))
        .take(KIT_SLOTS)
        .collect();
    if playing.is_empty() {
        return;
    }
    let groups: Vec<f32> = playing
        .iter()
        .map(|(s, _)| stored(&doc.modules[s], "choke").round())
        .collect();
    let gain = namespaced(k, KIT_GAIN);
    let relays: Vec<(&str, u64)> = NOTE_JACKS
        .into_iter()
        .filter(|(j, _)| cabled(out, k, "gate") && (*j != "velocity" || cabled(out, k, j)))
        .collect();

    // The pad of the slot before.
    let mut before: Option<ModuleId> = None;
    let mut strips = Vec::new();
    for (i, (s, l)) in playing.iter().enumerate() {
        let (s, sm) = (*s, &doc.modules[s]);
        let ns = |inner: u64| namespaced(s, inner);
        let pad = l.state.modules.iter().find(|(_, m)| m.kind == PAD_KIND);
        let pad = ns(*pad.expect("a hit has a pad").0);
        let strip = ns(STRIP);
        let fed: Vec<_> = relays
            .iter()
            .filter(|(j, _)| !own_gate(out, s) && !cabled(out, s, j))
            .collect();

        let rivals = (0..groups.len()).filter(|&j| j != i && groups[i] > 0.0);
        let choked_by = rivals
            .filter(|&j| groups[j] == groups[i])
            .fold(0u32, |mask, j| mask | 1 << j);
        let mute = on(&s, "mute") || (soloed && !on(&s, "solo"));
        let strip_params = [
            ("index", i as f32),
            ("choked_by", choked_by as f32),
            ("mute", f32::from(mute)),
            ("pan", stored(sm, "pan")),
        ];
        let strip_module = module(KIT_STRIP_INFO.kind, sm, &strip_params);
        out.modules.insert(strip, strip_module);

        for c in out.cables.values_mut() {
            if c.from == jack(s, "out") {
                c.from = jack(strip, "out");
            }
            for port in ["gate", "open", "velocity", "accent"] {
                if c.to == jack(s, port) {
                    c.to = jack(pad, port);
                }
            }
        }
        move_routes(out, (s, "pan"), (strip, "pan"), |_| ());
        move_routes(out, (s, "transpose"), (pad, "tune"), |_| ());
        // `expand_one` takes a route into `level_db` as one into an `out`.
        let level = slot_param("level_db");
        move_routes(out, (s, "level_db"), (s, "level_db"), |c| {
            rescale(c, level, &OUT_INFO.params[0])
        });
        let to_strip = cable(jack(s, "out"), jack(strip, "in"));
        out.cables.insert(strip, to_strip);

        let mut slot = sm.clone();
        // The strip pans, and a slot has no FX mode: that could leave the pad out.
        slot.params.remove("pan");
        slot.params.remove(DRY);
        slot.params
            .insert("level_db".into(), stored(sm, "level_db"));
        expand_one(out, s, &slot, l, false);

        let params = &mut out.modules.get_mut(&pad).expect("the copied pad").params;
        let own_tune = params.get("tune").copied().unwrap_or(0.0);
        let tune = slot_param("transpose");
        let tuned = (own_tune + stored(sm, "transpose")).clamp(tune.min, tune.max);
        for (name, v) in [
            ("note", stored(sm, "note")),
            ("pedal", stored(sm, "pedal_note")),
            ("open", stored(sm, "open_note")),
            ("listen", f32::from(listen)),
            ("tune", tuned),
            ("velocity", stored(sm, "velocity")),
            ("index", i as f32),
        ] {
            params.insert(name.into(), v);
        }

        for &&(j, relay) in &fed {
            let from = jack(namespaced(k, relay), "out");
            feed(out, ns(relay), from, jack(pad, j));
        }
        if let Some(pad_before) = before {
            feed(
                out,
                ns(PAD_MASK),
                jack(pad_before, "mask"),
                jack(pad, "mask"),
            );
        }
        before = Some(pad);
        strips.push((s, strip));
    }

    let last_pad = before.expect("a slot plays");
    let mut last_sum: Option<ModuleId> = None;
    for pair in strips.chunks(2) {
        let sum = namespaced(pair[0].0, SUM);
        out.modules.insert(sum, module(KIT_SUM_INFO.kind, kit, &[]));
        if let Some(sum_before) = last_sum {
            feed(out, sum, jack(sum_before, "out"), jack(sum, "bus"));
        }
        for (&(s, strip), port) in pair.iter().zip(["a", "b"]) {
            let id = namespaced(s, STRIP_MASK);
            feed(out, id, jack(last_pad, "mask"), jack(strip, "mask"));
            feed(out, namespaced(s, BUS), jack(strip, "bus"), jack(sum, port));
        }
        last_sum = Some(sum);
    }
    let last_sum = last_sum.expect("a slot plays");
    let level = [("gain_db", stored(kit, "level_db"))];
    out.modules.insert(gain, module("gain", kit, &level));
    let to_gain = cable(jack(last_sum, "out"), jack(gain, "in"));
    out.cables.insert(gain, to_gain);
    move_routes(out, (k, "level_db"), (gain, "gain_db"), |c| {
        rescale(c, slot_param("level_db"), &GAIN_INFO.params[0])
    });
    for &(_, relay) in &relays {
        let kind = match relay {
            PITCH => SOUND_PITCH_INFO.kind,
            _ => "attenuverter",
        };
        let id = namespaced(k, relay);
        out.modules.insert(id, module(kind, kit, &[]));
    }
    for c in out.cables.values_mut() {
        if c.from == jack(k, "out") {
            c.from = jack(gain, "out");
        }
        for (j, relay) in &relays {
            if c.to == jack(k, j) {
                c.to = jack(namespaced(k, *relay), "in");
            }
        }
    }
}
