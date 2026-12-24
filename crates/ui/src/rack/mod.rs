//! Rack geometry: where every module, control and jack sits, in world units (panel pixels at
//! 100 % zoom; 1u = 30 px, panel height 340). Drawing and hit-testing both read this, so what is
//! drawn is what is hit. Pure: no painting and no egui input, so it is tested headlessly.
//!
//! Stored module positions (`ModuleState.pos`) say which row a module is in and where it wants
//! to be along it. The layout packs each row left to right from those wishes, never overlapping:
//! a module starts at its stored x or at the previous module's right edge, whichever is further
//! right. Expansion (push) only widens a module here, so collapsing it gives back exactly the
//! stored arrangement; nothing about expansion is ever written to the patch.

use std::collections::BTreeSet;

mod amp;
mod env;
mod filter;
mod fx;
mod osc;
mod timing;
mod util;

pub use osc::fm6_blocks;
use osc::fm6_face;
use timing::midi_in_face;

use egui::{pos2, vec2, Pos2, Rect};
use kabl_core::sound_ref::{KIT_KIND, SLOT_KIND};
use kabl_core::{ModuleId, ModuleState, PatchState};
use kabl_modules::builtins::seq;
use kabl_modules::skin::{ControlKind, ModuleSkin};
use kabl_modules::{registry, ModuleInfo, ParamInfo, PortDirection, PortInfo, Taper};

use crate::kit_card::Rows;

pub const UNIT: f32 = 30.0;
pub const PANEL_H: f32 = 340.0;
pub const ROW_Y0: f32 = 10.0;
pub const ROW_PITCH: f32 = 370.0;
pub const RACK_X: f32 = 24.0;
pub const R_LARGE: f32 = 22.0;
pub const R_SMALL: f32 = 17.0;
pub const JACK_R: f32 = 13.0;
/// Output jack row (PLAN section 4): the port tray's bottom row, on the output plate.
pub const JACK_Y: f32 = 316.0;
/// The input row of a two-row tray.
pub const IN_ROW_Y: f32 = 272.0;
const DISPLAY_TOP: f32 = 52.0;
const DISPLAY_H: f32 = 64.0;
/// Control zone (PLAN section 4): below the well when there is one, to the tray.
const ZONE_TOP_WELL: f32 = 124.0;
const ZONE_TOP: f32 = 52.0;
const ZONE_BOTTOM: f32 = 236.0;
const ZONE_BOTTOM_WIDE: f32 = 278.0;
const ROW_GAP: f32 = 8.0;
const SEL_H: f32 = 20.0;
/// Faces at least this wide get a single-row tray.
const WIDE_FROM: f32 = 480.0;
const TRAY_TOP: f32 = 240.0;
const TRAY_TOP_WIDE: f32 = 282.0;
/// PLAN says 288; 285 lets a held 9.5 px label sit inside the plate at the compact tier.
const PLATE_TOP: f32 = 285.0;
const TRAY_BOTTOM: f32 = 330.0;
pub(crate) const SIDE: f32 = 12.0;
/// Knob radius by the number of knobs in the row: 1-2 large, 3 medium, 4 and more small.
const KNOB_L: f32 = 24.0;
const KNOB_M: f32 = 20.0;
const KNOB_S: f32 = 16.0;

/// Whether the jacks sit in one row. Shape's three do, to give the height to its line.
fn one_row(kind: &str, fw: f32) -> bool {
    fw >= WIDE_FROM || kind == "shape"
}

fn knob_r(n: usize) -> f32 {
    match n {
        0..=2 => KNOB_L,
        3 => KNOB_M,
        _ => KNOB_S,
    }
}

/// Screen px from a knob centre to its label (above) or value (below): the design offset
/// `r + 12` scaled, but never closer to the ring than 1.5 px plus half the text, because held
/// compact text does not shrink with the zoom `z`. `text_h` is the text height in screen px.
pub fn knob_text_dy(r: f32, z: f32, text_h: f32) -> f32 {
    ((r + 12.0) * z).max((r + 4.8) * z + 1.6 + text_h / 2.0)
}

/// Nut radius of a drawn jack (PLAN section 4); `JACK_R` is its larger hit radius.
pub const JACK_NUT: f32 = 11.0;

/// Narrowest jack pitch on a macro module: more than two pick radii (`JACK_R * 1.4`).
const MACRO_PITCH: f32 = 38.0;

/// Screen px from a jack centre up to its label centre, for text `text_h` px high at zoom `z`:
/// 22 design px scaled, never closer than 1.5 px above the nut.
pub fn jack_text_dy(z: f32, text_h: f32) -> f32 {
    (22.0 * z).max(JACK_NUT * z + 1.6 + text_h / 2.0)
}

/// Height of a knob cell: label, ring, value.
fn cell_h(r: f32) -> f32 {
    2.0 * r + 34.0
}

/// Stored-param prefix for the per-instance face choice: `face.<param>` = 1 on the face, 0 off
/// it, absent = the module's default. Presentation metadata in the patch; the compiler only reads
/// declared param names, so it never sees these.
pub const FACE_PREFIX: &str = "face.";
/// Stored-param prefix for a control's rank in the user's face order: `face.order.<param>`.
pub const FACE_ORDER_PREFIX: &str = "face.order.";

/// Stored params that are presentation or control metadata, never audio: faces, performance
/// pins (`pin.*`), MIDI CC mappings (`cc.*`) and a sequencer's launch settings (`launch.*`).
/// Editing them never rebuilds the graph.
pub fn is_presentation(param: &str) -> bool {
    param.starts_with(FACE_PREFIX)
        || param.starts_with(crate::perform::PIN_PREFIX)
        || param.starts_with(crate::perform::CC_PREFIX)
        || param.starts_with("launch.")
        || param.starts_with("cue")
        || param.starts_with(crate::perform::BTN_PREFIX)
}

pub fn face_key(param: &str) -> String {
    format!("{FACE_PREFIX}{param}")
}

/// The name a param's face choice is stored under: a sequencer bank param shares its bank-A
/// slot's choice (`c.v2` → `v2`), so every bank shows the same face.
pub fn face_name<'a>(info: &ModuleInfo, name: &'a str) -> &'a str {
    if info.kind == "seq" {
        seq::slot_name(name)
    } else {
        name
    }
}

/// Controls a family's face (PLAN section 4, R1) shows although the module lists them as
/// advanced. Presentation only: the module and saved racks are untouched, and a stored face
/// choice still wins.
fn on_face_by_default(kind: &str, param: &str) -> bool {
    osc::on_face(kind, param)
        || filter::on_face(kind, param)
        || env::on_face(kind, param)
        || timing::on_face(kind, param)
}

/// Selectors a family draws in the header cluster instead of the control zone.
fn in_header(kind: &str, param: &str) -> bool {
    env::in_header(kind, param)
}

/// A family's own knob radius for `param`, else the one the row count gives.
fn knob_override(kind: &str, param: &str) -> Option<f32> {
    osc::knob_size(kind, param)
        .or_else(|| filter::knob_size(kind, param))
        .or_else(|| env::knob_size(kind, param))
}

/// Which of `info.params` are on the face: the user's choice where stored, else the default.
pub fn primary_set(m: &ModuleState, info: &ModuleInfo) -> Vec<bool> {
    info.params
        .iter()
        .map(|p| {
            let name = face_name(info, p.name);
            match m.params.get(&face_key(name)) {
                Some(&v) => v >= 0.5,
                None => !info.advanced.contains(&name) || on_face_by_default(info.kind, name),
            }
        })
        .collect()
}

/// Whether param `name` of a module is drawn at all: a sequencer shows its module-wide params
/// and the edit bank's; every other module everything.
pub fn visible(info: &ModuleInfo, name: &str, edit_bank: usize) -> bool {
    visible_page(info, name, edit_bank, 0)
}

/// `visible`, with a sequencer showing only the steps of its face's `page` (8 steps each).
pub fn visible_page(info: &ModuleInfo, name: &str, edit_bank: usize, page: usize) -> bool {
    match info.kind {
        "seq" => {
            seq::bank_of(name).is_none_or(|(b, _)| b == edit_bank)
                && seq::step_of(name).is_none_or(|(_, n)| (n - 1) / 8 == page)
        }
        // The grid face edits every param itself.
        "drum.grid" => false,
        _ => true,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Geo {
    Knob { c: Pos2, r: f32 },
    Select { rect: Rect },
}

impl Geo {
    pub fn label_pos(&self) -> Pos2 {
        match *self {
            Geo::Knob { c, r } => c - vec2(0.0, r + 12.0),
            Geo::Select { rect } => pos2(rect.center().x, rect.top() - 13.0),
        }
    }
    pub fn value_pos(&self) -> Pos2 {
        match *self {
            Geo::Knob { c, r } => c + vec2(0.0, r + 12.0),
            Geo::Select { rect } => rect.center(),
        }
    }
    /// Everything this control draws: label, knob or selector, value.
    pub fn bounds(&self) -> Rect {
        match *self {
            Geo::Knob { c, r } => {
                Rect::from_min_max(c - vec2(r + 6.0, r + 17.0), c + vec2(r + 6.0, r + 17.0))
            }
            Geo::Select { rect } => rect,
        }
    }
    /// Pin toggle (choose mode), right of the label.
    pub fn pin_rect(&self, label: &str) -> Rect {
        let dx = label.chars().count() as f32 * 3.6 + 16.0;
        Rect::from_center_size(self.label_pos() + vec2(dx, 0.0), vec2(18.0, 18.0))
    }
}

#[derive(Debug, Clone)]
pub struct Ctl {
    pub param: &'static ParamInfo,
    pub primary: bool,
    pub geo: Geo,
}

#[derive(Debug, Clone)]
pub struct Jack {
    pub port: &'static PortInfo,
    pub c: Pos2,
    pub label_right: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Decor {
    None,
    Keys(Rect),
    /// A live display: the module kind says what it draws.
    Display(Rect),
    /// The clock's Run/Stop and Restart buttons.
    Transport(Rect),
    /// The sequencer's header strip: EDIT tabs on the left, PLAY buttons on the right.
    Banks(Rect),
    /// The FM voice's six operator blocks, side by side.
    Operators(Rect),
    /// The cue buttons (two rows of four) and Cancel.
    Cues(Rect),
    /// The drum grid's step editor.
    Grid(Rect),
    /// A part's card: its Sound's pins and named macros (`part_card`).
    Part(Rect),
    /// A drum kit's rows, or what a slot without a kit says (`kit_card`).
    Kit(Rect),
}

#[derive(Debug, Clone)]
pub struct Placed {
    pub id: ModuleId,
    pub info: &'static ModuleInfo,
    /// Face plus, when pushing, the advanced area: the room this module takes in its row.
    pub rect: Rect,
    pub face: Rect,
    pub adv: Option<Rect>,
    /// The advanced area floats over the neighbours instead of pushing them.
    pub overlay: bool,
    pub ctls: Vec<Ctl>,
    /// Params with no visible control right now (collapsed off the face).
    pub hidden: Vec<&'static ParamInfo>,
    pub jacks: Vec<Jack>,
    /// `+N` / `Less`; absent when the module has nothing off its face.
    pub toggle: Option<Rect>,
    /// `Done` while choosing primary controls.
    pub done: Option<Rect>,
    /// Output plate behind the output jacks.
    pub plate: Option<Rect>,
    /// The port tray the jacks sit in (two rows on narrow faces, one on wide ones).
    pub tray: Option<Rect>,
    pub decor: Decor,
    pub skin: Option<&'static ModuleSkin>,
    pub row: usize,
    /// A kit's slots as rows of its card, in id order; empty for every other kind.
    pub slots: Vec<Placed>,
}

impl Placed {
    pub fn ctl(&self, param: &str) -> Option<&Ctl> {
        self.ctls.iter().find(|c| c.param.name == param)
    }
    /// Width a value readout under knob `c` can use: the distance to the nearest knob in
    /// the same row, at most a knob pitch.
    pub fn slot_width(&self, c: &Ctl) -> f32 {
        let Geo::Knob { c: at, .. } = c.geo else {
            return 76.0;
        };
        self.ctls
            .iter()
            .filter(|o| o.param.name != c.param.name)
            .filter_map(|o| match o.geo {
                Geo::Knob { c: p, .. } if (p.y - at.y).abs() < 24.0 => Some((p.x - at.x).abs()),
                _ => None,
            })
            .fold(76.0, f32::min)
    }

    /// Width a label centred over jack `j` can use: the distance to the nearest jack in the
    /// same row, at most a knob pitch.
    pub fn jack_room(&self, j: &Jack) -> f32 {
        self.jacks
            .iter()
            .filter(|o| o.c != j.c && (o.c.y - j.c.y).abs() < 1.0)
            .map(|o| (o.c.x - j.c.x).abs())
            .fold(76.0, f32::min)
    }

    pub fn jack(&self, port: &str, dir: PortDirection) -> Option<&Jack> {
        self.jacks
            .iter()
            .find(|j| j.port.name == port && j.port.direction == dir)
    }
    /// Face and advanced area together, whether pushing or floating.
    pub fn full(&self) -> Rect {
        self.adv.map_or(self.rect, |a| self.rect.union(a))
    }
    pub(crate) fn translate(&mut self, d: egui::Vec2) {
        self.rect = self.rect.translate(d);
        self.face = self.face.translate(d);
        self.adv = self.adv.map(|r| r.translate(d));
        for c in &mut self.ctls {
            c.geo = match c.geo {
                Geo::Knob { c, r } => Geo::Knob { c: c + d, r },
                Geo::Select { rect } => Geo::Select {
                    rect: rect.translate(d),
                },
            };
        }
        for j in &mut self.jacks {
            j.c += d;
        }
        self.toggle = self.toggle.map(|r| r.translate(d));
        self.done = self.done.map(|r| r.translate(d));
        self.plate = self.plate.map(|r| r.translate(d));
        self.tray = self.tray.map(|r| r.translate(d));
        self.decor = match self.decor {
            Decor::None => Decor::None,
            Decor::Keys(r) => Decor::Keys(r.translate(d)),
            Decor::Display(r) => Decor::Display(r.translate(d)),
            Decor::Transport(r) => Decor::Transport(r.translate(d)),
            Decor::Banks(r) => Decor::Banks(r.translate(d)),
            Decor::Cues(r) => Decor::Cues(r.translate(d)),
            Decor::Grid(r) => Decor::Grid(r.translate(d)),
            Decor::Part(r) => Decor::Part(r.translate(d)),
            Decor::Kit(r) => Decor::Kit(r.translate(d)),
            Decor::Operators(r) => Decor::Operators(r.translate(d)),
        };
        for s in &mut self.slots {
            s.translate(d);
        }
    }
}

/// View state that decides geometry. None of it is patch data or undoable.
#[derive(Default)]
pub struct View<'a> {
    pub expanded: Option<&'a BTreeSet<ModuleId>>,
    pub float: bool,
    pub skins: bool,
    /// Module in choose mode and its pending face choice (aligned with `info.params`).
    pub choose: Option<(ModuleId, &'a [bool])>,
    /// Module being dragged and its live world position.
    pub moving: Option<(ModuleId, kabl_core::Vec2)>,
    /// Each sequencer's edit bank; absent = A.
    pub edit_banks: Option<&'a std::collections::HashMap<ModuleId, usize>>,
    /// Each sequencer's step page (0..4); absent = first.
    pub edit_pages: Option<&'a std::collections::HashMap<ModuleId, usize>>,
    /// Kits whose rows show their velocity and accent jacks.
    pub kit_levels: Option<&'a BTreeSet<ModuleId>>,
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub faces: std::collections::BTreeMap<kabl_core::CompositeId, Rect>,
    pub mods: Vec<Placed>,
    pub bounds: Rect,
    pub rows: usize,
}

impl Layout {
    /// The card of module `id`, or the row of a slot in its kit's card.
    pub fn get(&self, id: ModuleId) -> Option<&Placed> {
        let mut rows = self.mods.iter().flat_map(|m| &m.slots);
        let card = self.mods.iter().find(|m| m.id == id);
        card.or_else(|| rows.find(|s| s.id == id))
    }
}

pub fn row_of(y: f32) -> usize {
    ((y - ROW_Y0) / ROW_PITCH).round().max(0.0) as usize
}

pub fn row_y(row: usize) -> f32 {
    ROW_Y0 + row as f32 * ROW_PITCH
}

/// Stored position for a module dropped with its top-left at world `p`: nearest row, whole
/// units along it.
pub fn snap(p: Pos2) -> kabl_core::Vec2 {
    kabl_core::Vec2 {
        x: ((p.x / UNIT).round() * UNIT).max(RACK_X),
        y: row_y(row_of(p.y)),
    }
}

/// The sequencer's face on step page `page`: each face step control of steps 1..8 moves to the
/// same position of the page's steps, so a page reuses the first page's slots and choices.
fn paged_primary(info: &ModuleInfo, mut primary: Vec<bool>, page: usize) -> Vec<bool> {
    let base = primary.clone();
    for (i, p) in info.params.iter().enumerate() {
        let Some((kind, n)) = seq::step_of(p.name) else {
            continue;
        };
        primary[i] = (n - 1) / 8 == page && {
            let prefix = p.name.split_once('.').map_or("", |(b, _)| b);
            let dot = if prefix.is_empty() { "" } else { "." };
            let old = format!("{prefix}{dot}{kind}{}", n - 8 * page);
            info.params
                .iter()
                .position(|q| q.name == old)
                .is_some_and(|j| base[j])
        };
    }
    primary
}

/// The short label a face draws for `param` of `kind` when its family has one, else `None`
/// (callers fall back to the full label). Full names stay in the inspector and tooltips.
pub fn short_name(kind: &str, param: &str) -> Option<&'static str> {
    osc::short_name(kind, param)
        .or_else(|| filter::short_name(kind, param))
        .or_else(|| env::short_name(kind, param))
        .or_else(|| fx::short_name(kind, param))
        .or_else(|| amp::short_name(kind, param))
        .or_else(|| util::short_name(kind, param))
}

pub fn layout(state: &PatchState, v: &View) -> Layout {
    let mut placed: Vec<(usize, f32, Placed)> = Vec::new();
    let kits = kabl_engine::sound_ref::members(state);
    let in_kit: BTreeSet<ModuleId> = kits.values().flatten().copied().collect();
    for (&id, m) in &state.modules {
        // A slot is a row of its kit's card.
        if in_kit.contains(&id) {
            continue;
        }
        let Some(info) = registry::info_for(&m.kind) else {
            continue;
        };
        let page = v.edit_pages.and_then(|b| b.get(&id)).copied().unwrap_or(0);
        let primary = match v.choose {
            Some((cid, set)) if cid == id => set.to_vec(),
            _ if info.kind == "seq" && page > 0 => paged_primary(info, primary_set(m, info), page),
            _ => primary_set(m, info),
        };
        let choosing = v.choose.is_some_and(|(cid, _)| cid == id);
        let expanded = choosing || v.expanded.is_some_and(|e| e.contains(&id));
        let skin = info.skin.filter(|_| v.skins);
        let bank = v.edit_banks.and_then(|b| b.get(&id)).copied().unwrap_or(0);
        let shown: Vec<bool> = info
            .params
            .iter()
            .map(|p| visible_page(info, p.name, bank, page))
            .collect();
        let wired: Vec<&str> = state
            .cables
            .values()
            .filter_map(|c| match &c.from {
                kabl_core::PortRef::Module { id: from, port } if *from == id => Some(port.as_str()),
                _ => None,
            })
            .collect();
        let rows = (m.kind == KIT_KIND).then(|| {
            let levels = v.kit_levels.is_some_and(|k| k.contains(&id));
            Rows::of(state, kits.get(&id), levels)
        });
        // A part's card is as wide as its knobs need, a kit's as its rows need.
        let panel = if m.kind == kabl_core::sound_ref::SOUND_KIND {
            Some(Panel::Part(crate::part_card::count(state, id)))
        } else if let Some(rows) = &rows {
            Some(Panel::Kit(rows.width()))
        } else {
            skin.map(Panel::Skin)
        };
        let mut pl = place_local(info, &primary, &shown, &wired, expanded, choosing, panel);
        pl.id = id;
        if let (Some(rows), Decor::Kit(r)) = (rows, pl.decor) {
            pl.slots = rows.place(r);
        }
        let order = control_order(m, info);
        // Reassign existing same-kind face slots; no parameter identity or jack position changes.
        for stepped in [false, true] {
            let slots: Vec<_> = pl
                .ctls
                .iter()
                .filter(|c| c.primary && (c.param.taper == Taper::Stepped) == stepped)
                .map(|c| c.geo)
                .collect();
            let mut ordered: Vec<_> = pl
                .ctls
                .iter_mut()
                .filter(|c| c.primary && (c.param.taper == Taper::Stepped) == stepped)
                .collect();
            ordered.sort_by_key(|c| {
                order
                    .iter()
                    .position(|&i| info.params[i].name == c.param.name)
                    .unwrap_or(usize::MAX)
            });
            for (c, geo) in ordered.into_iter().zip(slots) {
                c.geo = geo;
            }
        }
        if v.float && pl.adv.is_some() && !choosing {
            pl.overlay = true;
            pl.rect = pl.face;
        }
        let pos = match v.moving {
            Some((mid, p)) if mid == id => p,
            _ => m.pos,
        };
        pl.row = row_of(pos.y);
        placed.push((pl.row, (pos.x / UNIT).round() * UNIT, pl));
    }
    placed.sort_by(|a, b| {
        (a.0, a.1, a.2.id)
            .partial_cmp(&(b.0, b.1, b.2.id))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let rows = placed.last().map_or(0, |p| p.0 + 1);
    let mut next_x = vec![RACK_X; rows];
    let mut bounds = Rect::NOTHING;
    let mut mods = Vec::with_capacity(placed.len());
    for (row, x, mut pl) in placed {
        let x = x.max(next_x[row]);
        pl.translate(vec2(x, row_y(row)));
        next_x[row] = pl.rect.right();
        bounds = bounds.union(pl.full());
        mods.push(pl);
    }
    Layout {
        mods,
        bounds,
        rows,
        faces: Default::default(),
    }
}

/// Wide enough for the longest option in 11.5 px mono on every segment.
pub fn sel_width(n: usize, longest: usize) -> f32 {
    (7.0 * longest as f32 + 14.0).max(30.0) * n as f32
}

fn options(info: &ModuleInfo, p: &ParamInfo) -> (usize, usize) {
    let n = (p.max - p.min).round() as usize + 1;
    let longest = crate::routing::step_labels(info.kind, p.name).map_or(1, |l| {
        l.iter().map(|s| s.chars().count()).max().unwrap_or(1)
    });
    (n, longest)
}

/// What a face is drawn from besides its module's params.
#[derive(Clone, Copy)]
enum Panel {
    /// A drawn panel.
    Skin(&'static ModuleSkin),
    /// A part's card, with this many knobs.
    Part(usize),
    /// A kit's card, this wide.
    Kit(f32),
}

/// One module's geometry at the origin, with id 0 (the caller sets it). `wired` names the
/// output ports that carry a cable.
fn place_local(
    info: &'static ModuleInfo,
    primary: &[bool],
    shown: &[bool],
    wired: &[&str],
    expanded: bool,
    choosing: bool,
    panel: Option<Panel>,
) -> Placed {
    let skin = match panel {
        Some(Panel::Skin(s)) => Some(s),
        _ => None,
    };
    let part = match panel {
        Some(Panel::Part(n)) => Some(n),
        _ => None,
    };
    let kit = match panel {
        Some(Panel::Kit(w)) => Some(w),
        _ => None,
    };
    // A step's ratchet count is a four-position knob: eight selectors would not fit the drawer.
    let knob = |p: &ParamInfo| {
        p.taper != Taper::Stepped
            || (info.kind == "seq" && seq::slot_name(p.name).starts_with('k'))
            // Thirty-two selectors would be wider than the module.
            || (info.kind == "seq" && seq::slot_name(p.name) == "length")
            // Sixteen selectors would be wider than the module.
            || (info.kind == "osc.va" && p.name == "unison")
    };
    let face_knobs: Vec<usize> = (0..info.params.len())
        .filter(|&i| shown[i] && primary[i] && knob(&info.params[i]))
        .collect();
    let (header_sels, face_sels): (Vec<usize>, Vec<usize>) = (0..info.params.len())
        .filter(|&i| shown[i] && primary[i] && !knob(&info.params[i]))
        .partition(|&i| in_header(info.kind, info.params[i].name));
    let macros = info.kind == "macro";
    let ins: Vec<&'static PortInfo> = info
        .ports
        .iter()
        .filter(|p| p.direction == PortDirection::Input)
        // The card's rows stand for the cables that end there.
        .filter(|p| info.kind != KIT_KIND || p.name != "slots")
        .collect();
    // A macro draws the outputs of the slots on its face, and every output that has a cable
    // (its ports and params share the names m1..m8), so no cable loses its anchor.
    let outs: Vec<&'static PortInfo> = info
        .ports
        .iter()
        .filter(|p| p.direction == PortDirection::Output)
        .filter(|p| {
            !macros
                || wired.contains(&p.name)
                || info
                    .params
                    .iter()
                    .position(|q| q.name == p.name)
                    .is_some_and(|i| primary[i])
        })
        .collect();
    // A macro module is as wide as the jacks it draws need, down to the narrowest panel. Their
    // pitch stays wide enough that two jacks' pick circles (JACK_R * 1.4) never overlap.
    let base_w = if let Some(w) = kit {
        w
    } else if macros {
        let need = 2.0 * SIDE + outs.len() as f32 * MACRO_PITCH;
        (need / UNIT).ceil().max(6.0) * UNIT
    } else {
        info.width_units as f32 * UNIT
    };
    let fw = match (skin, part) {
        // Two rows of knobs at the card's pitch.
        (_, Some(n)) => {
            let need = 2.0 * SIDE + n.div_ceil(2) as f32 * crate::part_card::PITCH;
            ((need / UNIT).ceil() * UNIT).max(6.0 * UNIT)
        }
        (Some(s), None) => ((s.panel_size.0 / UNIT).round() * UNIT).max(base_w),
        (None, None) if face_knobs.len() >= 3 && !matches!(info.kind, "osc.fm6" | "seq") => {
            base_w.max(((72.0 + 56.0 * (face_knobs.len() as f32 - 1.0)) / UNIT).ceil() * UNIT)
        }
        (None, None) => base_w,
    };
    let mut ctls: Vec<Ctl> = Vec::new();
    let mut jacks: Vec<Jack> = Vec::new();
    let mut decor = Decor::None;
    let mut off_face: Vec<usize> = (0..info.params.len())
        .filter(|&i| shown[i] && !primary[i])
        .collect();

    if let Some(skin) = skin {
        let at = |id: &str, kind: ControlKind| {
            skin.controls
                .iter()
                .find(|c| c.id == id && c.kind == kind)
                .map(|c| pos2(c.pos.0 * fw, c.pos.1 * PANEL_H))
        };
        let r = if face_knobs.len() == 1 {
            R_LARGE
        } else {
            R_SMALL
        };
        for &i in face_knobs.iter().chain(&face_sels) {
            let p = &info.params[i];
            match at(p.name, ControlKind::Knob) {
                Some(c) if knob(p) => ctls.push(Ctl {
                    param: p,
                    primary: true,
                    geo: Geo::Knob { c, r },
                }),
                Some(c) => {
                    let (n, longest) = options(info, p);
                    let rect = Rect::from_center_size(c, vec2(sel_width(n, longest), 28.0));
                    ctls.push(Ctl {
                        param: p,
                        primary: true,
                        geo: Geo::Select { rect },
                    });
                }
                // A primary control the art has no place for goes to the advanced area.
                None => off_face.push(i),
            }
        }
        off_face.sort_unstable();
        for port in info.ports {
            if let Some(c) = at(port.name, ControlKind::Jack) {
                jacks.push(Jack {
                    port,
                    c,
                    label_right: false,
                });
            }
        }
    } else {
        // Jacks first: they anchor the bottom of the face and never move.
        let column = info.kind == "out";
        let wide = one_row(info.kind, fw);
        // Jack pitch (PLAN section 4): 56 on a wide face, else up to 72, left aligned so the
        // inputs sit above the outputs.
        let pitch = if wide {
            56.0
        } else {
            // A macro's few outputs take the full pitch, so their names fit.
            let cols = ins.len().max(outs.len()).max(if macros { 1 } else { 3 });
            72.0f32.min((fw - 2.0 * SIDE) / cols as f32)
        };
        let col_x = |k: usize| SIDE + pitch / 2.0 + k as f32 * pitch;
        if matches!(info.kind, "split" | "join") {
            // Three jacks in one row, centred, pitch 28 (owner pick, option A): In L R / L R Out.
            for (k, &port) in ins.iter().chain(&outs).enumerate() {
                jacks.push(Jack {
                    port,
                    c: pos2(fw / 2.0 + (k as f32 - 1.0) * 28.0, JACK_Y),
                    label_right: false,
                });
            }
        } else if column {
            for (i, &port) in ins.iter().enumerate() {
                jacks.push(Jack {
                    port,
                    c: pos2(40.0, JACK_Y - 48.0 * (ins.len() - 1 - i) as f32),
                    label_right: true,
                });
            }
        } else if wide {
            // One row: inputs from the left on the tray, outputs from the right on the plate.
            for (k, &port) in ins.iter().enumerate() {
                jacks.push(Jack {
                    port,
                    c: pos2(col_x(k), JACK_Y),
                    label_right: false,
                });
            }
            for (k, &port) in outs.iter().enumerate() {
                let x = fw - SIDE - pitch / 2.0 - (outs.len() - 1 - k) as f32 * pitch;
                jacks.push(Jack {
                    port,
                    c: pos2(x, JACK_Y),
                    label_right: false,
                });
            }
        } else {
            for (k, &port) in ins.iter().enumerate() {
                jacks.push(Jack {
                    port,
                    c: pos2(col_x(k), IN_ROW_Y),
                    label_right: false,
                });
            }
            for (k, &port) in outs.iter().enumerate() {
                jacks.push(Jack {
                    port,
                    c: pos2(col_x(k), JACK_Y),
                    label_right: false,
                });
            }
        }
        let wide = one_row(info.kind, fw);
        let zone_bottom = if wide { ZONE_BOTTOM_WIDE } else { ZONE_BOTTOM };
        let n_knobs = face_knobs.len();
        let knob_rs: Vec<f32> = face_knobs
            .iter()
            .map(|&i| knob_override(info.kind, info.params[i].name).unwrap_or(knob_r(n_knobs)))
            .collect();
        let r_max = knob_rs.iter().copied().fold(0.0, f32::max);
        let rows_h = if n_knobs > 0 { cell_h(r_max) } else { 0.0 }
            + if !face_sels.is_empty() { SEL_H } else { 0.0 }
            + if n_knobs > 0 && !face_sels.is_empty() {
                ROW_GAP
            } else {
                0.0
            };
        let mut zone_top = ZONE_TOP;
        // Shape's line is there to be taken hold of: twice the height of a picture.
        let display_h = DISPLAY_H * if info.kind == "shape" { 2.0 } else { 1.0 };
        let zone_top_well = ZONE_TOP_WELL + display_h - DISPLAY_H;
        // Family tables first (their kinds keep the plain knob layout below the decor).
        let family = timing::decor(info.kind, fw)
            .or_else(|| filter::decor(info.kind))
            .or_else(|| env::decor(info.kind))
            .or_else(|| util::decor(info.kind));
        if let Some(d) = family {
            decor = d;
        } else if (matches!(
            info.kind,
            "osc.va"
                | "osc.wt"
                | "osc.fm"
                | "shape"
                | "filter.svf"
                | "filter.ladder"
                | "lfo"
                | "env.adsr"
                | "mixer"
                | "phaser"
                | "flanger"
                | "compressor"
                | "eq"
                | "limiter"
                | "bitcrusher"
                | "filter.comb"
                | "filter.formant"
                | "vocoder"
        ) || crate::drum_displays::is_voice(info.kind))
            && zone_top_well + rows_h <= zone_bottom
        {
            // The picture goes above the knobs when the knobs, the selectors and the jacks
            // still fit under it; else the module keeps its plain layout.
            decor = Decor::Display(Rect::from_min_size(
                pos2(SIDE, DISPLAY_TOP),
                vec2(fw - 2.0 * SIDE, display_h),
            ));
            zone_top = zone_top_well;
        }
        let zone = Rect::from_min_max(pos2(SIDE, ZONE_TOP), pos2(fw - SIDE, zone_bottom));
        if part.is_some() {
            decor = Decor::Part(zone);
        } else if matches!(info.kind, KIT_KIND | SLOT_KIND) {
            decor = Decor::Kit(zone);
        } else if info.kind == "midi.in" {
            decor = midi_in_face(info, &face_knobs, &face_sels, fw, &mut ctls, &mut off_face);
        } else if info.kind == "osc.fm6" {
            let all: Vec<usize> = (0..info.params.len())
                .filter(|i| face_knobs.contains(i) || face_sels.contains(i))
                .collect();
            decor = fm6_face(info, &all, fw, &mut ctls, &mut off_face);
        } else if matches!(info.kind, "out" | "delay" | "reverb") {
            decor = fx::sparse_face(info, &face_knobs, &face_sels, &mut ctls, &mut off_face);
        } else if info.kind == "seq" {
            let all: Vec<usize> = (0..info.params.len())
                .filter(|i| face_knobs.contains(i) || face_sels.contains(i))
                .collect();
            timing::seq_face(info, &all, fw, &mut ctls, &mut off_face);
        } else {
            // Rows centred in the control zone: knobs, a gap, then selectors.
            let n = face_knobs.len();
            let r = r_max;
            let y0 = zone_top + ((zone_bottom - zone_top - rows_h) / 2.0).max(0.0);
            let pitch = (fw - 2.0 * SIDE) / n.max(1) as f32;
            for (k, &i) in face_knobs.iter().enumerate() {
                ctls.push(Ctl {
                    param: &info.params[i],
                    primary: true,
                    geo: Geo::Knob {
                        c: pos2(
                            // VA Oscillator: uneven pitch so "Pulse width" has room (mockup).
                            if info.kind == "osc.va" && n == 3 && fw == 210.0 {
                                [39.0, 102.0, 172.0][k]
                            } else {
                                SIDE + pitch * (k as f32 + 0.5)
                            },
                            y0 + r + 17.1,
                        ),
                        r: knob_rs[k],
                    },
                });
            }
            let sel_top = y0 + if n > 0 { cell_h(r) + ROW_GAP } else { 0.0 };
            let total: usize = face_sels
                .iter()
                .map(|&i| options(info, &info.params[i]).0.max(8))
                .sum();
            let mut x = SIDE;
            for &i in &face_sels {
                let avail = fw - 2.0 * SIDE - 10.0 * (face_sels.len() as f32 - 1.0);
                let w = avail * options(info, &info.params[i]).0.max(8) as f32 / total as f32;
                let rect = Rect::from_min_size(pos2(x, sel_top), vec2(w, SEL_H));
                ctls.push(Ctl {
                    param: &info.params[i],
                    primary: true,
                    geo: Geo::Select { rect },
                });
                x += w + 10.0;
            }
            // Header selectors (a mode choice) sit in the right-hand cluster, right aligned.
            let mut right = fw - SIDE;
            for &i in header_sels.iter().rev() {
                let (n, longest) = options(info, &info.params[i]);
                let w = (7.0 * longest as f32 + 8.0) * n as f32;
                right -= w;
                ctls.push(Ctl {
                    param: &info.params[i],
                    primary: true,
                    geo: Geo::Select {
                        rect: Rect::from_min_size(pos2(right, 14.0), vec2(w, 18.0)),
                    },
                });
                right -= 8.0;
            }
        }
    }

    // Advanced area: everything off the face, appended right of it.
    let mut adv = None;
    let mut hidden: Vec<&'static ParamInfo> = Vec::new();
    if expanded && !off_face.is_empty() {
        let mut hk: Vec<usize> = off_face
            .iter()
            .copied()
            .filter(|&i| knob(&info.params[i]))
            .collect();
        // The sequencer: a velocity row (then gate length) and a probability row (then
        // transpose), one knob per step.
        // Rows of 14: velocities, gate length, ratchets 1-4 and length above probabilities,
        // transpose and ratchets 5-8.
        // The FM voice's drawer: one column per operator, Fine above Vel.
        let per_row = match info.kind {
            "seq" => 14,
            "osc.fm6" => 6,
            _ => 5,
        };
        // Knob spacing: the sequencer's 14 columns are packed closer.
        let pitch = if info.kind == "seq" { 57.0 } else { 76.0 };
        if info.kind == "seq" {
            hk.sort_by_key(|&i| {
                let slot = seq::slot_name(info.params[i].name);
                // Position within the page of 8, so every page lays out like the first.
                let d = seq::step_of(slot).map_or(0, |(_, n)| (n - 1) % 8 + 1);
                let (row, col) = match slot.as_bytes()[0] {
                    b'v' => (0, d),
                    b'g' => (0, 9),
                    b'k' if d <= 4 => (0, 9 + d),
                    b'r' => (1, d),
                    b'k' => (1, 9 + d),
                    b'l' => (0, 14),
                    _ => (1, 9),
                };
                (row, col, i)
            });
        }
        if info.kind == "osc.fm6" {
            hk.sort_by_key(|&i| {
                let n = info.params[i].name;
                (n.starts_with("vel"), n.as_bytes()[n.len() - 1], i)
            });
        }
        let hs: Vec<usize> = off_face
            .iter()
            .copied()
            .filter(|&i| !knob(&info.params[i]))
            .collect();
        let cols = hk.len().min(per_row);
        let sel_w = |i: usize| {
            let (n, longest) = options(info, &info.params[i]);
            sel_width(n, longest)
        };
        let sel_row: f32 = hs.iter().map(|&i| sel_w(i)).sum::<f32>()
            + 12.0 * hs.len().saturating_sub(1) as f32
            + 28.0;
        let knob_w = if cols > 0 {
            60.0 + pitch * (cols as f32 - 1.0)
        } else {
            0.0
        };
        let aw = (knob_w.max(sel_row.min(14.0 * UNIT)).max(5.0 * UNIT) / UNIT).ceil() * UNIT;
        let mut y = 112.0;
        for (k, &i) in hk.iter().enumerate() {
            if k > 0 && k % per_row == 0 {
                y += 110.0;
            }
            let x0 = (aw - pitch * (cols as f32 - 1.0)) / 2.0;
            let c = pos2(fw + x0 + pitch * (k % per_row) as f32, y);
            ctls.push(Ctl {
                param: &info.params[i],
                primary: false,
                geo: Geo::Knob { c, r: R_SMALL },
            });
        }
        let mut sy = if hk.is_empty() { 92.0 } else { y + 76.0 };
        let mut sx = 14.0;
        for &i in &hs {
            let w = sel_w(i);
            if sx > 14.0 && sx + w > aw - 14.0 {
                sx = 14.0;
                sy += 62.0;
            }
            let rect = Rect::from_min_size(pos2(fw + sx, sy), vec2(w, 28.0));
            ctls.push(Ctl {
                param: &info.params[i],
                primary: false,
                geo: Geo::Select { rect },
            });
            sx += w + 12.0;
        }
        adv = Some(Rect::from_min_size(pos2(fw, 0.0), vec2(aw, PANEL_H)));
    } else {
        hidden = off_face.iter().map(|&i| &info.params[i]).collect();
    }

    let has_off_face = !off_face.is_empty();
    let toggle = (has_off_face && !choosing)
        .then(|| Rect::from_min_size(pos2(fw - 46.0, 14.0), vec2(36.0, 18.0)));
    let done = choosing.then(|| Rect::from_min_size(pos2(fw - 62.0, 12.0), vec2(52.0, 26.0)));
    let outs_x = jacks
        .iter()
        .filter(|j| j.port.direction == PortDirection::Output)
        .map(|j| j.c.x);
    let (lo, hi) = outs_x.fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
    let has_row = skin.is_none() && !matches!(info.kind, "out" | "split" | "join");
    // Output plate: under the output jacks, a half pitch beyond the outer ones.
    // Two-row trays: the plate spans the tray (G1b target); one-row trays: just the outputs.
    let has_in = jacks
        .iter()
        .any(|j| j.port.direction == PortDirection::Input);
    let plate = (has_row && hi >= lo).then(|| {
        if !one_row(info.kind, fw) && has_in {
            Rect::from_min_max(pos2(8.0, PLATE_TOP), pos2(fw - 8.0, TRAY_BOTTOM))
        } else {
            Rect::from_min_max(
                pos2((lo - 28.0).max(8.0), PLATE_TOP),
                pos2((hi + 28.0).min(fw - 8.0), TRAY_BOTTOM),
            )
        }
    });
    // Port tray: two rows on narrow faces (when inputs exist), one on wide ones.
    let tray = (has_row && !jacks.is_empty()).then(|| {
        let has_ins = jacks
            .iter()
            .any(|j| j.port.direction == PortDirection::Input);
        let top = if one_row(info.kind, fw) || !has_ins {
            TRAY_TOP_WIDE
        } else {
            TRAY_TOP
        };
        Rect::from_min_max(pos2(8.0, top), pos2(fw - 8.0, TRAY_BOTTOM))
    });
    let face = Rect::from_min_size(Pos2::ZERO, vec2(fw, PANEL_H));
    let push_w = adv.map_or(0.0, |a| a.width());
    Placed {
        id: 0,
        info,
        rect: Rect::from_min_size(Pos2::ZERO, vec2(fw + push_w, PANEL_H)),
        face,
        adv,
        overlay: false,
        ctls,
        hidden,
        jacks,
        toggle,
        done,
        plate,
        tray,
        decor,
        skin,
        row: 0,
        slots: Vec::new(),
    }
}

/// Stable per-instance presentation order, shared by all sequencer banks.
pub fn control_order(m: &ModuleState, info: &ModuleInfo) -> Vec<usize> {
    let mut order: Vec<_> = (0..info.params.len()).collect();
    order.sort_by(|&a, &b| {
        let rank = |i: usize| {
            m.params
                .get(&format!(
                    "{FACE_ORDER_PREFIX}{}",
                    face_name(info, info.params[i].name)
                ))
                .copied()
                .unwrap_or_else(|| osc::order(info.kind, info.params[i].name).unwrap_or(i as f32))
        };
        rank(a).total_cmp(&rank(b)).then(a.cmp(&b))
    });
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use kabl_core::Vec2;

    fn module(kind: &str, x: f32, y: f32) -> ModuleState {
        ModuleState {
            kind: kind.into(),
            pos: Vec2 { x, y },
            params: Default::default(),
        }
    }

    fn rack() -> PatchState {
        let mut p = PatchState::new();
        let mut x = RACK_X;
        for (i, kind) in registry::KNOWN_KINDS.iter().enumerate() {
            p.modules
                .insert(i as u64 + 1, module(kind, x, row_y(i / 5)));
            x = if i == 4 { RACK_X } else { x + 150.0 };
        }
        p
    }

    #[test]
    fn seq_pages_put_each_eight_steps_on_the_face_in_the_same_slots() {
        let mut p = PatchState::new();
        p.modules.insert(1, module("seq", RACK_X, row_y(0)));
        let face = |page: usize| {
            let pages = std::collections::HashMap::from([(1, page)]);
            let l = layout(
                &p,
                &View {
                    edit_pages: Some(&pages),
                    ..Default::default()
                },
            );
            let m = &l.mods[0];
            let pos = |name: &str| m.ctl(name).filter(|c| c.primary).map(|c| c.geo.label_pos());
            (pos("p1"), pos("p9"), pos("p17"), pos("p32"), pos("g25"))
        };
        let first = face(0);
        assert!(first.0.is_some() && first.1.is_none() && first.2.is_none());
        let second = face(1);
        assert!(second.0.is_none() && second.1.is_some() && second.2.is_none());
        // Page 2's first pitch sits where page 1's first pitch does.
        assert_eq!(face(2).2, first.0);
        let last = face(3);
        assert!(last.3.is_some() && last.4.is_some());
    }

    fn rects(l: &Layout) -> Vec<(ModuleId, Rect)> {
        l.mods.iter().map(|m| (m.id, m.rect)).collect()
    }

    #[test]
    fn rows_pack_without_overlap_and_keep_stored_order() {
        let l = layout(&rack(), &View::default());
        for w in l.mods.windows(2) {
            if w[0].row == w[1].row {
                assert!(
                    w[0].rect.right() <= w[1].rect.left() + 1e-3,
                    "{} overlaps {}",
                    w[0].id,
                    w[1].id
                );
                assert!(w[0].id < w[1].id);
            }
        }
    }

    #[test]
    fn push_expansion_is_reversible_and_never_moves_the_face() {
        let p = rack();
        let env = p
            .modules
            .iter()
            .find(|(_, m)| m.kind == "vca")
            .map(|(&id, _)| id)
            .unwrap();
        let before = layout(&p, &View::default());
        let mut set = BTreeSet::new();
        set.insert(env);
        let open = layout(
            &p,
            &View {
                expanded: Some(&set),
                ..Default::default()
            },
        );
        let (a, b) = (before.get(env).unwrap(), open.get(env).unwrap());
        assert_eq!(a.face, b.face);
        assert_eq!(
            a.jacks.iter().map(|j| j.c).collect::<Vec<_>>(),
            b.jacks.iter().map(|j| j.c).collect::<Vec<_>>()
        );
        for c in &a.ctls {
            assert_eq!(
                Some(c.geo),
                b.ctl(c.param.name).map(|c| c.geo),
                "{}",
                c.param.name
            );
        }
        let adv = b.adv.expect("response is advanced");
        assert!(b.ctl("exponential").is_some() && a.ctl("exponential").is_none());
        // Right-hand neighbours in the row move by exactly the advanced width; others stay.
        for m in &open.mods {
            let old = before.get(m.id).unwrap();
            let dx = m.rect.left() - old.rect.left();
            if m.row == b.row && old.rect.left() > a.rect.left() {
                assert!((dx - adv.width()).abs() < 1e-3, "{} pushed by {dx}", m.id);
            } else if m.id != env {
                assert_eq!(dx, 0.0, "{} moved", m.id);
            }
        }
        // Collapse, many times over: exactly the original layout, no drift.
        for _ in 0..5 {
            let _ = layout(
                &p,
                &View {
                    expanded: Some(&set),
                    ..Default::default()
                },
            );
        }
        assert_eq!(rects(&layout(&p, &View::default())), rects(&before));
    }

    #[test]
    fn float_expansion_moves_nothing() {
        let p = rack();
        let vca = p
            .modules
            .iter()
            .find(|(_, m)| m.kind == "vca")
            .map(|(&id, _)| id)
            .unwrap();
        let mut set = BTreeSet::new();
        set.insert(vca);
        let before = layout(&p, &View::default());
        let float = layout(
            &p,
            &View {
                expanded: Some(&set),
                float: true,
                ..Default::default()
            },
        );
        assert_eq!(rects(&before), rects(&float));
        let m = float.get(vca).unwrap();
        assert!(m.overlay && m.adv.is_some());
    }

    #[test]
    fn controls_stay_inside_their_panel_and_apart() {
        let p = rack();
        for all_primary in [false, true] {
            for expanded in [false, true] {
                let mut q = p.clone();
                for m in q.modules.values_mut() {
                    let info = registry::info_for(&m.kind).unwrap();
                    for par in info.params {
                        if all_primary {
                            m.params.insert(face_key(par.name), 1.0);
                        }
                    }
                }
                let set: BTreeSet<ModuleId> = q.modules.keys().copied().collect();
                let v = View {
                    expanded: expanded.then_some(&set),
                    ..Default::default()
                };
                let l = layout(&q, &v);
                for m in &l.mods {
                    let area = m.full();
                    // The FM voice packs six envelopes into one row: its knob boxes are the
                    // drawn label and value, without the usual padding.
                    let dense = m.info.kind == "osc.fm6";
                    let mut boxes: Vec<Rect> = m
                        .ctls
                        .iter()
                        .map(|c| match c.geo {
                            Geo::Knob { .. } if dense => c.geo.bounds().shrink2(vec2(8.0, 6.0)),
                            _ => c.geo.bounds(),
                        })
                        .collect();
                    if let Decor::Display(r) = m.decor {
                        boxes.push(r);
                    }
                    boxes.extend(
                        m.jacks.iter().map(|j| {
                            Rect::from_center_size(j.c - vec2(0.0, 11.0), vec2(26.0, 44.0))
                        }),
                    );
                    for (i, a) in boxes.iter().enumerate() {
                        assert!(
                            area.expand(1.0).contains_rect(*a),
                            "{} ctl {i} outside {a:?} {area:?}",
                            m.info.kind
                        );
                        for b in &boxes[i + 1..] {
                            assert!(
                                !a.shrink(1.0).intersects(*b),
                                "{}: {a:?} overlaps {b:?}",
                                m.info.kind
                            );
                        }
                    }
                    if !expanded {
                        // The FM voice's envelope curves edit the A/D/S/R params of six operators.
                        let curves = if m.info.kind == "osc.fm6" { 24 } else { 0 };
                        let shown = m.ctls.len() + m.hidden.len() + curves;
                        let visible = m
                            .info
                            .params
                            .iter()
                            .filter(|p| visible(m.info, p.name, 0))
                            .count();
                        assert_eq!(shown, visible, "{}", m.info.kind);
                    }
                }
            }
        }
    }

    #[test]
    fn midi_in_face_shows_keys_mode_and_glide_with_room_for_their_names() {
        let mut p = PatchState::new();
        p.modules.insert(1, module("midi.in", RACK_X, row_y(0)));
        let l = layout(&p, &View::default());
        let m = l.get(1).unwrap();
        let Decor::Keys(keys) = m.decor else {
            panic!("no keys picture: {:?}", m.decor)
        };
        let names: Vec<&str> = m.ctls.iter().map(|c| c.param.name).collect();
        assert_eq!(names, ["mode", "glide"]);
        let plate = m.plate.expect("output plate");
        for c in &m.ctls {
            let Geo::Select { rect } = c.geo else {
                panic!("{} is not a selector", c.param.name)
            };
            // Three segments, each wide enough for LEGATO / ALWAYS in 11.5 px mono.
            assert!(rect.width() / 3.0 >= 6.0 * 7.0, "{rect:?}");
            assert!(c.geo.bounds().top() > keys.bottom() + 10.0);
            assert!(c.geo.bounds().bottom() < plate.top());
        }
        // Everything on the face: the three selectors fit, the knobs (glide time, bend,
        // channel) move to the advanced area and the picture gives way.
        let q = {
            let mut q = p.clone();
            for par in MIDI_PARAMS {
                q.modules
                    .get_mut(&1)
                    .unwrap()
                    .params
                    .insert(face_key(par), 1.0);
            }
            q
        };
        let l = layout(&q, &View::default());
        let m = l.get(1).unwrap();
        assert_eq!(m.decor, Decor::None);
        let names: Vec<&str> = m.ctls.iter().map(|c| c.param.name).collect();
        assert_eq!(names, ["mode", "priority", "glide"]);
        assert_eq!(m.hidden.len(), 3, "glide time, bend and channel");
        assert!(m.toggle.is_some());
    }

    const MIDI_PARAMS: [&str; 6] = ["mode", "priority", "glide", "glide_ms", "bend", "channel"];

    #[test]
    fn snapping_picks_the_nearest_row_and_unit() {
        assert_eq!(snap(pos2(44.0, 20.0)), Vec2 { x: 30.0, y: ROW_Y0 });
        assert_eq!(
            snap(pos2(301.0, 300.0)),
            Vec2 {
                x: 300.0,
                y: row_y(1)
            }
        );
        assert_eq!(
            snap(pos2(-50.0, -80.0)),
            Vec2 {
                x: RACK_X,
                y: ROW_Y0
            }
        );
        assert_eq!(row_of(snap(pos2(0.0, 900.0)).y), 2);
    }

    /// No built-in has a skin (core modules stay A / A-dark), so the skin path is checked with a
    /// test skin on the oscillator: controls land where the art places them, inside the face.
    #[test]
    fn a_skin_places_face_controls_where_its_art_says() {
        use kabl_modules::skin::ControlSkin;
        static CONTROLS: &[ControlSkin] = &[
            ControlSkin {
                id: "base_hz",
                kind: ControlKind::Knob,
                pos: (0.5, 0.36),
            },
            ControlSkin {
                id: "waveform",
                kind: ControlKind::Knob,
                pos: (0.5, 0.6),
            },
            ControlSkin {
                id: "pitch",
                kind: ControlKind::Jack,
                pos: (0.19, 0.84),
            },
            ControlSkin {
                id: "sync",
                kind: ControlKind::Jack,
                pos: (0.5, 0.84),
            },
            ControlSkin {
                id: "out",
                kind: ControlKind::Jack,
                pos: (0.81, 0.84),
            },
        ];
        static SKIN: ModuleSkin = ModuleSkin {
            panel_size: (210.0, 340.0),
            background_image: None,
            background_dark: None,
            labels_on_art: false,
            art_ink: [[0; 3]; 2],
            controls: CONTROLS,
        };
        let info = registry::info_for("osc.va").unwrap();
        let p = place_local(
            info,
            &[
                true, true, false, false, false, false, false, false, false, false,
            ],
            &[true; 10],
            &[],
            false,
            false,
            Some(Panel::Skin(&SKIN)),
        );
        assert_eq!(p.face.width(), 210.0);
        assert_eq!(
            p.ctl("base_hz").map(|c| c.geo),
            Some(Geo::Knob {
                c: pos2(105.0, 0.36 * PANEL_H),
                r: R_LARGE
            })
        );
        assert!(matches!(
            p.ctl("waveform").map(|c| c.geo),
            Some(Geo::Select { .. })
        ));
        assert_eq!(p.jacks.len(), 3);
        for c in &p.ctls {
            assert!(p.face.contains_rect(c.geo.bounds()), "{}", c.param.name);
        }
        // Off the face: the waveform goes to the advanced area like any module's.
        let p = place_local(
            info,
            &[
                true, false, false, false, false, false, false, false, false, false,
            ],
            &[true; 10],
            &[],
            true,
            false,
            Some(Panel::Skin(&SKIN)),
        );
        assert!(p.adv.is_some_and(|a| p
            .ctl("waveform")
            .is_some_and(|c| a.contains_rect(c.geo.bounds()))));
    }

    /// A macro module with slots `on` (1-based) on its face, and a cable from each of `wired`.
    fn macros(on: &[usize], wired: &[&str]) -> Placed {
        let mut e = crate::PatchEditor::new();
        let id = e.add_module(
            "macro",
            Vec2 {
                x: RACK_X,
                y: row_y(0),
            },
        );
        let face: Vec<_> = (1..=8)
            .map(|k| {
                (
                    id,
                    face_key(&format!("m{k}")),
                    Some(f32::from(on.contains(&k))),
                )
            })
            .collect();
        e.set_presentation(&face);
        // An input takes one cable, so each wired output gets its own VCA.
        for (k, port) in wired.iter().enumerate() {
            let vca = e.add_module(
                "vca",
                Vec2 {
                    x: RACK_X + k as f32 * 4.0 * UNIT,
                    y: row_y(1),
                },
            );
            e.connect(
                kabl_core::PortRef::Module {
                    id,
                    port: port.to_string(),
                },
                kabl_core::PortRef::Module {
                    id: vca,
                    port: "cv".into(),
                },
            );
        }
        layout(e.state(), &View::default()).get(id).unwrap().clone()
    }

    fn outs(p: &Placed) -> Vec<&str> {
        p.jacks
            .iter()
            .filter(|j| j.port.direction == PortDirection::Output)
            .map(|j| j.port.name)
            .collect()
    }

    #[test]
    fn macro_face_draws_only_its_slots_outputs_and_narrows() {
        let two = macros(&[1, 2], &[]);
        let all = macros(&[1, 2, 3, 4, 5, 6, 7, 8], &[]);
        assert_eq!(outs(&two), ["m1", "m2"]);
        assert_eq!(outs(&all).len(), 8);
        assert!(two.face.width() < all.face.width());
        assert_eq!(
            all.face.width(),
            480.0,
            "a full macro module keeps its width"
        );
        assert_eq!(two.face.width() % UNIT, 0.0, "on the panel grid");
        let none = macros(&[], &[]);
        assert!(outs(&none).is_empty());
        assert_eq!(none.face.width(), 6.0 * UNIT);
    }

    #[test]
    fn macro_cable_on_a_hidden_slot_keeps_its_jack() {
        let p = macros(&[1, 2], &["m5"]);
        assert_eq!(outs(&p), ["m1", "m2", "m5"]);
        assert!(p
            .face
            .contains(p.jack("m5", PortDirection::Output).unwrap().c));
    }

    #[test]
    fn many_cables_on_hidden_slots_widen_the_macro_so_jacks_stay_apart() {
        let wired = ["m2", "m3", "m4", "m5", "m6", "m7", "m8"];
        let p = macros(&[1], &wired);
        assert_eq!(outs(&p).len(), 8);
        let o: Vec<&Jack> = p
            .jacks
            .iter()
            .filter(|j| j.port.direction == PortDirection::Output)
            .collect();
        for (i, a) in o.iter().enumerate() {
            assert!(p.face.contains(a.c), "{} off the face", a.port.name);
            for b in &o[i + 1..] {
                // Two pick circles (lib.rs picks within JACK_R * 1.4) must not touch.
                assert!(
                    (a.c - b.c).length() > 2.0 * JACK_R * 1.4,
                    "{} and {} overlap: {:?} {:?}",
                    a.port.name,
                    b.port.name,
                    a.c,
                    b.c
                );
            }
        }
    }
}
