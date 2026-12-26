//! A drum kit's card (docs/presets/ORGANISATION.md 4.5): an inline `kit` with one row per slot.
//! The rows are part of the kit's geometry (`Placed::slots`), so a slot has no card of its own
//! while its kit is on the rack. A row shows the slot's values and its jacks; nothing in it is
//! edited. A slot without a kit here is a small card that says so.

use std::collections::BTreeSet;

use egui::{pos2, vec2, Align, Align2, CornerRadius, FontId, Id, Painter, Rect, Sense, Stroke, Ui};
use kabl_core::sound_ref::{KIT_KIND, SLOT_KIND};
use kabl_core::{CableState, ModuleId, PatchState, PortRef};
use kabl_modules::builtins::SLOT_PARAMS;
use kabl_modules::registry;

use crate::rack::{Decor, Jack, Layout, Placed, SIDE, UNIT};
use crate::style::Role;
use crate::theme::Theme;
use crate::{kit, names, part_card, PatchEditor, UiState, Xf};

/// Rows go down in blocks of this many, and blocks go side by side.
const BLOCK: usize = 5;
/// The line of column heads, then the rows.
const HEAD_H: f32 = 16.0;
const ROW_H: f32 = 42.0;
/// The chip that shows the velocity and accent jacks, at the right of the title line.
const LEVELS_W: f32 = 100.0;
const TAG_H: f32 = 16.0;
const TAG_TOP: f32 = 17.0;
/// How much the chip stands out over the tag's height above and below: the text held at its
/// smallest size on a rack zoomed out has to clear the chip's outline.
const CHIP_GROW: f32 = 4.0;
/// Clear space on both sides of a text in its column.
const PAD: f32 = 2.0;

/// The jacks the chip shows.
const LEVELS: [&str; 2] = ["velocity", "accent"];
/// A column with a jack: the port, its head.
const OUT: (&str, &str) = ("out", "Out");

#[derive(Clone, Copy, PartialEq)]
enum Col {
    Jack(&'static str, &'static str),
    Note,
    Hit,
    Level,
    Pan,
    Tune,
    Choke,
    MuteSolo,
}

impl Col {
    /// The width, and the least one of the hit's.
    fn width(self) -> f32 {
        match self {
            Col::Note => 84.0,
            Col::Hit => 120.0,
            Col::Level => 64.0,
            // Room for its head.
            Col::Jack("accent", _) => 50.0,
            Col::Pan | Col::MuteSolo => 44.0,
            // Two jacks' pick circles (`JACK_R * 1.4`) are clear of each other at this pitch.
            Col::Jack(..) | Col::Tune | Col::Choke => 40.0,
        }
    }

    fn head(self) -> &'static str {
        match self {
            Col::Jack(_, head) => head,
            Col::Note => "Note",
            Col::Hit => "Hit",
            Col::Level => "Level",
            Col::Pan => "Pan",
            Col::Tune => "Tune",
            Col::Choke => "Choke",
            Col::MuteSolo => "M / S",
        }
    }
}

/// The columns of a block `width` wide (0 for the narrowest one), with their left edges and
/// widths. What the others leave goes to the hit's.
fn columns(open: bool, levels: bool, width: f32) -> Vec<(Col, f32, f32)> {
    let jacks = [
        ("gate", "Gate", true),
        ("open", "Open", open),
        ("velocity", "Vel", levels),
        ("accent", "Accent", levels),
    ];
    let mut cols: Vec<Col> = jacks
        .into_iter()
        .filter(|j| j.2)
        .map(|(port, head, _)| Col::Jack(port, head))
        .collect();
    cols.extend([
        Col::Note,
        Col::Hit,
        Col::Level,
        Col::Pan,
        Col::Tune,
        Col::Choke,
        Col::MuteSolo,
        Col::Jack(OUT.0, OUT.1),
    ]);
    let spare = (width - cols.iter().map(|c| c.width()).sum::<f32>()).max(0.0);
    let mut x = 0.0;
    cols.into_iter()
        .map(|c| {
            let w = c.width() + if c == Col::Hit { spare } else { 0.0 };
            x += w;
            (c, x - w, w)
        })
        .collect()
}

/// The slots of one kit and which of their jacks show.
pub(crate) struct Rows {
    /// In id order, as the engine plays them, and whether the `open` jack shows.
    slots: Vec<(ModuleId, bool)>,
    /// The `velocity` and `accent` columns are there.
    levels: bool,
}

impl Rows {
    /// The rows of the kit with `slots`; `levels` is its "Vel / Accent" chip.
    pub fn of(state: &PatchState, slots: Option<&BTreeSet<ModuleId>>, levels: bool) -> Rows {
        let none = BTreeSet::new();
        let slots = slots.unwrap_or(&none);
        let cabled: BTreeSet<(ModuleId, &str)> = state
            .cables
            .values()
            .filter_map(|c| match &c.to {
                PortRef::Module { id, port } if slots.contains(id) => Some((*id, port.as_str())),
                _ => None,
            })
            .collect();
        let has_open =
            |id: ModuleId| value(state, id, "open_note") >= 0.0 || cabled.contains(&(id, "open"));
        Rows {
            slots: slots.iter().map(|&id| (id, has_open(id))).collect(),
            levels: levels || cabled.iter().any(|(_, port)| LEVELS.contains(port)),
        }
    }

    /// Every block's columns: a jack of one row makes its column in all of them.
    fn columns(&self, width: f32) -> Vec<(Col, f32, f32)> {
        let open = self.slots.iter().any(|&(_, open)| open);
        columns(open, self.levels && !self.slots.is_empty(), width)
    }

    /// The card's width, in whole units.
    pub fn width(&self) -> f32 {
        let block: f32 = self.columns(0.0).iter().map(|c| c.2).sum();
        ((blocks(self.slots.len()) as f32 * block + 2.0 * SIDE) / UNIT).ceil() * UNIT
    }

    /// The rows in the card's `Decor::Kit` rect `r`.
    pub fn place(&self, r: Rect) -> Vec<Placed> {
        let Some(info) = registry::info_for(SLOT_KIND) else {
            return Vec::new();
        };
        let width = r.width() / blocks(self.slots.len()) as f32;
        let columns = self.columns(width);
        let row = |(i, &(id, open)): (usize, &(ModuleId, bool))| {
            let at = vec2(
                (i / BLOCK) as f32 * width,
                HEAD_H + (i % BLOCK) as f32 * ROW_H,
            );
            let face = Rect::from_min_size(r.min + at, vec2(width, ROW_H));
            let jacks = columns
                .iter()
                .filter_map(|&(col, x, w)| match col {
                    Col::Jack("open", _) if !open => None,
                    Col::Jack(port, _) => Some(Jack {
                        port: info.ports.iter().find(|p| p.name == port)?,
                        c: pos2(face.left() + x + w / 2.0, face.center().y),
                        label_right: false,
                    }),
                    _ => None,
                })
                .collect();
            Placed {
                id,
                info,
                rect: face,
                face,
                adv: None,
                overlay: false,
                ctls: Vec::new(),
                hidden: Vec::new(),
                jacks,
                toggle: None,
                done: None,
                plate: None,
                tray: None,
                decor: Decor::None,
                skin: None,
                row: 0,
                slots: Vec::new(),
            }
        };
        self.slots.iter().enumerate().map(row).collect()
    }
}

fn blocks(slots: usize) -> usize {
    slots.div_ceil(BLOCK).max(1)
}

/// Whether `m` is a slot's row, not a slot's own card.
pub(crate) fn is_row(m: &Placed) -> bool {
    m.info.kind == SLOT_KIND && m.decor == Decor::None
}

/// Whether `c` puts a slot into a kit: the card shows it as the row, so it is no cable there.
pub(crate) fn is_membership(state: &PatchState, c: &CableState) -> bool {
    let is = |id: &ModuleId, kind: &str| state.modules.get(id).is_some_and(|m| m.kind == kind);
    match (&c.from, &c.to) {
        (PortRef::Module { id: s, port: a }, PortRef::Module { id: k, port: b }) => {
            b == "slots" && a == "out" && is(s, SLOT_KIND) && is(k, KIT_KIND)
        }
        _ => false,
    }
}

/// The module under `p` (world units): a slot on its row, else the card.
pub(crate) fn under(lay: &Layout, p: egui::Pos2) -> Option<ModuleId> {
    let m = lay.mods.iter().find(|m| m.face.contains(p))?;
    let row = m.slots.iter().find(|s| s.face.contains(p));
    Some(row.map_or(m.id, |s| s.id))
}

/// The modules whose cables light: the selected and the hovered one, a kit with its slots.
pub(crate) struct Lit(Vec<ModuleId>);

impl Lit {
    pub fn new(lay: &Layout, selected: Option<ModuleId>, hovered: Option<ModuleId>) -> Lit {
        let mut ids = Vec::new();
        for id in selected.into_iter().chain(hovered) {
            ids.push(id);
            let slots = lay.get(id).map_or(&[][..], |m| &m.slots);
            ids.extend(slots.iter().map(|s| s.id));
        }
        Lit(ids)
    }

    pub fn touches(&self, c: &CableState) -> bool {
        [&c.from, &c.to]
            .into_iter()
            .filter_map(|e| e.module_id())
            .any(|id| self.0.contains(&id))
    }
}

/// Param `name` of slot `id`, its default when not stored.
fn value(state: &PatchState, id: ModuleId, name: &str) -> f32 {
    let stored = state.modules.get(&id).and_then(|m| m.params.get(name));
    stored.copied().unwrap_or_else(|| {
        let p = SLOT_PARAMS.iter().find(|p| p.name == name);
        p.map_or(0.0, |p| p.default)
    })
}

/// Why slot `id` with a hit is silent, `None` when the hit can play.
fn silent(state: &PatchState, id: ModuleId) -> Option<&'static str> {
    match crate::library::link(&state.sounds.get(&id)?.preset) {
        None => Some("Hit not found"),
        Some(l) if !l.hit => Some("Not a hit, so it is silent"),
        Some(_) => None,
    }
}

/// `v` with at most one decimal.
fn number(v: f32) -> String {
    // Adding 0 turns -0 into 0.
    let v = (v * 10.0).round() / 10.0 + 0.0;
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

/// The notes that are set: the slot's, the pedal's and the open one.
fn notes(state: &PatchState, id: ModuleId) -> Vec<u8> {
    ["note", "pedal_note", "open_note"]
        .into_iter()
        .map(|p| value(state, id, p).round())
        .filter(|&n| n >= 0.0)
        .map(|n| n.min(127.0) as u8)
        .collect()
}

/// What a value column of slot `id` reads.
fn cell(state: &PatchState, id: ModuleId, col: Col) -> String {
    let get = |name| value(state, id, name);
    match col {
        Col::Note => match notes(state, id)[..] {
            [one] => format!("{one} {}", crate::browser::note_name(one)),
            ref all => {
                let all: Vec<_> = all.iter().map(u8::to_string).collect();
                all.join(" ")
            }
        },
        Col::Level => format!("{} dB", number(get("level_db"))),
        Col::Pan => match (get("pan") * 100.0).round() as i32 {
            0 => "C".into(),
            p if p < 0 => format!("L {}", -p),
            p => format!("R {p}"),
        },
        Col::Tune => {
            let t = number(get("transpose"));
            if t == "0" || t.starts_with('-') {
                t
            } else {
                format!("+{t}")
            }
        }
        Col::Choke => match get("choke").round() as i32 {
            0 => String::new(),
            g => g.to_string(),
        },
        Col::Jack(..) | Col::Hit | Col::MuteSolo => String::new(),
    }
}

/// The chip and the Keys tag in the title line (world units), for the title to keep clear of.
pub(crate) fn title_line(m: &Placed) -> [Rect; 2] {
    let chip = Rect::from_min_size(
        pos2(m.face.right() - SIDE - LEVELS_W, m.face.top() + TAG_TOP),
        vec2(LEVELS_W, TAG_H),
    );
    let right = if m.slots.is_empty() {
        chip.right()
    } else {
        chip.left() - part_card::TAG_GAP
    };
    let keys = Rect::from_min_size(
        pos2(right - part_card::KEYS_W, chip.top()),
        vec2(part_card::KEYS_W, TAG_H),
    );
    [chip.expand2(vec2(0.0, CHIP_GROW)), keys]
}

/// `text` centred at `at`, left out when it is wider than `room` (screen px).
fn fitted(p: &Painter, at: egui::Pos2, text: &str, font: &FontId, ink: egui::Color32, room: f32) {
    let g = p.layout_no_wrap(text.to_string(), font.clone(), ink);
    if g.size().x <= room {
        let r = Align2::CENTER_CENTER.anchor_size(at, g.size());
        p.galley(r.min, g, ink);
    }
}

/// What the parts of one kit's card are drawn from and with.
struct Face<'a> {
    state: &'a PatchState,
    painter: &'a Painter,
    th: &'a Theme,
    xf: Xf,
    columns: Vec<(Col, f32, f32)>,
}

/// Draws the `Decor::Kit` of `m`: a kit's rows without their jacks, or what a slot without a
/// kit says.
pub(crate) fn draw(
    editor: &PatchEditor,
    ui_state: &mut UiState,
    ui: &mut Ui,
    painter: &Painter,
    th: &Theme,
    xf: Xf,
    m: &Placed,
) {
    let Decor::Kit(r) = m.decor else {
        return;
    };
    let state = editor.state();
    if m.info.kind == SLOT_KIND {
        let kits = kabl_engine::sound_ref::members(state);
        let text = if kits.values().any(|slots| slots.contains(&m.id)) {
            "Its kit is in another composite"
        } else {
            "Not in a kit"
        };
        return message(ui_state, painter, th, xf, r, text);
    }
    let [chip, tag] = title_line(m);
    if ui_state.keys_part == Some(m.id) && crate::control::uncabled(state, m.id) {
        let key = format!("kit-keys:{}", m.id);
        let tip = "The keyboard plays this kit";
        part_card::keys_tag(ui_state, ui, painter, xf.r(tag), xf.zoom, key, tip);
    }
    if m.slots.is_empty() {
        let text = if kabl_engine::sound_ref::members(state).contains_key(&m.id) {
            "Its drums are in another composite"
        } else {
            "No drums in this kit"
        };
        return message(ui_state, painter, th, xf, r, text);
    }
    let face = Face {
        state,
        painter,
        th,
        xf,
        columns: columns_of(r, m),
    };
    levels_chip(&face, ui_state, ui, m, chip);
    heads(&face, ui_state, r, m);
    for s in &m.slots {
        row(&face, ui_state, ui, s);
    }
}

fn message(ui_state: &UiState, painter: &Painter, th: &Theme, xf: Xf, r: Rect, text: &str) {
    let Some(font) = kit::face::face_font(&ui_state.style, Role::Body, xf.zoom) else {
        return;
    };
    let r = xf.r(r);
    let mut job = egui::text::LayoutJob::simple(text.into(), font, th.ink2, r.width());
    job.halign = Align::Center;
    let g = painter.layout_job(job);
    let at = pos2(r.center().x, r.center().y - g.size().y / 2.0);
    painter.galley(at, g, th.ink2);
}

/// The columns kit `m` was placed with in `r`: an optional one is there when a row has its jack.
fn columns_of(r: Rect, m: &Placed) -> Vec<(Col, f32, f32)> {
    let has = |port: &str| {
        m.slots
            .iter()
            .any(|s| s.jacks.iter().any(|j| j.port.name == port))
    };
    let width = r.width() / blocks(m.slots.len()) as f32;
    columns(has("open"), has("velocity"), width)
}

/// The "Vel / Accent" chip: shows every row's velocity and accent jacks, a view choice.
fn levels_chip(face: &Face, ui_state: &mut UiState, ui: &mut Ui, m: &Placed, chip: Rect) {
    let &Face {
        state,
        painter,
        th,
        xf,
        ..
    } = face;
    let (id, z) = (m.id, xf.zoom);
    let st = ui_state.style.clone();
    let Some(font) = kit::face::face_font(&st, Role::Label, z) else {
        return;
    };
    let chip = xf.r(chip);
    let on = m.slots[0].jacks.iter().any(|j| j.port.name == "velocity");
    let round = CornerRadius::same((3.0 * z) as u8);
    let ink = if on {
        painter.rect_filled(chip, round, st.roles.accent);
        st.roles.on_accent
    } else {
        let edge = Stroke::new(1.0, th.ink2);
        painter.rect_stroke(chip, round, edge, egui::StrokeKind::Inside);
        th.ink2
    };
    fitted(
        painter,
        chip.center(),
        "Vel / Accent",
        &font,
        ink,
        chip.width(),
    );
    ui_state.record(format!("kit-levels:{id}"), chip);
    let resp = ui.interact(chip, Id::new(("kabl-kit-levels", id)), Sense::click());
    // A cable shows the jacks whatever the choice is, so a click has nothing to change.
    let held = (resp.hovered() || resp.clicked()) && levels_cabled(state, m);
    let resp = resp.on_hover_text(if held {
        "A cable keeps the velocity and accent jacks open"
    } else {
        "Show each drum's velocity and accent jacks"
    });
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, "Vel / Accent jacks")
    });
    if resp.clicked() && !held && !ui_state.kit_levels.remove(&id) {
        ui_state.kit_levels.insert(id);
    }
}

/// Whether a drum of kit `m` has a cable at its velocity or accent jack.
fn levels_cabled(state: &PatchState, m: &Placed) -> bool {
    state.cables.values().any(|c| match &c.to {
        PortRef::Module { id, port } => {
            LEVELS.contains(&port.as_str()) && m.slots.iter().any(|s| s.id == *id)
        }
        _ => false,
    })
}

/// What a stub cable (`crate::is_stub`) shows at a row's `jack` while it rests, from the jack
/// outwards (screen points). Other jacks are 40 beside it and `ROW_H` below, so the stub of
/// other jacks would end in another drum's gate. This one swings out to the middle between
/// them, always to the same side: two of them never end at one spot.
pub(crate) fn stub(jack: egui::Pos2, z: f32) -> Vec<egui::Pos2> {
    let (bend, tip) = (vec2(-17.0, 3.0), vec2(-20.0, ROW_H / 2.0));
    (0..=8)
        .map(|i| {
            let t = i as f32 / 8.0;
            jack + (bend * (2.0 * (1.0 - t) * t) + tip * (t * t)) * z
        })
        .collect()
}

/// The Hidden view's badge at a row's jack, and its size: `text` without its arrow, which the
/// column's head makes clear, small and cut to stay clear of the next jack's badge.
pub(crate) fn badge(p: &Painter, text: &str, z: f32) -> (String, f32) {
    let size = 0.92 * z;
    // `routing::defer_badge`'s font and the space it adds to the text; badges are 40 apart.
    let (font, room) = (FontId::proportional(10.5 * size), 38.0 * z - 12.0 * size);
    let fits = |s: &String| {
        let g = p.layout_no_wrap(s.clone(), font.clone(), egui::Color32::WHITE);
        g.size().x <= room
    };
    let text = text.trim_start_matches(['<', '>', ' ']);
    let mut text = match text.strip_suffix(" routes") {
        Some(n) => format!("x{n}"),
        None => text.to_string(),
    };
    let mut short = text.clone();
    while !fits(&short) && text.pop().is_some() {
        short = format!("{}\u{2026}", text.trim_end());
    }
    (short, size)
}

/// The column heads over each block, and a line between the rows of two blocks.
fn heads(face: &Face, ui_state: &UiState, r: Rect, m: &Placed) {
    let &Face {
        painter, th, xf, ..
    } = face;
    let (st, z) = (&ui_state.style, xf.zoom);
    let line = Stroke::new(1.0, st.roles.line2);
    let caption = kit::face::face_font(st, Role::Caption, z);
    // Zoomed out, only the columns that still show something keep their heads.
    let full = caption.is_some();
    let font = caption.or_else(|| kit::face::face_font(st, Role::Label, z));
    let blocks = blocks(m.slots.len());
    let width = r.width() / blocks as f32;
    for b in 0..blocks {
        let left = r.left() + b as f32 * width;
        if b > 0 {
            painter.line_segment(
                [
                    xf.p(pos2(left, r.top() + HEAD_H)),
                    xf.p(pos2(left, r.bottom())),
                ],
                line,
            );
        }
        let Some(font) = &font else { continue };
        for &(col, x, w) in &face.columns {
            let always = matches!(col, Col::Jack(..) | Col::Note | Col::Hit | Col::MuteSolo);
            if full || always {
                let at = xf.p(pos2(left + x + w / 2.0, r.top() + HEAD_H / 2.0));
                fitted(painter, at, col.head(), font, th.ink2, (w - 2.0 * PAD) * z);
            }
        }
    }
}

fn row(face: &Face, ui_state: &mut UiState, ui: &mut Ui, s: &Placed) {
    let &Face {
        state,
        painter,
        th,
        xf,
        ..
    } = face;
    let (id, z) = (s.id, xf.zoom);
    let st = ui_state.style.clone();
    let r = xf.r(s.face);
    ui_state.record(format!("kit-row:{id}"), r);
    painter.line_segment(
        [r.left_top(), r.right_top()],
        Stroke::new(1.0, st.roles.line),
    );
    if ui_state.selected_module == Some(id) {
        painter.rect_stroke(
            r,
            CornerRadius::same(3),
            Stroke::new(2.0, th.sel),
            egui::StrokeKind::Inside,
        );
    }
    let name = names::hit_name(state, id);
    let broken = crate::part_card::broken(state, ui_state, id);
    let silent = silent(state, id).or(broken.then_some(crate::part_card::BROKEN));
    if let Some(why) = silent {
        ui.interact(r, Id::new(("kabl-kit-row", id)), Sense::hover())
            .on_hover_text(why);
    }
    // The mark greys a broken row, so its text starts from the full ink.
    let ink = if name.is_none() || (silent.is_some() && !broken) {
        th.ink2
    } else {
        th.ink
    };
    let Some(label) = kit::face::face_font(&st, Role::Label, z) else {
        if broken {
            crate::part_card::mark_broken(painter, &st, th, z, r, r);
        }
        return;
    };
    let values = kit::face::face_font(&st, Role::Value, z);
    // The mark takes the place of the level, pan and tune.
    let mut mark = Rect::NOTHING;
    for &(col, x, w) in &face.columns {
        let room = (w - 2.0 * PAD) * z;
        let at = pos2(r.left() + (x + w / 2.0) * z, r.center().y);
        match col {
            Col::Jack(..) => {}
            Col::Level | Col::Pan | Col::Tune if broken => {
                mark = mark.union(Rect::from_center_size(at, vec2(w * z, r.height())));
            }
            Col::Hit => {
                let text = name.as_deref().unwrap_or("Empty");
                let inner = 6.0 * z;
                let g = crate::jack_label(painter, text, label.clone(), ink, room - 2.0 * inner);
                let chip = Rect::from_center_size(
                    at,
                    vec2(g.size().x + 2.0 * inner, (24.0 * z).max(g.size().y)),
                );
                if name.is_some() {
                    let edge = Stroke::new(1.0, st.roles.line2);
                    let round = CornerRadius::same((4.0 * z) as u8);
                    painter.rect_stroke(chip, round, edge, egui::StrokeKind::Inside);
                }
                painter.galley(chip.center() - g.size() / 2.0, g, ink);
            }
            Col::MuteSolo => {
                for (param, text, dx) in [("mute", "M", -0.25), ("solo", "S", 0.25)] {
                    let on = value(state, id, param) >= 0.5;
                    let at = at + vec2(dx * w * z, 0.0);
                    if on {
                        let lit = Rect::from_center_size(at, vec2(18.0, 18.0) * z);
                        let round = CornerRadius::same((3.0 * z) as u8);
                        painter.rect_filled(lit, round, st.roles.accent);
                        fitted(painter, at, text, &label, st.roles.on_accent, room / 2.0);
                    } else if values.is_some() {
                        fitted(painter, at, text, &label, th.ink2, room / 2.0);
                    }
                }
            }
            _ => match (&values, col) {
                (Some(font), _) => {
                    fitted(painter, at, &cell(state, id, col), font, ink, room);
                }
                // Zoomed out, a single note keeps its name; no other value is drawn.
                (None, Col::Note) => {
                    if let [one] = notes(state, id)[..] {
                        let name = crate::browser::note_name(one);
                        fitted(painter, at, &name, &label, ink, room);
                    }
                }
                _ => {}
            },
        }
    }
    if broken {
        crate::part_card::mark_broken(painter, &st, th, z, r, mark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kabl_core::{CableState, ModuleState};

    #[test]
    fn a_kit_lights_the_cables_of_its_slots() {
        let mut p = PatchState::new();
        for (id, kind) in [
            (1, KIT_KIND),
            (2, SLOT_KIND),
            (3, SLOT_KIND),
            (4, "seq"),
            (5, "out"),
        ] {
            let m = ModuleState {
                kind: kind.into(),
                pos: Default::default(),
                params: Default::default(),
            };
            p.modules.insert(id, m);
        }
        let jack = |id, port: &str| PortRef::Module {
            id,
            port: port.into(),
        };
        let cable = |from, to| CableState {
            from,
            to,
            params: Default::default(),
            steps: Vec::new(),
        };
        p.cables.insert(1, cable(jack(2, "out"), jack(1, "slots")));
        p.cables.insert(2, cable(jack(3, "out"), jack(1, "slots")));
        let gate = cable(jack(4, "gate"), jack(2, "gate"));
        let other = cable(jack(4, "gate"), jack(3, "gate"));
        let out = cable(jack(1, "out"), jack(5, "in"));
        let lay = crate::rack::layout(&p, &Default::default());
        let lit = |selected, hovered| {
            let lit = Lit::new(&lay, selected, hovered);
            [&gate, &other, &out].map(|c| lit.touches(c))
        };
        assert_eq!(lit(Some(1), None), [true; 3]);
        // The pointer on a row is on that slot, elsewhere on the card on the kit.
        let row = lay.get(2).unwrap().face.center();
        assert_eq!(under(&lay, row), Some(2));
        let card = lay.get(1).unwrap().face;
        assert_eq!(under(&lay, card.left_top() + vec2(5.0, 5.0)), Some(1));
        assert_eq!(lit(None, Some(2)), [true, false, false]);
        assert_eq!(lit(Some(5), None), [false, false, true]);
        assert_eq!(lit(None, None), [false; 3]);
    }
}
