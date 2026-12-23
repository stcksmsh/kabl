//! Live displays on module faces: oscillator cycle, filter response, envelope curve, LFO shape.
//! Each is drawn from the module's own parameters (so it is right with audio off) and, when the
//! engine's face taps report the module (`kabl_engine::facetap`), from what the module is doing:
//! the real cycle, the modulated cutoff, the stage the envelope is in, the LFO's phase.
//!
//! Every colour and shape comes from the theme through `kit::face`; what the picture shows
//! (axes, curves) is display behaviour and not themable.

use std::collections::HashMap;

use egui::{pos2, Pos2, Rect, Stroke};
use kabl_core::{ModuleId, PatchState, PortRef};
use kabl_engine::facetap::{FaceTarget, FaceTargets, MAX_FACE_TAPS};
use kabl_engine::patch_engine::Command;
use kabl_modules::module::Push;
use kabl_modules::{registry, ModuleInfo, ModuleView, PortDirection};

use crate::fx_displays;
use crate::kit::face;
use crate::routing;
use crate::style::{alpha, Style};
use crate::Xf;

/// What the engine's face taps last reported for one output of one module.
#[derive(Clone, Copy, Debug)]
pub struct LiveTap {
    /// The newest sample, and the extremes over the report window.
    pub last: f32,
    pub min: f32,
    pub max: f32,
    pub view: ModuleView,
    /// UI time the report arrived.
    pub at: f64,
}

impl LiveTap {
    /// The largest magnitude over the report window.
    pub fn peak(&self) -> f32 {
        self.last.abs().max(self.min.abs()).max(self.max.abs())
    }
}

/// A meter's peak hold: the highest recent peak, held for [`HOLD_SECS`], then falling at
/// [`FALL_DB_PER_S`].
#[derive(Clone, Copy, Debug)]
struct Hold {
    peak: f32,
    at: f64,
}

/// How long a peak is held before it starts to fall.
pub const HOLD_SECS: f64 = 1.0;
/// The fall of a released peak hold, in dB per second.
pub const FALL_DB_PER_S: f64 = 20.0;

impl Hold {
    fn level(&self, now: f64) -> f32 {
        let after = (now - self.at - HOLD_SECS).max(0.0);
        self.peak * 10f32.powf(-(FALL_DB_PER_S * after / 20.0) as f32)
    }
}

/// Face-tap reports by (module, output port index).
#[derive(Default)]
pub struct Live {
    pub taps: HashMap<(ModuleId, u8), LiveTap>,
    holds: HashMap<(ModuleId, u8), Hold>,
    /// The final output's peak levels (left, right), linear: the status-bar meter's source.
    pub master: [f32; 2],
}

/// The face-tap targets this frame's drawing asked for, and what was last sent.
#[derive(Default)]
pub struct Wants {
    asked: Vec<(u8, FaceTarget)>,
    sent: Option<(Vec<FaceTarget>, f64)>,
    token: u64,
    /// A display or knob wants its tap: the faces repaint while audio runs.
    pub active: bool,
    /// The taps a face (not only a cable) wants, as (module, output index).
    face_taps: Vec<(ModuleId, u8)>,
    /// Some tap is for a cable only: the cables decide whether frames are needed.
    pub cables: bool,
}

/// Priority of a requested tap, first to last (handover 5.1): the cables of the hovered or
/// selected module, the face displays and knobs, cables into Output, the other visible cables.
pub mod rank {
    pub const HOT: u8 = 0;
    pub const FACE: u8 = 1;
    pub const OUTPUT: u8 = 2;
    pub const VISIBLE: u8 = 3;
}

/// Re-send an unchanged set this often, in case the queue dropped the command.
const RESEND_SECS: f64 = 2.0;

impl Wants {
    /// Some tap a face reads, or the master meter, is above [`crate::cable_life::QUIET`]: the
    /// faces have something to animate. Silence (an Output's meter at rest) does not.
    pub fn signal(&self, live: &Live, now: f64) -> bool {
        let q = crate::cable_life::QUIET;
        live.master.iter().any(|&m| m >= q)
            || self.face_taps.iter().any(|&(m, p)| {
                // A meter's peak hold still falls for a while after the signal stops.
                live.tap(m, p, now).is_some_and(|t| t.peak() >= q) || live.held(m, p, now) >= q
            })
    }

    /// The last frame showed a Shape's line, with audio on.
    pub fn shape(&self) -> bool {
        (self.sent.iter().flat_map(|(w, _)| w)).any(|t| t.kind == "shape" && t.view)
    }

    /// A visible module's own display reads its output 0 and view; the compressor's reads `gr`
    /// (output 2), since the engine reads one output of each module instance.
    pub fn display(&mut self, id: ModuleId, kind: &'static str) {
        self.asked.push((
            rank::FACE,
            FaceTarget {
                module: id,
                port: if kind == "compressor" { 2 } else { 0 },
                kind,
                view: true,
            },
        ));
    }

    /// What a display reads besides its own output: the comb's pitch cable.
    pub fn feeds(&mut self, state: &PatchState, id: ModuleId, kind: &'static str) {
        // The comb reads its pitch cable, the mixer its four channel inputs.
        let wanted = |tp: &str| match kind {
            "filter.comb" => tp == "pitch",
            "mixer" => tp.starts_with("in"),
            _ => false,
        };
        for c in state.cables.values() {
            if let (PortRef::Module { id: f, port }, PortRef::Module { id: t, port: tp }) =
                (&c.from, &c.to)
            {
                if *t == id && wanted(tp) {
                    self.source(state, *f, port);
                }
            }
        }
    }

    /// A visible knob's route source.
    pub fn source(&mut self, state: &PatchState, id: ModuleId, port: &str) {
        self.source_ranked(state, id, port, rank::FACE);
    }

    /// An output read for a cable's glow, at priority `rank` (see [`rank`]).
    pub fn source_ranked(&mut self, state: &PatchState, id: ModuleId, port: &str, rank: u8) {
        let Some((index, _, kind)) = output_of(state, id, port) else {
            return;
        };
        self.asked.push((
            rank,
            FaceTarget {
                module: id,
                port: index,
                kind,
                view: false,
            },
        ));
    }

    /// End of frame: the command that changes what the engine reads, if any. Nothing is read
    /// while audio is off or nothing with a display is on screen, and no line of a Shape too small
    /// at `zoom` to draw one.
    pub fn frame(&mut self, audio: bool, zoom: f32, now: f64) -> Option<Command> {
        let mut want: Vec<FaceTarget> = Vec::new();
        // Per wanted tap: a face wants it, not only a cable.
        let mut face: Vec<bool> = Vec::new();
        let mut asked = std::mem::take(&mut self.asked);
        for (_, t) in asked.iter_mut().filter(|(_, t)| t.kind == "shape") {
            t.view &= detail(zoom) != Detail::Frame;
        }
        asked.sort_by_key(|(r, t)| (*r, !t.view));
        for (r, t) in asked {
            let is_face = r == rank::FACE;
            if let Some(i) = want
                .iter()
                .position(|w| w.module == t.module && w.port == t.port)
            {
                want[i].view |= t.view;
                face[i] |= is_face;
            } else if want.len() < MAX_FACE_TAPS {
                want.push(t);
                face.push(is_face);
            }
        }
        if !audio {
            want.clear();
            face.clear();
        }
        self.active = face.iter().any(|&f| f);
        self.face_taps = want
            .iter()
            .zip(&face)
            .filter(|(_, &f)| f)
            .map(|(t, _)| (t.module, t.port))
            .collect();
        self.cables = !want.is_empty() && !self.active;
        let before = self.sent.as_ref().map_or(&[][..], |(w, _)| w.as_slice());
        let changed = before != want.as_slice();
        let stale = self
            .sent
            .as_ref()
            .is_some_and(|(w, at)| !w.is_empty() && now - at > RESEND_SECS);
        if !changed && !stale {
            return None;
        }
        if changed {
            self.token += 1;
        }
        let cmd = Command::Faces((!want.is_empty()).then(|| FaceTargets::new(self.token, &want)));
        self.sent = Some((want, now));
        Some(cmd)
    }
}

/// Output port `port` of module `id`: its index among the module's outputs, its type and the
/// module's kind.
pub fn output_of(
    state: &PatchState,
    id: ModuleId,
    port: &str,
) -> Option<(u8, kabl_modules::PortType, &'static str)> {
    let info = registry::info_for(&state.modules.get(&id)?.kind)?;
    let (index, p) = info
        .ports
        .iter()
        .filter(|p| p.direction == PortDirection::Output)
        .enumerate()
        .find(|(_, p)| p.name == port)?;
    Some((index as u8, p.port_type, info.kind))
}

/// Reports older than this are not drawn as live.
const STALE_SECS: f64 = 0.6;

impl Live {
    /// Takes one face-tap report.
    pub fn accept(&mut self, r: &kabl_engine::facetap::FaceReport, now: f64) {
        for e in &r.entries[..r.n as usize] {
            if !e.found {
                self.taps.remove(&(e.module, e.port));
                self.holds.remove(&(e.module, e.port));
                continue;
            }
            let view = ModuleView {
                valid: e.view_valid,
                position: e.position,
                cycle: e.cycle_f32(),
            };
            self.set_tap(
                e.module,
                e.port,
                LiveTap {
                    last: e.last,
                    min: e.min,
                    max: e.max,
                    view,
                    at: now,
                },
            );
        }
    }

    /// Stores one tap's report (taken at `tap.at`) and updates its peak hold. `accept` calls
    /// this for each entry; the capture tools call it with driven values.
    pub fn set_tap(&mut self, id: ModuleId, port: u8, tap: LiveTap) {
        let h = self.holds.entry((id, port)).or_insert(Hold {
            peak: 0.0,
            at: tap.at,
        });
        if tap.peak() >= h.level(tap.at) {
            *h = Hold {
                peak: tap.peak(),
                at: tap.at,
            };
        }
        self.taps.insert((id, port), tap);
    }

    /// The held peak of tap `(id, port)` now, linear; 0 once it has fallen away.
    pub fn held(&self, id: ModuleId, port: u8, now: f64) -> f32 {
        self.holds.get(&(id, port)).map_or(0.0, |h| h.level(now))
    }

    pub fn tap(&self, id: ModuleId, port: u8, now: f64) -> Option<&LiveTap> {
        self.taps
            .get(&(id, port))
            .filter(|t| now - t.at < STALE_SECS)
    }

    /// The live value of output `port` of module `id` (by name) in units of its port type's full
    /// scale, or `None` while it is not reported.
    pub fn source_unit(
        &self,
        state: &PatchState,
        id: ModuleId,
        port: &str,
        now: f64,
    ) -> Option<f32> {
        self.source_value(state, id, port, now)
            .map(|(last, full)| last / full)
    }

    /// The newest sample of output `port` of module `id` and its port type's full scale.
    pub fn source_value(
        &self,
        state: &PatchState,
        id: ModuleId,
        port: &str,
        now: f64,
    ) -> Option<(f32, f32)> {
        let info = registry::info_for(&state.modules.get(&id)?.kind)?;
        let (index, p) = info
            .ports
            .iter()
            .filter(|p| p.direction == PortDirection::Output)
            .enumerate()
            .find(|(_, p)| p.name == port)?;
        let (lo, hi) = p.port_type.nominal_range();
        let full = lo.abs().max(hi.abs());
        Some((self.tap(id, index as u8, now)?.last, full))
    }
}

/// The modulated knob travel of `(id, param)` now: the base plus every active route's amount
/// times its source's live value. `None` when no route has a live source.
pub fn modulated_norm(
    live: &Live,
    state: &PatchState,
    routes: &[routing::RouteView],
    base_n: f32,
    now: f64,
) -> Option<f32> {
    let mut n = base_n;
    let mut any = false;
    for rt in routes.iter().filter(|r| !r.bypass) {
        if let Some(u) = live.source_unit(state, rt.from_id, &rt.from_port, now) {
            n += rt.amount * u;
            any = true;
        }
    }
    any.then_some(n.clamp(0.0, 1.0))
}

/// How much of a display survives at this zoom.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Detail {
    /// Frame only: the face is too small for a picture to read.
    Frame,
    /// A plain trace, no glow, fill or playhead.
    Trace,
    Full,
}

fn detail(z: f32) -> Detail {
    if z < 0.45 {
        Detail::Frame
    } else if z < 0.7 {
        Detail::Trace
    } else {
        Detail::Full
    }
}

/// The module a display shows, on its own face or on a composite face.
pub(crate) struct Shown {
    pub id: ModuleId,
    pub info: &'static ModuleInfo,
}

/// Whether modules of `kind` have a display for [`draw`] to draw.
pub(crate) fn has_display(kind: &str) -> bool {
    matches!(
        kind,
        "osc.va"
            | "osc.wt"
            | "osc.fm"
            | "osc.fm6"
            | "shape"
            | "filter.svf"
            | "filter.ladder"
            | "env.adsr"
            | "lfo"
    ) || fx_displays::has_display(kind)
}

/// The module's parameter `name` as the compiler reads it: stored value or default.
pub(crate) fn param(state: &PatchState, m: &Shown, name: &str) -> f32 {
    m.info
        .params
        .iter()
        .find(|q| q.name == name)
        .map_or(0.0, |q| routing::base_value(state, m.id, q))
}

/// Where a display of `r` (on screen) draws its trace.
fn inner(r: Rect, z: f32) -> Rect {
    r.shrink((5.0 * z).max(3.0))
}

/// Where a hand can hold the line in a display of `r` (world units): where it is drawn, once the
/// face is large enough to show it in full.
pub(crate) fn line_rect(xf: Xf, r: Rect) -> Option<Rect> {
    (detail(xf.zoom) == Detail::Full).then(|| inner(xf.r(r), xf.zoom))
}

/// Draws the display of module `id` of `info` in `r` (world units).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    state: &PatchState,
    st: &Style,
    live: &Live,
    now: f64,
    painter: &egui::Painter,
    xf: Xf,
    id: ModuleId,
    info: &'static ModuleInfo,
    r: Rect,
    face: egui::Color32,
) {
    let m = &Shown { id, info };
    let z = xf.zoom;
    let r = xf.r(r);
    face::display_frame(painter, st, r, face, z);
    let d = detail(z);
    if d == Detail::Frame {
        return;
    }
    let inner = inner(r, z);
    match m.info.kind {
        "osc.va" => osc_va(state, st, live, now, painter, m, inner, z, d),
        "osc.wt" | "osc.fm" | "osc.fm6" | "shape" => {
            scope(state, st, live, now, painter, m, inner, z, d)
        }
        "filter.svf" | "filter.ladder" => filter(state, st, live, now, painter, m, inner, z, d),
        "env.adsr" => envelope(state, st, live, now, painter, m, inner, z, d),
        "lfo" => lfo(state, st, live, now, painter, m, inner, z, d),
        _ => fx_displays::draw(state, st, live, now, painter, m, inner, z, d),
    }
}

/// A plotted function of `x` in 0..1 giving `y` in -1..1, across `r`.
pub(crate) fn plot(r: Rect, n: usize, f: impl Fn(f32) -> f32) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let x = i as f32 / n as f32;
            pos2(
                r.left() + r.width() * x,
                r.center().y - r.height() * 0.5 * f(x).clamp(-1.0, 1.0),
            )
        })
        .collect()
}

pub(crate) fn paint(
    p: &egui::Painter,
    st: &Style,
    pts: Vec<Pos2>,
    z: f32,
    d: Detail,
    base: Option<f32>,
) {
    if d == Detail::Full {
        face::trace(p, st, pts, z, base);
    } else {
        p.add(egui::Shape::line(
            pts,
            Stroke::new(1.4, face::trace_color(st)),
        ));
    }
}

/// One period of a plain waveform: 0 sine, 1 triangle, 2 saw, 3 square with pulse width `pw`.
pub(crate) fn wave(kind: i32, pw: f32, x: f32) -> f32 {
    match kind {
        0 => (std::f32::consts::TAU * x).sin(),
        1 => 1.0 - 4.0 * ((x + 0.25).fract() - 0.5).abs(),
        2 => 2.0 * x - 1.0,
        _ => {
            if x < pw {
                1.0
            } else {
                -1.0
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn osc_va(
    state: &PatchState,
    st: &Style,
    live: &Live,
    now: f64,
    p: &egui::Painter,
    m: &Shown,
    r: Rect,
    z: f32,
    d: Detail,
) {
    let tap = live.tap(m.id, 0, now).filter(|t| t.view.valid);
    let pts = match tap {
        Some(t) => cycle_points(&t.view.cycle, r),
        None => {
            let kind = param(state, m, "waveform").round() as i32;
            let pw = param(state, m, "pw") / 100.0;
            // Two cycles read as a waveform (G1b target), one ramp does not.
            plot(r, 192, |x| wave(kind, pw, (x * 2.0).fract()))
        }
    };
    paint(p, st, pts, z, d, None);
}

fn cycle_points(c: &[f32], r: Rect) -> Vec<Pos2> {
    let n = c.len() - 1;
    c.iter()
        .enumerate()
        .map(|(i, &y)| {
            pos2(
                r.left() + r.width() * i as f32 / n as f32,
                r.center().y - r.height() * 0.5 * y.clamp(-1.0, 1.0),
            )
        })
        .collect()
}

/// The line of Shape `id` as last reported, drawn across `r`; at rest without a report. It is
/// closed: its first point comes again at the right edge, so both ends meet.
pub(crate) fn shape_points(live: &Live, id: ModuleId, now: f64, r: Rect) -> Vec<Pos2> {
    match live.tap(id, 0, now).filter(|t| t.view.valid) {
        Some(t) => cycle_points(&[&t.view.cycle[..], &t.view.cycle[..1]].concat(), r),
        None => plot(r, 2, |_| 0.0),
    }
}

/// Where `p`, or the point of `r` nearest to it, is on a line drawn in `r`: `cycle_points` the
/// other way round.
pub(crate) fn push_at(p: Pos2, r: Rect) -> Push {
    let p = r.clamp(p);
    Push {
        place: (p.x - r.left()) / r.width(),
        height: (r.center().y - p.y) / (r.height() * 0.5),
    }
}

/// The resulting cycle of a table or FM oscillator, with the table position under it, or the line
/// of a Shape.
#[allow(clippy::too_many_arguments)]
fn scope(
    state: &PatchState,
    st: &Style,
    live: &Live,
    now: f64,
    p: &egui::Painter,
    m: &Shown,
    r: Rect,
    z: f32,
    d: Detail,
) {
    let wt = m.info.kind == "osc.wt";
    let tap = live.tap(m.id, 0, now).filter(|t| t.view.valid);
    let body = if wt {
        Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - (6.0 * z).max(4.0)))
    } else {
        r
    };
    let pts = match tap {
        _ if m.info.kind == "shape" => shape_points(live, m.id, now, body),
        Some(t) => cycle_points(&t.view.cycle, body),
        None => plot(body, 2, |_| 0.0),
    };
    paint(p, st, pts, z, d, None);
    if wt {
        let bar = Rect::from_min_max(pos2(r.left(), r.bottom() - (3.0 * z).max(2.0)), r.max);
        p.rect_filled(bar, 1.5, alpha(st.roles.disp_grid, 220));
        let pos = tap.map_or_else(|| param(state, m, "position"), |t| t.view.position);
        let pos = pos.clamp(0.0, 1.0);
        let x = bar.left() + bar.width() * pos;
        p.rect_filled(
            Rect::from_min_max(pos2(bar.left(), bar.top()), pos2(x, bar.bottom())),
            1.5,
            alpha(face::trace_color(st), 150),
        );
        p.circle_filled(
            pos2(x, bar.center().y),
            (3.0 * z).max(2.5),
            st.roles.disp_text,
        );
    }
}

/// |H| in dB of the filter at normalised frequency ratio `w = f / fc`.
fn svf_db(out: usize, w: f32, k: f32) -> f32 {
    // s = jw: LP 1/(1-w²+jkw), BP jw/(…), HP -w²/(…)
    let (re, im) = (1.0 - w * w, k * w);
    let den = (re * re + im * im).sqrt().max(1e-6);
    let num = match out {
        0 => 1.0,
        1 => w,
        3 => (1.0 - w * w).abs(),
        _ => w * w,
    };
    20.0 * (num / den).log10()
}

fn ladder_db(w: f32, k: f32) -> f32 {
    // 1 / ((1+jw)^4 + k)
    let (a, b) = (1.0f32, w);
    let sq = |(x, y): (f32, f32)| (x * x - y * y, 2.0 * x * y);
    let s2 = sq((a, b));
    let s4 = sq(s2);
    let (re, im) = (s4.0 + k, s4.1);
    -10.0 * (re * re + im * im).max(1e-12).log10()
}

#[allow(clippy::too_many_arguments)]
fn filter(
    state: &PatchState,
    st: &Style,
    live: &Live,
    now: f64,
    p: &egui::Painter,
    m: &Shown,
    r: Rect,
    z: f32,
    d: Detail,
) {
    let cutoff_p = m.info.params.iter().find(|q| q.name == "cutoff_hz");
    let res_p = m.info.params.iter().find(|q| q.name == "resonance");
    let (Some(cp), Some(rp)) = (cutoff_p, res_p) else {
        return;
    };
    let base = routing::base_value(state, m.id, cp);
    let res_base = routing::base_value(state, m.id, rp);
    let live_n = |q: &kabl_modules::ParamInfo, base: f32| {
        let routes = routing::routes_into(state, m.id, q.name);
        modulated_norm(live, state, &routes, q.to_norm(base), now).map(|n| q.from_norm(n))
    };
    let cutoff = live_n(cp, base).unwrap_or(base);
    let res = live_n(rp, res_base).unwrap_or(res_base);
    let (f_lo, f_hi) = (20.0f32, 20000.0f32);
    let fx = |f: f32| (f / f_lo).ln() / (f_hi / f_lo).ln();
    let ladder = m.info.kind == "filter.ladder";
    let ymap = |db: f32| ((db + 40.0) / 64.0 * 2.0 - 1.0).clamp(-1.0, 1.0);
    let sr = 48000.0f32;
    // The response of output `o` for a cutoff and resonance.
    let curve = |o: usize, cutoff: f32, res: f32| {
        let k = if ladder {
            4.4 * res.clamp(0.0, 1.0)
        } else {
            2.0 - 2.0 * res.clamp(0.0, 0.95)
        };
        let g = (std::f32::consts::PI * cutoff / sr).tan();
        plot(r, 80, |x| {
            let f = f_lo * (f_hi / f_lo).powf(x);
            let w = (std::f32::consts::PI * f / sr).tan() / g;
            ymap(if ladder {
                ladder_db(w, k)
            } else {
                svf_db(o, w, k)
            })
        })
    };
    // While modulation moves the response, the knob's own setting stays as a faint curve.
    let moved = (fx(cutoff) - fx(base)).abs() > 0.01 || (res - res_base).abs() > 0.02;
    let outs: &[usize] = if ladder { &[0] } else { &[0, 1, 2, 3] };
    let patched = |port: &str| {
        state
            .cables
            .values()
            .any(|c| matches!(&c.from, PortRef::Module { id, port: q } if *id == m.id && q == port))
    };
    for &o in outs {
        let port = ["lp", "bp", "hp", "notch"][o];
        let strong = ladder
            || patched(port)
            || (o == 0 && !["lp", "bp", "hp", "notch"].iter().any(|q| patched(q)));
        // One response, filled, for the selected output (G1b target).
        if !strong {
            continue;
        }
        if moved && d != Detail::Frame {
            p.add(egui::Shape::line(
                curve(o, base, res_base),
                Stroke::new(1.0, alpha(face::trace_color(st), 70)),
            ));
        }
        let pts = curve(o, cutoff, res);
        if strong {
            paint(p, st, pts, z, d, Some(r.bottom()));
        } else {
            p.add(egui::Shape::line(
                pts,
                Stroke::new(1.0, alpha(face::trace_color(st), 90)),
            ));
        }
    }
    let x = r.left() + r.width() * fx(cutoff).clamp(0.0, 1.0);
    p.line_segment(
        [pos2(x, r.top()), pos2(x, r.bottom())],
        Stroke::new(1.0, alpha(st.roles.disp_text, 90)),
    );
    if d == Detail::Full {
        let xb = r.left() + r.width() * fx(base).clamp(0.0, 1.0);
        if (xb - x).abs() > 1.5 {
            p.circle_stroke(
                pos2(xb, r.bottom() - 2.0 * z),
                (2.5 * z).max(2.0),
                Stroke::new(1.0, alpha(st.roles.disp_text, 160)),
            );
        }
        face::playhead(p, st, pos2(x, r.bottom() - 2.0 * z), z);
    }
}

#[allow(clippy::too_many_arguments)]
fn envelope(
    state: &PatchState,
    st: &Style,
    live: &Live,
    now: f64,
    p: &egui::Painter,
    m: &Shown,
    r: Rect,
    z: f32,
    d: Detail,
) {
    let (a, dec, s, rel) = (
        param(state, m, "attack_ms"),
        param(state, m, "decay_ms"),
        param(state, m, "sustain").clamp(0.0, 1.0),
        param(state, m, "release_ms"),
    );
    let wlog = |ms: f32| (1.0 + ms.max(0.1)).ln();
    let total = wlog(a) + wlog(dec) + wlog(rel) + 2.0;
    let sx = |x: f32| r.left() + r.width() * x / total;
    let sy = |y: f32| r.bottom() - r.height() * y;
    let (x1, x2) = (wlog(a), wlog(a) + wlog(dec));
    let x3 = x2 + 2.0;
    let pts = vec![
        pos2(sx(0.0), sy(0.0)),
        pos2(sx(x1), sy(1.0)),
        pos2(sx(x2), sy(s)),
        pos2(sx(x3), sy(s)),
        pos2(sx(total), sy(0.0)),
    ];
    paint(p, st, pts, z, d, Some(r.bottom()));
    if d != Detail::Full {
        return;
    }
    // At rest the marker sits at the start of the sustain (G1b target).
    let Some(t) = live.tap(m.id, 0, now).filter(|t| t.view.valid) else {
        let c = pos2(sx(x2 + 1.0), sy(s));
        p.line_segment(
            [pos2(c.x, r.top()), pos2(c.x, r.bottom())],
            Stroke::new(1.0, alpha(st.roles.disp_text, 70)),
        );
        face::playhead(p, st, c, z);
        return;
    };
    let level = t.last.clamp(0.0, 1.0);
    let at = match t.view.position.round() as i32 {
        1 => Some((x1 * level, level)),
        2 => Some((
            x1 + (x2 - x1) * ((1.0 - level) / (1.0 - s).max(0.01)).clamp(0.0, 1.0),
            level,
        )),
        3 => Some((x2 + 1.0, s)),
        4 => Some((
            x3 + (total - x3) * (1.0 - level / s.max(0.01)).clamp(0.0, 1.0),
            level,
        )),
        _ => None,
    };
    if let Some((x, y)) = at {
        let c = pos2(sx(x), sy(y));
        p.line_segment(
            [pos2(c.x, r.top()), pos2(c.x, r.bottom())],
            Stroke::new(1.0, alpha(st.roles.disp_text, 70)),
        );
        face::playhead(p, st, c, z);
    }
}

/// The LFO's sample-and-hold picture: eight held levels.
const STEPS: [f32; 8] = [0.3, -0.6, 0.8, -0.2, 0.55, -0.85, 0.1, 0.65];

/// The LFO's PUMP picture, unipolar like the shape (0 at the bottom of the plot): a fast rise,
/// a decay to the sustain while the gate (half the cycle) is high, then the release to 0.
fn pump(x: f32) -> f32 {
    let v = if x < 0.04 {
        x / 0.04
    } else if x < 0.5 {
        0.4 + 0.6 * (-(x - 0.04) / 0.08).exp()
    } else {
        0.4 * (-(x - 0.5) / 0.06).exp()
    };
    2.0 * v - 1.0
}

/// Whether `kind`'s `param` has a built-in icon glyph per option: the waveform selectors.
pub(crate) fn has_glyphs(kind: &str, param: &str) -> bool {
    matches!((kind, param), ("osc.va" | "lfo", "waveform"))
}

/// Waveform option `k`'s icon glyph (sine, triangle, saw, square, sample-and-hold steps, the
/// LFO's PUMP), one cycle across `r`.
pub(crate) fn glyph(p: &egui::Painter, r: Rect, k: usize, stroke: Stroke) {
    let pts = plot(r, 64, |x| match k {
        4 => STEPS[((x * 8.0) as usize).min(7)],
        5 => pump(x),
        _ => wave(k as i32, 0.5, x),
    });
    p.add(egui::Shape::line(pts, stroke));
}

#[allow(clippy::too_many_arguments)]
fn lfo(
    state: &PatchState,
    st: &Style,
    live: &Live,
    now: f64,
    p: &egui::Painter,
    m: &Shown,
    r: Rect,
    z: f32,
    d: Detail,
) {
    let kind = param(state, m, "waveform").round() as i32;
    // The module's own shapes: sine, triangle, saw, square; sample-and-hold as steps; PUMP as
    // its envelope.
    let f = |x: f32| match kind {
        1 => 1.0 - 4.0 * ((x + 0.25).fract() - 0.5).abs(),
        2 => 2.0 * x - 1.0,
        3 => {
            if x < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        4 => STEPS[((x * 8.0) as usize).min(7)],
        5 => pump(x),
        _ => (std::f32::consts::TAU * x).sin(),
    };
    paint(p, st, plot(r, 96, f), z, d, None);
    if d != Detail::Full {
        return;
    }
    if let Some(t) = live.tap(m.id, 0, now).filter(|t| t.view.valid) {
        let x = t.view.position.rem_euclid(1.0);
        // The dot rides the real output; the shape is the picture of one cycle.
        let y = if kind == 4 { t.last } else { f(x) };
        face::playhead(
            p,
            st,
            pos2(
                r.left() + r.width() * x,
                r.center().y - r.height() * 0.5 * y.clamp(-1.0, 1.0),
            ),
            z,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_tap_holds_the_loudest_peak_and_lets_a_quieter_one_fall_under_it() {
        let tap = |last: f32, at: f64| LiveTap {
            last,
            min: -last,
            max: last,
            view: Default::default(),
            at,
        };
        let mut live = Live::default();
        live.set_tap(7, 0, tap(0.8, 0.0));
        live.set_tap(7, 0, tap(0.2, 0.5));
        assert_eq!(
            live.held(7, 0, 0.5),
            0.8,
            "a quieter report leaves the hold"
        );
        live.set_tap(7, 0, tap(0.2, 3.0));
        assert!(
            (live.held(7, 0, 3.0) - 0.2).abs() < 1e-6,
            "the fallen hold yields to it"
        );
        assert_eq!(live.held(8, 0, 3.0), 0.0);
    }

    #[test]
    fn a_peak_hold_stays_for_a_second_then_falls_at_20_db_per_s() {
        let h = Hold {
            peak: 0.8,
            at: 10.0,
        };
        assert_eq!(h.level(10.0), 0.8);
        assert_eq!(h.level(10.0 + HOLD_SECS), 0.8);
        // One second after the hold ends: 20 dB down.
        assert!((h.level(12.0) - 0.08).abs() < 1e-4);
        assert!(h.level(20.0) < 1e-6);
    }

    /// The points of every line `draw` paints.
    fn lines(draw: impl FnOnce(&egui::Painter)) -> Vec<Vec<Pos2>> {
        let ctx = egui::Context::default();
        let mut draw = Some(draw);
        let out = ctx.run_ui(Default::default(), |ui| {
            let p = ui.ctx().layer_painter(egui::LayerId::background());
            (draw.take().unwrap())(&p);
        });
        out.shapes
            .into_iter()
            .filter_map(|c| match c.shape {
                egui::Shape::Path(p) => Some(p.points),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_lfo_pump_glyph_and_face_differ_from_sine_and_square() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(96.0, 40.0));
        let glyph_of = |k| lines(|p| glyph(p, r, k, Stroke::new(1.0, egui::Color32::WHITE)));
        let info = registry::info_for("lfo").unwrap();
        let face_of = |w: f32| {
            let mut state = PatchState::default();
            let mut m = kabl_core::ModuleState {
                kind: "lfo".into(),
                pos: Default::default(),
                params: Default::default(),
            };
            m.params.insert("waveform".into(), w);
            state.modules.insert(1, m);
            let shown = Shown { id: 1, info };
            let st = crate::style::line_solid_default(true);
            lines(|p| {
                lfo(
                    &state,
                    &st,
                    &Live::default(),
                    0.0,
                    p,
                    &shown,
                    r,
                    1.0,
                    Detail::Trace,
                )
            })
        };
        let differ = |a: &[Vec<Pos2>], b: &[Vec<Pos2>]| {
            a.len() != b.len()
                || a.iter().zip(b).any(|(a, b)| {
                    a.len() != b.len() || a.iter().zip(b).any(|(p, q)| (p.y - q.y).abs() > 1.0)
                })
        };
        let (pump, sine, square) = (glyph_of(5), glyph_of(0), glyph_of(3));
        assert!(!pump.is_empty());
        assert!(differ(&pump, &sine), "the PUMP glyph is not a sine");
        assert!(differ(&pump, &square), "the PUMP glyph is not a square");
        let (pump, sine, square) = (face_of(5.0), face_of(0.0), face_of(3.0));
        assert!(!pump.is_empty());
        assert!(differ(&pump, &sine), "the PUMP face is not a sine");
        assert!(differ(&pump, &square), "the PUMP face is not a square");
        // Unipolar and decaying: it peaks early, ends at its floor (the plot's bottom), and
        // sits between the two before the gate falls at half the cycle.
        let ys: Vec<f32> = pump[0].iter().map(|p| p.y).collect();
        let (top, bottom) = (r.top(), r.bottom());
        let peak = (0..ys.len())
            .min_by(|&i, &j| ys[i].total_cmp(&ys[j]))
            .unwrap();
        assert!(
            peak < ys.len() / 10 && ys[peak] < top + 2.0,
            "a fast rise to the top"
        );
        assert!((ys[ys.len() - 1] - bottom).abs() < 0.5, "released to 0");
        let held = ys[ys.len() * 2 / 5];
        assert!(held > top + 1.0 && held < bottom - 1.0, "the sustain");
    }

    /// A patch of one Shape, and the rectangle its face gives the line.
    fn shape() -> (PatchState, Rect) {
        let mut state = PatchState::default();
        let m = kabl_core::ModuleState {
            kind: "shape".into(),
            pos: Default::default(),
            params: Default::default(),
        };
        state.modules.insert(1, m);
        let rack = crate::rack::layout(&state, &Default::default());
        let placed = &rack.mods[0];
        let crate::rack::Decor::Display(r) = placed.decor else {
            panic!("the rack gives Shape no display: {:?}", placed.decor);
        };
        assert!(r.height() >= 128.0 && placed.face.contains_rect(r));
        for c in &placed.ctls {
            let knob = c.geo.bounds();
            assert!(!r.intersects(knob) && placed.face.contains_rect(knob));
            let clear = |j: &crate::rack::Jack| j.c.y - crate::rack::JACK_R > knob.bottom();
            assert!(placed.jacks.iter().all(clear), "a jack under the knob");
        }
        (state, r)
    }

    /// A height of 1 in a report.
    const ONE: f32 = i16::MAX as f32;

    /// What a report with `cycle` makes the display of module 1 paint, and where it may.
    fn painted(cycle: Option<[i16; 128]>, zoom: f32) -> (Vec<Vec<Pos2>>, Rect) {
        use kabl_engine::facetap::{FaceEntry, FaceReport};
        let (state, r) = shape();
        let entry = FaceEntry {
            module: 1,
            port: 0,
            found: true,
            last: 0.3,
            min: -0.9,
            max: 0.9,
            view_valid: cycle.is_some(),
            position: 0.0,
            cycle: cycle.unwrap_or([14_000; 128]),
        };
        let mut live = Live::default();
        let report = FaceReport {
            token: 1,
            generation: 1,
            end_sample: 0,
            n: 1,
            entries: [entry; kabl_engine::facetap::MAX_FACE_TAPS],
        };
        live.accept(&report, 1.0);
        let xf = Xf {
            origin: pos2(30.0, 20.0),
            zoom,
        };
        let st = crate::style::line_solid_default(true);
        let info = registry::info_for("shape").unwrap();
        let paint = |p: &egui::Painter| {
            draw(
                &state,
                &st,
                &live,
                1.1,
                p,
                xf,
                1,
                info,
                r,
                egui::Color32::GRAY,
            )
        };
        (lines(paint), xf.r(r))
    }

    #[test]
    fn a_shape_paints_the_line_it_reports() {
        // Neither symmetric nor centred, and its largest step is not at the ends.
        let cycle: [i16; 128] = std::array::from_fn(|i| {
            let x = std::f32::consts::TAU * i as f32 / 128.0;
            (18e3 * x.sin() + 7.7e3 * (3.0 * x + 1.0).sin() + 3.1e3 * (2.0 * x).cos()) as i16
        });
        let step = |i: usize| (f32::from(cycle[(i + 1) % 128]) - f32::from(cycle[i])).abs();
        let largest = (0..128).map(step).fold(0.0, f32::max) / ONE;
        for zoom in [0.6, 1.0, 1.7] {
            let (lines, r) = painted(Some(cycle), zoom);
            assert!(!lines.is_empty());
            for line in lines {
                assert_eq!(line.len(), 129, "every point, and the first again");
                assert!(line.iter().all(|&p| r.contains(p)));
                assert!(line.windows(2).all(|w| w[0].x < w[1].x), "out of order");
                assert_eq!(line[0].y, line[128].y, "the ends meet");
                // The face may leave a margin, but the height it uses is one scale for all.
                let unit = (line[128].x - line[0].x) / r.width();
                assert!(unit > 0.85, "the line fills the face: {unit}");
                let (hi, lo) = (0..128).fold((0, 0), |(hi, lo), i| {
                    let hi = if cycle[i] > cycle[hi] { i } else { hi };
                    (hi, if cycle[i] < cycle[lo] { i } else { lo })
                });
                let scale =
                    (line[lo].y - line[hi].y) / (f32::from(cycle[hi]) - f32::from(cycle[lo])) * ONE;
                assert!(scale > 0.4 * r.height(), "too flat: {scale}");
                for (i, p) in line.iter().enumerate() {
                    let y = r.center().y - scale * f32::from(cycle[i % 128]) / ONE;
                    assert!((p.y - y).abs() < 0.01, "point {i}: {} for {y}", p.y);
                }
                let jump = |w: &[Pos2]| (w[1].y - w[0].y).abs();
                let jump = line.windows(2).map(jump).fold(0.0, f32::max);
                assert!(jump <= largest * scale + 0.01, "{jump}");
            }
        }
    }

    #[test]
    fn a_hand_on_a_painted_point_holds_that_point() {
        let cycle: [i16; 128] = std::array::from_fn(|i| (i as i16 * 2 - 127) * 258);
        for zoom in [0.7, 1.0, 1.7] {
            let origin = pos2(30.0, 20.0);
            let line = line_rect(Xf { origin, zoom }, shape().1).unwrap();
            for painted in painted(Some(cycle), zoom).0 {
                for (i, &p) in painted.iter().enumerate() {
                    let push = push_at(p, line);
                    let height = f32::from(cycle[i % 128]) / ONE;
                    assert!((push.place - i as f32 / 128.0).abs() < 1e-3, "{i}");
                    assert!((push.height - height).abs() < 0.01, "{i}");
                }
            }
        }
    }

    #[test]
    fn the_lists_that_give_shape_its_face_agree() {
        // `painted` fails when the rack has no room for it.
        assert!(has_display("shape"), "nobody asks the engine for its line");
        assert!(!painted(None, 1.0).0.is_empty(), "nobody draws it");
        let st = crate::style::line_solid_default(true);
        assert!(std::ptr::eq(st.section_of("shape"), &st.sections.osc));
    }

    #[test]
    fn a_shape_without_a_line_paints_a_flat_one() {
        for zoom in [0.4, 0.6, 1.0] {
            let (lines, r) = painted(None, zoom);
            assert_eq!(lines.is_empty(), zoom < 0.45, "at zoom {zoom}");
            let ys = lines.iter().flatten().map(|p| p.y);
            assert!(ys.into_iter().all(|y| y == r.center().y), "at zoom {zoom}");
        }
        // The same frame with a line in it, and at every size of the face.
        assert!(painted(Some([14_000; 128]), 0.4).0.is_empty());
        assert!(!painted(Some([14_000; 128]), 0.6).0.is_empty());
    }
}
