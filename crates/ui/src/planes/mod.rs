//! The two sides of a piece. Sound is the rack; Picture is a second plane over the same columns,
//! where each Shape stands as a steel post with its line drawn large. `V` and the switch in the
//! toolbar turn the piece over.
//!
//! Which side is in front belongs to the window and is never saved. Whether a piece has a picture
//! side at all is saved with it ([`PICTURE_SIDE`]).

use egui::epaint::ClippedShape;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Sense, Stroke};
use kabl_core::{CompositeId, ModuleId, PatchState};

use crate::kit::Tip as _;
use crate::rack::{Layout, Placed};
use crate::style::{Font, Style};
use crate::{composite_layout, displays, hold_line, keys, kit, names, rack, show_rack, worked_on};
use crate::{Camera, PatchEditor, SavedCamera, Theme, UiState, MIN_ZOOM};

/// Stored on a piece's Output module: 1 = the piece has a picture side. The compiler reads only
/// declared params and older builds keep a `face.*` setting they do not know, so the file stays
/// an ordinary patch for them.
pub const PICTURE_SIDE: &str = "face.picture_side";

/// The longest a turn takes, whatever the theme's motion says.
const TURN_SECS: f32 = 0.25;

/// The colours of the Picture side (C2c): fixed, since the plane is dark in every theme.
const GROUND: Color32 = Color32::from_rgb(0x0C, 0x0D, 0x0E);
const DOT: Color32 = Color32::from_rgb(0x22, 0x24, 0x28);
const SCREEN: Color32 = Color32::from_rgb(0x07, 0x07, 0x08);
const STEEL: Color32 = Color32::from_rgb(0xB4, 0xBA, 0xC3);
const STEEL_FAR: Color32 = Color32::from_rgb(0x3A, 0x3E, 0x45);
const ON_STEEL: Color32 = Color32::from_rgb(0x11, 0x12, 0x13);
const TEXT: Color32 = Color32::from_rgb(0xA2, 0x9F, 0x99);
const PINK: Color32 = Color32::from_rgb(0xF4, 0x72, 0xB0);
const LINE: Color32 = Color32::from_rgb(0xFF, 0xF1, 0xDC);

/// How many times its column a post's screen is wide, where there is room.
const SCREEN_COLUMNS: f32 = 4.0;
/// How many panels high a post is while every Shape is in the same rack row.
const TALL: f32 = 1.6;

/// Whether the piece has a picture side.
pub fn has_picture_side(state: &PatchState) -> bool {
    (state.modules.values())
        .filter(|m| m.kind == "out")
        .any(|m| m.params.get(PICTURE_SIDE).is_some_and(|&v| v >= 0.5))
}

/// Gives the piece a picture side or takes it away, as one undo step. Nothing without an Output.
pub fn set_picture_side(editor: &mut PatchEditor, on: bool) {
    let outs = (editor.state().modules.iter()).filter(|(_, m)| m.kind == "out");
    let changes: Vec<_> = if on {
        outs.take(1)
            .map(|(&id, _)| (id, PICTURE_SIDE.to_string(), Some(1.0)))
            .collect()
    } else {
        outs.filter(|(_, m)| m.params.contains_key(PICTURE_SIDE))
            .map(|(&id, _)| (id, PICTURE_SIDE.to_string(), None))
            .collect()
    };
    editor.set_presentation(&changes);
}

/// Which side is in front, and the turn from one to the other.
#[derive(Default)]
pub struct Planes {
    picture: bool,
    /// This frame still shows the side that is in front; the next one shows the other.
    turning: bool,
    /// What the other side last looked like, and when it went: it fades out over the new one.
    leaving: Option<(Vec<ClippedShape>, f64)>,
    /// The space the rack had when it last placed its modules.
    settled: Option<Rect>,
    /// The composite the rack was in at the turn.
    scope: Option<CompositeId>,
    /// Where a turn put the camera because a post was out of view, and the rack's own camera.
    moved: Option<(Camera, SavedCamera)>,
    /// Where Fit put the camera with Picture in front.
    fit: Option<Camera>,
    /// The space changed under a view of Picture's own.
    resized: bool,
}

impl Planes {
    /// The Picture side is in front.
    pub fn picture(&self) -> bool {
        self.picture
    }

    /// The rack's own camera, if `camera` is where a turn put it.
    pub(crate) fn racks_camera(&self, camera: Camera) -> Option<SavedCamera> {
        self.moved
            .filter(|(to, _)| *to == camera)
            .map(|(_, rack)| rack)
    }

    /// The camera went back to a view of the rack: Picture has to find its posts in it again.
    pub(crate) fn camera_restored(&mut self) {
        self.moved = None;
        self.settled = None;
    }
}

/// The piece can be turned over: it has a picture side, and this is the app. A plugin has no
/// picture.
fn two_sided(editor: &PatchEditor, ui_state: &UiState) -> bool {
    ui_state.keys.computer && has_picture_side(editor.state())
}

/// A side of the piece has the window, not Sounds, a full Perform view or the design page.
fn in_view(ui_state: &UiState) -> bool {
    let perform_full = ui_state.perform_open && ui_state.perform_tall;
    !ui_state.browser_open && !perform_full && ui_state.panels.page.is_none()
}

fn turn(ui_state: &mut UiState, ctx: &egui::Context) {
    // Before the side is drawn once more, so that no drag it ends there is taken for a drop.
    let to_picture = !ui_state.planes.picture;
    end_gestures(ui_state, ctx, to_picture);
    ui_state.planes.turning ^= true;
}

/// Ends everything a hand has begun and not finished: nothing goes on behind the other side, and
/// nothing is taken up again on the way back. A value already written stays, as one undo step;
/// what waits for a release (a cable, a plug, a module) stays where it was.
fn end_gestures(ui_state: &mut UiState, ctx: &egui::Context, to_picture: bool) {
    // The line, the jacks, the modules, the knobs.
    ui_state.let_go();
    ui_state.pushing = None;
    ui_state.port_drag = None;
    ui_state.unplug = None;
    ui_state.pending_output = None;
    ui_state.moving = None;
    ui_state.drag = None;
    // Drags the widgets keep themselves (step bars, the drum grid, an envelope's handles): they
    // see the end of theirs.
    ctx.stop_dragging();
    // Menus, with what was typed or asked for in one.
    egui::Popup::close_all(ctx);
    ui_state.bank_rename = None;
    ui_state.knob_setup = None;
    ui_state.learn = None;
    // What only the rack can show. On the way to the rack it is what was asked for.
    if to_picture {
        ui_state.expanded.clear();
        ui_state.choose = None;
        ui_state.face_order = None;
        ui_state.reveal = None;
        ui_state.add_menu_req = false;
        ui_state.panels.fallback = None;
        ui_state.composites.panel = false;
    }
}

/// Something was opened that only the rack can show.
fn asks_for_rack(ui_state: &UiState) -> bool {
    !ui_state.expanded.is_empty()
        || ui_state.choose.is_some()
        || ui_state.reveal.is_some()
        || ui_state.panels.fallback.is_some()
        || ui_state.composites.panel
        || (ui_state.scope.is_some() && ui_state.scope != ui_state.planes.scope)
}

/// `V`, before any widget reads the keyboard, and what the document says about the sides.
pub(crate) fn input(editor: &PatchEditor, ui_state: &mut UiState, ctx: &egui::Context) {
    if !two_sided(editor, ui_state) {
        if ui_state.planes.picture {
            end_gestures(ui_state, ctx, false);
            camera_for_rack(editor, ui_state);
        }
        ui_state.planes = Planes::default();
        return;
    }
    if !in_view(ui_state) {
        ui_state.planes.turning = false;
        return;
    }
    if ui_state.planes.picture && asks_for_rack(ui_state) {
        turn(ui_state, ctx);
        return;
    }
    if !keys::free(ui_state, ctx) {
        return;
    }
    let taps = ctx.input_mut(|i| {
        let before = i.events.len();
        i.events.retain(|e| {
            !matches!(e, egui::Event::Key { key: egui::Key::V, pressed: true, repeat: false, modifiers, .. }
                if modifiers.is_none())
        });
        before - i.events.len()
    });
    if taps % 2 == 1 {
        turn(ui_state, ctx);
    }
}

/// The zoom at which the lines on screen are drawn: on the Picture side they show at any.
pub(crate) fn line_zoom(ui_state: &UiState) -> f32 {
    if ui_state.planes.picture {
        1.0
    } else {
        ui_state.zoom
    }
}

/// Whether the toolbar shows the switch.
pub(crate) fn has_switch(editor: &PatchEditor, ui_state: &UiState) -> bool {
    two_sided(editor, ui_state) && in_view(ui_state)
}

/// The `Sound | Picture` switch at the left of `room` in the toolbar; where it ends.
pub(crate) fn switch(ui_state: &mut UiState, ui: &mut egui::Ui, st: &Style, room: Rect) -> f32 {
    let picture = ui_state.planes.picture;
    let row = egui::Layout::left_to_right(egui::Align::Center);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(row));
    kit::view_switch(&mut ui, st, |ui| {
        for (label, key, side) in [
            ("Sound", "side:sound", false),
            ("Picture", "side:picture", true),
        ] {
            let r = kit::seg(ui, st, label, picture == side).tip(st, "Turn the piece over (V)");
            ui_state.record(key.into(), r.rect);
            if r.clicked() && picture != side {
                turn(ui_state, ui.ctx());
            }
        }
    });
    ui.min_rect().right() + st.sp(2)
}

/// The side in front, over what is left of the other one while it fades.
pub(crate) fn show(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    th: &Theme,
) {
    let space = ui.available_rect_before_wrap();
    let now = ui.input(|i| i.time);
    let layer = ui.layer_id();
    let next = |ui: &egui::Ui| {
        ui.ctx()
            .graphics(|g| g.get(layer).map_or(0, |l| l.next_idx().0))
    };
    let start = next(ui);
    if ui_state.planes.picture {
        picture(editor, ui_state, ui, th, space);
    } else {
        ui.painter()
            .rect_filled(space, CornerRadius::ZERO, ui_state.style.roles.rack);
        show_rack(editor, ui_state, ui, th);
        ui_state.planes.settled = Some(space);
    }
    let secs = Style::secs(ui_state.style.motion.view).min(TURN_SECS);
    if let Some((shapes, at)) = ui_state.planes.leaving.take() {
        let left = 1.0 - (now - at) as f32 / secs.max(1e-3);
        if left > 0.0 {
            for s in &shapes {
                let mut p = ui.painter().with_clip_rect(s.clip_rect);
                p.multiply_opacity(left);
                p.add(s.shape.clone());
            }
            ui.ctx().request_repaint();
            ui_state.planes.leaving = Some((shapes, at));
        }
    }
    if std::mem::take(&mut ui_state.planes.turning) {
        let shapes = ui.ctx().graphics(|g| {
            g.get(layer).map_or(Vec::new(), |l| {
                l.all_entries().skip(start).cloned().collect()
            })
        });
        ui_state.planes.leaving = Some((shapes, now));
        ui_state.planes.picture ^= true;
        ui_state.planes.scope = ui_state.scope;
        // Again: the last frame of the side that leaves could still begin something.
        let to_picture = ui_state.planes.picture;
        end_gestures(ui_state, ui.ctx(), to_picture);
        if to_picture {
            let lay = composite_layout(editor.state(), ui_state);
            bring_posts_in(ui_state, &lay);
        } else {
            camera_for_rack(editor, ui_state);
        }
        ui.ctx().request_repaint();
    }
}

/// Moves an untouched view so that what Picture has to show is wholly in it: the least pan at the
/// same zoom, or further out where that is not enough. At once, since the line under a hand must
/// not glide.
fn bring_posts_in(ui_state: &mut UiState, lay: &Layout) {
    if !ui_state.untouched() || posts(lay).is_empty() {
        return;
    }
    let world = extent(ui_state, lay);
    if ui_state.canvas.contains_rect(on_screen(ui_state, world)) {
        return;
    }
    let rack = ui_state.save_camera();
    (ui_state.zoom, ui_state.pan) = rack.at;
    ui_state.glide = None;
    ui_state.keep_visible(on_screen(ui_state, world));
    if !ui_state.canvas.contains_rect(on_screen(ui_state, world)) {
        ui_state.frame_world(world, rack.at.0);
    }
    ui_state.framed = Some(ui_state.camera());
    ui_state.planes.moved = Some((ui_state.camera(), rack));
}

/// World rect `world` on screen, once the camera is where it is heading.
fn on_screen(ui_state: &UiState, world: Rect) -> Rect {
    let (zoom, pan) = ui_state.camera();
    let origin = ui_state.canvas.min + pan;
    crate::Xf { origin, zoom }.r(world)
}

/// Undoes `bring_posts_in`, unless the user has moved the view since: then the rack follows.
fn give_back_camera(ui_state: &mut UiState) {
    if let Some(rack) = ui_state.planes.racks_camera(ui_state.camera()) {
        ui_state.restore_camera(rack);
    }
    ui_state.planes.moved = None;
}

/// The camera for the rack as it comes to the front. After a resize what the user is working on
/// is in view there, as when the rack itself is resized; on Picture the view did not move for it.
fn camera_for_rack(editor: &PatchEditor, ui_state: &mut UiState) {
    give_back_camera(ui_state);
    if std::mem::take(&mut ui_state.planes.resized) {
        let lay = composite_layout(editor.state(), ui_state);
        if let Some(world) = worked_on(editor, ui_state, &lay) {
            ui_state.keep_visible(on_screen(ui_state, world));
        }
    }
}

/// The rack places its modules and its camera when it draws. When the space changed or a piece
/// was loaded with Picture in front it does so unseen and out of reach, so the columns here stay
/// the rack's own. A view the user moved stays, and one that Fit gave the posts fits them again.
fn settle(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    th: &Theme,
    space: Rect,
) {
    if ui_state.fitted && ui_state.pending_fit.is_none() && ui_state.planes.settled == Some(space) {
        return;
    }
    let posts_fit = ui_state.planes.fit == Some(ui_state.camera());
    give_back_camera(ui_state);
    let loaded = !ui_state.fitted;
    let users = !ui_state.untouched();
    let view = (ui_state.zoom, ui_state.pan, ui_state.glide);
    let canvas = ui_state.canvas;
    let hits = ui_state.frame_hits.clone();
    let mut unseen = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(space)
            .invisible()
            .disabled(),
    );
    show_rack(editor, ui_state, &mut unseen, th);
    ui_state.frame_hits = hits;
    ui_state.planes.settled = Some(space);
    let lay = composite_layout(editor.state(), ui_state);
    ui_state.planes.resized |= !loaded && (users || posts_fit) && ui_state.canvas != canvas;
    if !loaded && users {
        (ui_state.zoom, ui_state.pan, ui_state.glide) = view;
    } else if !loaded && posts_fit {
        fit(ui_state, &lay);
        (ui_state.zoom, ui_state.pan) = ui_state.camera();
        ui_state.glide = None;
    } else {
        bring_posts_in(ui_state, &lay);
    }
}

fn picture(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    th: &Theme,
    space: Rect,
) {
    settle(editor, ui_state, ui, th, space);
    ui_state.step_glide(ui.ctx());
    let ground = ui.interact(space, Id::new("kabl-canvas-bg"), Sense::click_and_drag());
    if ground.dragged() {
        ui_state.pan_by(ground.drag_delta());
    }
    let xf = ui_state.xf();
    let painter = ui.painter_at(space);
    painter.rect_filled(space, CornerRadius::ZERO, GROUND);
    dots(&painter, space, xf.p(Pos2::ZERO), xf.zoom);
    let lay = composite_layout(editor.state(), ui_state);
    let posts = posts(&lay);
    for m in &posts {
        let mast = Rect::from_x_y_ranges(
            xf.p(m.face.min).x..=xf.p(m.face.min + vec2(MAST, 0.0)).x,
            space.y_range(),
        );
        painter.rect_filled(mast, CornerRadius::ZERO, STEEL_FAR);
    }
    for m in &posts {
        let r = xf.r(standing(m, &posts));
        if r.intersects(space) {
            post(editor.state(), ui_state, ui, &painter, m.id, r);
        }
    }
    if posts.is_empty() {
        painter.text(
            space.center(),
            Align2::CENTER_CENTER,
            "This piece has a picture side, but no Shape stands on it yet.",
            egui::FontId::new(15.0, Font::Sans.family(ui_state.style.fonts_ready)),
            TEXT,
        );
    }
    let edge = Rect::from_min_size(space.min, vec2(space.width(), 2.0));
    painter.rect_filled(edge, CornerRadius::ZERO, PINK);
    ui_state.record("plane:picture".into(), space);

    // Wheel pans, Ctrl+wheel zooms about the pointer, as on the rack.
    let over = ui.input(|i| i.pointer.hover_pos());
    let over = over.filter(|p| space.contains(*p) && ui.rect_contains_pointer(space));
    if let Some(p) = over.filter(|_| !crate::wheel::claimed(ui.ctx())) {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
        if zoom != 1.0 {
            ui_state.zoom_about(ui_state.zoom_target() * zoom, p);
            ui.ctx().request_repaint();
        } else if scroll != egui::Vec2::ZERO {
            ui_state.pan_by(scroll);
            ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
            ui.ctx().request_repaint();
        }
    }
}

fn posts(lay: &Layout) -> Vec<&Placed> {
    (lay.mods.iter())
        .filter(|m| m.info.kind == "shape")
        .collect()
}

/// The Fit button: glides to what stands on the side in front.
pub(crate) fn fit(ui_state: &mut UiState, lay: &Layout) {
    let world = extent(ui_state, lay).expand(4.0);
    ui_state.glide_to_world(world, 1.5);
    if ui_state.planes.picture {
        ui_state.planes.fit = Some(ui_state.camera());
        ui_state.planes.moved = None;
    }
}

/// What Fit fits, in world units: what stands on the side in front. Posts that the smallest zoom
/// cannot show together give way to one, the selected Shape's or else the first. An empty plane
/// fits the piece.
fn extent(ui_state: &UiState, lay: &Layout) -> Rect {
    let posts = posts(lay);
    if !ui_state.planes.picture || posts.is_empty() {
        return lay.bounds;
    }
    let all = (posts.iter()).fold(Rect::NOTHING, |all, m| all | standing(m, &posts));
    let room = ui_state.canvas.shrink(12.0).size() / MIN_ZOOM;
    if all.width() <= room.x && all.height() <= room.y {
        return all;
    }
    let selected = posts
        .iter()
        .find(|m| Some(m.id) == ui_state.selected_module);
    let first = || {
        (posts.iter())
            .min_by(|a, b| (a.row.cmp(&b.row)).then(a.face.left().total_cmp(&b.face.left())))
    };
    (selected.or_else(first)).map_or(all, |m| standing(m, &posts))
}

/// The width of a post's mast, in world units.
const MAST: f32 = 12.0;

/// Where Shape `m` stands, in world units: its left edge is its column, its height the rack row
/// it is in, so two in one column never meet. With no Shape in another row it is taller. The
/// screen reaches past the column to the right and stops short of the next Shape in the row.
fn standing(m: &Placed, posts: &[&Placed]) -> Rect {
    let next = (posts.iter())
        .filter(|o| o.row == m.row && o.face.left() > m.face.left())
        .map(|o| o.face.left() - 2.0 * MAST)
        .fold(f32::INFINITY, f32::min);
    let right = next
        .min(m.face.left() + SCREEN_COLUMNS * m.face.width())
        .max(m.face.right());
    let one_row = posts.iter().all(|o| o.row == m.row);
    let panels = if one_row { TALL } else { 1.0 };
    Rect::from_min_max(
        m.face.min,
        pos2(right, m.face.top() + rack::PANEL_H * panels),
    )
}

/// A Shape's post on screen in `r`: a cap with its name over a screen with its line.
fn post(
    state: &PatchState,
    ui_state: &mut UiState,
    ui: &egui::Ui,
    painter: &egui::Painter,
    id: ModuleId,
    r: Rect,
) {
    let z = ui_state.zoom;
    let now = ui.input(|i| i.time);
    ui_state.record(format!("post:{id}"), r);
    painter.rect_filled(r, CornerRadius::same((5.0 * z) as u8), STEEL);
    let (cap, body) = r.split_top_bottom_at_y(r.top() + 34.0 * z);
    painter
        .with_clip_rect(cap.intersect(painter.clip_rect()))
        .text(
            cap.left_center() + vec2(14.0 * z, 1.0 * z),
            Align2::LEFT_CENTER,
            names::rack_title(state, id),
            egui::FontId::new(
                16.0 * z,
                Font::SansSemibold.family(ui_state.style.fonts_ready),
            ),
            ON_STEEL,
        );
    let frame = 5.0 * z;
    let screen = Rect::from_min_max(body.min + vec2(frame, 0.0), body.max - vec2(frame, frame));
    painter.rect_filled(screen, CornerRadius::same((3.0 * z) as u8), SCREEN);

    ui_state.wants.display(id, "shape");
    let line = screen.shrink2(vec2(10.0, 24.0) * z);
    let points = displays::shape_points(&ui_state.live, id, now, line);
    let stroke = Stroke::new((4.0 * z).clamp(1.6, 6.0), LINE);
    let inside = painter.with_clip_rect(screen.intersect(painter.clip_rect()));
    inside.add(egui::Shape::line(points, stroke));
    let held = ui_state.push.is_some_and(|(module, _)| module == id);
    let hit = hold_line(ui_state, ui, painter.clip_rect(), id, line);
    hit.on_hover_cursor(if held {
        CursorIcon::Grabbing
    } else {
        CursorIcon::Grab
    });
}

/// The dot grid that marks the Picture side; it moves with the plane.
fn dots(p: &egui::Painter, space: Rect, origin: Pos2, zoom: f32) {
    let mut step = 40.0 * zoom;
    while step < 24.0 {
        step *= 2.0;
    }
    let from = |lo: f32, o: f32| o + ((lo - o) / step).ceil() * step;
    let mut y = from(space.top(), origin.y);
    while y < space.bottom() {
        let mut x = from(space.left(), origin.x);
        while x < space.right() {
            p.rect_filled(
                Rect::from_center_size(pos2(x, y), vec2(1.5, 1.5)),
                CornerRadius::ZERO,
                DOT,
            );
            x += step;
        }
        y += step;
    }
}
