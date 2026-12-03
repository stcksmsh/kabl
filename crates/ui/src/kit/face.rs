//! Module-face recipes: material, hardware, title, knob, jack, readouts and the display frame
//! and trace. Colours come from the theme's roles and the face's section palette, shapes from
//! the recipe slots; callers pass the zoom `z` and a screen-space position.

use crate::style::Shadow;
use crate::style::{
    alpha, mix, CompactText, DisplayFrame, DisplayTrace, FaceHardware, FaceMaterial, FaceTitle,
    JackRecipe, KnobBody, KnobMod, KnobScale, KnobValue, Role, Style, TEXT_FLOOR,
};
use egui::{
    epaint::Mesh, pos2, vec2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke,
    StrokeKind,
};
use std::sync::Arc;

/// Face text smaller than this on screen is left out: it would be noise, and the 11 px floor
/// would make it collide with its neighbours.
pub const HIDE_BELOW: f32 = 9.5;

/// The font of a type role at zoom `z`, never below the 11 px floor; `None` when the scaled text
/// is too small to read.
pub fn face_font(st: &Style, role: Role, z: f32) -> Option<FontId> {
    sized(st, role, z, HIDE_BELOW)
}

/// A module's name stays readable lower than the rest, so a zoomed-out rack still says what is
/// what.
fn title_font(st: &Style, z: f32) -> Option<FontId> {
    if st.slots.face.compact == CompactText::Hold {
        let t = st.type_role(Role::H3);
        return Some(FontId::new(
            (t.size * z).max(HOLD_TITLE),
            t.font.family(st.fonts_ready),
        ));
    }
    sized(st, Role::H3, z, 6.0)
}

/// Compact tier (`CompactText::Hold`): the smallest face text and title, in screen px.
pub const HOLD_FLOOR: f32 = 9.5;
const HOLD_TITLE: f32 = 10.5;
/// Zoom below which no face text is drawn under `Hold` (the overview tier) and above which
/// values and captions are drawn again (the full tier).
const OVERVIEW_BELOW: f32 = 0.55;
pub(crate) const FULL_FROM: f32 = 0.864;

/// Whether `z` is in the overview tier of a `Hold` style: no face text, not even the `+N` chip.
pub fn overview(st: &Style, z: f32) -> bool {
    st.slots.face.compact == CompactText::Hold && z < OVERVIEW_BELOW
}

/// Whether `z` is in the compact tier of a `Hold` style: held text, which is dropped where it
/// does not fit its slot (PLAN section 5), instead of overlapping its neighbours.
pub fn compact_tier(st: &Style, z: f32) -> bool {
    st.slots.face.compact == CompactText::Hold && (OVERVIEW_BELOW..FULL_FROM).contains(&z)
}

fn sized(st: &Style, role: Role, z: f32, hide_below: f32) -> Option<FontId> {
    let t = st.type_role(role);
    if st.slots.face.compact == CompactText::Hold {
        let value_like = matches!(role, Role::Value | Role::Caption);
        if z < OVERVIEW_BELOW || (value_like && z < FULL_FROM) {
            return None;
        }
        return Some(FontId::new(
            (t.size * z).max(HOLD_FLOOR),
            t.font.family(st.fonts_ready),
        ));
    }
    (t.size * z >= hide_below)
        .then(|| FontId::new((t.size * z).max(TEXT_FLOOR), t.font.family(st.fonts_ready)))
}

/// The font of a selector's option names. A selector's text is the control itself, not a value
/// readout, so the compact tier keeps it (held at the floor size) instead of dropping it.
pub fn selector_font(st: &Style, z: f32) -> Option<FontId> {
    face_font(st, Role::Value, z).or_else(|| {
        compact_tier(st, z).then(|| {
            let t = st.type_role(Role::Value);
            FontId::new((t.size * z).max(HOLD_FLOOR), t.font.family(st.fonts_ready))
        })
    })
}

/// Angle (radians from 12 o'clock, clockwise) of knob travel `n` on the 270° scale.
pub fn travel_angle(n: f32) -> f32 {
    (-135.0 + n.clamp(0.0, 1.0) * 270.0).to_radians()
}

pub fn on_circle(c: Pos2, radius: f32, angle: f32) -> Pos2 {
    c + vec2(angle.sin(), -angle.cos()) * radius
}

/// Points of the knob-travel arc `n0..n1` at `radius`.
pub fn arc_pts(c: Pos2, radius: f32, n0: f32, n1: f32) -> Vec<Pos2> {
    let (a0, a1) = (travel_angle(n0.min(n1)), travel_angle(n0.max(n1)));
    let steps = (((a1 - a0).abs() / 0.08).ceil() as usize).max(1);
    (0..=steps)
        .map(|i| on_circle(c, radius, a0 + (a1 - a0) * i as f32 / steps as f32))
        .collect()
}

/// A vertical gradient `top` to `bottom` over `rect` with the corners rounded by `r`: two caps
/// (the end colours, a few px of the ramp) and a mesh between them.
fn gradient_rect(p: &Painter, rect: Rect, r: u8, top: Color32, bottom: Color32) {
    let rr = (r as f32).min(rect.height() / 2.0);
    let t = rr / rect.height().max(1.0);
    let (c0, c1) = (mix(top, bottom, t), mix(top, bottom, 1.0 - t));
    let cap = |nw, ne, sw, se| CornerRadius { nw, ne, sw, se };
    let r = rr as u8;
    p.rect_filled(
        Rect::from_min_size(rect.min, vec2(rect.width(), rr)),
        cap(r, r, 0, 0),
        c0,
    );
    p.rect_filled(
        Rect::from_min_max(pos2(rect.left(), rect.bottom() - rr), rect.max),
        cap(0, 0, r, r),
        c1,
    );
    let mut mesh = Mesh::default();
    mesh.colored_vertex(pos2(rect.left(), rect.top() + rr), c0);
    mesh.colored_vertex(pos2(rect.right(), rect.top() + rr), c0);
    mesh.colored_vertex(pos2(rect.right(), rect.bottom() - rr), c1);
    mesh.colored_vertex(pos2(rect.left(), rect.bottom() - rr), c1);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}

fn face_shadow(s: Shadow) -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: [0, s.dy as i8],
        blur: s.blur as u8,
        spread: 0,
        color: alpha(Color32::BLACK, s.alpha),
    }
}

/// The colours at the top and bottom of a face's fill: the style's own ends, else (Line art)
/// the flat `base`, else the ends derived from `base` and the style's `gradient`. `surface`
/// paints exactly this, and `fill_at` reads it.
fn face_ends(st: &Style, base: Color32) -> (Color32, Color32) {
    let f = &st.slots.face;
    if f.top.a() > 0 && f.bottom.a() > 0 {
        (f.top, f.bottom)
    } else if f.material == FaceMaterial::Line {
        (base, base)
    } else {
        (
            mix(base, Color32::WHITE, f.gradient * 0.8),
            mix(base, Color32::BLACK, f.gradient * 0.65),
        )
    }
}

/// The face fill at screen height `y`: what `surface` paints there. A label's backing uses it,
/// so the backing is invisible on any face.
pub fn fill_at(st: &Style, face: Rect, y: f32, base: Color32) -> Color32 {
    let (top, bottom) = face_ends(st, base);
    let t = if face.height() > 0.0 {
        ((y - face.top()) / face.height()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    mix(top, bottom, t)
}

/// The face: shadow, material, edge and the corner hardware.
pub fn surface(p: &Painter, st: &Style, rect: Rect, base: Color32, edge: Color32, z: f32) {
    let f = &st.slots.face;
    let cr = CornerRadius::same(f.radius);
    let edge = if f.edge.a() > 0 { f.edge } else { edge };
    let (top, bottom) = face_ends(st, base);
    if f.material != FaceMaterial::Flat {
        let sh = f.own_shadow.unwrap_or(st.shadows[f.shadow.min(2)]);
        if sh.alpha > 0 {
            // A pre-blurred nine-slice texture: sixteen vertices instead of a tessellated feather.
            let tex = super::blur::drop_shadow(
                p.ctx(),
                rect.translate(egui::vec2(0.0, sh.dy)),
                f32::from(f.radius),
                sh.blur,
                sh.alpha,
            );
            p.add(tex.unwrap_or_else(|| face_shadow(sh).as_shape(rect, cr).into()));
        }
    }
    if f.material == FaceMaterial::Line {
        // Line art: the surface colour (or a faint gradient), one hairline edge, screws; no gloss
        // or grain.
        if top == bottom {
            p.rect_filled(rect, cr, base);
        } else {
            gradient_rect(p, rect, f.radius, top, bottom);
        }
        p.rect_stroke(rect, cr, Stroke::new(1.0, edge), StrokeKind::Inside);
        hardware(p, st, rect, z);
        return;
    }
    gradient_rect(p, rect, f.radius, top, bottom);
    if f.material == FaceMaterial::Lacquer && f.gloss > 0.0 {
        // Continuous top light: fades out over the whole face, so no edge cuts the content.
        let mut mesh = Mesh::default();
        let lit = Color32::from_white_alpha((f.gloss * 255.0) as u8);
        mesh.colored_vertex(rect.left_top(), lit);
        mesh.colored_vertex(rect.right_top(), lit);
        mesh.colored_vertex(rect.right_bottom(), Color32::TRANSPARENT);
        mesh.colored_vertex(rect.left_bottom(), Color32::TRANSPARENT);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        p.add(Shape::mesh(mesh));
    }
    if f.grain > 0.0 && z >= 0.5 {
        let a = (f.grain * 100.0) as u8;
        let mut y = rect.top() + 3.0;
        let mut lines = Vec::new();
        while y < rect.bottom() {
            lines.push(Shape::line_segment(
                [pos2(rect.left() + 1.0, y), pos2(rect.right() - 1.0, y)],
                Stroke::new(0.5, Color32::from_white_alpha(a)),
            ));
            y += 5.0;
        }
        p.extend(lines);
    }
    p.rect_stroke(rect, cr, Stroke::new(1.0, edge), StrokeKind::Inside);
    let lit = if f.material == FaceMaterial::Satin {
        f.highlight.max(38)
    } else {
        f.highlight
    };
    if lit > 0 {
        let inset = if f.material == FaceMaterial::Satin {
            1.0
        } else {
            f.radius as f32 * 0.6 + 1.0
        };
        p.line_segment(
            [
                rect.left_top() + vec2(inset, 1.0),
                rect.right_top() + vec2(-inset, 1.0),
            ],
            Stroke::new(1.0, Color32::from_white_alpha(lit)),
        );
    }
    if f.material != FaceMaterial::Flat || f.hardware != FaceHardware::None {
        hardware(p, st, rect, z);
    }
}

/// Corner nut centres of a `w` x `h` face, in face units from its top left. A face under 100
/// wide (Split, Join) has its three jacks across the bottom, so it keeps only the top pair.
pub fn screw_points(w: f32, h: f32) -> Vec<Pos2> {
    let ys: &[f32] = if w < 100.0 { &[9.0] } else { &[9.0, h - 9.0] };
    ys.iter()
        .flat_map(|&y| [pos2(9.0, y), pos2(w - 9.0, y)])
        .collect()
}

/// The corner nuts or screws.
pub fn hardware(p: &Painter, st: &Style, rect: Rect, z: f32) {
    let f = &st.slots.face;
    let nut = mix(st.roles.knob, st.roles.knob_hi, 0.35);
    let nut_edge = mix(st.roles.knob, st.roles.knob_hi, 0.8);
    if f.hardware != FaceHardware::None {
        for at in screw_points(rect.width() / z, rect.height() / z) {
            let c = rect.min + at.to_vec2() * z;
            p.circle_filled(c, 3.5 * z, nut);
            p.circle_stroke(c, 3.5 * z, Stroke::new(1.0, nut_edge));
            if f.hardware == FaceHardware::Screws {
                p.line_segment(
                    [c - vec2(2.4, 0.0) * z, c + vec2(2.4, 0.0) * z],
                    Stroke::new(1.0, nut_edge),
                );
            }
        }
    }
}

/// The module's name and its tag line. Returns the name's rect. `avoid` is the screen rects of
/// face content (jacks and their labels, knobs, displays): a left-aligned title that would
/// touch any of them is set centred instead, as the centred recipes are.
#[allow(clippy::too_many_arguments)]
/// The name a face shows when the full one does not fit beside the `+N` chip (PLAN section 4:
/// short name, never an ellipsis). Unlisted names are already short.
pub fn short_title(name: &str) -> &str {
    match name {
        "VA Oscillator" => "VA Osc",
        "SVF Filter" => "SVF",
        "ADSR Envelope" => "ADSR",
        "Ladder Filter" => "Ladder",
        "Comb Filter" => "Comb",
        "Wavetable Oscillator" => "Wavetable",
        "FM Operator" => "FM Op",
        "FM Voice (6 operators)" => "FM Voice",
        "Ring Modulator" => "Ring Mod",
        "Sample & Hold" => "S&H",
        "Comparator" => "Comp",
        "Crossfade" => "X-Fade",
        "Quantizer" => "Quant",
        "Attenuverter" => "Atten",
        "Compressor" => "Comp",
        "Arpeggiator" => "Arp",
        "Bitcrusher" => "Crush",
        _ => name,
    }
}

/// The text a title measures as: condensed-caps titles are drawn in capitals.
pub fn title_text(st: &Style, name: &str) -> String {
    if st.slots.face.title == FaceTitle::CondCaps {
        name.to_uppercase()
    } else {
        name.to_string()
    }
}

/// Room for a title on the row at screen `y`: from the left margin to the nearest thing in the
/// header band (`avoid`), or the `+N` chip's place, less a gap.
pub fn title_room_beside(face: Rect, z: f32, y: f32, avoid: &[Rect]) -> f32 {
    let right = avoid
        .iter()
        .filter(|a| a.top() < y + 8.0 * z && a.bottom() > y - 8.0 * z && a.left() > face.center().x)
        .map(|a| a.left())
        .fold(face.right() - 46.0 * z, f32::min);
    right - 10.0 * z - (face.left() + 12.0 * z)
}

/// Room for a title: the face less the `+N` chip, its gap and the side margin.
pub fn title_room(face_w: f32, z: f32) -> f32 {
    face_w - 66.0 * z
}

#[allow(clippy::too_many_arguments)]
pub fn title(
    p: &Painter,
    st: &Style,
    face: Rect,
    z: f32,
    name: &str,
    tag: &str,
    ink: Color32,
    ink2: Color32,
    avoid: &[Rect],
) -> Rect {
    let cx = face.center().x;
    let cond = st.slots.face.title == FaceTitle::CondCaps;
    let y = face.top() + if cond { 19.7 } else { 26.0 } * z;
    let y_tag = face.top() + if cond { 38.0 } else { 43.0 } * z;
    let mut rect = Rect::NOTHING;
    let name = match title_font(st, z) {
        Some(f)
            if p.layout_no_wrap(title_text(st, name), f.clone(), ink)
                .size()
                .x
                * 1.06
                > title_room_beside(face, z, y, avoid) =>
        {
            short_title(name)
        }
        _ => name,
    };
    let dot = st.slots.face.title == FaceTitle::LeftDot;
    let x0 = face.left() + if dot { 32.0 } else { 12.0 } * z;
    let left = st.slots.face.title != FaceTitle::CapsRule && {
        let size = |text: &str, font: Option<FontId>| {
            font.map_or(egui::Vec2::ZERO, |f| {
                p.layout_no_wrap(text.to_string(), f, ink).size()
            })
        };
        let n = size(name, title_font(st, z));
        let t = size(tag, face_font(st, Role::Caption, z));
        let name_r = Rect::from_min_size(pos2(x0, y - n.y / 2.0), n);
        let tag_r = Rect::from_min_size(pos2(x0, y_tag - t.y / 2.0), t);
        // Too wide for the room right of the dot: centre it, as the centred recipes do.
        name_r.max.x <= face.right() - 6.0 * z
            && tag_r.max.x <= face.right() - 6.0 * z
            && !avoid
                .iter()
                .any(|a| a.intersects(name_r) || a.intersects(tag_r))
    };
    let kind = match st.slots.face.title {
        FaceTitle::CapsRule => FaceTitle::CapsRule,
        FaceTitle::CondCaps => FaceTitle::CondCaps,
        _ if left => FaceTitle::LeftDot,
        _ => FaceTitle::Centered,
    };
    if let Some(mut font) = title_font(st, z) {
        // Keep clear of the "+N" chip on the right: a long name steps down a size.
        let w = p
            .layout_no_wrap(name.to_string(), font.clone(), ink)
            .size()
            .x;
        if w > face.width() - 100.0 * z {
            font.size = (font.size * 0.8).max(TEXT_FLOOR);
        }
        rect = match kind {
            FaceTitle::CondCaps => cond_draw(p, pos2(x0, y), name, &font, ink),
            FaceTitle::Centered => {
                p.text(pos2(cx, y), egui::Align2::CENTER_CENTER, name, font, ink)
            }
            FaceTitle::LeftDot => {
                if dot {
                    p.circle_filled(pos2(face.left() + 22.0 * z, y), 4.0 * z, st.roles.accent);
                }
                p.text(pos2(x0, y), egui::Align2::LEFT_CENTER, name, font, ink)
            }
            FaceTitle::CapsRule => {
                let r = p.text(
                    pos2(cx, y),
                    egui::Align2::CENTER_CENTER,
                    name.to_uppercase(),
                    font,
                    ink,
                );
                p.line_segment(
                    [
                        pos2(face.left() + 18.0 * z, y + 13.0 * z),
                        pos2(face.right() - 18.0 * z, y + 13.0 * z),
                    ],
                    Stroke::new(1.0, alpha(ink2, 120)),
                );
                r
            }
        };
    }
    if let Some(font) = face_font(st, Role::Caption, z) {
        let at = pos2(cx, y_tag);
        match kind {
            FaceTitle::LeftDot | FaceTitle::CondCaps => {
                p.text(pos2(x0, at.y), egui::Align2::LEFT_CENTER, tag, font, ink2);
            }
            _ => {
                p.text(at, egui::Align2::CENTER_CENTER, tag, font, ink2);
            }
        }
    }
    rect
}

/// Condensed caps title: uppercase with +0.07 em tracking, drawn glyph by glyph because egui
/// has no letter spacing. `at` is the left end, vertically centred. Returns the text rect.
pub fn cond_draw(p: &Painter, at: Pos2, text: &str, font: &FontId, col: Color32) -> Rect {
    let up = text.to_uppercase();
    let track = 0.07 * font.size;
    let mut prefix = String::new();
    for ch in up.chars() {
        let x = if prefix.is_empty() {
            0.0
        } else {
            p.layout_no_wrap(prefix.clone(), font.clone(), col).size().x
                + track * prefix.chars().count() as f32
        };
        p.text(
            at + vec2(x, 0.0),
            egui::Align2::LEFT_CENTER,
            ch,
            font.clone(),
            col,
        );
        prefix.push(ch);
    }
    let w = p.layout_no_wrap(up.clone(), font.clone(), col).size().x
        + track * up.chars().count().saturating_sub(1) as f32;
    Rect::from_min_size(at - vec2(0.0, font.size * 0.5), vec2(w, font.size))
}

/// A knob in the theme's body, scale and value-marker recipes. `rs` is the screen radius.
pub struct Knob {
    pub c: Pos2,
    pub rs: f32,
    pub z: f32,
    /// Knob travel, 0..=1.
    pub value: f32,
    /// Pointer hover or drag, eased 0..=1 over the hover token: a thin neutral ring.
    pub hover: f32,
    /// The inspected knob: an accent halo and ring, apart from hover and focus.
    pub inspected: bool,
    /// Keyboard focus: a crisp 2 px accent ring, offset 2 from the rim.
    pub focused: bool,
    /// Colour of the value arc: the accent, or the module's family ink (look B).
    pub arc: Color32,
}

pub fn knob(p: &Painter, st: &Style, k: &Knob) {
    let (c, rs, z) = (k.c, k.rs, k.z);
    let r = &st.roles;
    let ks = &st.slots.knob;
    let solid = ks.body == KnobBody::Solid;
    let track = rs + 3.5 * z;
    // The mockup's thin track: the ink at about a quarter strength.
    let track_col = if st.dark {
        Color32::from_rgba_unmultiplied(236, 234, 230, 66)
    } else {
        Color32::from_rgba_unmultiplied(26, 25, 23, 77)
    };
    match ks.scale {
        KnobScale::TrackArc | KnobScale::Ticks => {
            p.add(Shape::line(
                arc_pts(c, track, 0.0, 1.0),
                Stroke::new(2.5 * z, track_col),
            ));
        }
        KnobScale::None => {}
    }
    if ks.value == KnobValue::Arc && k.value > 0.004 {
        if solid && st.dark && ks.glow > 0.0 {
            // Glow underlay: the same arc, wide and faint.
            p.add(Shape::line(
                arc_pts(c, track, 0.0, k.value),
                Stroke::new(6.0 * z, alpha(k.arc, (40.0 * ks.glow.min(1.0) / 0.4) as u8)),
            ));
        }
        p.add(Shape::line(
            arc_pts(c, track, 0.0, k.value),
            Stroke::new(2.5 * z, k.arc),
        ));
    }
    let skirt = mix(r.knob, r.knob_hi, 0.25);
    let rim = alpha(mix(r.knob_hi, r.knob, 0.5), 255);
    match ks.body {
        KnobBody::Solid => {
            // The mockup's solid cap: one drop shadow, a flat skirt, a cap at 0.78 of the radius
            // shaded from the upper left (radial gradient in fourteen steps), a hairline rim.
            let sh = if st.dark { 115 } else { 36 };
            p.circle_filled(
                c + vec2(0.0, 2.0 * z),
                rs + 0.5 * z,
                alpha(Color32::BLACK, sh),
            );
            let skirt = if st.dark {
                Color32::from_rgb(0x14, 0x15, 0x18)
            } else {
                Color32::from_rgb(0xD6, 0xD2, 0xC9)
            };
            p.circle_filled(c, rs, skirt);
            let cap = rs * 0.78;
            for i in 0..14 {
                let t = i as f32 / 13.0;
                p.circle_filled(
                    c - vec2(cap * 0.24, cap * 0.4) * t * 0.5,
                    cap * (1.0 - 0.8 * t),
                    mix(r.knob, r.knob_hi, t),
                );
            }
            let rim = if st.dark {
                Color32::from_white_alpha(26)
            } else {
                r.line2
            };
            p.circle_stroke(c, rs - 0.5 * z, Stroke::new(1.0, rim));
            let a = travel_angle(k.value);
            p.line_segment(
                [on_circle(c, rs * 0.18, a), on_circle(c, rs * 0.68, a)],
                Stroke::new((if rs > 18.0 * z { 2.4 } else { 2.0 }) * z, r.knob_ink),
            );
        }
        KnobBody::Cap => {
            p.circle_filled(
                c + vec2(0.0, 1.6 * z),
                rs + 1.5 * z,
                alpha(Color32::BLACK, 50),
            );
            p.circle_filled(c, rs + 1.5 * z, skirt);
            p.circle_filled(c, rs * 0.84, r.knob);
            p.circle_stroke(c, rs * 0.84, Stroke::new((0.8 * z).max(0.8), rim));
        }
        KnobBody::Glass => {
            p.circle_filled(
                c + vec2(0.0, 1.6 * z),
                rs + 1.0 * z,
                alpha(Color32::BLACK, 50),
            );
            p.circle_filled(c, rs, r.knob);
            p.circle_filled(
                c + vec2(-rs * 0.15, -rs * 0.2),
                rs * 0.66,
                alpha(r.knob_hi, 90),
            );
            p.circle_stroke(c, rs, Stroke::new((1.0 * z).max(1.0), rim));
        }
        KnobBody::Disc => {
            p.circle_filled(c, rs, r.knob);
            p.circle_stroke(c, rs, Stroke::new((1.0 * z).max(1.0), rim));
        }
    }
    if k.hover > 0.01 {
        p.circle_stroke(
            c,
            rs + 1.5 * z,
            Stroke::new((1.2 * z).max(1.2), alpha(r.text, (170.0 * k.hover) as u8)),
        );
    }
    if k.inspected {
        p.circle_filled(c, rs + 4.0 * z, alpha(r.accent, 38));
        p.circle_stroke(
            c,
            rs + 1.5 * z,
            Stroke::new((1.6 * z).max(1.6), alpha(r.accent, 200)),
        );
    }
    if k.focused {
        p.circle_stroke(c, rs + 3.0 * z, Stroke::new(2.0, r.accent));
    }
    if solid {
        return;
    }
    let a = travel_angle(k.value);
    let w = (2.6 * z).max(1.6);
    match ks.value {
        KnobValue::Line => {
            p.line_segment(
                [on_circle(c, rs * 0.2, a), on_circle(c, rs * 0.78, a)],
                Stroke::new(w, r.knob_ink),
            );
        }
        KnobValue::Dot => {
            p.circle_filled(on_circle(c, rs * 0.62, a), (2.8 * z).max(1.8), r.knob_ink);
        }
        KnobValue::Notch => {
            p.line_segment(
                [on_circle(c, rs * 0.52, a), on_circle(c, rs * 0.84, a)],
                Stroke::new(w * 1.3, r.knob_ink),
            );
        }
        KnobValue::Arc => {
            p.line_segment(
                [on_circle(c, rs * 0.55, a), on_circle(c, rs * 0.8, a)],
                Stroke::new(w, r.knob_ink),
            );
        }
    }
}

/// The reachable range of a modulated knob, `lo..hi` in knob travel, at ring radius `rr`.
/// `strong` is the inspected or selected knob.
#[allow(clippy::too_many_arguments)]
pub fn mod_range(
    p: &Painter,
    st: &Style,
    c: Pos2,
    rr: f32,
    lo: f32,
    hi: f32,
    strong: bool,
    z: f32,
) {
    let col = if strong {
        st.roles.cv
    } else {
        st.roles.cv.gamma_multiply(0.75)
    };
    let w = if strong { 4.0 } else { 3.0 } * z;
    let pts = arc_pts(c, rr, lo, hi.max(lo + 0.004));
    match st.slots.knob.modulation {
        KnobMod::ArcDot => {
            let outline = alpha(mix(col, Color32::BLACK, 0.45), col.a());
            p.add(Shape::line(pts.clone(), Stroke::new(w + 2.5, outline)));
            p.add(Shape::line(pts, Stroke::new(w, col)));
        }
        KnobMod::ArcGlow => {
            let g = st.slots.knob.glow.max(0.35);
            p.add(Shape::line(
                pts.clone(),
                Stroke::new(w + 6.0 * z, alpha(col, (70.0 * g) as u8)),
            ));
            p.add(Shape::line(pts, Stroke::new(w, col)));
        }
        KnobMod::Segment => {
            p.extend(Shape::dashed_line(
                &pts,
                Stroke::new(w, col),
                4.0 * z,
                2.0 * z,
            ));
        }
    }
}

/// The value a modulated knob has right now, as a dot on its range ring.
pub fn live_dot(p: &Painter, st: &Style, c: Pos2, rr: f32, n: f32, z: f32) {
    let at = on_circle(c, rr, travel_angle(n));
    p.circle_filled(at, 4.4 * z, st.roles.cv.gamma_multiply(0.45));
    p.circle_filled(at, 3.4 * z, st.roles.knob_ink);
    p.circle_stroke(at, 3.4 * z, Stroke::new(1.4 * z, st.roles.cv));
}

/// A jack of the theme's recipe. `signal` is the port type's colour, shown as a rim when the
/// jack carries a cable.
#[allow(clippy::too_many_arguments)]
pub fn jack(
    p: &Painter,
    st: &Style,
    c: Pos2,
    r: f32,
    z: f32,
    signal: Color32,
    patched: bool,
    hot: bool,
) {
    jack_ch(p, st, c, r, z, signal, patched, hot, false);
}

/// [`jack`] with the channel count: a stereo jack of the `Hex` recipe shows a double ring.
#[allow(clippy::too_many_arguments)]
pub fn jack_ch(
    p: &Painter,
    st: &Style,
    c: Pos2,
    r: f32,
    z: f32,
    signal: Color32,
    patched: bool,
    hot: bool,
    stereo: bool,
) {
    let ro = &st.roles;
    let nut = mix(ro.knob, ro.knob_hi, 0.35);
    let edge = mix(ro.knob, ro.knob_hi, 0.8);
    match st.slots.jack {
        JackRecipe::Hex => {
            // The G4 mockup's jack (`jack()` in `g4-surfaces.html`, solid faces), in rack units
            // scaled with the jack: a shadow 1.5 down (r 11), a round nut (r 10.5, 1 px edge),
            // then a signal disc (r 7.2) with the hole (r 5); stereo: the hole (r 7.6) ringed in
            // the signal colour plus a ring at r 4.6, both 1.7 wide. A plugged cable draws its
            // plug on top. The recipe keeps its old name, `hex`, so saved themes still load.
            let k = r / 13.0;
            let (nut, edge) = if st.dark {
                (
                    mix(ro.raised, ro.line2, 0.36),
                    mix(ro.line2, ro.text, 0.067),
                )
            } else {
                (ro.raised, ro.line2)
            };
            let sh = if st.dark { 92 } else { 29 };
            p.circle_filled(c + vec2(0.0, 1.5 * k), 11.0 * k, alpha(Color32::BLACK, sh));
            p.circle_filled(c, 10.5 * k, nut);
            p.circle_stroke(c, 10.5 * k, Stroke::new((1.0 * z).max(0.75), edge));
            if stereo {
                let ring = Stroke::new((1.7 * z).max(1.0), signal);
                p.circle_filled(c, 7.6 * k, st.jack_hole());
                p.circle_stroke(c, 7.6 * k, ring);
                p.circle_stroke(c, 4.6 * k, ring);
            } else {
                p.circle_filled(c, 7.2 * k, signal);
                p.circle_filled(c, 5.0 * k, st.jack_hole());
            }
        }
        JackRecipe::Nut => {
            p.circle_filled(c, r, nut);
            p.circle_stroke(c, r, Stroke::new(1.0, edge));
            if patched {
                p.circle_stroke(c, r * 0.72, Stroke::new((2.2 * z).max(1.5), signal));
            }
            p.circle_filled(c, r * 0.54, st.jack_hole());
        }
        JackRecipe::GlowRing => {
            p.circle_filled(c, r, mix(ro.knob, st.jack_hole(), 0.4));
            if patched {
                let g = st.slots.knob.glow.max(0.4);
                p.circle_stroke(
                    c,
                    r * 0.86,
                    Stroke::new(5.0 * z, alpha(signal, (60.0 * g) as u8)),
                );
            }
            p.circle_stroke(
                c,
                r * 0.86,
                Stroke::new((2.0 * z).max(1.5), if patched { signal } else { edge }),
            );
            p.circle_filled(c, r * 0.5, st.jack_hole());
        }
        JackRecipe::Donut => {
            p.circle_stroke(
                c,
                r * 0.78,
                Stroke::new(r * 0.44, if patched { signal } else { nut }),
            );
            p.circle_stroke(c, r, Stroke::new(1.0, edge));
            p.circle_filled(c, r * 0.5, st.jack_hole());
        }
    }
    if hot {
        p.circle_stroke(c, r + 3.0 * z, Stroke::new(1.5, ro.focus));
    }
}

/// A value readout that fits `max_w`: the unit's space goes first. `None` when too small.
pub fn readout(
    p: &Painter,
    st: &Style,
    s: &str,
    z: f32,
    max_w: f32,
    col: Color32,
) -> Option<Arc<egui::Galley>> {
    let font = face_font(st, Role::Value, z)?;
    let g = p.layout_no_wrap(s.to_string(), font.clone(), col);
    if g.size().x <= max_w || !s.contains(' ') {
        return Some(g);
    }
    Some(p.layout_no_wrap(s.replace(' ', ""), font, col))
}

/// A shadow strip along one edge of `rect` (0 top, 1 left, 2 right), `depth` deep, fading from
/// alpha `a` at the edge to nothing.
fn fade(p: &Painter, rect: Rect, side: usize, depth: f32, a: u8) {
    let (c0, c1) = (alpha(Color32::BLACK, a), alpha(Color32::BLACK, 0));
    let (l, r, t, b) = (rect.left(), rect.right(), rect.top(), rect.bottom());
    let q = match side {
        0 => [
            (pos2(l, t), c0),
            (pos2(r, t), c0),
            (pos2(r, t + depth), c1),
            (pos2(l, t + depth), c1),
        ],
        1 => [
            (pos2(l, t), c0),
            (pos2(l, b), c0),
            (pos2(l + depth, b), c1),
            (pos2(l + depth, t), c1),
        ],
        _ => [
            (pos2(r, t), c0),
            (pos2(r, b), c0),
            (pos2(r - depth, b), c1),
            (pos2(r - depth, t), c1),
        ],
    };
    let mut mesh = Mesh::default();
    for (v, c) in q {
        mesh.colored_vertex(v, c);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}

/// The frame of a live display, seated into the face colour `face`: a tinted glass with a
/// bezel, a lit lower lip, an inner shadow at the top and sides and a faint sheen. Paper
/// themes keep the flat sheet.
pub fn display_frame(p: &Painter, st: &Style, rect: Rect, face: Color32, z: f32) {
    let r = &st.roles;
    let cr = CornerRadius::same((3.0 * z).clamp(2.0, 6.0) as u8);
    if st.slots.display.frame == DisplayFrame::Well {
        // Look A and B: a dark well cut into the face, a lit lip under it and a 7 px shadow
        // falling from the top edge.
        let cr = CornerRadius::same((4.0 * z).clamp(2.0, 6.0) as u8);
        p.rect_stroke(
            rect.translate(vec2(0.0, 1.0)).expand(1.0),
            cr,
            Stroke::new(1.0, alpha(Color32::WHITE, 15)),
            StrokeKind::Outside,
        );
        p.rect_filled(rect, cr, r.disp_bg);
        fade(p, rect, 0, (7.0 * z).max(3.0), 140);
        p.rect_stroke(
            rect,
            cr,
            Stroke::new(
                1.0,
                if st.slots.face.material == FaceMaterial::Line {
                    r.line2
                } else {
                    alpha(Color32::BLACK, 153)
                },
            ),
            StrokeKind::Inside,
        );
    } else if st.slots.display.frame == DisplayFrame::Paper {
        // Paper wells are the inset colour in both themes (light grey on paper, as in the mockup).
        p.rect_filled(rect, cr, r.disp_bg);
        p.rect_stroke(rect, cr, Stroke::new(1.0, r.line2), StrokeKind::Inside);
    } else {
        // Lower lip: the panel's edge catching the light under the cut.
        p.rect_stroke(
            rect.translate(vec2(0.0, 1.0)).expand(1.0),
            cr,
            Stroke::new(1.0, alpha(Color32::WHITE, 60)),
            StrokeKind::Outside,
        );
        p.rect_filled(rect, cr, mix(r.disp_bg, face, 0.12));
        fade(p, rect, 0, (7.0 * z).max(3.0), 120);
        fade(p, rect, 1, (4.0 * z).max(2.0), 70);
        fade(p, rect, 2, (4.0 * z).max(2.0), 70);
        let (w, h) = (rect.width(), rect.height());
        let mut sheen = Mesh::default();
        sheen.colored_vertex(rect.left_top(), alpha(Color32::WHITE, 14));
        sheen.colored_vertex(
            rect.left_top() + vec2(w * 0.5, 0.0),
            alpha(Color32::WHITE, 0),
        );
        sheen.colored_vertex(
            rect.left_top() + vec2(0.0, h * 0.6),
            alpha(Color32::WHITE, 0),
        );
        sheen.add_triangle(0, 1, 2);
        p.add(Shape::mesh(sheen));
        // Bezel.
        p.rect_stroke(
            rect,
            cr,
            Stroke::new(2.0, alpha(mix(face, Color32::BLACK, 0.7), 230)),
            StrokeKind::Inside,
        );
    }
    if rect.height() >= 28.0 {
        let grid = if st.slots.display.frame == DisplayFrame::Paper {
            alpha(r.line2, 90)
        } else {
            alpha(r.disp_grid, 200)
        };
        p.line_segment(
            [
                pos2(rect.left() + 2.0, rect.center().y),
                pos2(rect.right() - 2.0, rect.center().y),
            ],
            Stroke::new(1.0, grid),
        );
    }
}

/// The trace colour of a display.
pub fn trace_color(st: &Style) -> Color32 {
    if st.slots.display.frame == DisplayFrame::Paper && !st.dark {
        // The mockup's trace is the accent itself.
        st.roles.accent
    } else {
        st.roles.disp_trace
    }
}

/// A trace along `pts` in the theme's glow and width, optionally filled down to `base_y`.
pub fn trace(p: &Painter, st: &Style, pts: Vec<Pos2>, z: f32, base_y: Option<f32>) {
    let col = trace_color(st);
    let d = &st.slots.display;
    if let (Some(y), true) = (base_y, d.fill > 0.0) {
        let mut mesh = Mesh::default();
        let fill = alpha(col, (255.0 * d.fill * 0.5) as u8);
        for w in pts.windows(2) {
            let i = mesh.vertices.len() as u32;
            mesh.colored_vertex(w[0], fill);
            mesh.colored_vertex(w[1], fill);
            mesh.colored_vertex(pos2(w[1].x, y), alpha(fill, 0));
            mesh.colored_vertex(pos2(w[0].x, y), alpha(fill, 0));
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i, i + 2, i + 3);
        }
        p.add(Shape::mesh(mesh));
    }
    let w = (1.6 * z).clamp(1.2, 3.0);
    match st.slots.display.trace {
        DisplayTrace::Crisp => {}
        DisplayTrace::SoftGlow => {
            p.add(Shape::line(
                pts.clone(),
                Stroke::new(w + 3.0, alpha(col, (60.0 * d.glow) as u8)),
            ));
        }
        DisplayTrace::StrongGlow => {
            p.add(Shape::line(
                pts.clone(),
                Stroke::new(w + 5.0, alpha(col, (90.0 * d.glow.max(0.6)) as u8)),
            ));
            p.add(Shape::line(
                pts.clone(),
                Stroke::new(w + 2.0, alpha(col, (110.0 * d.glow.max(0.6)) as u8)),
            ));
        }
    }
    p.add(Shape::line(pts, Stroke::new(w, col)));
}

/// A playhead dot on a display.
pub fn playhead(p: &Painter, st: &Style, at: Pos2, z: f32) {
    let col = trace_color(st);
    p.circle_filled(at, 5.0 * z.max(0.7), alpha(col, 70));
    p.circle_filled(at, 3.0 * z.max(0.7), st.roles.disp_text);
}

/// The ink of a face title: the module family's colour for line styles with a coloured-title
/// family marker, else the plain face `ink`.
pub fn family_ink(st: &Style, kind: &str, ink: Color32) -> Color32 {
    let f = &st.slots.face;
    if f.material == FaceMaterial::Line && f.family == crate::style::FamilyMarker::Title {
        st.section_of(kind).ink
    } else {
        ink
    }
}

/// The family stripe along the top edge of a face (`FamilyMarker::Stripe`), clipped to the face
/// outline so it follows the corner radius.
pub fn family_stripe(p: &Painter, st: &Style, face: Rect, kind: &str, z: f32) {
    let f = &st.slots.face;
    if f.family == crate::style::FamilyMarker::Stripe {
        let band = Rect::from_min_size(face.min, vec2(face.width(), 4.0 * z));
        p.with_clip_rect(band.intersect(p.clip_rect())).rect_filled(
            face,
            CornerRadius::same(f.radius),
            st.section_of(kind).ink,
        );
    }
}

/// The groove colour of a face slider: the face surface pulled toward the text colour until it
/// stands at 3:1 against the surface, so the track reads in every theme.
pub fn slider_groove_color(st: &Style) -> Color32 {
    let r = &st.roles;
    (1..=20)
        .map(|i| mix(r.surface, r.text, i as f32 / 20.0))
        .find(|c| crate::style::contrast(*c, r.surface) >= 3.0)
        .unwrap_or(r.text)
}

/// Paints a face slider's groove around `track` (the line the handle's centre travels) and
/// returns it, for the caller's value fill.
pub fn slider_groove(p: &Painter, st: &Style, track: Rect, vertical: bool, z: f32) -> Rect {
    let size = if vertical {
        vec2(5.0 * z, track.height() + 8.0 * z)
    } else {
        vec2(track.width() + 8.0 * z, 5.0 * z)
    };
    let groove = Rect::from_center_size(track.center(), size);
    p.rect_filled(groove, 2.5 * z, slider_groove_color(st));
    groove
}

/// Prints a face slider's range ends, `lo` at the track's start and `hi` at its end, clear of
/// the handle and of the readout strip below `body`. Horizontal: under the handle, at the
/// body's left and right edges. Vertical: right of the tick marks, level with each end. When
/// the texts do not fit they lose a shared unit, and if they still do not fit nothing is
/// printed: overlapping labels would be worse than none.
pub fn slider_ends(
    p: &Painter,
    body: Rect,
    track: Rect,
    [lo, hi]: [String; 2],
    vertical: bool,
    z: f32,
    ink: Color32,
) {
    let font = FontId::proportional(11.0 * z);
    let lay =
        |lo: &str, hi: &str| [lo, hi].map(|s| p.layout_no_wrap(s.to_string(), font.clone(), ink));
    // Horizontal ends sit between the handle (radius up to 8) and the readout strip.
    let top = track.center().y + 9.0 * z;
    let room = if vertical {
        body.right() - 2.0 * z - (track.center().x + 18.0 * z)
    } else {
        track.center().x - 4.0 * z - (body.left() + 2.0 * z)
    };
    let fits = |g: &[Arc<egui::Galley>; 2]| {
        g.iter()
            .all(|g| g.size().x <= room && (vertical || top + g.size().y <= body.bottom()))
    };
    let mut g = lay(&lo, &hi);
    if !fits(&g) {
        match (lo.rsplit_once(' '), hi.rsplit_once(' ')) {
            (Some((a, u)), Some((b, v))) if u == v => g = lay(a, b),
            _ => return,
        }
        if !fits(&g) {
            return;
        }
    }
    let [glo, ghi] = g;
    let (lo_at, hi_at) = if vertical {
        let x = track.center().x + 18.0 * z;
        (
            pos2(x, track.bottom() - glo.size().y / 2.0),
            pos2(x, track.top() - ghi.size().y / 2.0),
        )
    } else {
        (
            pos2(body.left() + 2.0 * z, top),
            pos2(body.right() - 2.0 * z - ghi.size().x, top),
        )
    };
    p.galley(lo_at, glo, ink);
    p.galley(hi_at, ghi, ink);
}

#[cfg(test)]
mod fill_tests {
    use super::*;
    use crate::style::{builtin_a, line_solid_default, look_b_default};

    /// What `surface` painted at the face's middle: the gradient mesh's mid colour, else the
    /// flat fill.
    fn painted_mid(st: &Style, rect: Rect, base: Color32) -> Color32 {
        let ctx = egui::Context::default();
        let layer = egui::LayerId::background();
        let p = Painter::new(ctx.clone(), layer, rect.expand(40.0));
        surface(&p, st, rect, base, Color32::BLACK, 1.0);
        ctx.graphics(|g| {
            let list = g.get(layer).expect("painted");
            let shapes: Vec<_> = list.all_entries().map(|c| &c.shape).collect();
            // The gradient is an untextured mesh; the drop shadow is a textured one.
            let gradient = shapes.iter().find(|s| match s {
                Shape::Mesh(m) => m.texture_id == egui::TextureId::default(),
                _ => false,
            });
            if let Some(Shape::Mesh(m)) = gradient {
                mix(m.vertices[0].color, m.vertices[2].color, 0.5)
            } else {
                shapes
                    .iter()
                    .find_map(|s| match s {
                        Shape::Rect(r) if r.rect == rect && r.fill.a() > 0 => Some(r.fill),
                        _ => None,
                    })
                    .expect("a flat fill")
            }
        })
    }

    #[test]
    fn fill_at_matches_the_painted_face_on_looks_a_and_b() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(200.0, 340.0));
        let close = |a: Color32, b: Color32| {
            a.to_array()
                .iter()
                .zip(b.to_array())
                .all(|(x, y)| x.abs_diff(y) <= 2)
        };
        for dark in [true, false] {
            for (name, st) in [
                ("look A", line_solid_default(dark)),
                ("look B", look_b_default(dark)),
                ("builtin A", builtin_a(dark)),
            ] {
                let base = crate::theme::panel_theme(&st, "osc.va").panel;
                let got = fill_at(&st, rect, rect.center().y, base);
                let want = painted_mid(&st, rect, base);
                assert!(close(got, want), "{name} dark={dark}: {got:?} vs {want:?}");
            }
        }
    }
}
