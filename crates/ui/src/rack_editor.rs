//! Rack interaction is presentation-only until a drop or face Apply commits one transaction.
use crate::*;
use kabl_core::sound_ref::{KIT_KIND, SLOT_KIND};
use kabl_core::{CompositeId, Op};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Item {
    Module(ModuleId),
    Composite(CompositeId),
}
#[derive(Clone)]
pub(crate) struct ReturnView {
    scope: Option<CompositeId>,
    pan: EguiVec2,
    zoom: f32,
    module: Option<ModuleId>,
    composite: Option<CompositeId>,
    inspected: Option<(ModuleId, String)>,
    fitted: bool,
    open: BTreeSet<CompositeId>,
    last_inspected: Option<(ModuleId, String)>,
    lanes_shown: Option<(ModuleId, String, usize)>,
    route: Option<CableId>,
}
impl UiState {
    /// Shows composite `id`'s whole face, closing any other face or module's advanced controls.
    pub(crate) fn expand_composite(&mut self, id: CompositeId) {
        self.expanded.clear();
        self.expanded_composites = BTreeSet::from([id]);
    }
    pub(crate) fn enter_composite(&mut self, p: &PatchState, id: CompositeId) {
        if self.scope == Some(id) || !p.composites.contains_key(&id) {
            return;
        }
        self.navigation.push(ReturnView {
            scope: self.scope,
            pan: self.pan,
            zoom: self.zoom,
            module: self.selected_module,
            composite: self.selected_composite,
            inspected: self.inspected.clone(),
            fitted: self.fitted,
            open: self.composites.open.clone(),
            last_inspected: self.last_inspected.clone(),
            lanes_shown: self.lanes_shown.clone(),
            route: self.selected_route,
        });
        self.scope = Some(id);
        self.composites.open.clear();
        let mut next = Some(id);
        while let Some(id) = next {
            self.composites.open.insert(id);
            next = p.composites[&id].parent;
        }
        self.selected_module = None;
        self.selected_composite = None;
        self.inspected = None;
        self.expanded.clear();
        self.expanded_composites.clear();
        self.moving = None;
        self.fitted = false;
        self.lanes_shown = None;
        self.reveal = None;
    }
    pub(crate) fn back(&mut self) {
        if let Some(v) = self.navigation.pop() {
            self.scope = v.scope;
            self.pan = v.pan;
            self.zoom = v.zoom;
            self.glide = None;
            self.selected_module = v.module;
            self.selected_composite = v.composite;
            self.inspected = v.inspected;
            self.fitted = v.fitted;
            self.expanded.clear();
            self.expanded_composites.clear();
            self.moving = None;
            self.lanes_shown = v.lanes_shown;
            self.last_inspected = v.last_inspected;
            self.composites.open = v.open;
            self.selected_route = v.route;
            self.reveal = None;
        }
    }
}

/// The last result of `rack::layout` and what it was computed from.
#[derive(Default)]
pub(crate) struct Memo {
    last: Option<(Key, Layout)>,
    /// How many layouts were computed, for the tests.
    computed: usize,
}
/// Everything `rack::layout` reads. Compared by value, so there is nothing to invalidate.
#[derive(PartialEq)]
struct Key {
    shown: PatchState,
    skins: bool,
    edit_view: HashMap<ModuleId, usize>,
    edit_page: HashMap<ModuleId, usize>,
    kit_levels: BTreeSet<ModuleId>,
    /// What can change without an edit, per shown module: the address of its `ModuleInfo` (never
    /// freed, so it identifies one) and, for a part, how many controls its Sound has now.
    outside: Vec<(Option<usize>, Option<usize>)>,
}

/// The modules of the view's scope with exactly what `rack::layout` reads of them. This is the
/// memo's key and also the only document `rack::layout` gets: a read of anything else finds
/// nothing at once, instead of going stale later. Add what a new read needs here.
fn shown(p: &PatchState, view: &UiState) -> PatchState {
    // Members of child definitions are never duplicated in their parent rack.
    let nested: BTreeSet<ModuleId> = p
        .composites
        .iter()
        .filter(|(&id, c)| Some(id) != view.scope && c.parent == view.scope)
        .flat_map(|(&id, _)| kabl_core::composite::leaves(p, id))
        .collect();
    let in_scope = |id: &ModuleId| match view.scope {
        None => !p.composites.values().any(|c| c.members.contains(id)),
        Some(scope) => p
            .composites
            .get(&scope)
            .is_some_and(|c| c.members.contains(id)),
    };
    let modules: BTreeMap<_, _> = p
        .modules
        .iter()
        .filter(|(id, _)| in_scope(id) && !nested.contains(id))
        .map(|(&id, m)| {
            // The face choice and order, and whether a slot has an open note; no other param
            // moves anything.
            let face = m.params.range(rack::FACE_PREFIX.to_string()..);
            let open = (m.kind == SLOT_KIND)
                .then(|| m.params.get_key_value("open_note"))
                .flatten();
            let m = kabl_core::ModuleState {
                kind: m.kind.clone(),
                pos: m.pos,
                params: face
                    .take_while(|(k, _)| k.starts_with(rack::FACE_PREFIX))
                    .chain(open)
                    .map(|(k, &v)| (k.clone(), v))
                    .collect(),
            };
            (id, m)
        })
        .collect();
    let kind = |r: &PortRef| match r {
        PortRef::Module { id, .. } => modules.get(id).map(|m| m.kind.as_str()),
        _ => None,
    };
    let drums = |r: &PortRef| matches!(kind(r), Some(KIT_KIND | SLOT_KIND));
    // The kit of a slot can be in another scope: a cable to a second kit here must not pass as
    // the slot's place.
    let kits = if modules.values().any(|m| m.kind == SLOT_KIND) {
        kabl_engine::sound_ref::members(p)
    } else {
        Default::default()
    };
    let in_its_kit = |c: &kabl_core::CableState| {
        let (from, to) = (c.from.module_id(), c.to.module_id());
        from.zip(to)
            .is_some_and(|(s, k)| kits.get(&k).is_some_and(|slots| slots.contains(&s)))
    };
    // The jacks a macro draws off its face are those with a cable. A kit's rows are the slots
    // cabled to it, and a slot's optional jacks show while they have a cable.
    let cables = p
        .cables
        .iter()
        .filter(|(_, c)| {
            kind(&c.from) == Some("macro")
                || (drums(&c.from) || drums(&c.to))
                    && (!kit_card::is_membership(p, c) || in_its_kit(c))
        })
        .map(|(&id, c)| {
            let c = kabl_core::CableState {
                from: c.from.clone(),
                to: c.to.clone(),
                params: Default::default(),
                steps: Vec::new(),
            };
            (id, c)
        })
        .collect();
    // A part's card is as wide as its Sound's controls need.
    let sounds = p
        .sounds
        .iter()
        .filter(|(id, _)| modules.contains_key(id))
        .map(|(&id, r)| (id, r.clone()))
        .collect();
    PatchState {
        modules,
        cables,
        sounds,
        ..Default::default()
    }
}

/// `rack::layout` of what `view` shows, computed only when something it reads has changed: the
/// rack asks for it several times a frame.
fn module_layout(p: &PatchState, view: &UiState) -> Layout {
    let shown = shown(p, view);
    // Made before the layout: if a Sound changes in between, the next call sees another key.
    let key = Key {
        outside: shown
            .modules
            .iter()
            .map(|(&id, m)| {
                let info = kabl_modules::registry::info_for(&m.kind);
                let part = m.kind == kabl_core::sound_ref::SOUND_KIND;
                (
                    info.map(|i| std::ptr::from_ref(i).addr()),
                    part.then(|| part_card::count(&shown, id)),
                )
            })
            .collect(),
        shown,
        skins: view.skins,
        edit_view: view.edit_view.clone(),
        edit_page: view.edit_page.clone(),
        kit_levels: view.kit_levels.clone(),
    };
    let mut memo = view.rack_memo.borrow_mut();
    match &memo.last {
        Some((last, lay)) if *last == key => lay.clone(),
        _ => {
            let lay = rack::layout(&key.shown, &view.view());
            memo.computed += 1;
            memo.last = Some((key, lay.clone()));
            lay
        }
    }
}

pub(crate) fn layout(p: &PatchState, view: &UiState) -> Layout {
    let mut lay = module_layout(p, view);
    let mut items = Vec::new();
    for m in &mut lay.mods {
        let pos = p.modules[&m.id].pos;
        m.translate(pos2(pos.x, pos.y) - m.face.min);
        items.push((Item::Module(m.id), pos, m.face.width()));
    }
    for (&id, c) in &p.composites {
        if c.parent == view.scope {
            items.push((
                Item::Composite(id),
                c.pos,
                // The slot stays compact: an expanded face draws over its neighbours.
                c.panel.as_ref().map_or(240., |p| p.shown_width(false)),
            ));
        }
    }
    items.sort_by(|a, b| {
        (rack::row_of(a.1.y), a.1.x, a.0)
            .partial_cmp(&(rack::row_of(b.1.y), b.1.x, b.0))
            .unwrap()
    });
    lay.bounds = Rect::NOTHING;
    lay.rows = 0;
    let mut right = std::collections::BTreeMap::<usize, f32>::new();
    for (item, pos, width) in items {
        let row = rack::row_of(pos.y);
        let x = pos.x.max(*right.get(&row).unwrap_or(&rack::RACK_X));
        let rect = Rect::from_min_size(pos2(x, rack::row_y(row)), vec2(width, PANEL_H));
        right.insert(row, rect.right());
        lay.rows = lay.rows.max(row + 1);
        lay.bounds = lay.bounds.union(rect);
        match item {
            Item::Module(id) => {
                let m = lay.mods.iter_mut().find(|m| m.id == id).unwrap();
                m.translate(rect.min - m.face.min);
                m.row = row;
            }
            Item::Composite(id) => {
                lay.faces.insert(id, rect);
            }
        }
    }
    lay
}
pub(crate) fn items(lay: &Layout) -> Vec<(Item, Rect)> {
    lay.mods
        .iter()
        .map(|m| (Item::Module(m.id), m.face))
        .chain(lay.faces.iter().map(|(&id, &r)| (Item::Composite(id), r)))
        .collect()
}
/// Stable insertion slots use neighbour centres; only drop commits the resolved target row.
pub(crate) fn drop_plan(lay: &Layout, item: Item, live: Pos2, width: f32) -> Vec<(Item, Rect)> {
    let row = rack::row_of(live.y);
    let snapped = rack::snap(live);
    let mut neighbours: Vec<_> = items(lay)
        .into_iter()
        .filter(|(i, r)| *i != item && rack::row_of(r.top()) == row)
        .collect();
    neighbours.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    let index = neighbours
        .iter()
        .position(|(_, r)| live.x + width / 2. < r.center().x)
        .unwrap_or(neighbours.len());
    let left = if index == 0 {
        rack::RACK_X
    } else {
        neighbours[index - 1].1.right()
    };
    let right = neighbours
        .get(index)
        .map_or(f32::INFINITY, |(_, r)| r.left());
    let x = if right - left >= width {
        snapped.x.clamp(left, right - width)
    } else {
        right.max(left)
    };
    neighbours.insert(
        index,
        (
            item,
            Rect::from_min_size(pos2(x, rack::row_y(row)), vec2(width, PANEL_H)),
        ),
    );
    let mut next = rack::RACK_X;
    for (_, r) in &mut neighbours {
        let x = r.left().max(next);
        *r = r.translate(vec2(x - r.left(), 0.));
        next = r.right();
    }
    neighbours
}
fn commit_drop(editor: &mut PatchEditor, plan: &[(Item, Rect)]) {
    let mut ops = Vec::new();
    for &(item, r) in plan {
        let pos = Vec2 {
            x: r.left(),
            y: r.top(),
        };
        match item {
            Item::Module(id) if editor.state().modules[&id].pos != pos => {
                ops.push(Op::MoveModule { id, pos })
            }
            Item::Composite(id) if editor.state().composites[&id].pos != pos => {
                let mut value = editor.state().composites[&id].clone();
                value.pos = pos;
                ops.push(Op::SetComposite {
                    id,
                    value: Some(value),
                });
            }
            _ => {}
        }
    }
    if !ops.is_empty() {
        editor.restore_to(ops);
    }
}
pub(crate) fn update_drag(
    editor: &mut PatchEditor,
    view: &mut UiState,
    ui: &egui::Ui,
    lay: &Layout,
) {
    let Some(mut moving) = view.moving.take() else {
        return;
    };
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        moving.cancelled = true;
    }
    if !moving.cancelled {
        if let Some(pointer) = ui.input(|i| i.pointer.latest_pos()) {
            // Edge scrolling changes the camera, never the grab offset or the document.
            let c = view.canvas;
            let edge = 28.;
            let step = ui.input(|i| i.stable_dt).min(0.05) * 360.;
            if pointer.y > c.bottom() - edge {
                view.pan.y -= step;
            } else if pointer.y < c.top() + edge {
                view.pan.y += step;
            }
            if pointer.x > c.right() - edge {
                view.pan.x -= step;
            } else if pointer.x < c.left() + edge {
                view.pan.x += step;
            }
            let p = view.xf().inv(pointer) - moving.grab;
            moving.live = Vec2 { x: p.x, y: p.y };
        }
    }
    if ui.input(|i| i.pointer.any_released()) {
        if !moving.cancelled {
            let plan = drop_plan(
                lay,
                moving.item,
                pos2(moving.live.x, moving.live.y),
                moving.width,
            );
            if plan
                .iter()
                .any(|(i, r)| *i == moving.item && r.min != moving.origin)
            {
                commit_drop(editor, &plan);
            }
        }
    } else {
        view.moving = Some(moving);
        ui.ctx().request_repaint();
    }
}
pub(crate) fn body(
    view: &mut UiState,
    ui: &mut egui::Ui,
    item: Item,
    face: Rect,
    xf: Xf,
) -> egui::Response {
    let r = ui.interact(
        xf.r(face),
        Id::new(("rack-item", item)),
        Sense::click_and_drag(),
    );
    if r.clicked() || r.drag_started() {
        match item {
            Item::Module(id) => {
                view.selected_module = Some(id);
                view.selected_composite = None;
            }
            Item::Composite(id) => {
                view.selected_composite = Some(id);
                view.selected_module = None;
            }
        }
    }
    if r.drag_started() && view.moving.is_none() && view.expanded.is_empty() {
        if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
            view.moving = Some(Moving {
                item,
                grab: xf.inv(p) - face.min,
                live: Vec2 {
                    x: face.left(),
                    y: face.top(),
                },
                origin: face.min,
                width: face.width(),
                cancelled: false,
            });
        }
    }
    r
}

pub(crate) fn boundary(editor: &mut PatchEditor, view: &mut UiState, ui: &mut egui::Ui) {
    let Some(id) = view.scope else { return };
    let Some(c) = editor.state().composites.get(&id).cloned() else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        let r = ui.button("Back");
        view.record("subpatch:back".into(), r.rect);
        if r.clicked() {
            view.back();
        }
        let mut names = vec![c.name.clone()];
        let mut parent = c.parent;
        while let Some(id) = parent {
            let c = &editor.state().composites[&id];
            names.push(c.name.clone());
            parent = c.parent;
        }
        names.reverse();
        ui.strong(format!("Rack / {}", names.join(" / ")));
        ui.label("This instance · exposed boundary ports:");
        for (&key, e) in &c.ports {
            let dir =
                composites::direction(editor.state(), &e.target).unwrap_or(PortDirection::Input);
            let r = ui.button(crate::port_text(
                dir,
                &crate::names::exposure_label(editor.state(), e),
                " ",
            ));
            view.record(format!("boundary:{id}:{key}"), r.rect);
            if r.clicked() {
                on_port_click(editor, view, e.target.clone(), dir);
            }
        }
    });
    let external = external_dependencies(editor.state(), id);
    if !external.is_empty() {
        ui.label(format!(
            "External dependencies remain in parent rack: {}",
            external.join(", ")
        ));
    }
}

fn external_dependencies(p: &PatchState, id: CompositeId) -> Vec<String> {
    let leaves = kabl_core::composite::leaves(p, id);
    let mut deps = BTreeSet::new();
    for &mid in p.modules.keys() {
        if leaves.contains(&mid) {
            if let Some(clock) = banks::reference_clock(p, mid).filter(|c| !leaves.contains(c)) {
                deps.insert(crate::names::rack_title(p, clock));
            }
        }
        for cue in cues::cues(p, mid) {
            if leaves.contains(&mid) {
                if let Some(clock) = cue.clock.filter(|c| !leaves.contains(c)) {
                    deps.insert(format!(
                        "cue {} uses {}",
                        cue.name,
                        crate::names::rack_title(p, clock)
                    ));
                }
                for (seq, _) in cue.targets.iter().filter(|(seq, _)| !leaves.contains(seq)) {
                    deps.insert(format!(
                        "cue {} targets {}",
                        cue.name,
                        crate::names::rack_title(p, *seq)
                    ));
                }
            } else if cue.targets.iter().any(|(seq, _)| leaves.contains(seq)) {
                deps.insert(format!(
                    "cue {} on outside module {} launches these internals",
                    cue.name,
                    crate::names::rack_title(p, mid)
                ));
            }
        }
    }
    deps.into_iter().collect()
}

/// Centred near the top, from the width alone: a stable origin that follows a resized window
/// (Area's previous content size must not cap new content). Not constrained to the margin: an
/// Area clips its painting to that rect, and the modal's backdrop is painted inside it.
pub(crate) fn focused_area(ctx: &egui::Context, id: Id, width: f32) -> egui::Area {
    let bounds = ctx.content_rect().shrink(12.);
    let pos = pos2(bounds.center().x - width * 0.5, bounds.top() + 36.);
    egui::Area::new(id)
        .kind(egui::UiKind::Modal)
        .order(egui::Order::Foreground)
        .sense(Sense::hover())
        .fixed_pos(pos)
}
pub(crate) fn focused_height(ui: &mut egui::Ui) {
    ui.set_max_height((ui.ctx().content_rect().bottom() - ui.min_rect().top() - 24.).max(64.));
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn more(
    editor: &mut PatchEditor,
    view: &mut UiState,
    ui: &mut egui::Ui,
    scene: &Layout,
    drawn: &mut Drawn,
) {
    let Some(id) = view.expanded.iter().next().copied() else {
        return;
    };
    let Some(state) = editor.state().modules.get(&id) else {
        view.expanded.clear();
        return;
    };
    let Some(info) = registry::info_for(&state.kind) else {
        return;
    };
    let full = rack::layout(
        editor.state(),
        &rack::View {
            expanded: Some(&view.expanded),
            float: true,
            edit_banks: Some(&view.edit_view),
            edit_pages: Some(&view.edit_page),
            kit_levels: Some(&view.kit_levels),
            skins: view.skins,
            ..Default::default()
        },
    );
    let Some(m) = full.get(id).cloned() else {
        return;
    };
    let face = rack::primary_set(state, info);
    let ctx = ui.ctx().clone();
    let st = view.style.clone();
    let st = &*st;
    let kind = state.kind.clone();
    // Face layout works on a draft (pins and order), applied by Done as one undo step.
    if view.more_tab == 1 && view.choose.as_ref().is_none_or(|c| c.0 != id) {
        view.choose = Some((id, rack::primary_set(state, info)));
        view.face_order = None;
    }
    let mut close = false;
    let mut done = false;
    let width = kit::g4::Size::L
        .width()
        .min(ctx.content_rect().width() - 80.);
    let keys_id = Id::new(("more-keys", id));
    let mut keys = ctx.data(|d| d.get_temp::<bool>(keys_id)).unwrap_or(false);
    let modal = egui::Modal::new(Id::new("more-controls"))
        .frame(
            kit::g4::surface_frame(st, 12.0)
                .shadow(kit::eshadow(st, 2))
                .inner_margin(egui::Margin::symmetric(24, 18)),
        )
        .backdrop_color(kit::g4::tokens(st).scrim)
        .area(focused_area(&ctx, Id::new("more-controls"), width))
        .show(&ctx, |ui| {
            focused_height(ui);
            ui.set_width(width - 48.);
            // Header: name, kind, close.
            ui.horizontal(|ui| {
                kit::label(
                    ui,
                    st,
                    style::Role::Title,
                    kit::Tone::Text,
                    crate::names::rack_title(editor.state(), id),
                );
                kit::label(ui, st, style::Role::Value, kit::Tone::Text2, kind.as_str());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = kit::icon_button(ui, st, kit::Ic::Close, false, true)
                        .on_hover_text("Close (Esc)");
                    view.record("more:close".into(), r.rect);
                    close = r.clicked();
                });
            });
            kit::gap(ui, st, 2);
            kit::segmented(ui, st, |ui| {
                for (k, t) in ["Controls", "Face layout"].into_iter().enumerate() {
                    let r = kit::seg(ui, st, t, view.more_tab == k);
                    view.record(format!("more:tab:{k}"), r.rect);
                    if r.clicked() {
                        view.more_tab = k;
                    }
                }
            });
            kit::gap(ui, st, 2);
            let body_h = (ui.available_height() - 72.).max(80.);
            egui::ScrollArea::both()
                .max_height(body_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if view.more_tab == 1 {
                        if let Some(s) = editor.state().modules.get(&id).cloned() {
                            face_layout(view, ui, st, id, info, &s);
                        }
                        return;
                    }
                    // The draft decides what is on the face: a pin moves a control between the
                    // face chips and the More grid; Done applies it.
                    let draft = view
                        .choose
                        .as_ref()
                        .filter(|c| c.0 == id)
                        .map(|c| c.1.clone());
                    let index = |p: &kabl_modules::ParamInfo| {
                        info.params.iter().position(|q| q.name == p.name)
                    };
                    let pinned = |c: &rack::Ctl| match (&draft, index(c.param)) {
                        (Some(v), Some(i)) => v[i],
                        _ => c.primary,
                    };
                    let mut toggle = None;
                    let on_face: Vec<&'static kabl_modules::ParamInfo> = m
                        .ctls
                        .iter()
                        .filter(|c| pinned(c))
                        .map(|c| c.param)
                        .collect();
                    ui.horizontal(|ui| {
                        kit::section(ui, st, "On the face");
                        kit::label(
                            ui,
                            st,
                            style::Role::Value,
                            kit::Tone::Text2,
                            on_face.len().to_string(),
                        );
                    });
                    ui.horizontal_wrapped(|ui| {
                        for p in &on_face {
                            let r = ui
                                .add(
                                    kit::Button::new(st, routing::param_label(p))
                                        .icon(kit::Ic::Pin)
                                        .small(),
                                )
                                .on_hover_text("Unpin: move it to More");
                            view.record(format!("more:pin:{id}:{}", p.name), r.rect);
                            if r.clicked() {
                                toggle = Some(*p);
                            }
                        }
                    });
                    kit::gap(ui, st, 2);
                    let hidden: Vec<rack::Ctl> =
                        m.ctls.iter().filter(|c| !pinned(c)).cloned().collect();
                    ui.horizontal(|ui| {
                        kit::section(ui, st, "More");
                        kit::label(
                            ui,
                            st,
                            style::Role::Value,
                            kit::Tone::Text2,
                            hidden.len().to_string(),
                        );
                    });
                    // The hidden controls as a five-column grid of their own knobs and selectors.
                    const COLS: usize = 5;
                    const ROW: f32 = 96.0;
                    let cell = ui.available_width() / COLS as f32;
                    let rows = hidden.len().div_ceil(COLS);
                    let (space, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), rows as f32 * ROW),
                        Sense::hover(),
                    );
                    view.record(format!("more:{id}:body"), space.intersect(ui.clip_rect()));
                    let mut grid = m.clone();
                    grid.ctls = hidden
                        .iter()
                        .enumerate()
                        .map(|(k, c)| {
                            let at = pos2(
                                (k % COLS) as f32 * cell + cell * 0.5,
                                (k / COLS) as f32 * ROW + 46.0,
                            );
                            let geo = match c.geo {
                                rack::Geo::Knob { .. } => rack::Geo::Knob { c: at, r: 17.0 },
                                rack::Geo::Select { rect } => rack::Geo::Select {
                                    rect: Rect::from_center_size(
                                        at,
                                        egui::vec2(rect.width().min(cell - 12.0), rect.height()),
                                    ),
                                },
                            };
                            rack::Ctl { geo, ..c.clone() }
                        })
                        .collect();
                    let focus = Xf {
                        origin: space.min,
                        zoom: 1.0,
                    };
                    let painter = ui.painter_at(space.intersect(ui.clip_rect()));
                    let material = theme::panel_theme(&view.style, info.kind);
                    let look = Look {
                        z: 1.0,
                        ink: st.roles.text,
                        ink2: st.roles.text2,
                        slot: cell,
                    };
                    let now = ui.input(|i| i.time);
                    let mut own = Drawn::default();
                    let label_font = st.font(style::Role::Label);
                    // The grid draws its own pins: no choose-mode pins from `draw_control`.
                    let held = view.choose.take();
                    for c in &grid.ctls {
                        draw_control(
                            editor, view, ui, &painter, &material, focus, &grid, c, look, false,
                            now, &mut own,
                        );
                        if let rack::Geo::Select { .. } = c.geo {
                            painter.text(
                                focus.p(c.geo.label_pos()),
                                egui::Align2::CENTER_CENTER,
                                routing::param_label(c.param),
                                label_font.clone(),
                                st.roles.text,
                            );
                        }
                        // The pin beside the label puts it back on the face.
                        let w = ui.fonts_mut(|f| {
                            f.layout_no_wrap(
                                routing::param_label(c.param).to_string(),
                                label_font.clone(),
                                st.roles.text,
                            )
                            .size()
                            .x
                        });
                        let at = focus.p(c.geo.label_pos()) + egui::vec2(w * 0.5 + 12.0, 0.0);
                        let r = Rect::from_center_size(at, egui::vec2(20.0, 20.0));
                        let resp = ui
                            .interact(r, Id::new(("more-pin", id, c.param.name)), Sense::click())
                            .on_hover_text("Pin to the face");
                        view.record(format!("more:pin:{id}:{}", c.param.name), r);
                        let ink = if resp.hovered() {
                            st.roles.text
                        } else {
                            st.roles.text2
                        };
                        kit::icon(&painter, kit::Ic::Pin, at, 13.0, ink);
                        if resp.clicked() {
                            toggle = Some(c.param);
                        }
                    }
                    view.choose = held;
                    painter.extend(std::mem::take(&mut view.deferred));
                    drawn.ports.extend(own.ports);
                    if let Some(p) = toggle {
                        let on = m.ctls.iter().any(|c| c.param.name == p.name && pinned(c));
                        let set = &mut view.choose.get_or_insert_with(|| (id, face.clone())).1;
                        // Every bank of a sequencer shares the slot's choice.
                        let slot = rack::face_name(info, p.name);
                        for (k, q) in info.params.iter().enumerate() {
                            if rack::face_name(info, q.name) == slot {
                                set[k] = !on;
                            }
                        }
                    }
                    // Keyboard entry: an exact value for every control.
                    if keys {
                        kit::gap(ui, st, 2);
                        kit::section(ui, st, "Keyboard entry");
                        for c in &m.ctls {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(140., st.metrics.control_h),
                                    Sense::hover(),
                                );
                                ui.painter().text(
                                    r.left_center(),
                                    egui::Align2::LEFT_CENTER,
                                    routing::param_label(c.param),
                                    st.font(style::Role::Body),
                                    st.roles.text2,
                                );
                                perform::param_editor(
                                    editor,
                                    view,
                                    ui,
                                    id,
                                    c.param,
                                    false,
                                    Some(format!("more:value:{id}:{}", c.param.name)),
                                );
                            });
                        }
                    }
                });
            kit::gap(ui, st, 1);
            kit::rule(ui, st);
            ui.horizontal(|ui| {
                ui.set_height(52.);
                let r = ui.add(
                    kit::Button::new(st, "Keyboard entry…")
                        .ghost()
                        .selected(keys),
                );
                view.record("more:exact".into(), r.rect);
                if r.clicked() {
                    keys = !keys;
                    view.more_tab = 0;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.add(kit::Button::new(st, "Done").primary());
                    view.record(
                        if view.more_tab == 1 {
                            "face:apply".into()
                        } else {
                            "more:done".into()
                        },
                        r.rect,
                    );
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && ui.ctx().memory(|mem| mem.focused().is_none());
                    done = r.clicked() || enter;
                });
            });
        });
    ctx.data_mut(|d| d.insert_temp(keys_id, keys));
    view.record("more:dialog".into(), modal.response.rect);
    if done && view.choose.as_ref().is_some_and(|c| c.0 == id) {
        if let Some((cid, visible)) = view.choose.take() {
            let order = view.face_order.take();
            if let Err(e) = apply_face(editor, cid, &visible, order.as_deref()) {
                view.last_message = Some(e);
                view.choose = Some((cid, visible));
                view.face_order = order;
                return;
            }
        }
    }
    if done || close || (modal.should_close() && view.drag.is_none()) {
        view.choose = None;
        view.face_order = None;
        view.expanded.clear();
        view.last_inspected = view.inspected.clone();
        view.lanes_shown = inspected_extent(editor, view, scene).map(|(_, key)| key);
        view.reveal = None;
    }
}

/// The Face layout tab: which controls the module's face shows, and their order. Edits the
/// pending draft in `view.choose` / `view.face_order`; Done applies it.
fn face_layout(
    view: &mut UiState,
    ui: &mut egui::Ui,
    st: &crate::style::Style,
    id: ModuleId,
    info: &'static kabl_modules::ModuleInfo,
    m: &kabl_core::ModuleState,
) {
    let Some(mut visible) = view.choose.as_ref().map(|c| c.1.clone()) else {
        return;
    };
    let mut order = view
        .face_order
        .take()
        .unwrap_or_else(|| rack::control_order(m, info));
    kit::paragraph(
        ui,
        st,
        style::Role::Label,
        kit::Tone::Text2,
        "Ticked controls show on the face, in this order (within each row of knobs or \
         selectors). The rest stay under More controls.",
    );
    kit::gap(ui, st, 1);
    // The row being dragged by its grip (a position in `order`), and every row's rect.
    let drag_id = Id::new(("face-drag", id));
    let dragging: Option<usize> = ui.data(|d| d.get_temp(drag_id));
    let mut rows: Vec<(usize, Rect)> = Vec::new();
    for (n, &index) in order.iter().enumerate() {
        let p = &info.params[index];
        if rack::face_name(info, p.name) != p.name {
            continue;
        }
        let row = ui.horizontal(|ui| {
            let (g, gr) = ui.allocate_exact_size(vec2(14.0, st.metrics.control_h), Sense::drag());
            let hot = gr.hovered() || gr.dragged();
            kit::icon(
                ui.painter(),
                kit::Ic::Grip,
                g.center(),
                st.metrics.icon,
                if hot { st.roles.text } else { st.roles.text2 },
            );
            view.record(format!("face:grip:{id}:{}", p.name), g);
            if gr.drag_started() {
                ui.data_mut(|d| d.insert_temp(drag_id, n));
            }
            gr.on_hover_cursor(egui::CursorIcon::Grab)
                .on_hover_text("Drag to reorder");
            let r = kit::g4::checkbox(ui, st, &mut visible[index], &routing::param_label(p));
            view.record(format!("face:{id}:{}", p.name), r.rect);
        });
        rows.push((n, row.response.rect));
    }
    // While a grip is dragged: an accent line where the row lands; the release moves it.
    if let Some(from) = dragging {
        let (pos, released, held, esc) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.any_released(),
                i.pointer.any_down(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        let target = pos.and_then(|p| {
            rows.iter()
                .find(|(_, rc)| p.y < rc.bottom())
                .or(rows.last())
                .copied()
        });
        if let Some((to, rc)) = target.filter(|t| t.0 != from) {
            let y = if to > from {
                rc.bottom() + 2.0
            } else {
                rc.top() - 2.0
            };
            ui.painter()
                .hline(rc.x_range(), y, Stroke::new(2.0, st.roles.accent));
            if released {
                let moved = order.remove(from);
                order.insert(to, moved);
            }
        }
        if released || !held || esc {
            ui.data_mut(|d| d.remove::<usize>(drag_id));
        }
        ui.ctx().request_repaint();
    }
    kit::gap(ui, st, 1);
    let r = ui.add(kit::Button::new(st, "Restore defaults").ghost());
    view.record("face:restore".into(), r.rect);
    if r.clicked() {
        visible = info
            .params
            .iter()
            .map(|p| !info.advanced.contains(&rack::face_name(info, p.name)))
            .collect();
        order = (0..info.params.len()).collect();
    }
    view.choose = Some((id, visible));
    view.face_order = Some(order);
}

/// Writes a face draft (which controls show, their order) to module `id` as one undoable
/// presentation edit. Errors when the module's saved settings would pass
/// `kabl_core::MAX_MODULE_PARAMS`.
fn apply_face(
    editor: &mut PatchEditor,
    id: ModuleId,
    visible: &[bool],
    order: Option<&[usize]>,
) -> Result<(), String> {
    let before = editor.state().clone();
    let Some(info) = before
        .modules
        .get(&id)
        .and_then(|m| registry::info_for(&m.kind))
    else {
        return Ok(());
    };
    let mut candidate = before.clone();
    let module = candidate.modules.get_mut(&id).unwrap();
    module
        .params
        .retain(|k, _| !k.starts_with(rack::FACE_PREFIX));
    for (i, p) in info.params.iter().enumerate() {
        let name = rack::face_name(info, p.name);
        if name != p.name {
            continue;
        }
        let default = !info.advanced.contains(&name);
        if visible[i] != default {
            module
                .params
                .insert(rack::face_key(name), if visible[i] { 1. } else { 0. });
        }
    }
    if let Some(order) = order.filter(|o| o.iter().copied().ne(0..info.params.len())) {
        for (rank, &index) in order.iter().enumerate() {
            let name = rack::face_name(info, info.params[index].name);
            if name == info.params[index].name && rank != index {
                module
                    .params
                    .insert(format!("{}{name}", rack::FACE_ORDER_PREFIX), rank as f32);
            }
        }
    }
    if module.params.len() > kabl_core::MAX_MODULE_PARAMS {
        return Err(format!(
            "Face settings exceed per-module saved parameter limit ({}). Restore defaults or remove custom settings.",
            kabl_core::MAX_MODULE_PARAMS
        ));
    }
    if let Some(ops) = compare::diff(&before, &candidate) {
        editor.restore_to(ops);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (PatchEditor, UiState, ModuleId, CompositeId) {
        let mut e = PatchEditor::new();
        let a = e.add_module("osc.va", Vec2 { x: 24., y: 10. });
        let b = e.add_module("filter.svf", Vec2 { x: 240., y: 10. });
        let c =
            composites::encapsulate(&mut e, BTreeSet::from([b]), BTreeSet::new(), "Voice").unwrap();
        let mut v = UiState::default();
        v.validate(&e);
        (e, v, a, c)
    }
    fn frame(
        ctx: &egui::Context,
        e: &mut PatchEditor,
        v: &mut UiState,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        frame_size(ctx, e, v, events, vec2(1440., 900.))
    }
    fn frame_size(
        ctx: &egui::Context,
        e: &mut PatchEditor,
        v: &mut UiState,
        events: Vec<egui::Event>,
        size: EguiVec2,
    ) -> egui::FullOutput {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events,
            ..Default::default()
        });
        let mut root = egui::Ui::new(
            ctx.clone(),
            Id::new("repair-test"),
            egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
        );
        show(e, v, &mut root);
        ctx.end_pass()
    }
    fn button(p: Pos2, down: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed: down,
            modifiers: egui::Modifiers::NONE,
        }
    }
    fn click(ctx: &egui::Context, e: &mut PatchEditor, v: &mut UiState, key: &str) {
        let p = v.hits[key].center();
        frame(
            ctx,
            e,
            v,
            vec![egui::Event::PointerMoved(p), button(p, true)],
        );
        frame(ctx, e, v, vec![button(p, false)]);
        frame(ctx, e, v, vec![]);
    }
    #[test]
    fn real_default_child_wheel_never_pans_rack_but_outside_pan_and_zoom_work() {
        let (mut e, mut v, _, composite) = fixture();
        let mut c = e.state().composites[&composite].clone();
        let leaf = *c.members.first().unwrap();
        for key in 1..=20 {
            c.controls.insert(
                key,
                kabl_core::composite::Exposure {
                    label: format!("Control {key}"),
                    also: vec![],
                    mapping: None,
                    target: PortRef::Param {
                        id: leaf,
                        param: "cutoff_hz".into(),
                    },
                },
            );
        }
        e.restore_to(vec![Op::SetComposite {
            id: composite,
            value: Some(c),
        }]);
        let ctx = egui::Context::default();
        for _ in 0..4 {
            frame(&ctx, &mut e, &mut v, vec![]);
        }
        let p = v.hits[&format!("composite:{composite}:control:1")].center();
        let initial = (v.pan, v.zoom);
        let before = v.hits[&format!("composite:{composite}:control:1")];
        let event = |delta, modifiers| egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., delta),
            phase: egui::TouchPhase::Move,
            modifiers,
        };
        frame(&ctx, &mut e, &mut v, vec![egui::Event::PointerMoved(p)]);
        frame(
            &ctx,
            &mut e,
            &mut v,
            vec![event(-80., egui::Modifiers::NONE)],
        );
        frame(&ctx, &mut e, &mut v, vec![]);
        assert_ne!(v.hits[&format!("composite:{composite}:control:1")], before);
        assert_eq!((v.pan, v.zoom), initial);
        for _ in 0..12 {
            frame(
                &ctx,
                &mut e,
                &mut v,
                vec![event(-500., egui::Modifiers::NONE)],
            );
        }
        assert_eq!((v.pan, v.zoom), initial, "child bottom boundary owns wheel");
        frame(
            &ctx,
            &mut e,
            &mut v,
            vec![event(-80., egui::Modifiers::CTRL)],
        );
        assert_eq!((v.pan, v.zoom), initial, "child owns modifier wheel");
        let outside = v.canvas.right_top() + vec2(-20., 30.);
        frame(
            &ctx,
            &mut e,
            &mut v,
            vec![egui::Event::PointerMoved(outside)],
        );
        frame(
            &ctx,
            &mut e,
            &mut v,
            vec![event(-80., egui::Modifiers::NONE)],
        );
        assert_ne!(v.pan, initial.0);
        frame(
            &ctx,
            &mut e,
            &mut v,
            vec![event(80., egui::Modifiers::CTRL)],
        );
        assert_ne!(v.zoom, initial.1);
    }

    #[test]
    fn focused_content_grows_then_scrolls_only_at_viewport_bound() {
        for size in [vec2(1440., 900.), vec2(1280., 800.)] {
            let (mut e, mut v, id, _) = fixture();
            let ctx = egui::Context::default();
            v.expanded.insert(id);
            for _ in 0..5 {
                frame_size(&ctx, &mut e, &mut v, vec![], size);
            }
            let before = v.hits["more:dialog"];
            let rack = (v.pan, v.zoom, v.selected_module, v.selected_composite);
            let p = v.hits["more:exact"].center();
            frame_size(
                &ctx,
                &mut e,
                &mut v,
                vec![egui::Event::PointerMoved(p), button(p, true)],
                size,
            );
            frame_size(&ctx, &mut e, &mut v, vec![button(p, false)], size);
            for _ in 0..8 {
                frame_size(&ctx, &mut e, &mut v, vec![], size);
            }
            let expanded = v.hits["more:dialog"];
            assert!(
                expanded.height() > before.height() + 60.,
                "{before:?} vs {expanded:?}"
            );
            assert_eq!(expanded.min, before.min);
            assert!(expanded.bottom() <= size.y - 8.);
            assert!(expanded.contains_rect(v.hits["more:close"]));
            assert_eq!(
                rack,
                (v.pan, v.zoom, v.selected_module, v.selected_composite)
            );
        }
    }

    #[test]
    fn genuinely_tall_exact_content_is_bounded_and_last_entry_scrolls_into_reach() {
        let (mut e, mut v, _, _) = fixture();
        let id = e.add_module("seq", Vec2 { x: 600., y: 10. });
        let ctx = egui::Context::default();
        let size = vec2(1280., 800.);
        v.expanded.insert(id);
        for _ in 0..5 {
            frame_size(&ctx, &mut e, &mut v, vec![], size);
        }
        let p = v.hits["more:exact"].center();
        frame_size(
            &ctx,
            &mut e,
            &mut v,
            vec![egui::Event::PointerMoved(p), button(p, true)],
            size,
        );
        frame_size(&ctx, &mut e, &mut v, vec![button(p, false)], size);
        for _ in 0..8 {
            frame_size(&ctx, &mut e, &mut v, vec![], size);
        }
        let dialog = v.hits["more:dialog"];
        assert!(dialog.bottom() <= size.y - 8.);
        let prefix = format!("more:value:{id}:");
        let last = v
            .hits
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .max_by(|(_, a), (_, b)| a.bottom().total_cmp(&b.bottom()))
            .map(|(k, r)| (k.clone(), *r))
            .unwrap();
        assert!(
            last.1.bottom() > dialog.bottom(),
            "tall content genuinely needs scrolling"
        );
        let camera = (v.pan, v.zoom);
        // Over the scrolling body, above the dialog's footer.
        let p = pos2(dialog.left() + 30., dialog.bottom() - 110.);
        frame_size(
            &ctx,
            &mut e,
            &mut v,
            vec![egui::Event::PointerMoved(p)],
            size,
        );
        frame_size(
            &ctx,
            &mut e,
            &mut v,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -5000.),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            }],
            size,
        );
        for _ in 0..3 {
            frame_size(&ctx, &mut e, &mut v, vec![], size);
        }
        assert!(
            v.hits["more:dialog"].contains_rect(v.hits[&last.0]),
            "dialog {:?}, last {:?}",
            v.hits["more:dialog"],
            v.hits[&last.0]
        );
        assert!(v.hits["more:dialog"].contains_rect(v.hits["more:close"]));
        assert_eq!((v.pan, v.zoom), camera);
    }

    #[test]
    fn occupied_insertion_is_drawn_above_stationary_panel_below_ghost_and_matches_drop() {
        let (mut e, mut v, id, _) = fixture();
        let ctx = egui::Context::default();
        for _ in 0..3 {
            frame(&ctx, &mut e, &mut v, vec![]);
        }
        let before = e.state().clone();
        let p = v.hits[&format!("module:{id}")].left_top() + vec2(15., 20.);
        frame(
            &ctx,
            &mut e,
            &mut v,
            vec![egui::Event::PointerMoved(p), button(p, true)],
        );
        let to = p + vec2(210., 25.);
        let mut output = frame(&ctx, &mut e, &mut v, vec![egui::Event::PointerMoved(to)]);
        for _ in 0..3 {
            output = frame(&ctx, &mut e, &mut v, vec![egui::Event::PointerMoved(to)]);
        }
        let preview = v.hits["rack:drop-preview"];
        let sel = theme(&v.style).sel;
        let index = output.shapes.iter().position(|s| matches!(&s.shape, egui::epaint::Shape::Rect(r) if r.rect == preview && r.stroke.width == 2. && r.stroke.color == sel)).expect("visible insertion stroke");
        let neighbour = composite_layout(e.state(), &v)
            .faces
            .values()
            .next()
            .copied()
            .unwrap();
        let neighbour = v.xf().r(neighbour);
        assert!(preview.intersects(neighbour), "occupied destination");
        let stationary = output.shapes.iter().position(|s| matches!(&s.shape, egui::epaint::Shape::Text(t) if t.galley.text().contains("Voice"))).expect("stationary panel");
        assert!(index > stationary, "preview painted over stationary panel");
        let live = v.moving.as_ref().unwrap();
        let ghost = v.xf().r(Rect::from_min_size(
            pos2(live.live.x, live.live.y),
            vec2(live.width, PANEL_H),
        ));
        let lifted = output
            .shapes
            .iter()
            .rposition(|s| matches!(&s.shape, egui::epaint::Shape::Rect(r) if r.rect == ghost))
            .expect("foreground ghost");
        assert!(lifted > index, "ghost stays above insertion");
        frame(&ctx, &mut e, &mut v, vec![button(to, false)]);
        let placed = composite_layout(e.state(), &v);
        assert_eq!(v.xf().r(placed.get(id).unwrap().face), preview);
        e.undo();
        assert_eq!(e.state(), &before);
    }

    #[test]
    fn dropped_composite_moves_only_own_position_one_undo() {
        let (mut e, v, _, id) = fixture();
        let before = e.state().clone();
        let lay = layout(e.state(), &v);
        let plan = drop_plan(&lay, Item::Composite(id), pos2(100., rack::row_y(2)), 240.);
        commit_drop(&mut e, &plan);
        assert_eq!(e.state().modules, before.modules);
        assert_eq!(e.state().cables, before.cables);
        assert_eq!(e.state().composites[&id].pos.y, rack::row_y(2));
        e.undo();
        assert_eq!(e.state(), &before);
    }
    #[test]
    fn insertion_is_legal_stable_and_matches_committed_layout() {
        let (mut e, v, a, id) = fixture();
        let lay = layout(e.state(), &v);
        let plan = drop_plan(&lay, Item::Composite(id), pos2(-100., 10.), 240.);
        for pair in plan.windows(2) {
            assert!(pair[0].1.right() <= pair[1].1.left());
        }
        assert_eq!(
            plan,
            drop_plan(&lay, Item::Composite(id), pos2(-99., 11.), 240.)
        );
        commit_drop(&mut e, &plan);
        let placed = layout(e.state(), &v);
        for (item, r) in plan {
            let actual = match item {
                Item::Module(id) => placed.get(id).unwrap().face,
                Item::Composite(id) => placed.faces[&id],
            };
            assert_eq!(r, actual);
        }
        assert!(placed.get(a).is_some());
    }
    #[test]
    fn nested_navigation_and_scoped_add_restore_outer_view() {
        let (mut e, mut v, a, id) = fixture();
        v.pan = vec2(30., 70.);
        v.zoom = 0.7;
        v.selected_module = Some(a);
        v.fitted = true;
        let outer = layout(e.state(), &v);
        v.enter_composite(e.state(), id);
        assert!(layout(e.state(), &v).get(a).is_none());
        let before = e.state().clone();
        let added = e.add_module_in_scope("lfo", Vec2 { x: 500., y: 10. }, Some(id));
        assert!(e.state().composites[&id].members.contains(&added));
        e.undo();
        assert_eq!(e.state(), &before);
        v.back();
        assert_eq!(v.pan, vec2(30., 70.));
        assert_eq!(v.zoom, 0.7);
        assert_eq!(v.selected_module, Some(a));
        assert_eq!(layout(e.state(), &v).bounds, outer.bounds);
    }
    #[test]
    fn more_and_edit_drafts_never_reflow_outer_rack() {
        let (e, mut v, a, _) = fixture();
        let original = layout(e.state(), &v);
        v.expanded.insert(a);
        v.choose = Some((
            a,
            vec![true; registry::info_for("osc.va").unwrap().params.len()],
        ));
        let expanded = layout(e.state(), &v);
        assert_eq!(original.bounds, expanded.bounds);
        for m in original.mods {
            assert_eq!(m.face, expanded.get(m.id).unwrap().face);
        }
    }
    #[test]
    fn actual_knob_owns_pointer_and_escape_cancels_item() {
        let (mut e, mut v, a, _) = fixture();
        let ctx = egui::Context::default();
        for _ in 0..3 {
            frame(&ctx, &mut e, &mut v, vec![]);
        }
        let pan = v.pan;
        let before = e.state().clone();
        let p = v.hits[&format!("knob:{a}.base_hz")].center();
        frame(
            &ctx,
            &mut e,
            &mut v,
            vec![egui::Event::PointerMoved(p), button(p, true)],
        );
        frame(
            &ctx,
            &mut e,
            &mut v,
            vec![egui::Event::PointerMoved(p - vec2(0., 30.))],
        );
        assert!(v.moving.is_none());
        assert_eq!(v.pan, pan);
        frame(&ctx, &mut e, &mut v, vec![button(p, false)]);
        assert_eq!(e.state().modules[&a].pos, before.modules[&a].pos);
        let rect = v.hits[&format!("module:{a}")];
        let p = rect.left_top() + vec2(15., 20.);
        let stored = e.state().clone();
        frame(
            &ctx,
            &mut e,
            &mut v,
            vec![egui::Event::PointerMoved(p), button(p, true)],
        );
        frame(
            &ctx,
            &mut e,
            &mut v,
            vec![egui::Event::PointerMoved(p + vec2(100., 100.))],
        );
        assert!(v.moving.is_some());
        assert_eq!(e.state(), &stored);
        frame(
            &ctx,
            &mut e,
            &mut v,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        frame(&ctx, &mut e, &mut v, vec![button(p, false)]);
        assert_eq!(e.state(), &stored);
    }
    #[test]
    fn visibility_order_apply_persists_and_undo_keeps_ids() {
        let (mut e, mut v, a, _) = fixture();
        let ctx = egui::Context::default();
        for _ in 0..3 {
            frame(&ctx, &mut e, &mut v, vec![]);
        }
        let before = e.state().clone();
        let info = registry::info_for("osc.va").unwrap();
        let mut visible = rack::primary_set(&before.modules[&a], info);
        let i = info
            .params
            .iter()
            .position(|p| p.name == "waveform")
            .unwrap();
        visible[i] = false;
        let pulse = info.params.iter().position(|p| p.name == "pw").unwrap();
        visible[pulse] = true;
        let original = rack::layout(&before, &rack::View::default())
            .get(a)
            .unwrap()
            .ctl("base_hz")
            .unwrap()
            .geo;
        v.choose = Some((a, visible));
        let mut order = rack::control_order(&before.modules[&a], info);
        let at = order.iter().position(|&k| k == pulse).unwrap();
        order.swap(0, at);
        v.face_order = Some(order.clone());
        for _ in 0..3 {
            frame(&ctx, &mut e, &mut v, vec![]);
        }
        click(&ctx, &mut e, &mut v, "face:apply");
        assert!(!rack::primary_set(&e.state().modules[&a], info)[i]);
        assert_eq!(rack::control_order(&e.state().modules[&a], info), order);
        let placed = rack::layout(e.state(), &rack::View::default());
        let module = placed.get(a).unwrap();
        assert_ne!(module.ctl("base_hz").unwrap().geo, original);
        assert!(
            module.ctl("pw").unwrap().geo.label_pos().x
                < module.ctl("base_hz").unwrap().geo.label_pos().x
        );
        assert!(kabl_engine::runtime::runtime_changes(&before, e.state())
            .unwrap()
            .is_empty());
        let dir = tempfile::tempdir().unwrap();
        kabl_core::save(dir.path(), e.log()).unwrap();
        let loaded = kabl_core::load(dir.path()).unwrap();
        assert_eq!(loaded.state(), e.state());
        e.undo();
        assert_eq!(e.state(), &before);
    }
    #[test]
    fn real_composite_body_lifts_freely_drop_and_cancel_preserve_internals() {
        for authored in [false, true] {
            let (mut e, mut v, _, id) = fixture();
            if authored {
                let mut c = e.state().composites[&id].clone();
                c.panel = Some(Box::default());
                e.restore_to(vec![Op::SetComposite { id, value: Some(c) }]);
            }
            let ctx = egui::Context::default();
            for _ in 0..3 {
                frame(&ctx, &mut e, &mut v, vec![]);
            }
            v.zoom = 0.75;
            v.pan = vec2(30., 40.);
            frame(&ctx, &mut e, &mut v, vec![]);
            let before = e.state().clone();
            let pan = v.pan;
            let r = v.hits[&format!("composite:{id}:body")];
            let p = r.left_top() + vec2(13., 14.);
            frame(
                &ctx,
                &mut e,
                &mut v,
                vec![egui::Event::PointerMoved(p), button(p, true)],
            );
            let to = p + vec2(-80., 210.);
            for _ in 0..3 {
                frame(&ctx, &mut e, &mut v, vec![egui::Event::PointerMoved(to)]);
            }
            let mv = v.moving.as_ref().unwrap();
            assert_eq!(mv.item, Item::Composite(id));
            assert_eq!(v.selected_composite, Some(id));
            assert!((v.xf().p(pos2(mv.live.x, mv.live.y) + mv.grab) - to).length() < 0.001);
            assert_eq!(v.pan, pan);
            assert_eq!(e.state(), &before);
            assert!(v.hits.contains_key("rack:drop-preview"));
            frame(&ctx, &mut e, &mut v, vec![button(to, false)]);
            assert_ne!(e.state().composites[&id].pos, before.composites[&id].pos);
            assert_eq!(e.state().modules, before.modules);
            e.undo();
            assert_eq!(e.state(), &before);
        }
    }
    #[test]
    fn nested_back_restores_each_camera_selection_and_saved_leaf_positions() {
        let (mut e, mut v, a, parent) = fixture();
        let leaf = *e.state().composites[&parent].members.first().unwrap();
        let child = parent + 1;
        let mut nested = e.state().composites[&parent].clone();
        nested.parent = Some(parent);
        nested.name = "Nested".into();
        nested.definition.id = "nested-test".into();
        e.restore_to(vec![Op::SetComposite {
            id: child,
            value: Some(nested),
        }]);
        let mut c = e.state().composites[&child].clone();
        c.parent = Some(parent);
        let mut p = e.state().composites[&parent].clone();
        p.members.remove(&leaf);
        e.restore_to(vec![
            Op::SetComposite {
                id: parent,
                value: Some(p),
            },
            Op::SetComposite {
                id: child,
                value: Some(c),
            },
        ]);
        let before = e.state().clone();
        v.pan = vec2(40., 60.);
        v.zoom = 0.65;
        v.selected_module = Some(a);
        v.inspected = Some((leaf, "cutoff_hz".into()));
        v.last_inspected = v.inspected.clone();
        v.enter_composite(e.state(), parent);
        assert!(layout(e.state(), &v).mods.is_empty());
        assert!(layout(e.state(), &v).faces.contains_key(&child));
        v.pan = vec2(70., 90.);
        v.zoom = 0.8;
        v.selected_composite = Some(child);
        v.enter_composite(e.state(), child);
        assert_eq!(layout(e.state(), &v).mods.len(), 1);
        assert_eq!(layout(e.state(), &v).mods[0].id, leaf);
        v.back();
        assert_eq!(v.scope, Some(parent));
        assert_eq!((v.pan, v.zoom), (vec2(70., 90.), 0.8));
        assert_eq!(v.selected_composite, Some(child));
        v.back();
        assert_eq!(v.scope, None);
        assert_eq!((v.pan, v.zoom), (vec2(40., 60.), 0.65));
        assert_eq!(v.selected_module, Some(a));
        assert_eq!(v.last_inspected, v.inspected);
        assert_eq!(e.state(), &before);
    }
    #[test]
    fn edge_scroll_reaches_new_rows_without_editing_until_drop() {
        let (mut e, mut v, a, _) = fixture();
        let ctx = egui::Context::default();
        for _ in 0..3 {
            frame(&ctx, &mut e, &mut v, vec![]);
        }
        let r = layout(e.state(), &v).get(a).unwrap().face;
        let before = e.state().clone();
        let pan = v.pan;
        v.moving = Some(Moving {
            item: Item::Module(a),
            grab: vec2(15., 20.),
            live: Vec2 {
                x: r.left(),
                y: r.top(),
            },
            origin: r.min,
            width: r.width(),
            cancelled: false,
        });
        let at = pos2(v.canvas.center().x, v.canvas.bottom() - 2.);
        for _ in 0..100 {
            frame(&ctx, &mut e, &mut v, vec![egui::Event::PointerMoved(at)]);
        }
        assert!(v.pan.y < pan.y - 200.);
        assert_eq!(e.state(), &before);
        frame(&ctx, &mut e, &mut v, vec![button(at, false)]);
        assert!(rack::row_of(e.state().modules[&a].pos.y) >= 2);
        e.undo();
        assert_eq!(e.state(), &before);
    }
    #[test]
    fn add_appends_after_composites_and_preserves_existing_position() {
        let (mut e, mut v, a, id) = fixture();
        e.remove_module(a);
        let ctx = egui::Context::default();
        for _ in 0..3 {
            frame(&ctx, &mut e, &mut v, vec![]);
        }
        let face = layout(e.state(), &v).faces[&id];
        let before = e.state().composites[&id].pos;
        click(&ctx, &mut e, &mut v, "add-menu");
        let kind = PatchEditor::known_kinds()[0];
        click(&ctx, &mut e, &mut v, &format!("add:{kind}"));
        assert_eq!(layout(e.state(), &v).faces[&id], face);
        assert_eq!(e.state().composites[&id].pos, before);
        assert!(
            layout(e.state(), &v)
                .get(v.selected_module.unwrap())
                .unwrap()
                .face
                .left()
                >= face.right()
        );
    }
    #[test]
    fn light_and_dark_apply_to_drawers_dialogs_and_workspace() {
        let light = theme(&crate::style::builtin_a(false));
        let dark = theme(&crate::style::builtin_a(true));
        assert!(light.chrome.r() > 200 && light.rack.r() > 200 && light.ctext.r() < 80);
        assert!(dark.chrome.r() < 60 && dark.ctext.r() > 200);
        for t in [light, dark] {
            let v = t.visuals();
            assert_eq!(v.panel_fill, t.chrome);
            assert_eq!(v.window_fill, t.chrome);
            assert_eq!(v.extreme_bg_color, t.rack);
            assert_eq!(v.override_text_color, Some(t.ctext));
        }
    }

    /// Composite `id` with an authored 480-point face, folded at `compact`: a cutoff knob and
    /// an input jack on the compact face, a resonance knob from x 250. Its cutoff, resonance
    /// and jack keys.
    fn fold(e: &mut PatchEditor, id: CompositeId, compact: Option<f32>) -> (u64, u64, u64) {
        use kabl_core::panel::{Kind, Panel, Placement};
        let leaf = *e.state().composites[&id].members.first().unwrap();
        for (target, control) in [
            (
                PortRef::Param {
                    id: leaf,
                    param: "cutoff_hz".into(),
                },
                true,
            ),
            (
                PortRef::Param {
                    id: leaf,
                    param: "resonance".into(),
                },
                true,
            ),
            (
                PortRef::Module {
                    id: leaf,
                    port: "in".into(),
                },
                false,
            ),
        ] {
            composites::add_exposure(e, id, target, control).unwrap();
        }
        let mut c = e.state().composites[&id].clone();
        let key = |c: &kabl_core::Composite, name: &str| {
            *c.controls
                .iter()
                .chain(&c.ports)
                .find(|(_, x)| match &x.target {
                    PortRef::Param { param, .. } => param == name,
                    PortRef::Module { port, .. } => port == name,
                    PortRef::CableParam { .. } => false,
                })
                .unwrap()
                .0
        };
        let (cut, res, jack) = (key(&c, "cutoff_hz"), key(&c, "resonance"), key(&c, "in"));
        let at = |kind, x, y, width, height| Placement {
            kind,
            x,
            y,
            width,
            height,
            source: None,
            label: None,
            icons: Vec::new(),
        };
        let mut panel = Panel {
            width: 480.0,
            compact_width: compact,
            ..Panel::default()
        };
        panel
            .placements
            .insert(cut, at(Kind::Knob, 12.0, 72.0, 84.0, 110.0));
        panel
            .placements
            .insert(res, at(Kind::Knob, 250.0, 72.0, 84.0, 110.0));
        panel
            .placements
            .insert(jack, at(Kind::Jack, 100.0, 200.0, 60.0, 60.0));
        c.panel = Some(Box::new(panel));
        composites::set(e, id, c).unwrap();
        (cut, res, jack)
    }
    fn texts(out: &egui::FullOutput) -> Vec<String> {
        fn walk(s: &egui::Shape, out: &mut Vec<String>) {
            match s {
                egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut v = Vec::new();
        out.shapes.iter().for_each(|s| walk(&s.shape, &mut v));
        v
    }
    fn settle(ctx: &egui::Context, e: &mut PatchEditor, v: &mut UiState) -> egui::FullOutput {
        for _ in 0..3 {
            frame(ctx, e, v, vec![]);
        }
        frame(ctx, e, v, vec![])
    }
    #[test]
    fn a_folded_face_takes_the_compact_slot_and_hides_the_expanded_part() {
        let (mut e, mut v, _, id) = fixture();
        let (cut, res, _) = fold(&mut e, id, Some(240.0));
        let ctx = egui::Context::default();
        let out = settle(&ctx, &mut e, &mut v);
        let lay = layout(e.state(), &v);
        assert_eq!(lay.faces[&id].width(), 240.0);
        let body = v.hits[&format!("composite:{id}:body")];
        assert!((body.width() / v.zoom - 240.0).abs() < 0.5, "{body:?}");
        assert!(v
            .hits
            .contains_key(&format!("composite:{id}:control:{cut}")));
        assert!(!v
            .hits
            .contains_key(&format!("composite:{id}:control:{res}")));
        // The chip: its reserved rect, counting the one placement past the fold.
        let chip = v.hits[&format!("composite:{id}:more")];
        let face = body.min;
        assert!((chip.min - face - vec2(178.0, 310.0) * v.zoom).length() < 0.5);
        assert!((chip.size() - vec2(54.0, 22.0) * v.zoom).length() < 0.5);
        assert!(texts(&out).iter().any(|t| t == "+1"));
        // A click where the resonance knob would be reaches nothing of the composite's.
        let before = e.state().clone();
        let p = face + vec2(250.0 + 42.0, 72.0 + 56.0) * v.zoom;
        frame(
            &ctx,
            &mut e,
            &mut v,
            vec![egui::Event::PointerMoved(p), button(p, true)],
        );
        frame(&ctx, &mut e, &mut v, vec![button(p, false)]);
        settle(&ctx, &mut e, &mut v);
        assert_eq!(*e.state(), before);
        assert!(v.expanded_composites.is_empty());
        assert!(!v
            .hits
            .contains_key(&format!("composite:{id}:control:{res}")));
    }
    #[test]
    fn a_fold_with_nothing_past_it_draws_no_chip_and_keeps_the_compact_slot() {
        let (mut e, mut v, _, id) = fixture();
        let (_, res, _) = fold(&mut e, id, Some(360.0));
        let ctx = egui::Context::default();
        settle(&ctx, &mut e, &mut v);
        assert_eq!(layout(e.state(), &v).faces[&id].width(), 360.0);
        assert!(v
            .hits
            .contains_key(&format!("composite:{id}:control:{res}")));
        assert!(!v.hits.contains_key(&format!("composite:{id}:more")));
    }
    #[test]
    fn the_chip_shows_the_whole_face_over_an_unchanged_rack() {
        let (mut e, mut v, a, id) = fixture();
        let (_, res, jack) = fold(&mut e, id, Some(240.0));
        let ctx = egui::Context::default();
        settle(&ctx, &mut e, &mut v);
        let collapsed = layout(e.state(), &v);
        let body = v.hits[&format!("composite:{id}:body")];
        let port = |v: &UiState| v.hits[&format!("composite:{id}:port:{jack}")];
        let anchor = port(&v);
        click(&ctx, &mut e, &mut v, &format!("composite:{id}:more"));
        let out = settle(&ctx, &mut e, &mut v);
        assert_eq!(v.expanded_composites, BTreeSet::from([id]));
        assert!(texts(&out).iter().any(|t| t == "Less"));
        assert!(v
            .hits
            .contains_key(&format!("composite:{id}:control:{res}")));
        let whole = v.hits[&format!("composite:{id}:body")];
        assert_eq!(whole.min, body.min);
        assert!((whole.width() / v.zoom - 480.0).abs() < 0.5, "{whole:?}");
        // Same rack layout, and every jack where its cables were anchored.
        let expanded = layout(e.state(), &v);
        assert_eq!(collapsed.bounds, expanded.bounds);
        assert_eq!(collapsed.faces, expanded.faces);
        for m in &collapsed.mods {
            assert_eq!(m.face, expanded.get(m.id).unwrap().face);
        }
        assert_eq!(port(&v), anchor);
        // Opening a module's advanced controls closes the face, and the reverse.
        click(&ctx, &mut e, &mut v, &format!("toggle:{a}"));
        assert_eq!(v.expanded, BTreeSet::from([a]));
        assert!(v.expanded_composites.is_empty());
        v.expand_composite(id);
        assert!(v.expanded.is_empty());
        assert_eq!(v.expanded_composites, BTreeSet::from([id]));
        // "Less" folds it again, once the dialog has closed.
        settle(&ctx, &mut e, &mut v);
        click(&ctx, &mut e, &mut v, &format!("composite:{id}:more"));
        assert!(v.expanded_composites.is_empty());
    }
    #[test]
    fn an_unfolded_face_draws_as_before() {
        let (mut e, mut v, _, id) = fixture();
        let (cut, res, jack) = fold(&mut e, id, None);
        let ctx = egui::Context::default();
        settle(&ctx, &mut e, &mut v);
        assert_eq!(layout(e.state(), &v).faces[&id].width(), 480.0);
        let prefix = format!("composite:{id}:");
        let keys: BTreeSet<String> = v
            .hits
            .keys()
            .filter(|k| k.starts_with(&prefix))
            .cloned()
            .collect();
        let want: BTreeSet<String> = [
            "body".to_string(),
            "open".into(),
            "design".into(),
            "fallback".into(),
            format!("control:{cut}"),
            format!("control:{res}"),
            format!("port:{jack}"),
        ]
        .into_iter()
        .map(|k| format!("{prefix}{k}"))
        .collect();
        assert_eq!(keys, want);
        let fallback = v.hits[&format!("{prefix}fallback")];
        let body = v.hits[&format!("{prefix}body")];
        assert!(
            fallback.bottom() <= body.top() + 60.0 * v.zoom,
            "{fallback:?}"
        );
    }
    /// "Repair" sits in the header's title row: above the jacks, so no cable crosses it, and
    /// clear of the title (cut short instead) and the header's buttons, on the whole face and
    /// on the narrowest compact one beside its chip, at every rack zoom.
    #[test]
    fn the_fallback_is_in_the_header_clear_of_the_jacks_title_and_buttons() {
        for compact in [None, Some(180.0)] {
            for zoom in [0.5, 0.58, 0.75, 1.0, 1.5] {
                let (mut e, mut v, _, id) = fixture();
                fold(&mut e, id, compact);
                let mut c = e.state().composites[&id].clone();
                c.name = "Long name for a narrow face".into();
                composites::set(&mut e, id, c).unwrap();
                let ctx = egui::Context::default();
                settle(&ctx, &mut e, &mut v);
                v.zoom = zoom;
                v.pan = vec2(10., 10.);
                let out = settle(&ctx, &mut e, &mut v);
                let hit = |k: &str| v.hits[&format!("composite:{id}:{k}")];
                let (body, fallback) = (hit("body"), hit("fallback"));
                let case = format!("compact {compact:?} zoom {zoom}: {fallback:?} in {body:?}");
                assert!(
                    (body.width() - compact.unwrap_or(480.0) * zoom).abs() < 0.5,
                    "{case}"
                );
                assert!(texts(&out).iter().any(|t| t == "Repair"), "{case}");
                assert!(body.contains_rect(fallback), "{case}");
                assert!(fallback.bottom() <= body.top() + 60.0 * zoom, "{case}");
                let mut others = vec![hit("open"), hit("design")];
                others.extend(
                    v.hits
                        .iter()
                        .filter(|(k, _)| {
                            k.starts_with(&format!("composite:{id}:port:"))
                                || **k == format!("composite:{id}:more")
                        })
                        .map(|(_, r)| *r),
                );
                assert_eq!(others.len(), 3 + usize::from(compact.is_some()), "{case}");
                for r in others {
                    assert!(!r.intersects(fallback), "{case} meets {r:?}");
                }
                let mut title = None;
                for s in &out.shapes {
                    if let egui::Shape::Text(t) = &s.shape {
                        if t.galley.text() == "LONG NAME FOR A NARROW FACE" {
                            title = Some(t.galley.rect.translate(t.pos.to_vec2()));
                        }
                    }
                }
                let title = title.expect("title painted");
                assert!(title.right() < fallback.left(), "{case}: title {title:?}");
            }
        }
    }
    /// Every patch folder under `patches/`.
    fn factory_pieces() -> Vec<std::path::PathBuf> {
        let mut dirs = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches")];
        let mut pieces = Vec::new();
        while let Some(dir) = dirs.pop() {
            if dir.join("log.jsonl").exists() {
                pieces.push(dir);
                continue;
            }
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                }
            }
        }
        pieces
    }
    #[test]
    fn every_scope_of_every_factory_piece_places_each_item_once_without_overlap() {
        let pieces = factory_pieces();
        assert!(pieces.len() > 100, "{} pieces", pieces.len());
        for dir in pieces {
            let log = kabl_core::load(&dir).unwrap();
            let p = log.state();
            let kits = kabl_engine::sound_ref::members(p);
            for scope in std::iter::once(None).chain(p.composites.keys().copied().map(Some)) {
                let view = UiState {
                    scope,
                    ..Default::default()
                };
                let at = format!("{} in {scope:?}", dir.display());
                let owner = |id: &ModuleId| {
                    let mut c = p.composites.iter();
                    c.find(|(_, c)| c.members.contains(id)).map(|(&c, _)| c)
                };
                // A slot next to its kit is a row of the kit's card, not an item.
                let rows: Vec<_> = kits
                    .iter()
                    .flat_map(|(&k, slots)| slots.iter().map(move |&s| (k, s)))
                    .filter(|(k, s)| owner(k) == scope && owner(s) == scope)
                    .collect();
                let modules = p.modules.keys().filter(|id| owner(id) == scope);
                let modules = modules.filter(|id| rows.iter().all(|(_, s)| s != *id));
                let cards = p.composites.iter().filter(|(_, c)| c.parent == scope);
                let want: Vec<_> = modules
                    .map(|&id| Item::Module(id))
                    .chain(cards.map(|(&id, _)| Item::Composite(id)))
                    .collect();
                let lay = layout(p, &view);
                let cards = lay.mods.iter();
                let mut drawn: Vec<_> = cards
                    .flat_map(|m| m.slots.iter().map(move |s| (m.id, s.id)))
                    .collect();
                drawn.sort();
                assert_eq!(drawn, rows, "{at}: the rows of the kits");
                let mut placed = items(&lay);
                placed.sort_by_key(|(item, _)| *item);
                let got: Vec<_> = placed.iter().map(|(item, _)| *item).collect();
                assert_eq!(got, want, "{at}");
                for (i, (a, ra)) in placed.iter().enumerate() {
                    for (b, rb) in &placed[i + 1..] {
                        let o = ra.intersect(*rb);
                        assert!(
                            o.width() <= 0.01 || o.height() <= 0.01,
                            "{at}: {a:?} {ra:?} overlaps {b:?} {rb:?}"
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn an_expanded_face_closes_when_its_fold_or_composite_goes() {
        let (mut e, mut v, _, id) = fixture();
        fold(&mut e, id, Some(240.0));
        let ctx = egui::Context::default();
        settle(&ctx, &mut e, &mut v);
        click(&ctx, &mut e, &mut v, &format!("composite:{id}:more"));
        assert_eq!(v.expanded_composites, BTreeSet::from([id]));
        let mut c = e.state().composites[&id].clone();
        c.panel.as_mut().unwrap().compact_width = None;
        composites::set(&mut e, id, c).unwrap();
        settle(&ctx, &mut e, &mut v);
        assert!(v.expanded_composites.is_empty());
        assert!(!v.hits.contains_key(&format!("composite:{id}:more")));

        e.undo();
        settle(&ctx, &mut e, &mut v);
        click(&ctx, &mut e, &mut v, &format!("composite:{id}:more"));
        assert_eq!(v.expanded_composites, BTreeSet::from([id]));
        e.restore_to(vec![Op::SetComposite { id, value: None }]);
        settle(&ctx, &mut e, &mut v);
        assert!(v.expanded_composites.is_empty());
    }
    fn text(lay: &Layout) -> String {
        format!("{lay:?}")
    }
    /// The layout from an empty memo. The memo `v` has stays as it is.
    fn fresh(p: &PatchState, v: &UiState) -> String {
        let kept = v.rack_memo.take();
        let lay = text(&layout(p, v));
        v.rack_memo.replace(kept);
        lay
    }
    fn computed(v: &UiState) -> usize {
        v.rack_memo.borrow().computed
    }
    fn scopes(p: &PatchState) -> impl Iterator<Item = Option<CompositeId>> + '_ {
        std::iter::once(None).chain(p.composites.keys().copied().map(Some))
    }
    #[test]
    fn the_reduced_document_lays_out_like_the_whole_one() {
        let mut pieces: Vec<_> = factory_pieces()
            .iter()
            .map(|dir| {
                let p = kabl_core::load(dir).unwrap().state().clone();
                (dir.display().to_string(), p)
            })
            .collect();
        // No factory piece stores a face order.
        let (mut e, _, osc, _) = fixture();
        e.set_presentation(&[
            (osc, "face.order.base_hz".into(), Some(99.)),
            (osc, "face.waveform".into(), Some(0.)),
        ]);
        pieces.push(("a stored face order".into(), e.state().clone()));
        for (name, p) in &pieces {
            for scope in scopes(p) {
                let view = UiState {
                    scope,
                    ..Default::default()
                };
                let reduced = shown(p, &view);
                let modules = p.modules.iter();
                let whole = PatchState {
                    modules: modules
                        .filter(|(id, _)| reduced.modules.contains_key(id))
                        .map(|(&id, m)| (id, m.clone()))
                        .collect(),
                    cables: p.cables.clone(),
                    sounds: p.sounds.clone(),
                    ..Default::default()
                };
                let got = text(&rack::layout(&reduced, &view.view()));
                let want = text(&rack::layout(&whole, &view.view()));
                assert!(got == want, "{name} in {scope:?}");
            }
        }
    }
    #[test]
    fn every_factory_layout_is_the_same_from_the_memo() {
        let mut view = UiState::default();
        for dir in factory_pieces() {
            let log = kabl_core::load(&dir).unwrap();
            let p = log.state();
            for scope in scopes(p) {
                view.scope = scope;
                let at = format!("{} in {scope:?}", dir.display());
                let first = text(&layout(p, &view));
                let count = computed(&view);
                let again = text(&layout(p, &view));
                assert_eq!(computed(&view), count, "{at}: laid out again");
                assert!(first == again, "{at}: the repeated call differs");
                assert!(first == fresh(p, &view), "{at}: a fresh call differs");
            }
        }
    }
    /// The layout and the count after the last step of `a_layout_is_never_stale`.
    struct Steps {
        lay: String,
        computed: usize,
    }
    impl Steps {
        /// The layout now equals a fresh one, `differs` from the last step's or not, and was
        /// `renewed` or came from the memo.
        fn check(&mut self, e: &PatchEditor, v: &UiState, at: &str, differs: bool, renewed: bool) {
            let lay = text(&layout(e.state(), v));
            assert!(lay == fresh(e.state(), v), "{at}: stale");
            assert_eq!(lay != self.lay, differs, "{at}: differs from before");
            let count = computed(v);
            assert_eq!(count - self.computed, usize::from(renewed), "{at}: count");
            *self = Steps {
                lay,
                computed: count,
            };
        }
    }
    #[test]
    fn a_layout_is_never_stale() {
        type Edit = Box<dyn Fn(&mut PatchEditor)>;
        let (mut e, mut v, osc, composite) = fixture();
        let at = |x, row| Vec2 {
            x,
            y: rack::row_y(row),
        };
        let mac = e.add_module("macro", at(24., 1));
        let vca = e.add_module("vca", at(600., 1));
        let seq = e.add_module("seq", at(24., 2));
        let part = e.add_module(kabl_core::sound_ref::SOUND_KIND, at(24., 3));
        e.set_presentation(&[(mac, "face.m8".into(), Some(0.))]);
        fold(&mut e, composite, None);
        let (lfo, cable) = e.reserved_ids();

        let port = |id, port: &str| PortRef::Module {
            id,
            port: port.into(),
        };
        let face = |key: &str, value| -> Edit {
            let key = key.to_string();
            Box::new(move |e| e.set_presentation(&[(osc, key.clone(), Some(value))]))
        };
        let refer = |preset: &str| -> Edit {
            let value = Some(kabl_core::SoundRef {
                preset: preset.into(),
                hash: String::new(),
                name: String::new(),
            });
            Box::new(move |e| {
                e.edit(vec![Op::SetSound {
                    id: part,
                    value: value.clone(),
                }])
            })
        };
        let set = |change: fn(&mut kabl_core::Composite)| -> Edit {
            Box::new(move |e| {
                let mut c = e.state().composites[&composite].clone();
                change(&mut c);
                composites::set(e, composite, c).unwrap();
            })
        };
        let add: Edit = Box::new(move |e| assert_eq!(e.add_module("lfo", at(900., 1)), lfo));
        let shift: Edit = Box::new(move |e| e.move_module(lfo, at(900., 3)));
        let remove: Edit = Box::new(move |e| e.remove_module(lfo));
        let connect: Edit =
            Box::new(move |e| assert_eq!(e.connect(port(mac, "m8"), port(vca, "cv")), cable));
        let disconnect: Edit = Box::new(move |e| e.disconnect(cable));
        // Whether the layout differs after each edit, and whether it is computed again.
        let edits = [
            ("add a module", add, true, true),
            ("move a module", shift, true, true),
            ("remove a module", remove, true, true),
            ("choose a face", face("face.waveform", 0.), true, true),
            ("order a face", face("face.order.base_hz", 99.), true, true),
            ("connect an off-face macro", connect, true, true),
            ("remove its cable", disconnect, true, true),
            // A part without a Sound and one whose Sound is missing look the same.
            (
                "refer to a missing Sound",
                refer("factory:none"),
                false,
                true,
            ),
            (
                "refer to a Sound",
                refer("factory:presets/afterglow"),
                true,
                true,
            ),
            // The row placement runs on every call, so composites need no new layout.
            (
                "move a composite",
                set(|c| c.pos.y = rack::row_y(2)),
                true,
                false,
            ),
            (
                "fold a composite",
                set(|c| c.panel.as_mut().unwrap().compact_width = Some(240.)),
                true,
                false,
            ),
        ];
        let mut steps = Steps {
            lay: text(&layout(e.state(), &v)),
            computed: computed(&v),
        };
        for (name, edit, differs, renewed) in edits {
            edit(&mut e);
            steps.check(&e, &v, name, differs, renewed);
            assert!(e.undo());
            steps.check(&e, &v, &format!("undo {name}"), differs, renewed);
            assert!(e.redo());
            steps.check(&e, &v, &format!("redo {name}"), differs, renewed);
        }

        v.enter_composite(e.state(), composite);
        steps.check(&e, &v, "enter a composite", true, true);
        v.back();
        steps.check(&e, &v, "leave a composite", true, true);
        v.edit_view.insert(seq, 1);
        steps.check(&e, &v, "edit another bank", true, true);
        v.edit_page.insert(seq, 1);
        steps.check(&e, &v, "edit another page", true, true);
        // No module has a skin, so only the count shows that this is part of the key.
        v.skins = !v.skins;
        steps.check(&e, &v, "toggle skins", false, true);

        let mut other = PatchState::new();
        for (&id, m) in &e.state().modules {
            let m = kabl_core::ModuleState {
                kind: "vca".into(),
                ..m.clone()
            };
            other.modules.insert(id, m);
        }
        e = PatchEditor::seed_from(&other);
        v.validate(&e);
        steps.check(&e, &v, "replace the patch", true, true);
    }
    #[test]
    fn zoom_and_drag_reuse_the_layout_and_a_drop_renews_it() {
        let (mut e, mut v, id, _) = fixture();
        let ctx = egui::Context::default();
        settle(&ctx, &mut e, &mut v);
        let count = computed(&v);
        let same = |e: &mut PatchEditor, v: &mut UiState, events: Vec<egui::Event>| {
            frame(&ctx, e, v, events);
            assert_eq!(computed(v), count, "nothing to lay out");
            assert!(text(&layout(e.state(), v)) == fresh(e.state(), v));
        };
        let wheel = |delta, modifiers| egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., delta),
            phase: egui::TouchPhase::Move,
            modifiers,
        };
        let (pan, zoom) = (v.pan, v.zoom);
        let empty = v.canvas.right_top() + vec2(-20., 30.);
        same(&mut e, &mut v, vec![egui::Event::PointerMoved(empty)]);
        same(&mut e, &mut v, vec![wheel(-40., egui::Modifiers::NONE)]);
        assert_ne!(v.pan, pan);
        same(&mut e, &mut v, vec![wheel(-80., egui::Modifiers::CTRL)]);
        for _ in 0..30 {
            same(&mut e, &mut v, vec![]);
        }
        assert_ne!(v.zoom, zoom);

        let before = layout(e.state(), &v).get(id).unwrap().face;
        let from = v.xf().r(before).left_top() + vec2(13., 14.);
        let to = from + vec2(60., rack::ROW_PITCH) * v.zoom;
        let press = vec![egui::Event::PointerMoved(from), button(from, true)];
        same(&mut e, &mut v, press);
        for k in 1..=5 {
            let p = from + (to - from) * (k as f32 / 5.);
            same(&mut e, &mut v, vec![egui::Event::PointerMoved(p)]);
        }
        assert_eq!(v.moving.as_ref().unwrap().item, Item::Module(id));

        frame(&ctx, &mut e, &mut v, vec![button(to, false)]);
        assert_eq!(computed(&v), count + 1, "the drop lays out once");
        let lay = layout(e.state(), &v);
        assert!(text(&lay) == fresh(e.state(), &v));
        let after = lay.get(id).unwrap().face;
        assert_eq!(after.top(), rack::row_y(1));
        assert_eq!(v.hits[&format!("module:{id}")], v.xf().r(after));
    }
    #[test]
    fn an_unchanged_patch_is_laid_out_once() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/estuary");
        let mut e = PatchEditor::from_log(kabl_core::load(&dir).unwrap());
        let mut v = UiState::default();
        let ctx = egui::Context::default();
        settle(&ctx, &mut e, &mut v);
        let count = computed(&v);
        assert!(count > 0);
        for _ in 0..10 {
            frame(&ctx, &mut e, &mut v, vec![]);
        }
        assert_eq!(computed(&v), count, "idle frames");

        // A knob of a sequencer the rack shows.
        let lay = layout(e.state(), &v);
        let seq = lay.mods.iter().find(|m| m.info.kind == "seq").unwrap();
        let knob = seq.ctl("v1").unwrap().param;
        for k in 0..10 {
            let value = knob.min + (knob.max - knob.min) * (k as f32 + 0.5) / 10.;
            e.set_param(seq.id, knob.name, value);
            assert_eq!(e.state().modules[&seq.id].params[knob.name], value);
            frame(&ctx, &mut e, &mut v, vec![]);
        }
        assert_eq!(computed(&v), count, "a knob's value moves nothing");

        let below = Vec2 {
            x: rack::RACK_X,
            y: rack::row_y(lay.rows),
        };
        e.move_module(seq.id, below);
        frame(&ctx, &mut e, &mut v, vec![]);
        assert_eq!(computed(&v), count + 1, "a move lays out once");
    }
    #[test]
    fn a_kind_registered_later_appears() {
        let kind = "test.rack.later";
        let mut e = PatchEditor::new();
        let id = e.add_module(kind, Vec2 { x: 24., y: 10. });
        let v = UiState::default();
        assert!(layout(e.state(), &v).get(id).is_none());
        kabl_modules::code::host::register_stand_in(kind, 1, None, "test", None);
        assert!(layout(e.state(), &v).get(id).is_some());
    }
}
