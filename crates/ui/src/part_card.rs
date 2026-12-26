//! A part's card (docs/presets/ORGANISATION.md 5.1): the face of a `sound` module shows the
//! referenced Sound's performance-panel pins and its named macros as knobs, and nothing else.
//! Turning one writes the part's own stored value (`k.<inner>.<param>` or `mN` on the
//! reference, never the Sound's modules); a double-click removes it, so the part follows the
//! Sound again. A "Keys" tag marks the part the keyboard plays, and a "Changed" chip a part
//! whose Sound changed since the part was stamped; its menu re-stamps the part or makes it local.
//! A Full / Dry toggle (5.1.1) plays the part with or without its Sound's FX section; it is
//! greyed when the Sound has no FX section that passes the check. A part whose Sound does not
//! compile is greyed and says so ([`broken`]), and a popup names those Sounds ([`broken_notice`]).

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::{pos2, vec2, Align2, CornerRadius, Id, Painter, Rect, Sense, Ui};
use kabl_core::sound_ref::{Linked, SoundRef, DRY, SOUND_KIND};
use kabl_core::{ModuleId, Op, ParamTarget, PatchState};
use kabl_engine::sound_ref::has_partition;
use kabl_modules::builtins::MACRO_INFO;
use kabl_modules::ParamInfo;

use crate::control::BrokenNotice;
use crate::rack::{Decor, Placed};
use crate::theme::Theme;
use crate::wheel::OwnedScroll;
use crate::{kit, perform, routing, style, PatchEditor, UiState, Xf};

/// The most knobs a card shows; the rest are counted in a `+N` caption.
pub const MAX: usize = 16;
/// Knob radius and pitch on the card (the rack's small knob).
const KNOB_R: f32 = 16.0;
pub const PITCH: f32 = 56.0;
/// The caption line above the knobs: the Full / Dry toggle and `+N` on the left, the Keys tag
/// on the right.
const TAG_H: f32 = 16.0;
/// What the card of a broken part and the row of a broken drum read.
pub(crate) const BROKEN: &str = "Broken preset";
/// The Keys tag's width, and the Changed chip's, which sits left of it with a gap.
pub(crate) const KEYS_W: f32 = 40.0;
const CHANGED_W: f32 = 58.0;
/// The Full / Dry toggle's width: what the narrowest card leaves beside Changed and Keys.
const FX_W: f32 = 50.0;
pub(crate) const TAG_GAP: f32 = 4.0;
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

/// Part `id`'s Sound, when it is found, can be played as a part, and is not the version the part
/// was stamped with. A missing or unsupported Sound is never marked or re-stamped.
pub fn changed(state: &PatchState, id: ModuleId) -> Option<Arc<Linked>> {
    let l = linked(state, id).filter(|l| l.supported)?;
    (l.hash != state.sounds.get(&id)?.hash).then_some(l)
}

/// Stamps part `id` with its Sound's current version (hash and name), when [`changed`]. The
/// part's stored values are left as they are.
pub(crate) fn restamp(state: &PatchState, id: ModuleId) -> Option<Op> {
    let l = changed(state, id)?;
    let r = state.sounds.get(&id)?;
    Some(Op::SetSound {
        id,
        value: Some(SoundRef {
            preset: r.preset.clone(),
            hash: l.hash.clone(),
            name: l.name.clone(),
        }),
    })
}

/// Part `id`'s rows, in the Changed chip's menu and the module menu: "Use this version" when
/// the Sound changed, "Make local" when the part can be copied now. True when it drew a row.
pub fn part_menu(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut Ui,
    id: ModuleId,
) -> bool {
    let mut drew = false;
    if let Some(op) = restamp(editor.state(), id) {
        drew = true;
        let r = crate::menu_row(
            ui,
            ui_state,
            "part-accept",
            None,
            "Use this version",
            kit::Tone::Text,
        )
        .on_hover_text("Keep the Sound as it is now; the mark goes away.");
        if r.clicked() {
            editor.edit(vec![op]);
            ui.close();
        }
    }
    if linked(editor.state(), id).is_some_and(|l| l.supported)
        && ui_state.library.is_some()
        && crate::browser::make_local_blocked(ui_state).is_none()
    {
        drew = true;
        let r = crate::menu_row(
            ui,
            ui_state,
            "part-make-local",
            None,
            "Make local",
            kit::Tone::Text,
        )
        .on_hover_text("Copy the Sound to Your Sounds and have this part follow the copy.");
        if r.clicked() {
            if let Err(e) = crate::browser::make_local(editor, ui_state, id) {
                ui_state.last_message = Some(e);
            }
            ui.close();
        }
    }
    drew
}

/// Whether module `id` refers to a preset that does not compile.
pub(crate) fn broken(state: &PatchState, ui_state: &UiState, id: ModuleId) -> bool {
    let sound = state.sounds.get(&id);
    sound.is_some_and(|s| ui_state.broken.contains_key(&s.preset))
}

/// The names of the drums of part `id`'s kit preset that a broken preset silences.
fn broken_drums(state: &PatchState, ui_state: &UiState, id: ModuleId) -> Vec<String> {
    if ui_state.broken.is_empty() {
        return Vec::new();
    }
    let Some(kit) = linked(state, id).filter(|l| l.kit.is_some()) else {
        return Vec::new();
    };
    let names = crate::names::rack_names(&kit.state);
    let drums = kit.state.sounds.keys();
    let drums = drums.filter(|&&slot| broken(&kit.state, ui_state, slot));
    drums.map(|slot| names[slot].clone()).collect()
}

/// Greys what is painted in `r` and marks it: the part or drum there is silent.
pub(crate) fn mark_broken(
    painter: &Painter,
    st: &style::Style,
    th: &Theme,
    z: f32,
    r: Rect,
    text: Rect,
) {
    let warn = kit::tone(st, kit::Tone::Warn);
    painter.rect_filled(r, CornerRadius::ZERO, th.panel.gamma_multiply(0.5));
    broken_outline(painter, st, z, r);
    // Label, not Body, for the zoomed-out rack, as the Keys tag.
    if let Some(font) = kit::face::face_font(st, style::Role::Label, z) {
        let g = painter.layout_no_wrap(BROKEN.into(), font, warn);
        let at = text.center() - g.size() / 2.0;
        painter.rect(
            Rect::from_min_size(at, g.size()).expand2(vec2(6.0, 3.0) * z),
            CornerRadius::same((3.0 * z) as u8),
            th.panel,
            egui::Stroke::new(z, warn),
            egui::StrokeKind::Inside,
        );
        painter.galley(at, g, warn);
    }
}

/// The outline around what a broken preset silences.
fn broken_outline(painter: &Painter, st: &style::Style, z: f32, r: Rect) {
    let outline = egui::Stroke::new((2.0 * z).max(1.0), kit::tone(st, kit::Tone::Warn));
    painter.rect_stroke(r, CornerRadius::ZERO, outline, egui::StrokeKind::Inside);
}

/// The tag of part `m` whose kit preset plays without its broken `drums`: in the free line above
/// the card's `Decor::Part`. An outline around the card where that line cannot be read.
fn broken_drums_tag(
    ui_state: &mut UiState,
    ui: &mut Ui,
    painter: &Painter,
    th: &Theme,
    xf: Xf,
    m: &Placed,
    drums: &[String],
) {
    let Decor::Part(r) = m.decor else {
        return;
    };
    let (st, z) = (ui_state.style.clone(), xf.zoom);
    let Some(font) = kit::face::face_font(&st, style::Role::Label, z) else {
        broken_outline(painter, &st, z, xf.r(m.face));
        return;
    };
    let warn = kit::tone(&st, kit::Tone::Warn);
    let text = match drums.len() {
        1 => "Broken drum",
        _ => "Broken drums",
    };
    let g = painter.layout_no_wrap(text.into(), font, warn);
    let line = xf.p(pos2(r.left(), r.top() - 3.0 - TAG_H / 2.0));
    let size = vec2(g.size().x + 12.0 * z, g.size().y.max(TAG_H * z));
    let tag = Align2::LEFT_CENTER.anchor_size(line, size);
    painter.rect(
        tag,
        CornerRadius::same((3.0 * z) as u8),
        th.panel,
        egui::Stroke::new(z, warn),
        egui::StrokeKind::Inside,
    );
    painter.galley(tag.center() - g.size() / 2.0, g, warn);
    ui.interact(tag, Id::new(("kabl-broken-drums", m.id)), Sense::hover())
        .on_hover_text(format!(
            "Silent, their presets are broken: {}",
            drums.join(", ")
        ));
    ui_state.record(format!("part-broken-drums:{}", m.id), tag);
}

/// The popup of a piece that opened with broken presets: each once, with the parts and drums on
/// it.
pub(crate) fn broken_notice(state: &PatchState, ui_state: &mut UiState, ctx: &egui::Context) {
    if ui_state.broken_notice != BrokenNotice::Open {
        return;
    }
    let st = ui_state.style.clone();
    let names = crate::names::rack_names(state);
    let kits = kabl_engine::sound_ref::members(state);
    let linker = crate::library::linker();
    let user = |id: &ModuleId| {
        let kit = kits.iter().find(|(_, slots)| slots.contains(id));
        match kit {
            Some((kit, _)) => format!("{} in {}", names[id], names[kit]),
            None => names[id].clone(),
        }
    };
    let mut button = None;
    let closed = kit::g4::modal_framed(
        ctx,
        &st,
        "dlg-broken-preset",
        kit::g4::Size::M,
        "Broken presets",
        |ui| {
            let mut line = |role, tone, text: String| kit::paragraph(ui, &st, role, tone, text);
            line(
                style::Role::Body,
                kit::Tone::Text,
                "These presets have an error and cannot play. The parts and drums that use them \
                 are silent; the rest of the piece plays."
                    .into(),
            );
            // The list scrolls, so the button stays on screen.
            egui::ScrollArea::vertical()
                .id_salt("dlg-broken-preset-list")
                .auto_shrink([false, true])
                .max_height(240.0)
                .show_owned(ui, |ui| {
                    let mut line =
                        |role, tone, text: String| kit::paragraph(ui, &st, role, tone, text);
                    for (preset, b) in ui_state.broken.iter() {
                        let on = |p: &PatchState| -> Vec<ModuleId> {
                            let on = p.sounds.iter().filter(|(_, s)| s.preset == *preset);
                            on.map(|(&id, _)| id).collect()
                        };
                        let mut users: Vec<_> = on(state).iter().map(&user).collect();
                        for (part, kit) in crate::control::kit_presets(state, &linker) {
                            let drums = crate::names::rack_names(&kit.state);
                            for slot in on(&kit.state) {
                                users.push(format!("{} in {}", drums[&slot], names[&part]));
                            }
                        }
                        users.sort();
                        line(style::Role::Label, kit::Tone::Warn, b.name.clone());
                        let used = format!("Used by {}. Error: {}.", users.join(", "), b.error);
                        line(style::Role::Body, kit::Tone::Text2, used);
                    }
                });
            let mut line = |role, tone, text: String| kit::paragraph(ui, &st, role, tone, text);
            line(
                style::Role::Body,
                kit::Tone::Text,
                "To hear them again, open the preset and repair it, or choose another one for \
                 the part or drum."
                    .into(),
            );
        },
        |_| {},
        |ui| button = Some(ui.add(kit::Button::new(&st, "Close").g4(32.0))),
    );
    let button = button.filter(|b| {
        ui_state.record("broken-preset:close".into(), b.rect);
        b.clicked()
    });
    if closed || button.is_some() {
        ui_state.broken_notice = BrokenNotice::Closed;
    }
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

/// The "Keys" tag of a part's or a drum kit's card in `tag` (screen px), recorded as `key`.
pub(crate) fn keys_tag(
    ui_state: &mut UiState,
    ui: &mut Ui,
    painter: &Painter,
    tag: Rect,
    z: f32,
    key: String,
    tip: &str,
) {
    let st = ui_state.style.clone();
    painter.rect_filled(tag, CornerRadius::same((3.0 * z) as u8), st.roles.accent);
    if let Some(font) = kit::face::face_font(&st, style::Role::Label, z) {
        painter.text(
            tag.center(),
            Align2::CENTER_CENTER,
            "Keys",
            font,
            st.roles.on_accent,
        );
    }
    ui.interact(tag, Id::new(("kabl-keys-tag", &key)), Sense::hover())
        .on_hover_text(tip);
    ui_state.record(key, tag);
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

    let keys = ui_state.keys_part == Some(id) && crate::control::uncabled(editor.state(), id);
    if keys {
        let tag = xf.r(Rect::from_min_size(
            pos2(r.right() - KEYS_W, r.top()),
            vec2(KEYS_W, TAG_H),
        ));
        let key = format!("part-keys:{id}");
        keys_tag(
            ui_state,
            ui,
            painter,
            tag,
            z,
            key,
            "The keyboard plays this part",
        );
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
    if broken(editor.state(), ui_state, id) {
        mark_broken(painter, &st, th, z, xf.r(m.face), xf.r(r));
        return;
    }

    let drums = broken_drums(editor.state(), ui_state, id);
    if !drums.is_empty() {
        broken_drums_tag(ui_state, ui, painter, th, xf, m, &drums);
    }

    fx_toggle(editor, ui_state, ui, painter, th, xf, m);

    if changed(editor.state(), id).is_some() {
        let right = if keys {
            r.right() - KEYS_W - TAG_GAP
        } else {
            r.right()
        };
        let chip = xf.r(Rect::from_min_size(
            pos2(right - CHANGED_W, r.top()),
            vec2(CHANGED_W, TAG_H),
        ));
        ui_state.record(format!("part-changed:{id}"), chip);
        let warn = kit::tone(&st, kit::Tone::Warn);
        painter.rect_stroke(
            chip,
            CornerRadius::same((3.0 * z) as u8),
            egui::Stroke::new(z, warn),
            egui::StrokeKind::Inside,
        );
        if let Some(font) = caption.clone() {
            painter.text(chip.center(), Align2::CENTER_CENTER, "Changed", font, warn);
        }
        let resp = ui
            .interact(chip, Id::new(("kabl-part-changed", id)), Sense::click())
            .on_hover_text(
                "This Sound changed since the piece was saved. Saving the piece keeps the new \
                 version.",
            );
        egui::Popup::menu(&resp)
            .frame(kit::popover_frame(&st))
            .width(180.0)
            .show(|ui| {
                part_menu(editor, ui_state, ui, id);
            });
    }

    let every = all(editor.state(), id);
    let more = every.len().saturating_sub(MAX);
    if more > 0 {
        if let Some(font) = caption {
            let at = xf.p(pos2(r.left() + FX_W + TAG_GAP, r.top() + TAG_H / 2.0));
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

/// Part `m`'s Full / Dry toggle at the left of the caption row. A click sets or unsets the
/// part's `dry` param in one undo step. Greyed, inert and showing Full when the Sound has no FX
/// section that passes the check; a stored `dry` is kept then.
fn fx_toggle(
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
    let Some(l) = linked(editor.state(), id) else {
        return;
    };
    let z = xf.zoom;
    let st = &ui_state.style;
    let (accent, on_accent) = (st.roles.accent, st.roles.on_accent);
    let font = kit::face::face_font(st, style::Role::Label, z);
    let enabled = has_partition(&l);
    let dry = enabled
        && editor
            .state()
            .modules
            .get(&id)
            .and_then(|m| m.params.get(DRY))
            .is_some_and(|&v| v >= 0.5);
    let chip = xf.r(Rect::from_min_size(r.left_top(), vec2(FX_W, TAG_H)));
    let round = CornerRadius::same((3.0 * z) as u8);
    let (full, dry_half) = chip.split_left_right_at_fraction(0.5);
    let active = if dry { dry_half } else { full };
    painter.rect_stroke(
        chip,
        round,
        egui::Stroke::new(z, th.ink2),
        egui::StrokeKind::Inside,
    );
    let on_ink = if enabled {
        painter.rect_filled(active, round, accent);
        on_accent
    } else {
        painter.rect_stroke(
            active,
            round,
            egui::Stroke::new(z, th.ink2),
            egui::StrokeKind::Inside,
        );
        th.ink2
    };
    if let Some(font) = font {
        for (half, text) in [(full, "Full"), (dry_half, "Dry")] {
            let ink = if half == active { on_ink } else { th.ink2 };
            painter.text(
                half.center(),
                Align2::CENTER_CENTER,
                text,
                font.clone(),
                ink,
            );
        }
    }
    ui_state.record(format!("part-fx:{id}"), chip);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui
        .interact(chip, Id::new(("kabl-part-fx", id)), sense)
        .on_hover_text(if enabled {
            "Full plays the Sound's own effects; Dry leaves them out."
        } else {
            "This Sound has no FX section to leave out."
        });
    if !enabled {
        return;
    }
    if resp.is_pointer_button_down_on() || resp.clicked() {
        ui_state.selected_module = Some(id);
    }
    if resp.clicked() {
        let target = ParamTarget::Module {
            id,
            param: DRY.into(),
        };
        editor.edit(vec![if dry {
            Op::UnsetParam { target }
        } else {
            Op::SetParam { target, value: 1.0 }
        }]);
    }
}
