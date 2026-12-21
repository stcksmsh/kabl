//! A part's card (docs/presets/ORGANISATION.md 5.1): the face of a `sound` module shows the
//! referenced Sound's performance-panel pins and its named macros as knobs, and nothing else.
//! Turning one writes the part's own stored value (`k.<inner>.<param>` or `mN` on the
//! reference, never the Sound's modules); a double-click removes it, so the part follows the
//! Sound again. A "Keys" tag marks the part the keyboard plays.

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::{pos2, vec2, Align2, CornerRadius, Id, Painter, Rect, Sense, Ui};
use kabl_core::sound_ref::{Linked, SOUND_KIND};
use kabl_core::{ModuleId, Op, ParamTarget, PatchState, PortRef};
use kabl_modules::builtins::MACRO_INFO;
use kabl_modules::ParamInfo;

use crate::rack::{Decor, Placed};
use crate::theme::Theme;
use crate::{kit, perform, routing, style, PatchEditor, UiState, Xf};

/// The most knobs a card shows; the rest are counted in a `+N` caption.
pub const MAX: usize = 16;
/// Knob radius and pitch on the card (the rack's small knob).
const KNOB_R: f32 = 16.0;
pub const PITCH: f32 = 56.0;
/// The caption line above the knobs: `+N` on the left, the Keys tag on the right.
const TAG_H: f32 = 16.0;
const ROW_GAP: f32 = 8.0;
/// Pixels of vertical drag for the whole knob travel, as on every rack knob.
const SWEEP_PX: f32 = 150.0;

/// One knob of a part's card.
#[derive(Debug, Clone)]
pub struct PartControl {
    /// The stored param on the reference: `k.<inner>.<param>` for a pin, `mN` for a macro.
    pub key: String,
    pub label: String,
    pub info: &'static ParamInfo,
    /// The part's own value, else the Sound's, else the param's default.
    pub value: f32,
}

/// The Sound part `id` refers to, when it can be found.
fn linked(state: &PatchState, id: ModuleId) -> Option<Arc<Linked>> {
    if state.modules.get(&id)?.kind != SOUND_KIND {
        return None;
    }
    crate::library::link(&state.sounds.get(&id)?.preset)
}

/// Every control of the card, before the [`MAX`] cut: the valid pins in panel order, then the
/// named macros no pin already showed, m1..m8. A pin on a named macro is that macro (`mN`), as
/// the engine maps both keys to the same inner param. Buttons and params the inner module lacks
/// are skipped, as the engine skips them.
fn all(state: &PatchState, id: ModuleId) -> Vec<PartControl> {
    let Some(l) = linked(state, id).filter(|l| l.supported) else {
        return Vec::new();
    };
    let own = state.modules.get(&id).map(|m| &m.params);
    let inner = |m: ModuleId, p: &str| l.state.modules.get(&m)?.params.get(p).copied();
    let control = |key: String, label: String, info: &'static ParamInfo, inner: Option<f32>| {
        let value = own
            .and_then(|o| o.get(&key).copied())
            .or(inner)
            .unwrap_or(info.default);
        PartControl {
            key,
            label,
            info,
            value,
        }
    };
    let mut out = Vec::new();
    let mut macros_shown = BTreeSet::new();
    for pin in perform::pins(&l.state) {
        if !l.pins.contains(&(pin.id, pin.key.clone())) {
            continue;
        }
        let Some(info) = perform::pin_param(&l.state, &pin) else {
            continue;
        };
        let key = if l.macros.get(&pin.key) == Some(&pin.id) {
            macros_shown.insert(pin.key.clone());
            pin.key.clone()
        } else {
            format!("k.{}.{}", pin.id, pin.key)
        };
        let label = perform::pin_label(&l.state, &pin);
        out.push(control(key, label, info, inner(pin.id, &pin.key)));
    }
    for (key, &m) in &l.macros {
        if macros_shown.contains(key) {
            continue;
        }
        let Some(info) = MACRO_INFO.params.iter().find(|p| p.name == key) else {
            continue;
        };
        let label = crate::macro_name(&l.state, m, key).unwrap_or_else(|| key.clone());
        out.push(control(key.clone(), label, info, inner(m, key)));
    }
    out
}

/// How many knobs part `id`'s card shows (the rack sizes the face by it).
pub fn count(state: &PatchState, id: ModuleId) -> usize {
    all(state, id).len().min(MAX)
}

/// Knob centres for `n` knobs in `r` (world units): two rows, the first holding the extra one.
fn centres(r: Rect, n: usize) -> Vec<egui::Pos2> {
    let cols = n.div_ceil(2).max(1);
    let cell = 2.0 * KNOB_R + 34.0;
    let rows = if n > cols { 2.0 } else { 1.0 };
    let h = rows * cell + (rows - 1.0) * ROW_GAP;
    let top = r.top() + TAG_H + ((r.height() - TAG_H - h) / 2.0).max(0.0);
    let x0 = r.center().x - (cols as f32 - 1.0) * PITCH / 2.0;
    (0..n)
        .map(|k| {
            let (row, col) = (k / cols, k % cols);
            pos2(
                x0 + col as f32 * PITCH,
                top + row as f32 * (cell + ROW_GAP) + KNOB_R + 17.0,
            )
        })
        .collect()
}

/// Whether part `id`'s note jacks are free, so the keyboard may play it.
fn uncabled(state: &PatchState, id: ModuleId) -> bool {
    !state.cables.values().any(|c| {
        matches!(&c.to, PortRef::Module { id: to, port }
            if *to == id && matches!(port.as_str(), "gate" | "pitch" | "velocity"))
    })
}

/// Draws part `m`'s card in its `Decor::Part` rect and applies its edits.
pub fn draw(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut Ui,
    painter: &Painter,
    th: &Theme,
    xf: Xf,
    m: &Placed,
) {
    let (id, Decor::Part(r)) = (m.id, m.decor) else {
        return;
    };
    let st = ui_state.style.clone();
    let z = xf.zoom;
    // Label, not Caption: a compact-text style drops captions below full zoom, which would
    // leave the Keys tag blank and the `+N` count missing on a rack zoomed out to fit.
    let caption = kit::face::face_font(&st, style::Role::Label, z);

    if ui_state.keys_part == Some(id) && uncabled(editor.state(), id) {
        let tag = xf.r(Rect::from_min_size(
            pos2(r.right() - 40.0, r.top()),
            vec2(40.0, TAG_H),
        ));
        ui_state.record(format!("part-keys:{id}"), tag);
        painter.rect_filled(tag, CornerRadius::same((3.0 * z) as u8), st.roles.accent);
        if let Some(font) = caption.clone() {
            painter.text(
                tag.center(),
                Align2::CENTER_CENTER,
                "Keys",
                font,
                st.roles.on_accent,
            );
        }
        ui.interact(tag, Id::new(("kabl-part-keys", id)), Sense::hover())
            .on_hover_text("The keyboard plays this part");
    }

    let message = match linked(editor.state(), id) {
        None => Some("Sound not found"),
        Some(l) if !l.supported => Some("Can't play this Sound as a part"),
        Some(_) => None,
    };
    if let Some(msg) = message {
        if let Some(font) = kit::face::face_font(&st, style::Role::Body, z) {
            painter.text(xf.p(r.center()), Align2::CENTER_CENTER, msg, font, th.ink2);
        }
        return;
    }

    let every = all(editor.state(), id);
    let more = every.len().saturating_sub(MAX);
    if more > 0 {
        if let Some(font) = caption {
            let at = xf.p(pos2(r.left(), r.top() + TAG_H / 2.0));
            let t = painter.text(at, Align2::LEFT_CENTER, format!("+{more}"), font, th.ink2);
            ui.interact(t, Id::new(("kabl-part-more", id)), Sense::hover())
                .on_hover_text(format!(
                    "{more} more pins and macros than the card has room for"
                ));
        }
    }
    let shown = &every[..every.len().min(MAX)];
    let label_font = kit::face::face_font(&st, style::Role::Label, z);
    let value_font = kit::face::face_font(&st, style::Role::Value, z);
    for (c, at) in shown.iter().zip(centres(r, shown.len())) {
        let centre = xf.p(at);
        let hit = Rect::from_center_size(centre, egui::Vec2::splat((KNOB_R + 4.0) * 2.0 * z));
        ui_state.record(format!("part:{id}.{}", c.key), hit);
        let resp = ui
            .interact(
                hit,
                Id::new(("kabl-part-knob", id, &c.key)),
                Sense::click_and_drag(),
            )
            .on_hover_text(format!(
                "{}: {}",
                c.label,
                routing::fmt_value(c.info, c.value)
            ));
        if resp.is_pointer_button_down_on() || resp.clicked() {
            ui_state.selected_module = Some(id);
        }
        let target = ParamTarget::Module {
            id,
            param: c.key.clone(),
        };
        let mut value = c.value;
        // The travel so far and whether this drag has written yet, kept across frames so a
        // stepped param still moves under slow drags.
        let held = Id::new(("kabl-part-drag", id, &c.key));
        if resp.drag_started() {
            ui.data_mut(|d| d.insert_temp(held, (c.info.to_norm(c.value), false)));
        }
        if resp.dragged() {
            let dy = resp.drag_delta().y;
            let (mut n, written) = ui
                .data(|d| d.get_temp::<(f32, bool)>(held))
                .unwrap_or((c.info.to_norm(c.value), false));
            if dy != 0.0 {
                let fine = if ui.input(|i| i.modifiers.shift) {
                    0.1
                } else {
                    1.0
                };
                n = (n - dy / SWEEP_PX * fine).clamp(0.0, 1.0);
                value = c.info.from_norm(n);
                editor.set_param_gesture(target.clone(), value, !written);
                ui.data_mut(|d| d.insert_temp(held, (n, true)));
            }
        }
        if resp.double_clicked()
            && editor
                .state()
                .modules
                .get(&id)
                .is_some_and(|m| m.params.contains_key(&c.key))
        {
            editor.edit(vec![Op::UnsetParam { target }]);
            value = all(editor.state(), id)
                .into_iter()
                .find(|o| o.key == c.key)
                .map_or(c.value, |o| o.value);
        }
        let on = resp.hovered() || resp.dragged();
        kit::face::knob(
            painter,
            &st,
            &kit::face::Knob {
                c: centre,
                rs: KNOB_R * z,
                z,
                value: c.info.to_norm(value),
                hover: if on { 1.0 } else { 0.0 },
                inspected: false,
                focused: false,
                arc: st.arc_ink(SOUND_KIND),
            },
        );
        if let Some(font) = label_font.clone() {
            let dy = crate::rack::knob_text_dy(KNOB_R, z, font.size * 1.075);
            painter.text(
                centre - vec2(0.0, dy),
                Align2::CENTER_CENTER,
                &c.label,
                font,
                th.ink,
            );
        }
        if let Some(font) = value_font.clone() {
            let dy = crate::rack::knob_text_dy(KNOB_R, z, font.size * 1.075);
            painter.text(
                centre + vec2(0.0, dy),
                Align2::CENTER_CENTER,
                routing::fmt_value(c.info, value),
                font,
                th.ink2,
            );
        }
    }
}
