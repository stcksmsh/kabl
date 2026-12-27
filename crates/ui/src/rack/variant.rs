//! Rack legibility spike: alternative arrangements of the top-level rack, chosen with
//! `KABL_RACK_VARIANT`. View-only: a variant rewrites the stored positions of a throwaway copy
//! of the patch before it is laid out, so members, cables, params and the sound never change.
//!
//! - `a` (flow): rows follow signal flow; sources first, each stage on the row below the one
//!   that feeds it, ordered within a row by where its inputs sit.
//! - `b` (typed): today's order; cables coloured by the source port's signal type and CV
//!   cables drawn thinner (see `lib.rs`).
//! - `c` (short): today's reading order, wrapped into shorter rows.

use std::collections::{BTreeMap, BTreeSet};

use kabl_core::{CompositeId, ModuleId, PatchState};

use super::{row_y, Layout, RACK_X};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RackVariant {
    #[default]
    Today,
    Flow,
    Typed,
    Short,
}

impl RackVariant {
    pub const ALL: [RackVariant; 4] = [Self::Today, Self::Flow, Self::Typed, Self::Short];

    pub fn from_env() -> Self {
        Self::parse(&std::env::var("KABL_RACK_VARIANT").unwrap_or_default())
    }

    pub fn parse(s: &str) -> Self {
        match s.trim() {
            "a" => Self::Flow,
            "b" => Self::Typed,
            "c" => Self::Short,
            _ => Self::Today,
        }
    }

    pub fn letter(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::Flow => "a",
            Self::Typed => "b",
            Self::Short => "c",
        }
    }
}

/// Widest row the flow variant packs before it wraps.
const FLOW_WRAP: f32 = 1600.0;
/// Widest row the short variant packs before it wraps.
const SHORT_WRAP: f32 = 920.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Item {
    M(ModuleId),
    C(CompositeId),
}

/// A copy of `p` with the top-level rack rearranged for `v`, or `None` when `v` keeps today's
/// arrangement. `lay` is today's layout of `p`, used for widths and reading order.
pub fn reorder(p: &PatchState, v: RackVariant, lay: &Layout) -> Option<PatchState> {
    if !matches!(v, RackVariant::Flow | RackVariant::Short) {
        return None;
    }
    let mut items: Vec<(Item, f32, f32, f32)> = lay
        .mods
        .iter()
        .map(|m| (Item::M(m.id), m.rect.min.y, m.rect.min.x, m.rect.width()))
        .chain(
            lay.faces
                .iter()
                .map(|(&c, r)| (Item::C(c), r.min.y, r.min.x, r.width())),
        )
        .collect();
    items.sort_by(|a, b| (a.1, a.2, a.0).partial_cmp(&(b.1, b.2, b.0)).unwrap());
    let width: BTreeMap<Item, f32> = items.iter().map(|i| (i.0, i.3)).collect();
    let order: Vec<Item> = items.iter().map(|i| i.0).collect();
    let rows = match v {
        RackVariant::Short => wrap(&order, &width, SHORT_WRAP),
        _ => flow_rows(p, &order, &width),
    };
    let mut q = p.clone();
    for (r, row) in rows.iter().enumerate() {
        for &it in row {
            let pos = match it {
                Item::M(id) => q.modules.get_mut(&id).map(|m| &mut m.pos),
                Item::C(id) => q.composites.get_mut(&id).map(|c| &mut c.pos),
            };
            if let Some(pos) = pos {
                pos.x = 0.0;
                pos.y = row_y(r);
            }
        }
    }
    Some(q)
}

fn wrap(order: &[Item], width: &BTreeMap<Item, f32>, max: f32) -> Vec<Vec<Item>> {
    let mut rows: Vec<Vec<Item>> = Vec::new();
    let mut x = RACK_X;
    for &it in order {
        let w = width[&it];
        match rows.last_mut() {
            Some(row) if x + w <= max || row.is_empty() => row.push(it),
            _ => {
                rows.push(vec![it]);
                x = RACK_X;
            }
        }
        x += w;
    }
    rows
}

/// Top-level edges: which rack item feeds which, through any cable between their leaves.
fn edges(p: &PatchState, order: &[Item]) -> BTreeSet<(Item, Item)> {
    let mut of: BTreeMap<ModuleId, Item> = BTreeMap::new();
    for &it in order {
        match it {
            Item::M(id) => {
                of.insert(id, it);
            }
            Item::C(c) => {
                for m in kabl_core::composite::leaves(p, c) {
                    of.insert(m, it);
                }
            }
        }
    }
    let side = |r: &kabl_core::PortRef| {
        kabl_core::composite::owner(p, r).and_then(|m| of.get(&m).copied())
    };
    p.cables
        .values()
        .filter_map(|c| Some((side(&c.from)?, side(&c.to)?)))
        .filter(|(a, b)| a != b)
        .collect()
}

fn flow_rows(p: &PatchState, order: &[Item], width: &BTreeMap<Item, f32>) -> Vec<Vec<Item>> {
    let rank: BTreeMap<Item, usize> = order.iter().enumerate().map(|(i, &it)| (it, i)).collect();
    // Back edges (against today's reading order) are dropped so the rest is acyclic.
    let fwd: Vec<(Item, Item)> = edges(p, order)
        .into_iter()
        .filter(|(a, b)| rank[a] < rank[b])
        .collect();
    let mut layer: BTreeMap<Item, usize> = order.iter().map(|&it| (it, 0)).collect();
    for &it in order {
        let l = fwd
            .iter()
            .filter(|e| e.1 == it)
            .map(|e| layer[&e.0] + 1)
            .max()
            .unwrap_or(0);
        layer.insert(it, l);
    }
    // A pure source sits just above the first stage it feeds.
    for &it in order {
        if fwd.iter().any(|e| e.1 == it) {
            continue;
        }
        if let Some(m) = fwd.iter().filter(|e| e.0 == it).map(|e| layer[&e.1]).min() {
            layer.insert(it, m.saturating_sub(1));
        }
    }
    let depth = layer.values().copied().max().unwrap_or(0);
    let mut rows: Vec<Vec<Item>> = Vec::new();
    let mut x_of: BTreeMap<Item, f32> = BTreeMap::new();
    for l in 0..=depth {
        let mut these: Vec<Item> = order.iter().copied().filter(|i| layer[i] == l).collect();
        let bary = |it: &Item| {
            let up: Vec<f32> = fwd
                .iter()
                .filter(|e| e.1 == *it)
                .filter_map(|e| x_of.get(&e.0).copied())
                .collect();
            if up.is_empty() {
                f32::MAX
            } else {
                up.iter().sum::<f32>() / up.len() as f32
            }
        };
        these.sort_by(|a, b| (bary(a), rank[a]).partial_cmp(&(bary(b), rank[b])).unwrap());
        let mut x = RACK_X;
        let mut row: Vec<Item> = Vec::new();
        for it in these {
            let w = width[&it];
            if !row.is_empty() && x + w > FLOW_WRAP {
                rows.push(std::mem::take(&mut row));
                x = RACK_X;
            }
            x_of.insert(it, x + w / 2.0);
            row.push(it);
            x += w;
        }
        if !row.is_empty() {
            rows.push(row);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{rack_editor, UiState};

    fn gantry() -> PatchState {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/gantry");
        crate::editor::PatchEditor::from_log(kabl_core::load(&dir).expect("load gantry"))
            .state()
            .clone()
    }

    #[test]
    fn today_and_typed_keep_master_positions() {
        let p = gantry();
        let view = UiState::default();
        let lay = rack_editor::layout(&p, &view);
        assert!(reorder(&p, RackVariant::Today, &lay).is_none());
        assert!(reorder(&p, RackVariant::Typed, &lay).is_none());
    }

    #[test]
    fn reorders_change_only_positions() {
        let p = gantry();
        let view = UiState::default();
        let lay = rack_editor::layout(&p, &view);
        for v in [RackVariant::Flow, RackVariant::Short] {
            let mut q = reorder(&p, v, &lay).expect("variant reorders");
            assert_ne!(q, p, "{v:?} should move something");
            for (id, m) in q.modules.iter_mut() {
                m.pos = p.modules[id].pos;
            }
            for (id, c) in q.composites.iter_mut() {
                c.pos = p.composites[id].pos;
            }
            assert_eq!(q, p, "{v:?} changed more than positions");
        }
    }
}
