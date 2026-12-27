//! Knob modulation UI over the real patch: route views, the reachable-range math the ring
//! draws, the modulated knob (body edits the base, ring edits the selected route's amount),
//! stepped selectors, and the routing drawer. Everything edits through `PatchEditor`, so undo,
//! save and the engine see exactly what the screen shows.
//!
//! Ranges drawn here are computed from the base, the route amounts and each source's nominal
//! range (`PortType::nominal_range`). They are what the routes *can* reach, not measured
//! telemetry, and the drawer says so.

use std::borrow::Cow;

use egui::{Color32, Id, Pos2, Rect, Sense, Stroke, Vec2 as EguiVec2};
use kabl_core::{CableId, CompositeId, ModuleId, ParamTarget, PatchState, PortRef};
use kabl_engine::compile::DEFAULT_ROUTE_AMOUNT;
use kabl_modules::builtins::{seq, SEQ_INFO};
use kabl_modules::{registry, ParamInfo, PortDirection, Taper};

use crate::kit;
use crate::style::Role;
use crate::theme::theme;
use crate::{cable_color, PatchEditor, UiState};

/// Ring band (route amount handle) spans `r + RING_INNER ..= r + RING_OUTER` around a knob of
/// radius `r`; the range arc is drawn at `r + RING_DRAW`. World units (scaled by zoom).
const RING_INNER: f32 = 4.0;
const RING_OUTER: f32 = 15.0;
const RING_DRAW: f32 = 11.0;
const DRAG_PIXELS_FOR_FULL_SWEEP: f32 = 150.0;
/// Plugs (route cable ends) sit in the 6 o'clock gap the 270° scale leaves free.
const PLUG_DROP: f32 = 8.0;
const PLUG_SPREAD: f32 = 15.0;
const MAX_PLUGS: usize = 3;
/// Spacing between per-source lanes around an inspected knob.
const LANE_GAP: f32 = 7.0;
/// Collapsed per-source rings: at most this many, this far apart, inside the ring band.
const MINI_LANES: usize = 4;
const MINI_GAP: f32 = 2.5;
/// Longest time the lanes take to open or close, in ms.
const LANES_MS: f32 = 180.0;

const BYPASS_GREY: Color32 = Color32::from_gray(120);

/// How a control is drawn: zoom, and the label/value ink (theme ink, or a skin's ink on art).
#[derive(Clone, Copy)]
pub(crate) struct Look {
    pub z: f32,
    pub ink: Color32,
    pub ink2: Color32,
    /// Room for a value readout under the control, world units.
    pub slot: f32,
}

/// One modulation route into a param, as the UI needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteView {
    pub cable: CableId,
    pub from_id: ModuleId,
    pub from_port: String,
    /// Signed fraction of knob travel per unit of normalized source.
    pub amount: f32,
    pub bypass: bool,
    /// Source nominal range divided by its full scale: (-1, 1) bipolar, (0, 1) unipolar.
    pub src: (f32, f32),
    /// Routes into this route's amount (a macro, LFO or envelope moving its depth).
    pub depth: Vec<DepthView>,
}

/// One route into another route's amount.
#[derive(Debug, Clone, PartialEq)]
pub struct DepthView {
    pub cable: CableId,
    pub from_id: ModuleId,
    pub from_port: String,
    /// Signed change of the route's amount per unit of normalized source.
    pub amount: f32,
    pub bypass: bool,
    pub src: (f32, f32),
}

/// Nominal range of an output port divided by its full scale.
fn source_range(state: &PatchState, id: ModuleId, port: &str) -> (f32, f32) {
    state
        .modules
        .get(&id)
        .and_then(|m| registry::info_for(&m.kind))
        .and_then(|info| {
            info.ports
                .iter()
                .find(|p| p.direction == PortDirection::Output && p.name == port)
        })
        .map(|p| {
            let (lo, hi) = p.port_type.nominal_range();
            let full = lo.abs().max(hi.abs());
            (lo / full, hi / full)
        })
        .unwrap_or((-1.0, 1.0))
}

/// Routes into the amount of route `route`, in cable-id order.
pub fn depth_into(state: &PatchState, route: CableId) -> Vec<DepthView> {
    state
        .cables
        .iter()
        .filter_map(|(&cable, c)| {
            let (PortRef::CableParam { cable: t, param }, PortRef::Module { id, port }) =
                (&c.to, &c.from)
            else {
                return None;
            };
            (*t == route && param == kabl_engine::compile::DEPTH).then(|| DepthView {
                cable,
                from_id: *id,
                from_port: port.clone(),
                amount: c
                    .params
                    .get("amount")
                    .copied()
                    .unwrap_or(DEFAULT_ROUTE_AMOUNT),
                bypass: c.params.get("bypass").is_some_and(|&b| b >= 0.5),
                src: source_range(state, *id, port),
            })
        })
        .collect()
}

impl RouteView {
    /// The route's amount with its depth routes at their lowest and highest.
    pub fn amount_span(&self) -> (f32, f32) {
        self.depth
            .iter()
            .filter(|d| !d.bypass)
            .fold((self.amount, self.amount), |(lo, hi), d| {
                let (a, b) = (d.amount * d.src.0, d.amount * d.src.1);
                (lo + a.min(b), hi + a.max(b))
            })
    }

    /// Lowest and highest knob travel the route adds, over its source range and its amount span.
    fn contribution(&self) -> (f32, f32) {
        let (a0, a1) = self.amount_span();
        let c = [
            a0 * self.src.0,
            a0 * self.src.1,
            a1 * self.src.0,
            a1 * self.src.1,
        ];
        (
            c.iter().copied().fold(f32::MAX, f32::min),
            c.iter().copied().fold(f32::MIN, f32::max),
        )
    }
}

/// Every route into `(id, param)`, in cable-id order.
pub fn routes_into(state: &PatchState, id: ModuleId, param: &str) -> Vec<RouteView> {
    let mut out = Vec::new();
    for (&cable, c) in &state.cables {
        let PortRef::Param { id: to, param: p } = &c.to else {
            continue;
        };
        if *to != id || !reaches(state, id, p, param) {
            continue;
        }
        let PortRef::Module {
            id: from_id,
            port: from_port,
        } = &c.from
        else {
            continue;
        };
        let src = source_range(state, *from_id, from_port);
        out.push(RouteView {
            cable,
            from_id: *from_id,
            from_port: from_port.clone(),
            amount: c
                .params
                .get("amount")
                .copied()
                .unwrap_or(DEFAULT_ROUTE_AMOUNT),
            bypass: c.params.get("bypass").is_some_and(|&b| b >= 0.5),
            src,
            depth: depth_into(state, cable),
        });
    }
    out
}

/// Whether a route stored as `stored` on module `id` drives `param`.
pub fn reaches(_state: &PatchState, _id: ModuleId, stored: &str, param: &str) -> bool {
    stored == param
}

/// Unclamped knob-travel span one route can add to `base_norm`: `(low, high)`.
pub fn route_span(r: &RouteView, base_norm: f32) -> (f32, f32) {
    let (lo, hi) = r.contribution();
    (base_norm + lo, base_norm + hi)
}

/// Unclamped span of every active (non-bypassed) route summed, as the engine sums them.
pub fn combined_span(routes: &[RouteView], base_norm: f32) -> (f32, f32) {
    let (mut lo, mut hi) = (base_norm, base_norm);
    for r in routes.iter().filter(|r| !r.bypass) {
        let (a, b) = r.contribution();
        lo += a;
        hi += b;
    }
    (lo, hi)
}

/// "LFO", or "MIDI In velocity" for a non-`out` port, the module as the rack names it; a
/// named macro by its name.
pub fn source_label(state: &PatchState, from_id: ModuleId, port: &str) -> String {
    let name = crate::names::rack_title(state, from_id);
    if let Some(n) = crate::macro_name(state, from_id, port) {
        return format!("{n} ({name})");
    }
    if port == "out" {
        name
    } else {
        format!("{name} {port}")
    }
}

/// Option names for stepped params, where the module defines them.
pub fn step_labels(kind: &str, param: &str) -> Option<&'static [&'static str]> {
    let param = if kind == "seq" {
        seq::slot_name(param)
    } else {
        param
    };
    Some(match (kind, param) {
        ("env.adsr", "timing") => &["CONT", "KEY"],
        ("lfo", "waveform") => &["SIN", "TRI", "SAW", "SQR", "S&H", "PMP"],
        ("osc.va", "waveform") => &["SIN", "TRI", "SAW", "SQR"],
        ("osc.va", "restart") => &["ALIGNED", "SPREAD"],
        ("noise", "color") => &["WHITE", "PINK"],
        ("osc.fm", "ratio") => &kabl_modules::builtins::RATIO_LABELS,
        ("osc.fm6", r) if r.starts_with("ratio") => &kabl_modules::builtins::RATIO_LABELS,
        ("osc.fm6", "algorithm") => &kabl_modules::builtins::ALGORITHM_LABELS,
        ("osc.fm" | "osc.fm6", "oversample") => &["2X", "4X"],
        ("quantizer", "scale") => &kabl_modules::builtins::SCALE_LABELS,
        ("quantizer", "root") => &[
            "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
        ],
        ("sample.hold", "mode") => &kabl_modules::builtins::HOLD_MODE_LABELS,
        ("slew", "mode") => &kabl_modules::builtins::SLEW_MODE_LABELS,
        ("random", "bipolar") => &kabl_modules::builtins::BIPOLAR_LABELS,
        ("osc.wt", "table") => &kabl_modules::wavetable::FACTORY_NAMES,
        ("osc.wt", "user") => &["OFF", "1", "2", "3", "4", "5", "6", "7", "8"],
        ("vca", "exponential") => &["LIN", "EXP"],
        ("seq", g) if g.starts_with('g') && g.len() == 2 => &["OFF", "ON"],
        ("seq", k) if k.starts_with('k') && k.len() == 2 => &["1X", "2X", "3X", "4X"],
        ("drum.clap", "bursts") => &["2", "3", "4", "5", "6"],
        ("arp", "mode") => &["UP", "DOWN", "UP-DN", "PLAYED", "RANDOM"],
        ("arp", "octaves") => &["1", "2", "3", "4"],
        ("arp", "latch") => &["OFF", "ON"],
        ("arp", "ratchet") => &["1X", "2X", "3X", "4X"],
        ("arp", "rate") => &["1/16", "1/8", "1/8D", "1/4", "1/2", "BAR"],
        ("delay", "sync") => &["FREE", "1/16", "1/8", "1/8D", "1/4"],
        ("delay", "mode") => &["MONO", "PING"],
        ("seq", "gate_mode") => &["CLOCK", "LENGTH"],
        ("seq", "direction") => &["FWD", "REV", "PEND"],
        ("lfo", "sync") => &kabl_modules::builtins::SYNC_LABELS,
        ("seq", "bank") => &seq::BANK_NAMES,
        ("midi.in", "mode") => &["POLY", "MONO", "LEGATO"],
        ("midi.in", "priority") => &["LAST", "LOW", "HIGH"],
        ("midi.in", "glide") => &["OFF", "ALWAYS", "LEGATO"],
        _ => return None,
    })
}

/// Label naming the target outside its module's face: a sequencer bank param says its bank
/// (`B · P3`), everything else as `param_label`.
pub fn target_label(p: &ParamInfo) -> String {
    match seq::bank_of(p.name) {
        Some((b, _)) if SEQ_INFO.params.iter().any(|q| std::ptr::eq(q, p)) => {
            format!("{} · {}", seq::BANK_NAMES[b], param_label(p))
        }
        _ => param_label(p),
    }
}

/// The label a face draws: the family's short name where it has one (`rack::short_name`), else
/// `param_label`. The inspector and tooltips keep the full `param_label`.
pub fn face_label(kind: &str, p: &ParamInfo) -> String {
    crate::rack::short_name(kind, p.name).map_or_else(|| param_label(p), str::to_string)
}

/// The mockup's short face labels for the compact tier (zoom below the full-text tier), where
/// a knob's column is too narrow for the full word. Decay is shortened on the ADSR only, where
/// four knobs share the row.
pub fn compact_label(kind: &str, label: &str) -> Option<&'static str> {
    Some(match label {
        "Attack" => "Atk",
        "Damping" => "Damp",
        "Decay" if kind == "env.adsr" => "Dec",
        "Feedback" => "Fdbk",
        "Frequency" => "Freq",
        "Gate length" => "Gate",
        "Length" => "Len",
        "Pulse width" => "PW",
        "Release" => "Rel",
        "Resonance" => "Res",
        "Sustain" => "Sus",
        "Level 1" => "Lv 1",
        "Level 2" => "Lv 2",
        "Level 3" => "Lv 3",
        "Level 4" => "Lv 4",
        _ => return None,
    })
}

/// Human label for a param name: `attack_ms` → `Attack`. A sequencer bank param is labelled
/// by its slot (`c.v2` → `V2`), as on the face.
pub fn param_label(p: &ParamInfo) -> String {
    let name = if SEQ_INFO.params.iter().any(|q| std::ptr::eq(q, p)) {
        let slot = seq::slot_name(p.name);
        if let Some(k) = slot.strip_prefix('r').filter(|k| k.len() == 1) {
            return format!("Prob {k}");
        }
        if let Some(k) = slot.strip_prefix('k').filter(|k| k.len() == 1) {
            return format!("Ratch {k}");
        }
        match slot {
            "bank" => return "Startup".into(),
            "direction" => return "Direction".into(),
            "gate_len" => return "Gate length".into(),
            _ => slot,
        }
    } else {
        p.name
    };
    match name {
        "base_hz" => return "Frequency".into(),
        "hf" => return "Hiss".into(),
        "exponential" => return "Response".into(),
        "div" => return "Divide by".into(),
        "gate_len" => return "Gate length".into(),
        "octaves" => return "Octaves".into(),
        "gate_mode" => return "Gate".into(),
        "damp_hz" => return "Damping".into(),
        "level_db" => return "Level".into(),
        // The drums: the kick's two sweep knobs and the hat's two decays against its gate jacks.
        "sweep_ms" => return "Fall".into(),
        "closed_ms" => return "Tick".into(),
        "open_ms" => return "Ring".into(),
        "pw" => return "Pulse width".into(),
        "predelay_ms" => return "Pre-delay".into(),
        "glide_ms" => return "Glide time".into(),
        // The EQ's band controls: the band alone would label frequency and gain alike.
        "low_hz" => return "Low freq".into(),
        "low_db" => return "Low gain".into(),
        "mid1_hz" => return "Mid1 freq".into(),
        "mid1_db" => return "Mid1 gain".into(),
        "mid1_q" => return "Mid1 Q".into(),
        "mid2_hz" => return "Mid2 freq".into(),
        "mid2_db" => return "Mid2 gain".into(),
        "mid2_q" => return "Mid2 Q".into(),
        "high_hz" => return "High freq".into(),
        "high_db" => return "High gain".into(),
        n if n.starts_with("level") && n.len() > 5 => return format!("Level {}", &n[5..]),
        // The FM voice's per-operator controls: short, so six envelopes fit a row.
        n if n.len() > 3 && n.ends_with(|c: char| ('1'..='6').contains(&c)) => {
            let (base, op) = n.split_at(n.len() - 1);
            let short = match base {
                "ratio" => "Ratio",
                "fine" => "Fine",
                "vel" => "Vel",
                "attack" => "Att",
                "decay" => "Dec",
                "sustain" => "Sus",
                "release" => "Rel",
                _ => "",
            };
            if !short.is_empty() {
                return format!("{short} {op}");
            }
        }
        _ => {}
    }
    let base = name
        .strip_suffix(&format!("_{}", p.unit.to_lowercase()))
        .unwrap_or(name);
    let mut s = base.replace('_', " ");
    if let Some(first) = s.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    s
}

pub fn fmt_value(p: &ParamInfo, v: f32) -> String {
    match p.unit {
        "ms" if v >= 1000.0 => format!("{:.2} s", v / 1000.0),
        "ms" if v < 10.0 => format!("{v:.2} ms"),
        "ms" => format!("{v:.0} ms"),
        "Hz" if v >= 1000.0 => format!("{:.2} kHz", v / 1000.0),
        "Hz" if v < 10.0 => format!("{v:.2} Hz"),
        "Hz" => format!("{v:.0} Hz"),
        // `+ 0.0` turns the -0 that `round` gives for -0.4 into 0, as the module plays it.
        "st" => format!("{:+} st", v.round() + 0.0),
        "±st" => format!("±{} st", v.round() + 0.0),
        "ch" if v.round() < 1.0 => "ALL".to_string(),
        "ch" => format!("ch {}", v.round()),
        "s" => format!("{v:.2} s"),
        "bpm" => format!("{v:.0} bpm"),
        "%" => format!("{v:.0} %"),
        "dB" => format!("{:+.1} dB", v + 0.0),
        "°" => format!("{v:.0}°"),
        "ct" => format!("{:+.0} ct", v.round() + 0.0),
        "x" => format!("{}X", v.round()),
        "bands" => format!("{}", v.round()),
        "steps" => format!("{} steps", v.round()),
        "note" => {
            const NAMES: [&str; 12] = [
                "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
            ];
            let n = v.round().clamp(0.0, 127.0) as usize;
            format!("{n} {}{}", NAMES[n % 12], n as i32 / 12 - 1)
        }
        _ => format!("{v:.2}"),
    }
}

/// Parses `"8"`, `"8 ms"`, `"1.5 s"`, `"2k"`, `"2 kHz"` into the param's own unit.
pub fn parse_value(p: &ParamInfo, text: &str) -> Option<f32> {
    let t = text.trim().to_lowercase();
    let num_end = t
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(t.len());
    let v: f32 = t[..num_end].parse().ok()?;
    let suffix = t[num_end..].trim();
    let scale = match (p.unit, suffix) {
        ("ms", "s") => 1000.0,
        ("Hz", "k" | "khz") => 1000.0,
        _ => 1.0,
    };
    let v = v * scale;
    v.is_finite().then(|| v.clamp(p.min, p.max))
}

use crate::kit::face::{on_circle, travel_angle};

fn arc(painter: &egui::Painter, center: Pos2, radius: f32, n0: f32, n1: f32, stroke: Stroke) {
    let (a0, a1) = (travel_angle(n0.min(n1)), travel_angle(n0.max(n1)));
    let steps = (((a1 - a0).abs() / 0.08).ceil() as usize).max(1);
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| on_circle(center, radius, a0 + (a1 - a0) * i as f32 / steps as f32))
        .collect();
    painter.add(egui::Shape::line(points, stroke));
}

/// What a knob-area drag edits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Grab {
    /// The base value (knob body), in knob travel 0..1.
    Body,
    /// The selected route's amount through the ring band.
    Ring(CableId),
    /// Ring band pressed with no source selected: edits nothing.
    RingNone,
    /// A route's amount through its lane dot.
    Lane(CableId),
}

/// Shift-drag moves values this much slower.
const FINE: f32 = 0.1;

/// One arrow-key step of a focused knob, in knob travel (Shift: `FINE` of it).
pub(crate) const KEY_STEP: f32 = 0.02;

/// `egui_wants_keyboard_input`, but a focused knob does not count: a knob takes arrows, not
/// text, so undo, `A` and Escape keep working while one has focus.
pub(crate) fn wants_text_input(ctx: &egui::Context) -> bool {
    let knob = ctx.data(|d| d.get_temp::<Id>(Id::new("kabl-knob-focused")));
    ctx.egui_wants_keyboard_input() && (knob.is_none() || ctx.memory(|m| m.focused()) != knob)
}

/// Whether the last way the user moved focus was the keyboard (Tab or an arrow key): the focus
/// ring shows only then, so a mouse click never leaves one behind.
fn keyboard_nav(ctx: &egui::Context, pressed_key: bool) -> bool {
    let id = Id::new("kabl-keyboard-nav");
    let (tab, press) = ctx.input(|i| (i.key_pressed(egui::Key::Tab), i.pointer.any_pressed()));
    let mut on = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    if press {
        on = false;
    }
    if tab || pressed_key {
        on = true;
    }
    ctx.data_mut(|d| d.insert_temp(id, on));
    on
}

/// The knob a drag is held on: a module parameter's (body, ring or lane dot), a composite
/// face knob on a route's amount, or one on a mapped control.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Held {
    Param(ModuleId, &'static ParamInfo),
    Route(CableId),
    /// A mapped composite control, by its composite and control key. The grab's value is the
    /// mapped position, 0..1.
    Mapped(CompositeId, u64),
}

/// Mapped control `key` of composite `id`, if it still exists and is mapped.
pub(crate) fn mapped_exposure(
    state: &PatchState,
    id: CompositeId,
    key: u64,
) -> Option<&kabl_core::Exposure> {
    let e = state.composites.get(&id)?.controls.get(&key)?;
    e.mapping.is_some().then_some(e)
}

/// One drag on a knob body, ring or lane dot. The value follows each frame's vertical pointer
/// motion, from the press point on (so egui's drag threshold loses nothing), ×0.1 while Shift
/// is held. Escape cancels it (see `show`): the edit is reverted and leaves no undo entry.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DragGrab {
    pub on: Held,
    pub kind: Grab,
    pub value: f32,
    last_y: f32,
    /// The gesture has written its first (undoable) edit.
    pub committed: bool,
    pub cancelled: bool,
}

impl DragGrab {
    pub(crate) fn new(ui: &egui::Ui, on: Held, kind: Grab, value: f32) -> Self {
        DragGrab {
            on,
            kind,
            value,
            last_y: ui.input(|i| i.pointer.press_origin()).map_or(0.0, |p| p.y),
            committed: false,
            cancelled: false,
        }
    }

    /// Advances by this frame's pointer motion. Returns the value to write and whether it is
    /// the gesture's first write, or `None` once cancelled.
    fn step(
        &mut self,
        ui: &egui::Ui,
        resp: &egui::Response,
        lo: f32,
        hi: f32,
    ) -> Option<(f32, bool)> {
        if self.cancelled {
            return None;
        }
        let y = resp.interact_pointer_pos()?.y;
        let scale = if ui.input(|i| i.modifiers.shift) {
            FINE
        } else {
            1.0
        };
        let before = self.value;
        self.value =
            (self.value - (y - self.last_y) / DRAG_PIXELS_FOR_FULL_SWEEP * scale).clamp(lo, hi);
        self.last_y = y;
        // Nothing moved: nothing to write. A mapped control's stored value outside its
        // mapping stays as it is until the control really moves.
        if self.value == before {
            return None;
        }
        let first = !self.committed;
        self.committed = true;
        Some((self.value, first))
    }

    fn is(&self, id: ModuleId, param: &str) -> bool {
        matches!(self.on, Held::Param(i, p) if i == id && p.name == param)
    }

    /// Whether everything this grab writes still exists: its module, the route it edits, or
    /// its mapped control.
    pub(crate) fn live(&self, state: &PatchState) -> bool {
        let held = match self.on {
            Held::Param(id, _) => state.modules.contains_key(&id),
            Held::Route(c) => state.cables.contains_key(&c),
            Held::Mapped(id, key) => mapped_exposure(state, id, key).is_some(),
        };
        held && match self.kind {
            Grab::Ring(c) | Grab::Lane(c) => state.cables.contains_key(&c),
            Grab::Body | Grab::RingNone => true,
        }
    }

    pub(crate) fn is_route(&self, cable: CableId) -> bool {
        matches!(self.on, Held::Route(c) if c == cable)
    }

    pub(crate) fn is_mapped(&self, id: CompositeId, key: u64) -> bool {
        matches!(self.on, Held::Mapped(i, k) if i == id && k == key)
    }
}

/// Runs this frame of the drag that `resp` carries, if `held` says the grab is this widget's:
/// a body writes its parameter (a route knob's body, the route's amount), a ring or lane its
/// route's amount, one undo step per gesture. Every knob drags through here so speed, Shift,
/// the threshold and Escape agree. A mapped control writes through `mapped`, the exposure its
/// face drew (on the design page, the draft's).
/// Returns the grab after this frame's step.
pub(crate) fn drag(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &egui::Ui,
    resp: &egui::Response,
    mapped: Option<&kabl_core::Exposure>,
    held: impl Fn(&DragGrab) -> bool,
) -> Option<DragGrab> {
    let mut grab = ui_state.drag.filter(held);
    if resp.dragged() {
        if let Some(g) = grab.as_mut() {
            match (g.kind, g.on) {
                (Grab::Ring(cable) | Grab::Lane(cable), _) => {
                    if let Some((amount, first)) = g.step(ui, resp, -1.0, 1.0) {
                        editor.set_route_amount(cable, amount, first);
                    }
                }
                (Grab::Body, Held::Param(id, param)) => {
                    if let Some((n, first)) = g.step(ui, resp, 0.0, 1.0) {
                        editor.set_param_gesture(
                            ParamTarget::Module {
                                id,
                                param: param.name.into(),
                            },
                            param.from_norm(n),
                            first,
                        );
                    }
                }
                // A face knob on a route's amount: the whole knob travel is the amount's range.
                (Grab::Body, Held::Route(cable)) => {
                    if let Some((n, first)) = g.step(ui, resp, 0.0, 1.0) {
                        let amount = crate::panels::ROUTE_AMOUNT.from_norm(n);
                        editor.set_route_amount(cable, amount, first);
                    }
                }
                // A mapped control: the whole knob travel is the mapping's range, and every
                // target moves through its own scale.
                (Grab::Body, Held::Mapped(..)) => {
                    if let Some((e, m)) = mapped.and_then(|e| Some((e, e.mapping.as_ref()?))) {
                        if let Some((t, first)) = g.step(ui, resp, 0.0, 1.0) {
                            let wrote =
                                crate::perform::move_mapped(editor, e, m.display.at(t), first);
                            // No undo entry yet: Escape must not discard someone else's.
                            if first && !wrote {
                                g.committed = false;
                            }
                        }
                    }
                }
                (Grab::RingNone, _) => {}
            }
            ui_state.drag = Some(*g);
        }
    }
    if resp.drag_stopped() && grab.is_some() {
        ui_state.drag = None;
    }
    grab
}

/// Makes `(id, param)` the inspected knob. Newly inspecting a knob with exactly one route
/// selects that route; with several, the selection stays only if it belongs to this knob.
/// Re-pressing the knob already inspected never changes the selection, so after the selected
/// route is removed the ring edits nothing until a source is picked explicitly.
pub(crate) fn inspect(ui_state: &mut UiState, routes: &[RouteView], id: ModuleId, param: &str) {
    ui_state.selected_module = Some(id);
    if ui_state.inspected.as_ref() == Some(&(id, param.to_string())) {
        return;
    }
    ui_state.inspected = Some((id, param.to_string()));
    if routes.len() == 1 {
        ui_state.selected_route = Some(routes[0].cable);
    } else if !routes
        .iter()
        .any(|r| Some(r.cable) == ui_state.selected_route)
    {
        ui_state.selected_route = None;
    }
}

/// The stored base value of `param` on module `id`, or its default.
pub fn base_value(state: &PatchState, id: ModuleId, param: &ParamInfo) -> f32 {
    let Some(m) = state.modules.get(&id) else {
        return param.default;
    };
    m.params.get(param.name).copied().unwrap_or(param.default)
}

/// A module's name in little room: the short one where there is one (`LFO`, `Osc`), else the
/// module's own. "?" only for a kind nobody knows.
pub fn short_name(kind: &str) -> &'static str {
    table_name(kind)
        .or_else(|| registry::info_for(kind).map(|i| i.name))
        .unwrap_or("?")
}

/// The widest a name in a badge may be, in points at zoom 1. A badge sits over the label of the
/// jack below, and a wider name covers it on the Filter and Logic faces.
const BADGE_NAME_WIDTH: f32 = 40.5;

/// What a badge calls `kind` when there is room. A plug-in may have no name: its kind id then.
pub fn badge_full_name(kind: &str) -> Cow<'static, str> {
    match kind {
        "seq" => "Seq",
        "arp" => "Arp",
        "drum.pad" => "Pad",
        "sound.pitch" => "Pitch",
        _ if short_name(kind).trim().is_empty() => return kind.to_string().into(),
        _ => short_name(kind),
    }
    .into()
}

/// [`badge_full_name`] for a badge at a jack or knob, no wider than [`BADGE_NAME_WIDTH`]. A
/// plug-in's author chooses its name, so one that does not fit is cut and ends in "..".
pub fn badge_name(ctx: &egui::Context, kind: &str) -> Cow<'static, str> {
    let name = badge_full_name(kind);
    let fits = |s: &str| {
        let font = egui::FontId::proportional(10.5);
        let galley = ctx.fonts_mut(|f| f.layout_no_wrap(s.to_string(), font, Color32::WHITE));
        galley.size().x <= BADGE_NAME_WIDTH
    };
    if fits(&name) {
        return name;
    }
    let mut cut = String::new();
    for c in name.chars() {
        if !fits(&format!("{cut}{c}..")) {
            break;
        }
        cut.push(c);
    }
    format!("{}..", cut.trim_end()).into()
}

/// The kinds with a short name.
fn table_name(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "midi.in" => "MIDI",
        "osc.va" => "Osc",
        "osc.fm" => "FM",
        "osc.fm6" => "FM6",
        "quantizer" => "Quant",
        "sample.hold" => "S&H",
        "slew" => "Slew",
        "attenuverter" => "Atten",
        "logic" => "Logic",
        "comparator" => "Comp",
        "crossfade" => "Xfade",
        "pan" => "Pan",
        "random" => "Rand",
        "osc.wt" => "Wave",
        "filter.svf" => "Filter",
        "env.adsr" => "ADSR",
        "lfo" => "LFO",
        "vca" => "VCA",
        "out" => "Out",
        "mixer" => "Mixer",
        "ringmod" => "Ring",
        "noise" => "Noise",
        "filter.ladder" => "Ladder",
        "chorus" => "Chorus",
        "drive" => "Drive",
        "phaser" => "Phaser",
        "flanger" => "Flanger",
        "compressor" => "Compr",
        "eq" => "EQ",
        "limiter" => "Limit",
        "bitcrusher" => "Crush",
        "filter.comb" => "Comb",
        "filter.formant" => "Formant",
        "vocoder" => "Vocoder",
        "audio.in" => "Audio in",
        "drum.kick" => "Kick",
        "drum.snare" => "Snare",
        "drum.rim" => "Rim",
        "drum.snap" => "Snap",
        "drum.clap" => "Clap",
        "drum.hat" => "Hat",
        "drum.cymbal" => "Cymbal",
        "drum.ride" => "Ride",
        "drum.tom" => "Tom",
        "drum.shaker" => "Shaker",
        "drum.cowbell" => "Cowbell",
        "midi.note" => "Note",
        "drum.grid" => "Grid",
        _ => return None,
    })
}

/// Text drawn after the cables (values, pills, badges), so a cable never hides a value.
fn defer_text(
    ui_state: &mut UiState,
    painter: &egui::Painter,
    pos: Pos2,
    align: egui::Align2,
    text: &str,
    font: egui::FontId,
    color: Color32,
) -> Rect {
    let galley = painter.layout_no_wrap(text.to_string(), font, color);
    let rect = align.anchor_size(pos, galley.size());
    ui_state
        .deferred
        .push(egui::Shape::galley(rect.min, galley, color));
    rect
}

/// Rounded value pill with a coloured edge (a modulated knob's value), drawn after the cables.
fn defer_pill(
    ui_state: &mut UiState,
    painter: &egui::Painter,
    center: Pos2,
    text: &str,
    edge: Color32,
    z: f32,
) {
    let th = theme(&ui_state.style);
    let galley =
        painter.layout_no_wrap(text.to_string(), egui::FontId::monospace(11.5 * z), th.ink);
    let size = EguiVec2::new((galley.size().x + 12.0 * z).max(44.0 * z), 20.0 * z);
    let rect = Rect::from_center_size(center, size);
    let cr = egui::CornerRadius::same((size.y / 2.0) as u8);
    ui_state
        .deferred
        .push(egui::Shape::rect_filled(rect, cr, th.panel));
    ui_state.deferred.push(egui::Shape::rect_stroke(
        rect,
        cr,
        Stroke::new(1.6 * z, edge),
        egui::StrokeKind::Inside,
    ));
    let at = rect.center() - galley.size() / 2.0;
    ui_state
        .deferred
        .push(egui::Shape::galley(at, galley, th.ink));
}

/// Where the badge of a jack goes when another jack is right below it: under the jack it covers
/// that jack's label. Every other badge stays under its jack.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BadgePlace {
    #[default]
    Under,
    OnJack,
    /// In place of the jack's own label, which its tooltip then gives.
    OnLabel,
}

impl BadgePlace {
    /// The value of the developer switch `KABL_BADGES`: `A`, `B` or `C`.
    pub fn from_switch(v: &str) -> Option<Self> {
        match v {
            "A" => Some(Self::Under),
            "B" => Some(Self::OnJack),
            "C" => Some(Self::OnLabel),
            _ => None,
        }
    }
}

/// Badge (Hidden cables): text in a rounded outline, drawn after the cables.
pub(crate) fn defer_badge(
    ui_state: &mut UiState,
    painter: &egui::Painter,
    center: Pos2,
    text: &str,
    col: Color32,
    z: f32,
) {
    let th = theme(&ui_state.style);
    let galley =
        painter.layout_no_wrap(text.to_string(), egui::FontId::proportional(10.5 * z), col);
    let rect = Rect::from_center_size(center, EguiVec2::new(galley.size().x + 12.0 * z, 15.0 * z));
    let cr = egui::CornerRadius::same((7.0 * z) as u8);
    ui_state
        .deferred
        .push(egui::Shape::rect_filled(rect, cr, th.panel));
    ui_state.deferred.push(egui::Shape::rect_stroke(
        rect,
        cr,
        Stroke::new(1.3 * z, col),
        egui::StrokeKind::Inside,
    ));
    let at = rect.center() - galley.size() / 2.0;
    ui_state.deferred.push(egui::Shape::galley(at, galley, col));
}

/// Draws and handles one continuous param knob of radius `r` (world units) at screen `center`.
/// Returns the plug points (route cable ends) in route order; routes past `MAX_PLUGS` share the
/// last point.
#[allow(clippy::too_many_arguments)]
pub(crate) fn param_knob(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    id: ModuleId,
    param: &'static ParamInfo,
    center: Pos2,
    r: f32,
    look: Look,
) -> Vec<(CableId, Pos2)> {
    param_knob_named(
        editor, ui_state, ui, painter, id, param, center, r, look, true,
    )
}

/// `param_knob`, with `named: false` leaving its name off: a composite face prints its own label.
#[allow(clippy::too_many_arguments)]
pub(crate) fn param_knob_named(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    id: ModuleId,
    param: &'static ParamInfo,
    center: Pos2,
    r: f32,
    look: Look,
    named: bool,
) -> Vec<(CableId, Pos2)> {
    let th = theme(&ui_state.style);
    let z = look.z;
    let base = base_value(editor.state(), id, param);
    let routes = routes_into(editor.state(), id, param.name);
    let base_n = param.to_norm(base);
    if painter.clip_rect().contains(center) {
        for rt in routes.iter().filter(|r| !r.bypass) {
            ui_state
                .wants
                .source(editor.state(), rt.from_id, &rt.from_port);
        }
    }
    let key = format!("{id}.{}", param.name);
    let inspected = ui_state.inspected.as_ref() == Some(&(id, param.name.to_string()));
    // How far the source lanes are open: 0 = collapsed arcs hugging the ring, 1 = the full,
    // draggable lanes of an inspected knob. A short ease-out; a theme with no drawer motion
    // opens them at once.
    let open = ui.ctx().animate_bool_with_time_and_easing(
        Id::new(("kabl-lanes-open", id, param.name)),
        inspected,
        crate::style::Style::secs(ui_state.style.motion.drawer.min(LANES_MS)),
        egui::emath::easing::cubic_out,
    );

    let rs = r * z;
    let rect = Rect::from_center_size(center, EguiVec2::splat((r + RING_OUTER) * z * 2.0));
    ui_state.record(
        format!("knob:{key}"),
        Rect::from_center_size(center, EguiVec2::splat(((r + 4.0) * z * 2.0).max(20.0))),
    );
    if !routes.is_empty() {
        ui_state.record(
            format!("ring:{key}"),
            Rect::from_center_size(
                on_circle(center, (r + RING_DRAW) * z, travel_angle(0.5)),
                EguiVec2::splat(6.0),
            ),
        );
    }
    let resp = ui.interact(
        rect,
        Id::new(("kabl-knob", id, param.name)),
        Sense::click_and_drag() | Sense::focusable_noninteractive(),
    );

    if resp.clicked() || resp.drag_started() {
        inspect(ui_state, &routes, id, param.name);
        // A click or press gives the knob keyboard focus (arrows, Tab onward).
        resp.request_focus();
    }
    // Double-click: back to the default, one undo step like any edit.
    if resp.double_clicked() && base != param.default {
        // `first`: its own step even right after a drag of the same knob.
        editor.set_param_gesture(
            ParamTarget::Module {
                id,
                param: param.name.into(),
            },
            param.default,
            true,
        );
    }
    // Arrow keys on a focused knob: up/right +1 step, down/left -1, Shift fine. egui would
    // otherwise spend the arrows moving focus.
    let mut key_edit = false;
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(Id::new("kabl-knob-focused"), resp.id));
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                resp.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        let fine = ui.input(|i| i.modifiers.shift);
        let mut dir = 0.0_f32;
        ui.input_mut(|i| {
            for (key, d) in [
                (egui::Key::ArrowUp, 1.0),
                (egui::Key::ArrowRight, 1.0),
                (egui::Key::ArrowDown, -1.0),
                (egui::Key::ArrowLeft, -1.0),
            ] {
                let hit = if fine {
                    i.consume_key(egui::Modifiers::SHIFT, key)
                } else {
                    i.consume_key(egui::Modifiers::NONE, key)
                };
                if hit {
                    dir += d;
                }
            }
        });
        if dir != 0.0 {
            key_edit = true;
            let step = KEY_STEP * if fine { FINE } else { 1.0 };
            let n =
                (param.to_norm(base_value(editor.state(), id, param)) + dir * step).clamp(0.0, 1.0);
            editor.set_param(id, param.name, param.from_norm(n));
        }
    }
    let kbd = keyboard_nav(ui.ctx(), key_edit);
    if resp.drag_started() {
        // Where the button went down, not where the pointer is once egui calls it a drag: a
        // quick flick from the body must not grab the ring.
        let d = ui
            .input(|i| i.pointer.press_origin())
            .map_or(0.0, |p| p.distance(center));
        let ring = d > (r + RING_INNER) * z;
        let selected = routes
            .iter()
            .find(|rt| Some(rt.cable) == ui_state.selected_route);
        let grab = match selected {
            // Collapsed multi-source rings are display only: pressing them opens the lanes
            // (the `inspect` above) and edits nothing.
            _ if routes.len() >= 2 && !inspected && ring => None,
            Some(sel) if ring => Some((Grab::Ring(sel.cable), sel.amount)),
            None if !routes.is_empty() && ring => Some((Grab::RingNone, 0.0)),
            _ => Some((Grab::Body, base_n)),
        };
        ui_state.drag = grab.map(|(k, v)| DragGrab::new(ui, Held::Param(id, param), k, v));
    }
    let grab = drag(editor, ui_state, ui, &resp, None, |g| g.is(id, param.name));
    // Re-read after this frame's edit so the drawing below shows the new value.
    let base = base_value(editor.state(), id, param);
    let base_n = param.to_norm(base);
    let routes = routes_into(editor.state(), id, param.name);
    // Screen readers: a slider named "<Module> <Param>" whose value is the param in its own unit.
    // Arrow keys already edit it (above), so the focus path needs nothing more.
    resp.widget_info(|| {
        let module = editor
            .state()
            .modules
            .get(&id)
            .and_then(|m| kabl_modules::registry::info_for(&m.kind))
            .map_or("", |i| i.name);
        egui::WidgetInfo::slider(
            true,
            f64::from(base),
            format!("{module} {}", param_label(param)),
        )
    });

    // Scale, body and value marker from the theme's knob recipe.
    let focused = resp.has_focus() && kbd;
    let m = &ui_state.style.motion;
    let (hover_ms, press_ms) = (m.hover, m.press);
    let on = resp.hovered() || resp.dragged() || focused;
    let hover = crate::kit::smooth_to(
        ui.ctx(),
        Id::new(("kabl-knob-hover", id, param.name)),
        if on { 1.0 } else { 0.0 },
        if resp.dragged() { press_ms } else { hover_ms },
    );
    crate::kit::face::knob(
        painter,
        &ui_state.style,
        &crate::kit::face::Knob {
            c: center,
            rs,
            z,
            value: base_n,
            hover,
            inspected,
            focused,
            arc: ui_state.style.arc_ink(
                editor
                    .state()
                    .modules
                    .get(&id)
                    .map_or("", |m| m.kind.as_str()),
            ),
        },
    );

    // Collapsed knob with several sources: one thin ring per source (display only; pressing
    // opens the editable lanes). Otherwise: combined reachable range, the selected route's own
    // span on top + its peak dot.
    let rr = (r + RING_DRAW) * z;
    if routes.len() >= 2 && open == 0.0 {
        for (k, rt) in routes.iter().take(MINI_LANES).enumerate() {
            let radius = (r + RING_INNER + 1.0 + MINI_GAP * k as f32) * z;
            let (lo, hi) = route_span(rt, base_n);
            let color = if rt.bypass {
                BYPASS_GREY
            } else {
                cable_color(&ui_state.style, rt.cable)
            };
            arc(
                painter,
                center,
                radius,
                0.0,
                1.0,
                Stroke::new(0.5, th.tick.gamma_multiply(0.6)),
            );
            arc(
                painter,
                center,
                radius,
                lo.clamp(0.0, 1.0),
                hi.clamp(0.0, 1.0),
                Stroke::new(1.8 * z, color),
            );
        }
    } else if !routes.is_empty() {
        if routes.iter().any(|rt| !rt.bypass) {
            let (lo, hi) = combined_span(&routes, base_n);
            let strong = inspected
                || routes
                    .iter()
                    .any(|rt| Some(rt.cable) == ui_state.selected_route);
            for (edge, clamped) in [(0.0, lo < 0.0), (1.0, hi > 1.0)] {
                if clamped {
                    let a = travel_angle(edge);
                    let (p0, p1) = (
                        on_circle(center, rs + 5.0 * z, a),
                        on_circle(center, rs + 17.0 * z, a),
                    );
                    painter.line_segment(
                        [p0, p1],
                        Stroke::new(4.5 * z, th.cv.lerp_to_gamma(Color32::BLACK, 0.45)),
                    );
                    painter.line_segment([p0, p1], Stroke::new(2.5 * z, th.cv));
                }
            }
            crate::kit::face::mod_range(
                painter,
                &ui_state.style,
                center,
                rr,
                lo.clamp(0.0, 1.0),
                hi.clamp(0.0, 1.0),
                strong,
                z,
            );
        } else {
            let (lo, hi) = combined_span(
                &routes
                    .iter()
                    .map(|rt| RouteView {
                        bypass: false,
                        ..rt.clone()
                    })
                    .collect::<Vec<_>>(),
                base_n,
            );
            painter.extend(egui::Shape::dashed_line(
                &arc_points(center, rr, lo.clamp(0.0, 1.0), hi.clamp(0.0, 1.0)),
                Stroke::new(2.0 * z, look.ink2),
                4.0 * z,
                3.0 * z,
            ));
        }
        if let Some(sel) = routes
            .iter()
            .find(|rt| Some(rt.cable) == ui_state.selected_route)
        {
            let (lo, hi) = route_span(sel, base_n);
            let color = if sel.bypass {
                BYPASS_GREY
            } else {
                cable_color(&ui_state.style, sel.cable)
            };
            arc(
                painter,
                center,
                rr,
                lo.clamp(0.0, 1.0),
                hi.clamp(0.0, 1.0),
                Stroke::new(1.6 * z, color),
            );
            let tip = on_circle(
                center,
                rr,
                travel_angle((base_n + sel.amount * sel.src.1).clamp(0.0, 1.0)),
            );
            painter.circle_filled(tip, 4.2 * z, th.panel);
            painter.circle_stroke(
                tip,
                4.2 * z,
                Stroke::new(2.4 * z, color.lerp_to_gamma(Color32::BLACK, 0.45)),
            );
            painter.circle_filled(tip, 2.2 * z, color);
        }
    }

    // Where the modulation puts the knob right now, from the sources' live values.
    if !routes.is_empty() {
        let now = ui.input(|i| i.time);
        if let Some(n) =
            crate::displays::modulated_norm(&ui_state.live, editor.state(), &routes, base_n, now)
        {
            crate::kit::face::live_dot(painter, &ui_state.style, center, rr, n, z);
        }
    }

    // Plugs in the 6 o'clock gap.
    let shown = routes.len().min(MAX_PLUGS);
    let mut plugs = Vec::with_capacity(routes.len());
    for (i, rt) in routes.iter().enumerate() {
        let slot = i.min(MAX_PLUGS - 1);
        let x = (slot as f32 - (shown as f32 - 1.0) / 2.0) * PLUG_SPREAD * z;
        let p = center + EguiVec2::new(x, rs + PLUG_DROP * z);
        plugs.push((rt.cable, p));
        if i < MAX_PLUGS && ui_state.cable_view == crate::CableView::Hidden {
            let c = if rt.bypass {
                BYPASS_GREY
            } else {
                cable_color(&ui_state.style, rt.cable)
            };
            painter.circle_filled(p, 5.0 * z, c.lerp_to_gamma(Color32::BLACK, 0.45));
            painter.circle_filled(p, 3.4 * z, c);
        }
    }

    // Label above, value below (a pill with a coloured edge when modulated). A sequencer step's
    // pitch has no label: the face draws the step number higher up (G4 mockup).
    let seq_step = SEQ_INFO.params.iter().any(|q| std::ptr::eq(q, param))
        && seq::slot_name(param.name).starts_with('p');
    if let Some(font) = crate::kit::face::face_font(&ui_state.style, crate::style::Role::Label, z)
        .filter(|_| !seq_step && named)
    {
        painter.text(
            center - EguiVec2::new(0.0, crate::rack::knob_text_dy(r, z, font.size * 1.075)),
            egui::Align2::CENTER_CENTER,
            crate::macro_name(editor.state(), id, param.name).unwrap_or_else(|| {
                let kind = editor
                    .state()
                    .modules
                    .get(&id)
                    .map_or("", |m| m.kind.as_str());
                let full = face_label(kind, param);
                if z < crate::kit::face::FULL_FROM {
                    compact_label(kind, &full).map_or(full, str::to_string)
                } else {
                    full
                }
            }),
            font,
            look.ink,
        );
    }
    let value = fmt_value(param, base);
    let vh = crate::kit::face::selector_font(&ui_state.style, z).map_or(0.0, |f| f.size * 1.075);
    let vpos = center + EguiVec2::new(0.0, crate::rack::knob_text_dy(r, z, vh));
    // Line panels: values read in the dimmer text colour (G1b target).
    let value_ink = if ui_state.style.slots.face.material == crate::style::FaceMaterial::Line {
        look.ink2
    } else {
        look.ink
    };
    if routes.is_empty() {
        if let Some(g) = crate::kit::face::readout(
            painter,
            &ui_state.style,
            &value,
            z,
            look.slot * z - 4.0,
            value_ink,
        ) {
            let rect = egui::Align2::CENTER_CENTER.anchor_size(vpos, g.size());
            painter.add(egui::Shape::galley(rect.min, g, value_ink));
        }
    } else {
        let edge = if routes.iter().any(|rt| !rt.bypass) {
            th.cv
        } else {
            look.ink2
        };
        defer_pill(ui_state, painter, vpos, &value, edge, z);
        if routes.len() > MAX_PLUGS {
            defer_text(
                ui_state,
                painter,
                center + EguiVec2::new(PLUG_SPREAD * 1.6 * z, rs + PLUG_DROP * z),
                egui::Align2::LEFT_CENTER,
                &format!("+{}", routes.len() - (MAX_PLUGS - 1)),
                egui::FontId::proportional(10.0 * z),
                edge,
            );
        }
        // Hidden cables: say where modulation comes from.
        if ui_state.cable_view == crate::CableView::Hidden {
            // ASCII only: the bundled fallback fonts have no arrow glyphs.
            let badge = if routes.len() == 1 {
                let kind = editor
                    .state()
                    .modules
                    .get(&routes[0].from_id)
                    .map_or("", |m| m.kind.as_str());
                format!("< {}", badge_name(painter.ctx(), kind))
            } else {
                format!("< {} mods", routes.len())
            };
            defer_badge(
                ui_state,
                painter,
                vpos + EguiVec2::new(0.0, 19.0 * z),
                &badge,
                edge,
                z,
            );
        }
    }

    // While editing: the value being changed, and whose.
    let fine = if ui.input(|i| i.modifiers.shift) {
        " · fine"
    } else {
        ""
    };
    let editing = match grab.map(|g| (g.kind, g.cancelled)) {
        Some((_, true)) if resp.dragged() => Some("Cancelled".to_string()),
        Some((Grab::Ring(_), _)) if resp.dragged() => routes
            .iter()
            .find(|rt| Some(rt.cable) == ui_state.selected_route)
            .map(|rt| {
                format!(
                    "{}: {:+.1} %{fine}",
                    source_label(editor.state(), rt.from_id, &rt.from_port),
                    rt.amount * 100.0
                )
            }),
        Some((Grab::RingNone, _)) if resp.dragged() => {
            Some("No source selected: pick one in the drawer".to_string())
        }
        Some((Grab::Body, _)) if resp.dragged() => Some(format!(
            "{} {}{fine}",
            param_label(param),
            fmt_value(param, base)
        )),
        _ if hover > 0.01 => Some(format!("{} {}", param_label(param), fmt_value(param, base))),
        _ => None,
    };
    if let Some(text) = editing {
        // Tooltip layer: above cables and not clipped by the canvas.
        let top = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            Id::new("kabl-knob-pill"),
        ));
        pill_faded(
            &top,
            &ui_state.style,
            center - EguiVec2::new(0.0, (r + RING_OUTER) * z + 4.0),
            &text,
            hover,
        );
    }

    if open > 0.0 && !routes.is_empty() {
        source_lanes(
            editor, ui_state, ui, id, param, center, r, z, base_n, &routes, open, inspected,
        );
    }
    plugs
}

fn arc_points(center: Pos2, radius: f32, n0: f32, n1: f32) -> Vec<Pos2> {
    let (a0, a1) = (travel_angle(n0.min(n1)), travel_angle(n0.max(n1)));
    let steps = (((a1 - a0).abs() / 0.08).ceil() as usize).max(1);
    (0..=steps)
        .map(|i| on_circle(center, radius, a0 + (a1 - a0) * i as f32 / steps as f32))
        .collect()
}

/// Unzoomed radius of lane `k` around a knob of radius `r`, `open` of the way (0..=1) from its
/// collapsed arc inside the knob's ring band to its full lane outside it.
fn lane_radius(r: f32, k: usize, open: f32) -> f32 {
    let mini = r + RING_INNER + 1.0 + MINI_GAP * k.min(MINI_LANES - 1) as f32;
    let full = r + RING_OUTER + LANE_GAP * (k as f32 + 1.0);
    mini + (full - mini) * open
}

/// Unzoomed radius of the backdrop behind `n` source lanes around a knob of radius `r`.
pub(crate) fn lanes_outer(r: f32, n: usize) -> f32 {
    r + RING_OUTER + LANE_GAP * n as f32 + LANE_GAP / 2.0
}

/// Concentric lanes, one per route, shown around the inspected knob (a single lane for a
/// single source): each lane draws that route's own span, and its handle (at the route's positive
/// peak) selects the route and drags its amount, without the drawer. Drawn and hit-tested on
/// the foreground layer so neighbouring knobs never steal the handles.
#[allow(clippy::too_many_arguments)]
fn source_lanes(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    id: ModuleId,
    param: &'static ParamInfo,
    center: Pos2,
    r: f32,
    z: f32,
    base_n: f32,
    routes: &[RouteView],
    open: f32,
    inspected: bool,
) {
    let lane_radius = |k: usize| lane_radius(r, k, open) * z;
    let canvas = ui.clip_rect();
    let top = ui
        .ctx()
        .layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            Id::new(("kabl-lanes", id, param.name)),
        ))
        .with_clip_rect(canvas);
    let outer = (r + RING_OUTER + (lanes_outer(r, routes.len()) - r - RING_OUTER) * open) * z;
    top.circle_filled(
        center,
        outer,
        crate::style::alpha(ui_state.style.roles.surface, (215.0 * open) as u8),
    );
    for (k, rt) in routes.iter().enumerate() {
        let radius = lane_radius(k);
        let selected = Some(rt.cable) == ui_state.selected_route;
        let color = if rt.bypass {
            BYPASS_GREY
        } else {
            cable_color(&ui_state.style, rt.cable)
        };
        arc(
            &top,
            center,
            radius,
            0.0,
            1.0,
            Stroke::new(1.0, Color32::from_gray(60)),
        );
        let (lo, hi) = route_span(rt, base_n);
        arc(
            &top,
            center,
            radius,
            lo.clamp(0.0, 1.0),
            hi.clamp(0.0, 1.0),
            Stroke::new(
                (1.8 + (if selected { 2.2 } else { 0.7 }) * open) * z.max(0.7),
                color,
            ),
        );
        // Dots only while inspected (from the first frame, wherever the lane is): a closing
        // lane is display only.
        if !inspected {
            continue;
        }
        let peak = (base_n + rt.amount * rt.src.1).clamp(0.0, 1.0);
        let at = on_circle(center, radius, travel_angle(peak));
        // At least 9 px to grab, whatever the zoom.
        let hit = Rect::from_center_size(at, EguiVec2::splat(((LANE_GAP + 2.0) * z).max(9.0)));
        // A dot outside the canvas is not drawn, so it must not catch presses meant for the
        // drawer or toolbar either (unless it is mid-drag: the drag keeps its dot).
        let dragging = ui_state
            .drag
            .is_some_and(|g| g.is(id, param.name) && g.kind == Grab::Lane(rt.cable));
        if !canvas.contains(at) && !dragging {
            continue;
        }
        ui_state.record(format!("lane:{}", rt.cable), hit);
        let resp = egui::Area::new(Id::new(("kabl-lane", rt.cable)))
            .order(egui::Order::Middle)
            .fixed_pos(hit.min)
            .constrain(false)
            .show(ui.ctx(), |ui| {
                ui.allocate_exact_size(hit.size(), Sense::click_and_drag())
                    .1
            })
            .inner;
        let hot = selected || resp.hovered() || resp.dragged();
        top.circle_filled(at, if hot { 5.0 } else { 3.5 } * z.max(0.7), color);
        if hot {
            top.circle_stroke(at, 5.5 * z.max(0.7), Stroke::new(1.0, Color32::WHITE));
        }
        if resp.clicked() || resp.drag_started() {
            ui_state.selected_route = Some(rt.cable);
        }
        if resp.drag_started() {
            ui_state.drag = Some(DragGrab::new(
                ui,
                Held::Param(id, param),
                Grab::Lane(rt.cable),
                rt.amount,
            ));
        }
        let grab = drag(editor, ui_state, ui, &resp, None, |g| {
            g.is(id, param.name) && g.kind == Grab::Lane(rt.cable)
        });
        if resp.hovered() || resp.dragged() {
            pill(
                &ui.ctx().layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    Id::new("kabl-lane-pill"),
                )),
                &ui_state.style,
                center - EguiVec2::new(0.0, outer + 4.0),
                &match grab {
                    Some(g) if g.cancelled => "Cancelled".to_string(),
                    _ => format!(
                        "{}: {:+.1} %",
                        source_label(editor.state(), rt.from_id, &rt.from_port),
                        grab.map_or(rt.amount, |g| g.value) * 100.0
                    ),
                },
            );
        }
    }
}

pub(crate) fn pill(
    painter: &egui::Painter,
    st: &crate::style::Style,
    bottom_center: Pos2,
    text: &str,
) {
    pill_faded(painter, st, bottom_center, text, 1.0);
}

/// `pill` at `fade` (0..=1) of full strength.
fn pill_faded(
    painter: &egui::Painter,
    st: &crate::style::Style,
    bottom_center: Pos2,
    text: &str,
    fade: f32,
) {
    let fade = fade.clamp(0.0, 1.0);
    let ink = st.roles.text.gamma_multiply(fade);
    let galley = painter.layout_no_wrap(text.to_string(), egui::FontId::proportional(11.0), ink);
    let size = galley.size() + EguiVec2::new(10.0, 4.0);
    let rect = Rect::from_center_size(bottom_center - EguiVec2::new(0.0, size.y / 2.0), size);
    painter.rect_filled(
        rect,
        4.0,
        crate::style::alpha(st.roles.raised, (235.0 * fade) as u8),
    );
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, st.roles.accent.gamma_multiply(fade)),
        egui::StrokeKind::Outside,
    );
    painter.galley(rect.min + EguiVec2::new(5.0, 2.0), galley, ink);
}

/// Smallest text a dropdown selector draws, however far the rack is zoomed out.
const MIN_SELECTOR_TEXT: f32 = 10.0;

/// Segmented selector for a `Taper::Stepped` param (envelope timing, waveforms) at screen
/// `rect`, label above. Accepts routes like a knob (its whole rect is the drop target); returns
/// its plug point for route cables. `icons` draws an icon per segment instead of its text: one
/// alpha-mask texture per option, or none for the built-in glyphs (text where there are none).
#[allow(clippy::too_many_arguments)]
pub(crate) fn stepped_selector(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    id: ModuleId,
    kind: &str,
    param: &'static ParamInfo,
    rect: Rect,
    look: Look,
    icons: Option<&[egui::load::SizedTexture]>,
) -> Vec<(CableId, Pos2)> {
    debug_assert_eq!(param.taper, Taper::Stepped);
    let th = theme(&ui_state.style);
    let z = look.z;
    let value = base_value(editor.state(), id, param).round();
    let n = (param.max - param.min).round() as usize + 1;
    let labels = step_labels(kind, param.name);
    let key = format!("{id}.{}", param.name);
    ui_state.record(format!("knob:{key}"), rect);
    let routes = routes_into(editor.state(), id, param.name);
    // A selector names itself by its options (G1b target): no label above it.
    let text_of = |k: usize| {
        labels
            .and_then(|l| l.get(k).copied())
            .map_or(format!("{}", param.min + k as f32), str::to_string)
    };
    // The FM voice's algorithm: the header says `ALG n`; the list and the tooltip add the routing.
    let alg = kind == "osc.fm6" && param.name == "algorithm";
    let short_of = |k: usize| {
        if alg {
            format!("ALG {}", k + 1)
        } else {
            text_of(k)
        }
    };
    let w = rect.width() / n as f32;
    // Segments too narrow for the longest option would draw their labels over each other: a
    // dropdown of the same options instead, whatever the module. Icons shrink with their
    // segments instead, so every segment stays a click target.
    let longest = (0..n)
        .map(|k| text_of(k).chars().count())
        .max()
        .unwrap_or(1);
    if icons.is_none() && w < (7.2 * longest as f32 + 2.0) * z {
        let cur = ((value - param.min).max(0.0) as usize).min(n - 1);
        let opened = ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            // Scaled with the rack, so a zoomed-out dropdown stays inside its face, but never
            // below 10 px text; the face then clips what does not fit.
            let base = egui::TextStyle::Monospace.resolve(ui.style()).size;
            let s = z.max(MIN_SELECTOR_TEXT / base);
            ui.set_clip_rect(ui.clip_rect().intersect(rect));
            let sp = ui.spacing_mut();
            sp.icon_width *= s;
            sp.icon_spacing *= s;
            sp.button_padding *= s;
            sp.interact_size *= s;
            let size = base * s;
            egui::ComboBox::from_id_salt(("kabl-sel", id, param.name))
                .width((rect.width() - 24.0 * s).max(0.0))
                .selected_text(egui::RichText::new(short_of(cur)).monospace().size(size))
                .show_ui(ui, |ui| {
                    for k in 0..n {
                        let item = if alg {
                            format!("{}  {}", short_of(k), text_of(k))
                        } else {
                            text_of(k)
                        };
                        if ui.selectable_label(k == cur, item).clicked() {
                            inspect(ui_state, &routes, id, param.name);
                            editor.set_param(id, param.name, param.min + k as f32);
                        }
                    }
                })
                .response
        });
        // Opening the list inspects the control, as picking a segment does.
        if opened.inner.clicked() {
            inspect(ui_state, &routes, id, param.name);
        }
        if alg {
            opened.inner.on_hover_text(text_of(cur));
        }
        return selector_plug(ui_state, painter, look, &routes, rect);
    }
    painter.rect_filled(rect, 4.0 * z, th.seg_bg);
    for k in 0..n {
        let opt = param.min + k as f32;
        let r = Rect::from_min_size(
            rect.min + EguiVec2::new(k as f32 * w, 0.0),
            EguiVec2::new(w, rect.height()),
        );
        ui_state.record(format!("sel:{key}.{k}"), r.shrink(1.0));
        let resp = ui.interact(r, Id::new(("kabl-sel", id, param.name, k)), Sense::click());
        let on = opt == value;
        if on {
            painter.rect_filled(r.shrink(2.0 * z), 3.0 * z, th.seg_on);
        } else if resp.hovered() {
            painter.rect_stroke(
                r.shrink(2.0 * z),
                3.0 * z,
                Stroke::new(1.0, th.sel),
                egui::StrokeKind::Inside,
            );
        }
        let ink = if on { th.seg_on_text } else { look.ink2 };
        // The icon's square, inset from the segment so neighbours never touch.
        let side = (r.width() - 6.0 * z).min(r.height() - 8.0 * z).max(1.0);
        let icon = Rect::from_center_size(r.center(), EguiVec2::splat(side));
        match icons {
            Some(tex) if tex.len() == n => {
                let size = tex[k].size;
                let fit = Rect::from_center_size(icon.center(), size * side / size.max_elem());
                painter.image(
                    tex[k].id,
                    fit,
                    Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                    ink,
                );
            }
            Some(_) if crate::displays::has_glyphs(kind, param.name) => {
                let g = icon.shrink2(EguiVec2::new(0.0, side * 0.2));
                crate::displays::glyph(painter, g, k, Stroke::new((1.6 * z).max(1.0), ink));
            }
            _ => {
                if let Some(font) = crate::kit::face::selector_font(&ui_state.style, z) {
                    painter.text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        text_of(k),
                        font,
                        ink,
                    );
                }
            }
        }
        if resp.clicked() {
            inspect(ui_state, &routes, id, param.name);
            if !on && icons.is_some() {
                // A face icon selector: every click its own undo step, as a face toggle.
                let target = ParamTarget::Module {
                    id,
                    param: param.name.into(),
                };
                editor.set_param_gesture(target, opt, true);
            } else if !on {
                editor.set_param(id, param.name, opt);
            }
        }
    }
    selector_plug(ui_state, painter, look, &routes, rect)
}

/// A composite face slider for continuous `param` in `rect` (screen): the horizontal kit look,
/// or a vertical fader. The pointer sets the value along the track through the param's taper;
/// each press or drag is one undo step. Returns the plug points of its routes, as a selector.
#[allow(clippy::too_many_arguments)]
pub(crate) fn face_slider(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    id: ModuleId,
    param: &'static ParamInfo,
    rect: Rect,
    look: Look,
    vertical: bool,
) -> Vec<(CableId, Pos2)> {
    debug_assert_ne!(param.taper, Taper::Stepped);
    let th = theme(&ui_state.style);
    let z = look.z;
    let key = format!("{id}.{}", param.name);
    let routes = routes_into(editor.state(), id, param.name);
    // The bottom strip holds the readout; the track is where the handle's centre travels.
    let body = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.max.y - 16.0 * z));
    let track = if vertical {
        Rect::from_min_max(
            Pos2::new(body.center().x, body.top() + 9.0 * z),
            Pos2::new(body.center().x, body.bottom() - 9.0 * z),
        )
    } else {
        Rect::from_min_max(
            Pos2::new(body.left() + 10.0 * z, body.center().y),
            Pos2::new(body.right() - 10.0 * z, body.center().y),
        )
    };
    ui_state.record(format!("knob:{key}"), rect);
    ui_state.record(format!("slider:{key}"), track);
    let resp = ui.interact(
        rect,
        Id::new(("kabl-slider", id, param.name)),
        Sense::click_and_drag(),
    );
    if resp.clicked() || resp.drag_started() {
        inspect(ui_state, &routes, id, param.name);
    }
    let first = if resp.dragged() {
        Some(resp.drag_started())
    } else {
        resp.clicked().then_some(true)
    };
    if let (Some(first), Some(p)) = (first, resp.interact_pointer_pos()) {
        let t = if vertical {
            (track.bottom() - p.y) / track.height()
        } else {
            (p.x - track.left()) / track.width()
        };
        editor.set_param_gesture(
            ParamTarget::Module {
                id,
                param: param.name.into(),
            },
            param.from_norm(t.clamp(0.0, 1.0)),
            first,
        );
    }
    let base = base_value(editor.state(), id, param);
    let t = param.to_norm(base).clamp(0.0, 1.0);
    let hot = resp.hovered() || resp.dragged();
    kit::face::slider_ends(
        painter,
        body,
        track,
        [0.0, 1.0].map(|t| fmt_value(param, param.from_norm(t))),
        vertical,
        z,
        look.ink2,
    );
    if vertical {
        for k in 0..=4 {
            let y = track.bottom() - track.height() * k as f32 / 4.0;
            let len = if k % 2 == 0 { 7.0 } else { 4.0 } * z;
            for side in [-1.0, 1.0] {
                let x = track.center().x + side * 9.0 * z;
                painter.line_segment(
                    [Pos2::new(x, y), Pos2::new(x + side * len, y)],
                    Stroke::new(1.0 * z, look.ink2),
                );
            }
        }
        let groove = kit::face::slider_groove(painter, &ui_state.style, track, true, z);
        let y = track.bottom() - track.height() * t;
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(groove.left(), y), groove.max),
            2.0 * z,
            th.sel,
        );
        let cap = Rect::from_center_size(
            Pos2::new(track.center().x, y),
            EguiVec2::new((30.0 * z).min(rect.width() - 4.0 * z), 14.0 * z),
        );
        painter.rect_filled(cap.translate(EguiVec2::new(0.0, 1.5 * z)), 3.0 * z, th.nut);
        painter.rect_filled(cap, 3.0 * z, th.knob);
        painter.rect_stroke(
            cap,
            3.0 * z,
            Stroke::new(1.0 * z, if hot { th.sel } else { th.nut_edge }),
            egui::StrokeKind::Inside,
        );
        painter.line_segment(
            [
                Pos2::new(cap.left() + 4.0 * z, y),
                Pos2::new(cap.right() - 4.0 * z, y),
            ],
            Stroke::new(2.0 * z, th.pointer),
        );
    } else {
        let roles = &ui_state.style.roles;
        let groove = kit::face::slider_groove(painter, &ui_state.style, track, false, z);
        let x = track.left() + track.width() * t;
        painter.rect_filled(
            Rect::from_min_max(groove.min, Pos2::new(x, groove.max.y)),
            2.5 * z,
            roles.accent,
        );
        let r = (7.0 + if hot { 1.0 } else { 0.0 }) * z;
        let h = Pos2::new(x, track.center().y);
        painter.circle_filled(h, r, roles.raised);
        painter.circle_stroke(h, r, Stroke::new(1.5 * z, roles.accent));
    }
    painter.text(
        Pos2::new(rect.center().x, rect.max.y - 8.0 * z),
        egui::Align2::CENTER_CENTER,
        fmt_value(param, base),
        egui::FontId::proportional(11.0 * z),
        look.ink,
    );
    let module = editor
        .state()
        .modules
        .get(&id)
        .and_then(|m| registry::info_for(&m.kind))
        .map_or("", |i| i.name);
    resp.widget_info(|| {
        egui::WidgetInfo::slider(
            true,
            f64::from(base),
            format!("{module} {}", param_label(param)),
        )
    });
    selector_plug(ui_state, painter, look, &routes, rect)
}

/// A selector's route plug and "< N mods" badge, below its rect.
pub(crate) fn selector_plug(
    ui_state: &mut UiState,
    painter: &egui::Painter,
    look: Look,
    routes: &[RouteView],
    rect: Rect,
) -> Vec<(CableId, Pos2)> {
    let th = theme(&ui_state.style);
    let z = look.z;
    let plug = Pos2::new(rect.center().x, rect.max.y + 6.0 * z);
    if !routes.is_empty() {
        let col = if routes.iter().all(|r| r.bypass) {
            look.ink2
        } else {
            th.cv
        };
        painter.circle_filled(plug, 3.4 * z, col);
        if ui_state.cable_view == crate::CableView::Hidden {
            defer_badge(
                ui_state,
                painter,
                plug + EguiVec2::new(0.0, 12.0 * z),
                &format!(
                    "< {} mod{}",
                    routes.len(),
                    if routes.len() == 1 { "" } else { "s" }
                ),
                col,
                z,
            );
        }
    }
    routes.iter().map(|rt| (rt.cable, plug)).collect()
}

/// The routing drawer for the inspected param: base entry, reachable range, one row per route
/// with select / amount / invert / bypass / remove.
pub(crate) fn drawer(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui) {
    let Some((id, pname)) = ui_state.inspected.clone() else {
        return;
    };
    let Some((kind, param)) = editor.state().modules.get(&id).and_then(|m| {
        let info = registry::info_for(&m.kind)?;
        Some((
            m.kind.clone(),
            info.params.iter().find(|p| p.name == pname)?,
        ))
    }) else {
        ui_state.inspected = None;
        return;
    };
    let base = base_value(editor.state(), id, param);
    let routes = routes_into(editor.state(), id, param.name);
    let st = ui_state.style.clone();
    let st = &*st;

    // Header: the control, its module chip, Explain.
    kit::gap(ui, st, 1);
    let head = ui.horizontal(|ui| {
        kit::label(ui, st, Role::H3, kit::Tone::Text, target_label(param));
        kit::tag(
            ui,
            st,
            &crate::names::rack_title(editor.state(), id),
            st.roles.text2,
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = ui
                .add(
                    kit::Button::new(st, "Explain")
                        .ghost()
                        .small()
                        .tone(kit::Tone::Accent),
                )
                .on_hover_text("What this control does, its base value and what moves it");
            ui_state.record(format!("explain-control:{id}.{pname}"), r.rect);
            if r.clicked() {
                crate::explain::open(
                    ui_state,
                    crate::explain::Subject::Control {
                        id,
                        key: pname.clone(),
                    },
                    None,
                );
            }
        });
    });
    // Just shown from an explanation: this control's routes, not the module list, in view.
    if std::mem::take(&mut ui_state.explain.scroll_to_routes) {
        ui.scroll_to_rect(head.response.rect, Some(egui::Align::TOP));
    }
    crate::daw_name::drawer_line(editor.state(), ui_state, ui, id, &pname);
    crate::drawer::not_exposed(ui_state, ui, st, id, &pname);
    if ui_state.explain.help {
        if let Some(h) = crate::help::param_help(&kind, param.name) {
            kit::paragraph(ui, st, Role::Body, kit::Tone::Text, h);
        }
        kit::paragraph(
            ui,
            st,
            Role::Caption,
            kit::Tone::Text2,
            crate::help::range_text(&kind, param),
        );
    }
    kit::gap(ui, st, 1);

    // Base value entry and Default.
    ui.horizontal(|ui| {
        kit::label(ui, st, Role::Body, kit::Tone::Text, "Base");
        let key = (id, pname.clone());
        if ui_state.base_text_for.as_ref() != Some(&key) {
            ui_state.base_text = fmt_value(param, base);
            ui_state.base_text_for = Some(key);
        }
        let resp = kit::field(ui, st, &mut ui_state.base_text, "", None, Some(96.0));
        ui_state.record(format!("base-entry:{id}.{pname}"), resp.rect);
        if resp.lost_focus() {
            if let Some(v) = parse_value(param, &ui_state.base_text) {
                if v != base {
                    editor.set_param(id, param.name, v);
                }
            }
            ui_state.base_text_for = None;
        } else if !resp.has_focus() && ui_state.base_text != fmt_value(param, base) {
            ui_state.base_text = fmt_value(param, base);
        }
        let r = ui.add(
            kit::Button::new(st, "Default")
                .ghost()
                .small()
                .tone(kit::Tone::Accent),
        );
        if r.clicked() {
            editor.set_param(id, param.name, param.default);
        }
    });
    kit::gap(ui, st, 1);

    // The range every source together can sweep, the base and where it is now.
    let base_n = param.to_norm(base);
    let (lo, hi) = combined_span(&routes, base_n);
    let now = ui.input(|i| i.time);
    let now_n =
        crate::displays::modulated_norm(&ui_state.live, editor.state(), &routes, base_n, now)
            .unwrap_or(base_n);
    let w = ui.available_width();
    kit::g4::range_bar(
        ui,
        st,
        w,
        kit::g4::Range {
            min: 0.0,
            max: 1.0,
            base: base_n,
            lo,
            hi,
            now: now_n,
        },
        |n| fmt_value(param, param.from_norm(n)),
    );
    kit::gap(ui, st, 1);

    ui.horizontal(|ui| {
        kit::section(ui, st, "Routes");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            kit::label(
                ui,
                st,
                Role::Value,
                kit::Tone::Text2,
                routes.len().to_string(),
            );
        });
    });
    if routes.is_empty() {
        kit::paragraph(
            ui,
            st,
            Role::Caption,
            kit::Tone::Text2,
            "No modulation. Drag an output jack onto the knob, or add a source.",
        );
    }

    let mut remove = None;
    for rt in &routes {
        let label = source_label(editor.state(), rt.from_id, &rt.from_port);
        let dot = if rt.bypass {
            BYPASS_GREY
        } else {
            cable_color(&ui_state.style, rt.cable)
        };
        let selected = Some(rt.cable) == ui_state.selected_route;
        let e = route_card(
            ui, ui_state, "", rt.cable, &label, dot, rt.amount, rt.bypass, selected, None,
        );
        if e.select {
            ui_state.selected_route = Some(rt.cable);
        }
        e.apply(editor, ui_state, rt.cable, rt.amount, &mut remove);
    }

    // Any module output as another source.
    let outputs = module_outputs(editor.state());
    let w = ui.available_width();
    let resp = ui.add(
        kit::Button::new(st, "Add source")
            .icon(kit::Ic::Plus)
            .min_width(w),
    );
    ui_state.record(format!("route-add:{id}.{pname}"), resp.rect);
    let mut add = None;
    egui::Popup::menu(&resp)
        .frame(kit::popover_frame(st))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(w.min(280.0))
        .show(|ui| {
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for (label, from) in &outputs {
                        if kit::menu_item(ui, st, label, false).clicked() {
                            add = Some(from.clone());
                            ui.close();
                        }
                    }
                });
        });
    if let Some(from) = add {
        let route = editor.connect_route(from, id, param.name);
        ui_state.selected_route = Some(route);
    }
    kit::paragraph(
        ui,
        st,
        Role::Caption,
        kit::Tone::Text2,
        "Ranges come from each source's nominal range, not measured audio. Block rate (64 samples).",
    );

    if let Some(cable) = remove {
        editor.disconnect(cable);
        if ui_state.selected_route == Some(cable) {
            ui_state.selected_route = None;
        }
    }
    // Behind More, as in the cable editor: what moves the selected route's depth (a macro,
    // LFO or envelope), and the patch-wide lists.
    let more_id = more_key(id, &pname);
    let mut more = ui.data(|d| d.get_temp::<bool>(more_id)).unwrap_or(false);
    let r = ui.add(kit::Button::new(st, "More").ghost().small().icon(if more {
        kit::Ic::Down
    } else {
        kit::Ic::Right
    }));
    ui_state.record(format!("route-more:{id}.{pname}"), r.rect);
    if r.clicked() {
        more = !more;
        ui.data_mut(|d| d.insert_temp(more_id, more));
    }
    if let Some(sel) = ui_state
        .selected_route
        .filter(|c| more && routes.iter().any(|r| r.cable == *c))
    {
        cable_param_routes(ui, editor, ui_state, sel, kabl_engine::compile::DEPTH);
    }
}

fn more_key(id: ModuleId, param: &str) -> Id {
    Id::new(("route-more", id, param))
}

/// The inspected control's More disclosure is open, or no control is inspected: the drawer
/// then also shows the patch-wide lists and routes.
pub(crate) fn more_open(ctx: &egui::Context, ui_state: &UiState) -> bool {
    ui_state.inspected.as_ref().is_none_or(|(id, p)| {
        ctx.data(|d| d.get_temp::<bool>(more_key(*id, p)))
            .unwrap_or(false)
    })
}

/// Every module output, labelled as a route source.
fn module_outputs(state: &PatchState) -> Vec<(String, PortRef)> {
    state
        .modules
        .iter()
        .filter_map(|(&id, m)| Some((id, registry::info_for(&m.kind)?)))
        .flat_map(|(id, info)| {
            info.ports
                .iter()
                .filter(|p| p.direction == PortDirection::Output)
                .map(move |p| {
                    (
                        source_label(state, id, p.name),
                        PortRef::Module {
                            id,
                            port: p.name.to_string(),
                        },
                    )
                })
        })
        .collect()
}

/// What the user did on a route card this frame.
#[derive(Default)]
struct CardEdit {
    select: bool,
    amount: Option<(f32, bool)>,
    invert: bool,
    bypass: Option<bool>,
    pattern: bool,
    remove: bool,
}

impl CardEdit {
    /// Applies the edits to route `route`, whose amount is `amount`; a removal goes to `remove`.
    fn apply(
        &self,
        editor: &mut PatchEditor,
        ui_state: &mut UiState,
        route: CableId,
        amount: f32,
        remove: &mut Option<CableId>,
    ) {
        if let Some((a, first)) = self.amount {
            editor.set_route_amount(route, a, first);
        }
        if self.invert {
            editor.set_route_amount(route, -amount, true);
        }
        if let Some(b) = self.bypass {
            editor.set_route_bypass(route, b);
        }
        if self.pattern {
            ui_state.cable_fn = Some(route);
        }
        if self.remove {
            *remove = Some(route);
        }
    }
}

/// The source of a route: a pill with the route's colour dot. A tap selects the route.
fn source_chip(
    ui: &mut egui::Ui,
    st: &crate::style::Style,
    label: &str,
    dot: Color32,
) -> egui::Response {
    let text = kit::fit_text(ui, st, label, (ui.available_width() - 34.0).max(24.0));
    let g = ui
        .painter()
        .layout_no_wrap(text, st.font(Role::Label), st.roles.text);
    let (rect, resp) =
        ui.allocate_exact_size(EguiVec2::new(g.size().x + 30.0, 24.0), Sense::click());
    let r = &st.roles;
    let edge = if resp.hovered() { r.line2 } else { r.line };
    ui.painter().rect(
        rect,
        12.0,
        r.inset,
        Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .circle_filled(Pos2::new(rect.left() + 12.0, rect.center().y), 4.0, dot);
    ui.painter().galley(
        Pos2::new(rect.left() + 21.0, rect.center().y - g.size().y / 2.0),
        g,
        r.text,
    );
    resp
}

/// One route as a G4 card: the source chip, invert / bypass / pattern / remove icon buttons,
/// an optional `note`, then the bipolar depth slider and its value. A selected card wears an
/// accent border. `keys` prefixes the hit-test names: "" for routes into knobs, "croute-" for
/// routes into cable parameters.
#[allow(clippy::too_many_arguments)]
fn route_card(
    ui: &mut egui::Ui,
    ui_state: &mut UiState,
    keys: &str,
    route: CableId,
    label: &str,
    dot: Color32,
    amount: f32,
    bypass: bool,
    selected: bool,
    note: Option<String>,
) -> CardEdit {
    let st = ui_state.style.clone();
    let r = &st.roles;
    let mut out = CardEdit::default();
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 8))
        .corner_radius(8)
        .fill(if selected {
            r.raised
        } else {
            Color32::TRANSPARENT
        })
        // One stroke width either way: the frame's size includes it, and selecting a card
        // must not move the rows under the pointer.
        .stroke(Stroke::new(1.5, if selected { r.accent } else { r.line }))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = st.sp(1);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let b = kit::icon_button(ui, &st, kit::Ic::Trash, false, true)
                        .on_hover_text("Remove this route");
                    ui_state.record(format!("{keys}remove:{route}"), b.rect);
                    out.remove = b.clicked();
                    let b = kit::icon_button(ui, &st, kit::Ic::Wave, false, true)
                        .on_hover_text("Step pattern and pass probability for this route");
                    ui_state.record(format!("{keys}pattern:{route}"), b.rect);
                    out.pattern = b.clicked();
                    let b = kit::icon_button(ui, &st, kit::Ic::Bypass, bypass, true)
                        .on_hover_text("Bypass: the route stays but moves nothing");
                    ui_state.record(format!("{keys}bypass:{route}"), b.rect);
                    if b.clicked() {
                        out.bypass = Some(!bypass);
                    }
                    let b = kit::icon_button(ui, &st, kit::Ic::Invert, amount < 0.0, true)
                        .on_hover_text("Invert the depth");
                    ui_state.record(format!("{keys}invert:{route}"), b.rect);
                    out.invert = b.clicked();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let c = source_chip(ui, &st, label, dot);
                        ui_state.record(format!("{keys}row:{route}"), c.rect);
                        out.select = c.clicked();
                    });
                });
            });
            if let Some(n) = note {
                kit::label(ui, &st, Role::Caption, kit::Tone::Text2, n);
            }
            let mut pct = (amount * 100.0) as f64;
            let readout = format!("{pct:+.1} %");
            let col = if bypass { r.text3 } else { r.cv };
            let resp =
                kit::slider_bipolar(ui, &st, &mut pct, -100.0..=100.0, Some(0.5), &readout, col);
            ui_state.record(format!("{keys}amount:{route}"), resp.rect);
            // The 0.5 % snap also moves an amount set elsewhere (the knob's ring): only a
            // press or an arrow key on the slider is an edit.
            let touched = resp.is_pointer_button_down_on()
                || resp.clicked()
                || (resp.has_focus()
                    && ui.input(|i| {
                        i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowRight)
                    }));
            if resp.changed() && touched {
                let continuing = resp.dragged() && !resp.drag_started();
                out.amount = Some((pct as f32 / 100.0, !continuing));
            }
        });
    out
}

/// A functional cable's mark: three small bars at `at` on a small backing plate, so a patterned
/// or probabilistic cable reads differently from a plain one, resting or lit. Presentation is
/// a placeholder for the design effort.
pub(crate) fn functional_mark(
    at: Pos2,
    zoom: f32,
    color: Color32,
    backing: Color32,
) -> Vec<egui::Shape> {
    let u = 2.0 * zoom.clamp(0.6, 1.5);
    let mut shapes = vec![egui::Shape::rect_filled(
        Rect::from_min_max(
            Pos2::new(at.x - u * 2.6, at.y - u * 3.8),
            Pos2::new(at.x + u * 2.6, at.y + u * 0.8),
        ),
        u,
        backing,
    )];
    for (i, h) in [2.0, 1.0, 3.0].into_iter().enumerate() {
        let x = at.x + (i as f32 - 1.0) * u * 1.6;
        shapes.push(egui::Shape::rect_filled(
            Rect::from_min_max(
                Pos2::new(x - u * 0.5, at.y - h * u),
                Pos2::new(x + u * 0.5, at.y),
            ),
            0.0,
            color,
        ));
    }
    shapes
}

/// Whether `c` has a node in the engine: a pattern or a pass probability below 100 %.
pub(crate) fn is_functional(c: &kabl_core::CableState) -> bool {
    kabl_cables::is_functional(&c.params)
}

/// What a cable's own parameter is called next to its value.
pub(crate) fn cable_param_label(param: &str) -> &'static str {
    match param {
        "prob" => "Chance",
        "morph" => "Morph",
        "amount" => "Depth",
        _ => "Glide",
    }
}

/// One route into a cable parameter: source, amount, invert, bypass, pattern and remove, with
/// the same widgets and amount range as a route into a module knob. `target` also names which
/// cable and parameter it moves (the drawer's list). Every edit is an ordinary cable param edit.
fn cable_route_row(
    ui: &mut egui::Ui,
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    route: CableId,
    target: bool,
    remove: &mut Option<CableId>,
) {
    let Some(c) = editor.state().cables.get(&route).cloned() else {
        return;
    };
    let PortRef::CableParam { cable, param } = &c.to else {
        return;
    };
    let PortRef::Module { id, port } = &c.from else {
        return;
    };
    let amount = c
        .params
        .get("amount")
        .copied()
        .unwrap_or(kabl_engine::compile::DEFAULT_ROUTE_AMOUNT);
    let bypass = c.params.get("bypass").is_some_and(|&b| b >= 0.5);
    let label = source_label(editor.state(), *id, port);
    let dot = if bypass {
        BYPASS_GREY
    } else {
        cable_color(&ui_state.style, route)
    };
    let note = target.then(|| format!("moves {} of cable #{cable}", cable_param_label(param)));
    let e = route_card(
        ui, ui_state, "croute-", route, &label, dot, amount, bypass, false, note,
    );
    e.apply(editor, ui_state, route, amount, remove);
}

/// The sources that move parameter `param` of cable `cable`: one row each, and a chooser that
/// adds an output of any module as another. A wire cannot be dropped on a wire, so this is the
/// way to route into a cable.
pub(crate) fn cable_param_routes(
    ui: &mut egui::Ui,
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    cable: CableId,
    param: &str,
) {
    let routes: Vec<CableId> = editor
        .state()
        .cables
        .iter()
        .filter(|(_, c)| matches!(&c.to, PortRef::CableParam { cable: t, param: p } if *t == cable && p == param))
        .map(|(&id, _)| id)
        .collect();
    let mut remove = None;
    let st = ui_state.style.clone();
    let mut add = None;
    let chips: Vec<(CableId, String)> = routes
        .iter()
        .filter_map(|&r| {
            let c = editor.state().cables.get(&r)?;
            let PortRef::Module { id, port } = &c.from else {
                return None;
            };
            Some((r, source_label(editor.state(), *id, port)))
        })
        .collect();
    let state = editor.state();
    let outputs: Vec<(String, PortRef)> = state
        .modules
        .iter()
        .filter_map(|(&id, m)| Some((id, registry::info_for(&m.kind)?)))
        .flat_map(|(id, info)| {
            info.ports
                .iter()
                .filter(|p| p.direction == PortDirection::Output)
                .map(move |p| {
                    (
                        id,
                        PortRef::Module {
                            id,
                            port: p.name.to_string(),
                        },
                    )
                })
        })
        .map(|(id, r)| {
            let PortRef::Module { port, .. } = &r else {
                unreachable!()
            };
            (source_label(state, id, port), r)
        })
        .collect();
    // G4: "Moved by nothing" (or the routes below) and a ghost "+ Source" menu at the right.
    let resp = ui
        .horizontal(|ui| {
            kit::label(ui, &st, Role::Label, kit::Tone::Text2, "Moved by");
            if routes.is_empty() {
                kit::label(ui, &st, Role::Label, kit::Tone::Text2, "nothing");
            }
            // One chip per source (cv dot, name); a tap shows its depth, invert and bypass.
            for &(route, ref name) in &chips {
                let font = st.font(Role::Label);
                let g = ui
                    .painter()
                    .layout_no_wrap(name.clone(), font, st.roles.text);
                let (r, resp) = ui
                    .allocate_exact_size(egui::vec2(g.size().x + 30.0, 24.0), egui::Sense::click());
                let open = ui.data(|d| d.get_temp::<bool>(egui::Id::new(("croute-open", route))));
                let fill = if open.unwrap_or(false) || resp.hovered() {
                    st.roles.raised
                } else if st.dark {
                    st.roles.inset
                } else {
                    st.roles.surface
                };
                ui.painter().rect(
                    r,
                    12.0,
                    fill,
                    egui::Stroke::new(1.0, st.roles.line),
                    egui::StrokeKind::Inside,
                );
                ui.painter().circle_filled(
                    egui::pos2(r.left() + 12.0, r.center().y),
                    3.5,
                    st.roles.cv,
                );
                ui.painter().galley(
                    egui::pos2(r.left() + 21.0, r.center().y - g.size().y / 2.0),
                    g,
                    st.roles.text,
                );
                ui_state.record(format!("croute-chip:{route}"), r);
                if resp.clicked() {
                    let id = egui::Id::new(("croute-open", route));
                    ui.data_mut(|d| d.insert_temp(id, !open.unwrap_or(false)));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let resp = ui
                    .add(
                        kit::Button::new(&st, "Source")
                            .icon(kit::Ic::Plus)
                            .ghost()
                            .small(),
                    )
                    .on_hover_text(format!("Route a signal into {}", cable_param_label(param)));
                egui::Popup::menu(&resp)
                    .frame(kit::popover_frame(&st))
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .width(240.0)
                    .show(|ui| {
                        egui::ScrollArea::vertical()
                            .max_height(320.0)
                            .show(ui, |ui| {
                                for (label, from) in &outputs {
                                    let r = kit::menu_item(ui, &st, label, false);
                                    if let PortRef::Module { id, port } = from {
                                        ui_state.record(
                                            format!("croute-source:{cable}:{param}:{id}.{port}"),
                                            r.rect,
                                        );
                                    }
                                    if r.clicked() {
                                        add = Some(from.clone());
                                        ui.close();
                                    }
                                }
                            });
                    });
                resp
            })
            .inner
        })
        .inner;
    ui_state.record(format!("croute-add:{cable}:{param}"), resp.rect);
    for route in routes {
        let open = ui.data(|d| d.get_temp::<bool>(egui::Id::new(("croute-open", route))));
        if open.unwrap_or(false) {
            cable_route_row(ui, editor, ui_state, route, false, &mut remove);
        }
    }
    if let Some(from) = add {
        // A new source opens its depth row, to set how far it moves the parameter.
        if let Some(route) = editor.connect_cable_route(from, cable, param) {
            ui.data_mut(|d| d.insert_temp(egui::Id::new(("croute-open", route)), true));
        }
    }
    if let Some(route) = remove {
        editor.disconnect(route);
    }
}

/// Every route into a cable parameter, listed in the routing drawer with the routes into
/// knobs. Hidden when there are none.
pub(crate) fn cable_routes(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui) {
    let routes: Vec<CableId> = editor
        .state()
        .cables
        .iter()
        .filter(|(_, c)| matches!(c.to, PortRef::CableParam { .. }))
        .map(|(&id, _)| id)
        .collect();
    if routes.is_empty() {
        return;
    }
    let st = ui_state.style.clone();
    kit::rule(ui, &st);
    kit::section(ui, &st, "Routes into cables");
    let mut remove = None;
    for route in routes {
        cable_route_row(ui, editor, ui_state, route, true, &mut remove);
    }
    if let Some(route) = remove {
        editor.disconnect(route);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oscillator_restart_reads_aligned_and_spread_in_its_help_too() {
        let labels = step_labels("osc.va", "restart").unwrap();
        assert_eq!(labels, ["ALIGNED", "SPREAD"]);
        let help = crate::help::param_help("osc.va", "restart").unwrap();
        assert!(labels.iter().all(|l| help.contains(l)), "{help}");
        assert!(!help.contains(['0', '1']), "{help}");
    }

    /// A route whose amount a source moves shows the whole span the knob can reach.
    #[test]
    fn depth_routes_widen_the_span_a_route_can_reach() {
        let mk = |depth: Vec<DepthView>| RouteView {
            cable: 1,
            from_id: 1,
            from_port: "out".into(),
            amount: 0.0,
            bypass: false,
            src: (-1.0, 1.0),
            depth,
        };
        let d = |bypass| DepthView {
            cable: 2,
            from_id: 2,
            from_port: "m1".into(),
            amount: 0.5,
            bypass,
            src: (0.0, 1.0),
        };
        assert_eq!(combined_span(&[mk(vec![])], 0.5), (0.5, 0.5));
        assert_eq!(combined_span(&[mk(vec![d(false)])], 0.5), (0.0, 1.0));
        assert_eq!(combined_span(&[mk(vec![d(true)])], 0.5), (0.5, 0.5));
        assert_eq!(route_span(&mk(vec![d(false)]), 0.5), (0.0, 1.0));
    }

    /// The label shows the semitone the sequencer plays (it rounds), never "-0 st".
    #[test]
    fn collapsed_lanes_stay_inside_the_knobs_ring_band() {
        for r in [10.0, 18.0, 30.0] {
            for k in 0..8 {
                // Collapsed: inside the ring band, so a neighbouring knob is never covered.
                assert!(lane_radius(r, k, 0.0) <= r + RING_OUTER, "r {r} lane {k}");
                // Open: outside it, a lane gap apart.
                assert!(lane_radius(r, k, 1.0) > r + RING_OUTER);
                assert!(lane_radius(r, k, 0.5) < lane_radius(r, k, 1.0));
            }
        }
    }

    #[test]
    fn every_drum_kind_has_a_short_name() {
        let drums: Vec<_> = kabl_modules::registry::KNOWN_KINDS
            .iter()
            .filter(|k| k.starts_with("drum."))
            .collect();
        assert!(drums.len() >= 6, "only {} drum kinds", drums.len());
        for kind in drums {
            assert!(table_name(kind).is_some(), "{kind} has no short name");
        }
    }

    #[test]
    fn pitch_labels_match_the_played_semitone() {
        let p = kabl_modules::registry::info_for("seq").unwrap().params[0];
        for (v, want) in [
            (-0.4, "+0 st"),
            (0.4, "+0 st"),
            (6.6, "+7 st"),
            (-6.5, "-7 st"),
        ] {
            assert_eq!(fmt_value(&p, v), want);
            assert_eq!(fmt_value(&p, v), format!("{:+} st", v.round() + 0.0));
        }
    }
}
