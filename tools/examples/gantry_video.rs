//! The Gantry promo video (docs/promo/GANTRY-VIDEO.md): the factory piece Gantry played by its
//! own cue score through the engine, offline, and drawn with the real kabl UI (look B, dark,
//! 1920x1080, 60 frames a second of virtual time, so a slow software renderer gives the same
//! clip). The audio is the same engine run, rendered into a buffer: nothing is played.
//!
//! ```sh
//! PP_RUN=1 target/release/examples/presets_piece phrases SCORE.json
//! xvfb-run -a -s "-screen 0 1920x1080x24" target/release/examples/gantry_video \
//!   video docs/promo/gantry-video.json SCORE.json OUT.mp4 [--cut full|rough] [--bars A-B] \
//!   [--gain DB] [--stills DIR]
//! target/release/examples/gantry_video audio docs/promo/gantry-video.json SCORE.json OUT.wav
//! target/release/examples/gantry_video list docs/promo/gantry-video.json SCORE.json [--cut C]
//! ```
//!
//! `SCORE.json` is the cue score `presets_piece phrases` writes with `PP_RUN=1`: for the shot
//! list's slug, `secs` (the song end, where the clock stops), `hits` (`[t, note, velocity|0]`)
//! and `cues` (`[cc, t]`, cue n = cc - 39). It is played the way `render_until` plays the factory
//! clip: clocks stopped, the first cue at once, Run at 0.5 s, each later cue at its time with its
//! stored timing (so it lands on its bar), Stop at `secs`, then the tail.
//!
//! `video` draws the cut's shots for a bar window (default: the cut's own bars; `full` is the
//! whole song plus the tail). The engine always starts at bar 0 and runs undrawn up to the
//! window, so every frame is the state of the full song. It writes `OUT.mp4` (H.264 yuv420p,
//! AAC), `OUT.wav` (the window's audio, 48 kHz float, with the gain and the end-card fade) and
//! stills of the finished video just after each cut and in the middle of each caption.
//!
//! The audio is the song's own mix with one gain: the one that brings the whole song (`secs`
//! plus the tail, no fade) to -14 LUFS integrated, or less if the true peak would pass -1 dBTP
//! (measured with ffmpeg's loudnorm). A window measures the whole song in a separate undrawn
//! run first, unless `--gain` gives it, and reports whether that run's samples match the drawn
//! run's. Sound fades out only under the end card.
//!
//! Split shots (Rack | Perform, 960x1080 each) are two deterministic passes: the main pass
//! draws the Rack into the left half, a second engine run from bar 0 draws Perform into the
//! right half at the same frames, and ffmpeg overlays its right half on the main video during
//! the split shots. Both passes draw the same overlays (captions, cards), so they meet cleanly.
//!
//! A cut with a `film` (docs/promo/gantry-short.json) is a short: a camera flies over the rack
//! alone. The rack is drawn at twice the finished size, at the zoom the camera needs, seen in
//! perspective and scaled down, so the picture is never enlarged and the app's bars are outside
//! it. Its screen is twice the picture (`-screen 0 3840x3840x24`), `--font FILE` sets the font of
//! its caption and end card, and its gain is measured on its own window. `--at BARS` draws only
//! those bars, as stills, and lists the places a camera key can name.
//!
//! `audio` writes the whole song with its gain and prints the loudness before and after.
//! `list` prints the window, the shots and captions with their frames, and the patch counts.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command as Proc, Stdio};

use basedrop::Collector;
use eframe::egui;
use egui::{Align2, Color32, FontId, Pos2, Rect};
use kabl_core::{CompositeId, ModuleId, PatchState, PortRef};
use kabl_engine::facetap::{FaceTarget, FaceTargets, MAX_FACE_TAPS};
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::KeyEvent;
use kabl_engine::patch_engine::{Command, PatchEngine, Timing};
use kabl_engine::runtime::RuntimeTarget;
use kabl_modules::builtins::Transport;
use kabl_ui::cable_life::{CableLife, Intensity};
use kabl_ui::{cues, show, CableView, PatchEditor, UiState};
use serde::Deserialize;

const SR: f32 = 48000.0;
const FPS: usize = 60;
/// Samples per video frame.
const STEP: usize = SR as usize / FPS;
const W: u32 = 1920;
const H: u32 = 1080;
/// The end card's colours and box: the product's mark, as filled strokes of a 100 x 100 square.
const GROUND: Color32 = Color32::from_rgb(0x0A, 0x09, 0x12);
const ORANGE: Color32 = Color32::from_rgb(0xF2, 0xA3, 0x3A);
const BOX: [[f32; 4]; 5] = [
    [53.0, 9.0, 91.0, 19.0],
    [81.0, 9.0, 91.0, 91.0],
    [9.0, 81.0, 91.0, 91.0],
    [9.0, 9.0, 19.0, 91.0],
    [9.0, 9.0, 27.0, 19.0],
];
const WORDMARK: &str = "wordmark";
/// The clock's Run, seconds: bar 0 of the song.
const RUN_AT: f64 = 0.5;
const TARGET_LUFS: f64 = -14.0;
/// -1 dBTP, less a margin for loudnorm printing two decimals.
const CEILING_DBTP: f64 = -1.05;
/// Draws at a shot's first moment before it is recorded: the view's canvas settles, the camera
/// is placed on it, and the cables of a drawn frame are known.
const WARM: usize = 3;
/// Draws of the whole rack before a pass, to find where every module sits.
const PROBE: usize = 4;
/// The same for a film's shot: the rack settles whole first, then the camera's places are read
/// from it, and it is drawn `AIM` times as the camera sees it.
const FILM_WARM: usize = 6;
const AIM: usize = 3;
/// How far past the surface a film lays the app out: more than its bars are wide.
const BARS: f32 = 160.0;
/// Frames drawn before a still, for the cables to reach their light.
const LEAD: usize = 20;

// ---- the cue score ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
struct Score {
    /// The song end: the clock stops here.
    secs: f32,
    /// (seconds, note, velocity; 0 = off).
    hits: Vec<(f32, u8, u8)>,
    /// (seconds, cue n), in launch order.
    cues: Vec<(f32, usize)>,
}

fn parse_score(text: &str, slug: &str) -> Result<Score, String> {
    let all: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let p = all.get(slug).ok_or(format!("no {slug} in the score"))?;
    let num = |v: &serde_json::Value| v.as_f64().ok_or(format!("not a number: {v}"));
    let list = |k: &str| {
        p.get(k)
            .and_then(|v| v.as_array())
            .cloned()
            .ok_or(format!("{slug}: no {k}"))
    };
    let secs = num(p.get("secs").ok_or("no secs")?)? as f32;
    let mut hits = Vec::new();
    for h in list("hits")? {
        let note = num(&h[1])?;
        let vel = num(&h[2])?;
        if !(0.0..=127.0).contains(&note) || !(0.0..=127.0).contains(&vel) {
            return Err(format!("hit out of range: {h}"));
        }
        hits.push((num(&h[0])? as f32, note as u8, vel as u8));
    }
    let mut cues = Vec::new();
    for c in list("cues")? {
        let cc = num(&c[0])? as usize;
        let n = cc
            .checked_sub(39)
            .filter(|&n| n >= 1)
            .ok_or(format!("cue cc {cc}"))?;
        cues.push((num(&c[1])? as f32, n));
    }
    if cues.windows(2).any(|w| w[1].0 < w[0].0) {
        return Err("cues out of order".into());
    }
    Ok(Score { secs, hits, cues })
}

// ---- bars, seconds, frames ------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
struct Grid {
    bar_secs: f64,
}

impl Grid {
    fn from_bpm(bpm: f64) -> Grid {
        Grid {
            bar_secs: 240.0 / bpm,
        }
    }
    /// Seconds from the start of the render to bar `bar`.
    fn time(self, bar: f64) -> f64 {
        RUN_AT + bar * self.bar_secs
    }
    /// The video frame a bar line falls on.
    fn frame(self, bar: f64) -> usize {
        frame_of(self.time(bar))
    }
    /// The bar at the start of a video frame.
    fn bar(self, frame: usize) -> f64 {
        (frame as f64 / FPS as f64 - RUN_AT) / self.bar_secs
    }
    fn beat_frames(self) -> f64 {
        self.bar_secs / 4.0 * FPS as f64
    }
}

fn frame_of(t: f64) -> usize {
    (t * FPS as f64).round().max(0.0) as usize
}

/// Frames `start..end` of the render a window of bars covers: from bar `a` (bar 0 starts at the
/// first sample, with the half second before the Run), to bar `b`, or to the end of the tail.
fn window(
    grid: Grid,
    song_end: f64,
    tail: f64,
    a: f64,
    b: Option<f64>,
    bars: f64,
) -> (usize, usize) {
    let start = if a <= 0.0 { 0 } else { grid.frame(a) };
    let end = match b {
        Some(b) if b < bars => grid.frame(b),
        _ => frame_of(song_end + tail),
    };
    (start, end)
}

fn parse_bars(s: &str) -> Option<(f64, Option<f64>)> {
    let (a, b) = s.split_once('-')?;
    let a = a.trim().parse().ok()?;
    let b = b.trim();
    Some((
        a,
        if b.is_empty() {
            None
        } else {
            Some(b.parse().ok()?)
        },
    ))
}

// ---- the shot list ----------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct ShotList {
    patch: String,
    slug: String,
    song_bars: f64,
    tail_secs: f64,
    groups: BTreeMap<String, Group>,
    cuts: BTreeMap<String, Cut>,
}

#[derive(Debug, Deserialize)]
struct Group {
    /// Modules the rack shows at the top level (not inside a composite).
    #[serde(default)]
    ids: Vec<ModuleId>,
    /// Composites by name: their cards on the rack.
    #[serde(default)]
    composites: Vec<String>,
    /// A macro knob by name: the macro module and every module its cables reach.
    #[serde(default, rename = "macro")]
    knob_name: Option<String>,
    /// With `macro`: frame the knob's module too (default), or only where its cables land.
    #[serde(default = "yes")]
    knob: bool,
    /// With `macro`: frame where its cables land too (default), or only the knob's module.
    #[serde(default = "yes")]
    reach: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
struct Cut {
    bars: (f64, Option<f64>),
    shots: Vec<Shot>,
    #[serde(default)]
    captions: Vec<Caption>,
    title: Option<Title>,
    end: Option<EndCard>,
    /// A short filmed by a moving camera instead of the whole window (`Film`).
    film: Option<Film>,
}

/// A cut whose rack is drawn on a surface `over` times the finished picture, at the zoom the
/// camera needs, and scaled down: the app's bars fall outside the surface, and no move ever
/// enlarges a drawn pixel.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
struct Film {
    size: (u32, u32),
    over: u32,
    /// Where the caption's middle is, as a share of the picture's height.
    caption: f32,
}

impl Film {
    fn surface(self) -> (u32, u32) {
        (self.size.0 * self.over, self.size.1 * self.over)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum View {
    Rack,
    Perform,
    /// Rack on the left, Perform on the right, 960x1080 each.
    Split,
}

#[derive(Debug, Clone, Deserialize)]
struct Shot {
    bar: f64,
    view: View,
    /// A group's name, or "whole" (the default) for the whole patch.
    #[serde(default)]
    frame: Option<String>,
    /// Push in: the picture scales from 1 to `to` over the shot, toward a group.
    push: Option<Move>,
    /// Pull out: from `from` back to 1 over the shot.
    pull: Option<Move>,
    /// Darken toward this opacity over the shot.
    dim: Option<f32>,
    /// A group of one module the rack selects, with the Focus cable view: the cables touching
    /// it at full strength, the rest faint.
    #[serde(default)]
    select: Option<String>,
    /// With `select`, the All cable view instead: the rest of the cables stay as bright.
    #[serde(default)]
    all_cables: bool,
    /// A macro by name: a ring marks its knob on the rack.
    #[serde(default)]
    mark: Option<String>,
    /// The camera's path, in a cut with a `film`.
    #[serde(default)]
    camera: Vec<Key>,
    /// A composite by name whose inside the shot shows, in a cut with a `film`.
    #[serde(default)]
    inside: Option<String>,
    /// How much closer the camera jumps on every beat, falling back before the next one.
    #[serde(default)]
    bump: f32,
}

/// One point of a camera's path.
#[derive(Debug, Clone, Deserialize)]
struct Key {
    bar: f64,
    /// What the rack recorded drawing there, by its hit name ("knob:1.m1").
    at: String,
    /// World units added to that place's centre.
    #[serde(default)]
    by: (f32, f32),
    /// World units seen from the top of the picture to the bottom.
    high: f32,
    /// Degrees the rack is turned about its vertical axis, its horizontal axis, and the view's.
    #[serde(default)]
    turn: [f32; 3],
    /// How the camera travels from this key to the next.
    #[serde(default)]
    go: Go,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Go {
    /// Slow at both keys.
    #[default]
    Ease,
    /// Slow at the first key.
    In,
    /// Slow at the second key.
    Out,
    Linear,
}

impl Go {
    fn at(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        match self {
            Go::Ease => ease(x),
            Go::In => x * x * x,
            Go::Out => 1.0 - (1.0 - x).powi(3),
            Go::Linear => x,
        }
    }
}

/// Where the camera is: the world point in the middle of the picture, the world units seen from
/// top to bottom there, and the rack's turn in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cam {
    at: Pos2,
    high: f32,
    turn: [f32; 3],
}

/// The camera's distance to the middle of the picture, in picture heights: a long lens, so a
/// turned rack keeps its shape.
const LENS: f32 = 1.6;

impl Cam {
    /// The camera at `bar` on `keys`, whose places are at `places` (world units).
    fn on(keys: &[Key], places: &[Pos2], bar: f64) -> Cam {
        let cam = |i: usize| Cam {
            at: places[i] + egui::vec2(keys[i].by.0, keys[i].by.1),
            high: keys[i].high,
            turn: keys[i].turn,
        };
        let i = keys.iter().rposition(|k| k.bar <= bar).unwrap_or(0);
        let Some(next) = keys.get(i + 1) else {
            return cam(i);
        };
        let x = ((bar - keys[i].bar) / (next.bar - keys[i].bar)) as f32;
        let x = keys[i].go.at(x);
        let (a, b) = (cam(i), cam(i + 1));
        // Heights by ratio, so a zoom runs at an even speed; the place by the height gone
        // through, so what the camera heads for stays put while it closes in.
        let high = a.high * (b.high / a.high).powf(x);
        let moved = if (b.high / a.high).ln().abs() > 0.1 {
            (high - a.high) / (b.high - a.high)
        } else {
            x
        };
        Cam {
            at: a.at + (b.at - a.at) * moved,
            high,
            turn: std::array::from_fn(|k| a.turn[k] + (b.turn[k] - a.turn[k]) * x),
        }
    }

    /// The rack's x and y axes as the camera sees them: right, down, away.
    fn axes(&self) -> [[f32; 3]; 2] {
        let [yaw, pitch, roll] = self.turn.map(f32::to_radians);
        let turned = |x: f32, y: f32| {
            let (x, z) = (x * yaw.cos(), x * yaw.sin());
            let (y, z) = (
                y * pitch.cos() - z * pitch.sin(),
                y * pitch.sin() + z * pitch.cos(),
            );
            [
                x * roll.cos() - y * roll.sin(),
                x * roll.sin() + y * roll.cos(),
                z,
            ]
        };
        [turned(1.0, 0.0), turned(0.0, 1.0)]
    }

    /// Where the world point `p` lands on a picture of `size`.
    fn project(&self, p: Pos2, size: egui::Vec2) -> Pos2 {
        let d = (p - self.at) / self.high;
        let [x, y] = self.axes();
        let v: [f32; 3] = std::array::from_fn(|k| x[k] * d.x + y[k] * d.y);
        let near = LENS / (LENS + v[2]).max(0.05);
        (size / 2.0 + egui::vec2(v[0], v[1]) * near * size.y).to_pos2()
    }

    /// The world point seen at `q` on a picture of `size`.
    fn seen(&self, q: Pos2, size: egui::Vec2) -> Pos2 {
        let s = (q.to_vec2() - size / 2.0) / size.y;
        let [x, y] = self.axes();
        // d.x * x + d.y * y lies on the ray through s: v0 = s.x (1 + v2 / LENS), and v1 alike.
        let row = |k: usize, s: f32| (x[k] - s * x[2] / LENS, y[k] - s * y[2] / LENS);
        let ((a, b), (c, d)) = (row(0, s.x), row(1, s.y));
        let det = a * d - b * c;
        let world = egui::vec2(s.x * d - b * s.y, a * s.y - s.x * c) / det;
        self.at + world * self.high
    }

    /// The world the picture shows, with a little around it.
    fn view(&self, size: egui::Vec2) -> Rect {
        let mut r = Rect::NOTHING;
        for q in [
            Pos2::ZERO,
            Pos2::new(size.x, 0.0),
            Pos2::new(0.0, size.y),
            size.to_pos2(),
        ] {
            r.extend_with(self.seen(q, size));
        }
        r.expand(self.high * 0.01)
    }
}

/// The rack zoom that draws `view` on a surface: the largest step of a ladder that fits, so a
/// slow move keeps one zoom and its text does not shimmer.
fn film_zoom(view: Rect, surface: egui::Vec2) -> f32 {
    let fit = (surface.x / view.width()).min(surface.y / view.height());
    2f32.powf((fit.log2() * 4.0).floor() / 4.0)
}

#[derive(Debug, Clone, Deserialize)]
struct Move {
    #[serde(default)]
    from: Option<f32>,
    #[serde(default)]
    to: Option<f32>,
    #[serde(default)]
    toward: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct Caption {
    bars: (f64, f64),
    text: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Title {
    bars: (f64, f64),
    dissolve_beats: f64,
    text: String,
    sub: String,
}

#[derive(Debug, Clone, Deserialize)]
struct EndCard {
    bar: f64,
    lines: Vec<String>,
}

impl Shot {
    /// The picture's scale `x` (0..1) of the way through the shot, and the group it heads for.
    fn scale(&self, x: f32) -> (f32, Option<&str>) {
        if let Some(m) = &self.push {
            let to = m.to.unwrap_or(1.2);
            (1.0 + (to - 1.0) * ease(x), m.toward.as_deref())
        } else if let Some(m) = &self.pull {
            let from = m.from.unwrap_or(1.2);
            (from + (1.0 - from) * ease(x), m.toward.as_deref())
        } else {
            (1.0, None)
        }
    }
}

/// What the rack draws at the top level: a module, or a composite's card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Shown {
    Module(ModuleId),
    Card(CompositeId),
}

/// Where module `id` is seen on the top-level rack: itself, or the outermost composite holding it.
fn shown(state: &PatchState, id: ModuleId) -> Shown {
    let Some(mut c) = state
        .composites
        .iter()
        .find(|(_, c)| c.members.contains(&id))
        .map(|(&c, _)| c)
    else {
        return Shown::Module(id);
    };
    while let Some(up) = state.composites[&c].parent {
        c = up;
    }
    Shown::Card(c)
}

/// What a group frames in `state`. Errors on an id, a composite or a macro name the patch lacks,
/// and on a module named by id that sits inside a composite (name the composite instead). A
/// macro's cables that land inside a composite frame its card.
fn resolve(group: &Group, state: &PatchState) -> Result<Vec<Shown>, String> {
    let mut out = Vec::new();
    for &id in &group.ids {
        if !state.modules.contains_key(&id) {
            return Err(format!("no module {id}"));
        }
        match shown(state, id) {
            Shown::Card(c) => {
                let name = &state.composites[&c].name;
                return Err(format!("module {id} is inside the {name} composite"));
            }
            m => out.push(m),
        }
    }
    for name in &group.composites {
        match state
            .composites
            .iter()
            .find(|(_, c)| c.parent.is_none() && &c.name == name)
        {
            Some((&c, _)) => out.push(Shown::Card(c)),
            None => return Err(format!("no top-level composite {name}")),
        }
    }
    if let Some(name) = &group.knob_name {
        let (knob, port) = macro_knob(state, name)?;
        if group.knob {
            out.push(shown(state, knob));
        }
        if group.reach {
            out.extend(
                destinations(state, knob, &port)
                    .into_iter()
                    .map(|d| shown(state, d)),
            );
        }
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

/// The macro module holding the knob named `name`, and the knob's param (also its output).
fn macro_knob(state: &PatchState, name: &str) -> Result<(ModuleId, String), String> {
    state
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "macro")
        .find_map(|(&id, _)| {
            (1..=8)
                .find(|k| state.label(id, &format!("name.m{k}")) == Some(name))
                .map(|k| (id, format!("m{k}")))
        })
        .ok_or(format!("no macro named {name}"))
}

/// The modules the cables from output `port` of `id` reach, one entry per cable.
fn destinations(state: &PatchState, id: ModuleId, port: &str) -> Vec<ModuleId> {
    state
        .cables
        .values()
        .filter(|c| matches!(&c.from, PortRef::Module { id: f, port: p } if *f == id && p == port))
        .filter_map(|c| c.to.module_id())
        .collect()
}

/// A caption's text with `{modules}` and `{cables}` counted from the patch.
fn caption_text(text: &str, state: &PatchState) -> String {
    text.replace("{modules}", &state.modules.len().to_string())
        .replace("{cables}", &state.cables.len().to_string())
}

/// A shot placed on the frames of the render.
#[derive(Debug, Clone)]
struct Placed {
    shot: Shot,
    start: usize,
    end: usize,
}

/// The cut's shots on frames, clipped to `start..end`; the first shot reaches back to `start`.
fn place(cut: &Cut, grid: Grid, start: usize, end: usize) -> Vec<Placed> {
    let mut out: Vec<Placed> = Vec::new();
    for (i, s) in cut.shots.iter().enumerate() {
        let a = grid.frame(s.bar).max(start);
        let b = cut
            .shots
            .get(i + 1)
            .map_or(end, |n| grid.frame(n.bar))
            .min(end);
        if a >= b {
            continue;
        }
        out.push(Placed {
            shot: s.clone(),
            start: a,
            end: b,
        });
    }
    if let Some(first) = out.first_mut() {
        first.start = start;
    }
    out
}

/// Raised-cosine 0..1 over x in 0..1.
fn ease(x: f32) -> f32 {
    0.5 - 0.5 * (x.clamp(0.0, 1.0) * std::f32::consts::PI).cos()
}

// ---- the engine, driven by the score ----------------------------------------------------------

fn load_patch(list: &ShotList) -> PatchState {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    kabl_core::load(&root.join(&list.patch))
        .unwrap_or_else(|e| panic!("load {}: {e:?}", list.patch))
        .state()
        .clone()
}

fn bpm_of(state: &PatchState) -> f64 {
    let bpm: Vec<f32> = state
        .modules
        .values()
        .filter(|m| m.kind == "clock")
        .map(|m| m.params.get("bpm").copied().unwrap_or(120.0))
        .collect();
    assert!(
        !bpm.is_empty() && bpm.iter().all(|&b| b == bpm[0]),
        "one tempo: {bpm:?}"
    );
    f64::from(bpm[0])
}

/// The song playing through the engine block by block, as `render_until` plays the factory clip.
struct Driver {
    state: PatchState,
    engine: PatchEngine,
    _collector: Collector,
    clocks: Vec<ModuleId>,
    cue_id: ModuleId,
    score: Score,
    /// Blocks rendered.
    b: usize,
    next_cue: usize,
    /// Every sample rendered, interleaved stereo, from the first.
    audio: Vec<f32>,
}

impl Driver {
    fn new(state: &PatchState, score: &Score) -> Driver {
        let collector = Collector::new();
        let engine = PatchEngine::new(&collector.handle(), state, SR, 8).expect("compiles");
        let clocks = state
            .modules
            .iter()
            .filter(|(_, m)| m.kind == "clock")
            .map(|(&id, _)| id)
            .collect();
        let cue_id = state
            .modules
            .iter()
            .find(|(_, m)| m.kind == "cues")
            .map(|(&id, _)| id)
            .expect("a cues module");
        Driver {
            state: state.clone(),
            engine,
            _collector: collector,
            clocks,
            cue_id,
            score: score.clone(),
            b: 0,
            next_cue: 0,
            audio: Vec::new(),
        }
    }

    fn samples(&self) -> usize {
        self.b * BLOCK
    }

    /// One block; returns the cue it launched.
    fn block(&mut self) -> Option<usize> {
        let t0 = (self.b * BLOCK) as f32 / SR;
        let t1 = t0 + BLOCK as f32 / SR;
        if self.b == 0 {
            for &c in &self.clocks {
                self.engine.transport(c, Transport::Stop);
            }
        }
        let run = RUN_AT as f32;
        if t0 <= run && run < t1 {
            for &c in &self.clocks {
                self.engine.transport(c, Transport::Run);
            }
        }
        let stop = self.score.secs;
        if t0 <= stop && stop < t1 {
            for &c in &self.clocks {
                self.engine.transport(c, Transport::Stop);
            }
        }
        let mut launched = None;
        if let Some(&(at, n)) = self.score.cues.get(self.next_cue) {
            // The first cue sets the song up before the Run, at once, as render_until does.
            let first = self.next_cue == 0;
            if first || t1 > at {
                let mut cmds = Vec::new();
                cues::launch_stored(&mut cmds, &self.state, self.cue_id, n).expect("launch");
                for mut cmd in cmds {
                    if let (Command::Launch(la), true) = (&mut cmd, first) {
                        la.timing = Timing::Now;
                    }
                    self.engine.command(&cmd);
                }
                self.next_cue += 1;
                launched = Some(n);
            }
        }
        for &(at, note, velocity) in &self.score.hits {
            if at >= t0 && at < t1 {
                self.engine.key(if velocity > 0 {
                    KeyEvent::On { note, velocity }
                } else {
                    KeyEvent::Off { note }
                });
            }
        }
        let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
        self.engine.process_block(&mut l, &mut r);
        for (a, c) in l.iter().zip(&r) {
            self.audio.extend_from_slice(&[*a, *c]);
        }
        self.b += 1;
        launched
    }
}

/// The whole song and its tail, undrawn.
fn render_song(state: &PatchState, score: &Score, tail: f64) -> Vec<f32> {
    let mut d = Driver::new(state, score);
    let n = frame_of(f64::from(score.secs) + tail) * STEP;
    while d.samples() < n {
        d.block();
    }
    d.audio.truncate(n * 2);
    d.audio
}

fn write_wav(path: &Path, interleaved: &[f32]) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: SR as u32,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for s in interleaved {
        w.write_sample(*s).unwrap();
    }
    w.finalize().unwrap();
}

/// Integrated loudness (LUFS) and true peak (dBTP) of a file, by ffmpeg's loudnorm.
fn loudness(path: &Path) -> (f64, f64) {
    let out = Proc::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(path)
        .args([
            "-af",
            "loudnorm=I=-14:TP=-1:print_format=json",
            "-f",
            "null",
            "-",
        ])
        .output()
        .expect("ffmpeg");
    let text = String::from_utf8_lossy(&out.stderr);
    let field = |k: &str| -> f64 {
        let at = text.find(&format!("\"{k}\"")).expect("loudnorm field");
        let rest = &text[at..];
        let v = rest.split('"').nth(3).expect("value");
        v.trim().parse().unwrap_or(f64::NEG_INFINITY)
    };
    (field("input_i"), field("input_tp"))
}

/// The one gain for the whole song: to -14 LUFS, or to a -1 dBTP true peak if that is lower.
fn song_gain(lufs: f64, tp: f64) -> f64 {
    (TARGET_LUFS - lufs).min(CEILING_DBTP - tp)
}

/// Measures the whole song (`audio`, unfaded) in a scratch file; returns (LUFS, dBTP, gain dB).
fn measure_song(audio: &[f32], scratch: &Path) -> (f64, f64, f64) {
    let p = scratch.join("song-raw.wav");
    write_wav(&p, audio);
    let (i, tp) = loudness(&p);
    (i, tp, song_gain(i, tp))
}

// ---- the video --------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum PassKind {
    /// Every shot; the Rack in the left half for split shots. Its audio is the mix.
    Main,
    /// Perform in the right half of the split shots only.
    Right,
}

/// The screenshot the app waits for.
#[derive(Clone, Copy, PartialEq)]
enum Wait {
    Ui,
    Frame,
}

/// Where a module or a composite card sits on the rack (world units), from a probe draw.
type Rects = BTreeMap<Shown, Rect>;

struct Pass {
    kind: PassKind,
    driver: Driver,
    editor: PatchEditor,
    ui: UiState,
    /// None when only stills are made.
    ffmpeg: Option<Child>,
    /// The frame being made (from the start of the render); frames before it are written.
    frame: usize,
    end: usize,
    shot: Option<usize>,
    warm: usize,
    probe: usize,
    rects: Rects,
    /// The patch's whole extent with its cables, world units.
    whole: Rect,
    /// Where the current shot's push heads, screen px.
    focus: Pos2,
    /// The engine's morph reports of the frame, given to the UI again before every draw (its
    /// macro rings read them against the wall clock).
    morphs: Vec<(RuntimeTarget, f32, f32, f32)>,
    /// The film camera and the origin and zoom of the rack drawn for it.
    film: Option<(Cam, Pos2, f32)>,
    /// Where the shot's camera keys are, world units.
    places: Vec<Pos2>,
    /// The composite the rack is inside, and the hits still to click to get to the shot's.
    inside: Option<String>,
    clicks: Vec<String>,
    pressed: bool,
    /// The rack's zoom and pan that show all of what it is inside.
    home: Option<(f32, egui::Vec2)>,
    /// The UI draw a screenshot was asked of: its rect, rack or Perform, and its time.
    last: Option<(Rect, bool, f64)>,
    /// The face taps the UI asked for last, in its own order.
    asked: Option<FaceTargets>,
    /// The taps last given to the engine, and their token.
    sent: Option<Vec<FaceTarget>>,
    token: u64,
    /// The macro outputs the current shot shows: tapped first (`merged_taps`).
    force: Vec<(ModuleId, String)>,
    /// The marked knob in the UI shot, screen px.
    mark: Option<Rect>,
}

struct Video {
    list_groups: BTreeMap<String, Vec<Shown>>,
    /// The macro a group is built on, by group name.
    group_macros: BTreeMap<String, String>,
    state: PatchState,
    score: Score,
    grid: Grid,
    shots: Vec<Placed>,
    captions: Vec<(usize, usize, String)>,
    title: Option<(usize, usize, usize, Title)>,
    end_card: Option<(usize, Vec<String>)>,
    start: usize,
    end: usize,
    film: Option<Film>,
    font: Option<Vec<u8>>,
    /// Only these frames, as stills in this folder, instead of the video.
    only: Option<(Vec<usize>, PathBuf)>,
    /// Pointer events for the next draw.
    pointer: Vec<egui::Event>,
    passes: Vec<PassKind>,
    pass: Option<Pass>,
    wait: Option<Wait>,
    compose: bool,
    shot_tex: Option<egui::TextureHandle>,
    idle: usize,
    scratch: PathBuf,
    user: tempfile::TempDir,
    /// The window's audio from the main pass and from the right pass (for the sameness check).
    main_audio: Option<Vec<f32>>,
    right_audio: Option<Vec<f32>>,
    /// Both audios, handed out when the window closes.
    result: Done,
}

type Done = std::rc::Rc<std::cell::RefCell<Option<(Vec<f32>, Option<Vec<f32>>)>>>;

fn video_file(scratch: &Path, kind: PassKind) -> PathBuf {
    scratch.join(match kind {
        PassKind::Main => "main.mkv",
        PassKind::Right => "right.mkv",
    })
}

/// A finished frame as a PNG, averaged down to a film's size.
fn save_still(path: &Path, image: &egui::ColorImage, film: Option<Film>) {
    let [w, h] = image.size.map(|n| n as u32);
    let raw = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    let mut img = image::RgbaImage::from_raw(w, h, raw).expect("a whole image");
    if let Some(f) = film {
        img = image::imageops::thumbnail(&img, f.size.0, f.size.1);
    }
    img.save(path).expect("the still");
}

/// A fresh scratch folder beside `out`, in `<out stem>-scratch/`, so the job's scratch
/// stays with its output and nothing is left in the system temp folder.
fn scratch_beside(out: &Path) -> tempfile::TempDir {
    let stem = out.file_stem().and_then(|s| s.to_str()).unwrap_or("gantry");
    let dir = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .join(format!("{stem}-scratch"));
    std::fs::create_dir_all(&dir).expect("the scratch folder");
    tempfile::tempdir_in(&dir).expect("scratch")
}

/// Takes the drawn frames; those of a film are averaged down to its size.
fn frame_sink(path: &Path, film: Option<Film>) -> Child {
    let (w, h) = film.map_or((W, H), Film::surface);
    let down = match film {
        Some(f) => format!("scale={}:{}:flags=area", f.size.0, f.size.1),
        None => "null".into(),
    };
    Proc::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
        ])
        .args(["-s", &format!("{w}x{h}"), "-r", &FPS.to_string(), "-i", "-"])
        .args(["-vf", &down])
        .args([
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "8", "-pix_fmt", "yuv444p",
        ])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .expect("ffmpeg")
}

impl Video {
    fn open(&self, kind: PassKind) -> Pass {
        let mut driver = Driver::new(&self.state, &self.score);
        let mut ui = UiState::default();
        ui.library = Some(kabl_ui::library::Library::open(
            Some(kabl_ui::library::built_factory_dir()),
            self.user.path().to_path_buf(),
        ));
        ui.theme = "kabl.look_b".into();
        ui.dark = true;
        ui.drawer_open = false;
        ui.browser_open = false;
        ui.inspect.audio = true;
        ui.cable_life = CableLife::GlowPulses;
        ui.cable_intensity = Intensity::High;
        ui.status_bpm = Some(bpm_of(&self.state) as f32);
        ui.doc = Some(kabl_ui::browser::Doc::new(
            "Gantry",
            kabl_ui::browser::DocOrigin::Library("factory:presets/gantry".into()),
            &self.state,
        ));
        // Up to the window undrawn; the pads and clocks learn what happened on the way.
        let to = self.start * STEP;
        while driver.samples() < to {
            if let Some(n) = driver.block() {
                driver_reports(&driver, &mut ui, &mut Vec::new());
                cues::launched(&mut ui, &self.state, driver.cue_id, n);
            }
        }
        let mut morphs = Vec::new();
        driver_reports(&driver, &mut ui, &mut morphs);
        let end = match kind {
            PassKind::Main => self.end,
            PassKind::Right => self
                .shots
                .iter()
                .filter(|s| s.shot.view == View::Split)
                .map(|s| s.end)
                .max()
                .unwrap_or(self.start),
        };
        println!(
            "{kind:?} pass: frames {}..{end}, engine at {:.2} s",
            self.start,
            driver.samples() as f32 / SR
        );
        let mut pass = Pass {
            kind,
            editor: PatchEditor::seed_from(&self.state),
            ui,
            driver,
            ffmpeg: self
                .only
                .is_none()
                .then(|| frame_sink(&video_file(&self.scratch, kind), self.film)),
            frame: self.start,
            end,
            shot: None,
            warm: 0,
            probe: PROBE,
            rects: Rects::new(),
            whole: Rect::NOTHING,
            focus: Pos2::new(W as f32 / 2.0, H as f32 / 2.0),
            morphs,
            film: None,
            places: Vec::new(),
            inside: None,
            clicks: Vec::new(),
            pressed: false,
            home: None,
            last: None,
            asked: None,
            sent: None,
            token: 0,
            force: Vec::new(),
            mark: None,
        };
        pass.mirror_macros();
        pass
    }

    /// The surface the UI is drawn on.
    fn surface(&self) -> egui::Vec2 {
        let (w, h) = self.film.map_or((W, H), Film::surface);
        egui::vec2(w as f32, h as f32)
    }

    fn shot_at(&self, frame: usize) -> usize {
        self.shots
            .iter()
            .position(|s| (s.start..s.end).contains(&frame))
            .unwrap_or(self.shots.len() - 1)
    }

    /// The finished frame of a film, at the surface's size: the drawn rack as the camera sees
    /// it, then the caption or the end card.
    fn compose_film(&self, ctx: &egui::Context, frame: usize, film: Option<(Cam, Pos2, f32)>) {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("gantry frame"),
        ));
        let size = self.surface();
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        painter.rect_filled(screen, 0.0, GROUND);
        // Sizes on the finished picture, in its short side's hundredths.
        let u = size.min_elem() / 100.0;
        let word = |px: f32| {
            FontId::new(
                px,
                match self.font {
                    Some(_) => egui::FontFamily::Name(WORDMARK.into()),
                    None => egui::FontFamily::Monospace,
                },
            )
        };
        if let Some((_, lines)) = self.end_card.as_ref().filter(|c| frame >= c.0) {
            let line = |i: usize| lines.get(i).map_or("", String::as_str);
            let name = painter.layout_no_wrap(line(0).into(), word(u * 26.0), Color32::WHITE);
            let side = u * 22.0;
            let gap = u * 7.0;
            let tall = size.y > size.x;
            let mid = screen.center();
            // Box and name side by side on a wide picture, stacked on a tall one.
            let (b, n) = if tall {
                let top = mid.y - u * 42.0;
                (
                    Pos2::new(mid.x - side / 2.0, top),
                    Pos2::new(mid.x - name.size().x / 2.0, top + side + gap * 0.4),
                )
            } else {
                let left = mid.x - (side + gap + name.size().x) / 2.0;
                let y = mid.y - u * 10.0;
                (
                    Pos2::new(left, y - side / 2.0),
                    Pos2::new(left + side + gap, y - name.size().y / 2.0),
                )
            };
            for [x0, y0, x1, y1] in BOX {
                let k = side / 100.0;
                painter.rect_filled(
                    Rect::from_min_max(b + egui::vec2(x0, y0) * k, b + egui::vec2(x1, y1) * k),
                    0.0,
                    ORANGE,
                );
            }
            let below = if tall {
                n.y + name.size().y
            } else {
                mid.y + u * 14.0
            };
            painter.galley(n, name, Color32::WHITE);
            for (i, (px, grey)) in [(6.0, 235), (4.6, 165)].into_iter().enumerate() {
                painter.text(
                    Pos2::new(mid.x, below + u * (5.0 + 9.0 * i as f32)),
                    Align2::CENTER_CENTER,
                    line(i + 1),
                    word(u * px),
                    Color32::from_gray(grey),
                );
            }
            return;
        }
        let Some((cam, origin, zoom)) = film else {
            return;
        };
        let shot = &self.shots[self.shot_at(frame)];
        let x = (frame - shot.start) as f32 / (shot.end - shot.start).max(1) as f32;
        let light = 1.0 - shot.shot.dim.unwrap_or(0.0) * ease(x);
        let light = Color32::from_gray((255.0 * light).round() as u8);
        let mut mesh = egui::Mesh::with_texture(self.shot_tex.as_ref().expect("the UI shot").id());
        const N: u32 = 64;
        for j in 0..=N {
            for i in 0..=N {
                let uv = egui::vec2(i as f32, j as f32) / N as f32;
                let world = ((uv * size + screen.min.to_vec2()) - origin.to_vec2()) / zoom;
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: cam.project(world.to_pos2(), size),
                    uv: uv.to_pos2(),
                    color: light,
                });
                if i < N && j < N {
                    let a = j * (N + 1) + i;
                    mesh.add_triangle(a, a + 1, a + N + 1);
                    mesh.add_triangle(a + 1, a + N + 2, a + N + 1);
                }
            }
        }
        painter.add(mesh);
        let fade = self.grid.beat_frames() as f32 / 4.0;
        for (s, e, text) in &self.captions {
            if (*s..*e).contains(&frame) {
                let a = ((frame - s) as f32 / fade).min((e - frame) as f32 / fade);
                let galley = painter.layout_no_wrap(text.clone(), word(u * 6.4), Color32::WHITE);
                let y = self.film.map_or(0.86, |f| f.caption);
                let at = Pos2::new(size.x / 2.0, size.y * y);
                let plate = Rect::from_center_size(at, galley.size() + egui::vec2(6.0, 3.2) * u);
                painter.rect_filled(plate, 0.0, GROUND.gamma_multiply(0.92 * ease(a)));
                painter.galley_with_override_text_color(
                    at - galley.size() / 2.0,
                    galley,
                    Color32::WHITE.gamma_multiply(ease(a)),
                );
            }
        }
    }

    /// The finished frame: the UI shot (scaled for a push or pull), then dims, title card, end
    /// card and captions, all on frame numbers so both passes draw them alike.
    fn compose(&self, ctx: &egui::Context, frame: usize, focus: Pos2, mark: Option<Rect>) {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("gantry frame"),
        ));
        let (w, h) = (W as f32, H as f32);
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(w, h));
        painter.rect_filled(screen, 0.0, Color32::BLACK);
        let shot = &self.shots[self.shot_at(frame)];
        let x = (frame - shot.start) as f32 / (shot.end - shot.start).max(1) as f32;
        let (z, _) = if shot.shot.view == View::Split {
            (1.0, None)
        } else {
            shot.shot.scale(x)
        };
        // Output pixel p shows source pixel focus + (p - focus) / z.
        let uv = Rect::from_min_max(
            Pos2::new((focus.x - focus.x / z) / w, (focus.y - focus.y / z) / h),
            Pos2::new(
                (focus.x + (w - focus.x) / z) / w,
                (focus.y + (h - focus.y) / z) / h,
            ),
        );
        painter.image(
            self.shot_tex.as_ref().expect("the UI shot").id(),
            screen,
            uv,
            Color32::WHITE,
        );
        let shade = |a: f32, c: Color32| {
            if a > 0.0 {
                painter.rect_filled(screen, 0.0, c.gamma_multiply(a.min(1.0)));
            }
        };
        if let Some(d) = shot.shot.dim {
            shade(d * ease(x), Color32::BLACK);
        }
        let beat = self.grid.beat_frames() as f32;
        // The marked knob: a ring, in over a beat from the cut, scaled with the picture.
        if let (Some(r), Some(_)) = (mark, &shot.shot.mark) {
            let a = ease((frame - shot.start) as f32 / beat);
            let at = focus + (r.center() - focus) * z;
            let radius = (r.width().max(r.height()) / 2.0 + 10.0) * z;
            painter.circle_stroke(
                at,
                radius,
                egui::Stroke::new(3.0, Color32::WHITE.gamma_multiply(0.9 * a)),
            );
        }
        // Captions: one line on a dark plate in the lower third, in and out over half a beat.
        let fade = beat / 2.0;
        for (s, e, text) in &self.captions {
            if !(*s..*e).contains(&frame) {
                continue;
            }
            let a = ease((frame - s) as f32 / fade).min(ease((e - frame) as f32 / fade));
            let galley = painter.layout_no_wrap(
                text.clone(),
                FontId::proportional(44.0),
                Color32::WHITE.gamma_multiply(a),
            );
            let at = Pos2::new(w / 2.0, h - 120.0);
            let plate = Rect::from_center_size(at, galley.size() + egui::vec2(56.0, 28.0));
            painter.rect_filled(
                plate,
                12.0,
                Color32::from_black_alpha(170).gamma_multiply(a),
            );
            painter.galley(at - galley.size() / 2.0, galley, Color32::WHITE);
        }
        let c = Pos2::new(w / 2.0, h / 2.0);
        let card = |a: f32, lines: &[(&str, f32, u8)], top: f32| {
            let mut y = top;
            for &(text, size, grey) in lines {
                painter.text(
                    Pos2::new(c.x, y),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(size),
                    Color32::from_gray(grey).gamma_multiply(a),
                );
                y += size * 0.75 + 40.0;
            }
        };
        if let Some((s, e, dissolve, t)) = &self.title {
            if (*s..*e).contains(&frame) {
                // Black with the title, dissolving to the picture over its last beats.
                let a = 1.0 - ease((frame as f32 - (*e - *dissolve) as f32) / *dissolve as f32);
                shade(a, Color32::BLACK);
                card(a, &[(&t.text, 160.0, 255), (&t.sub, 48.0, 175)], c.y - 50.0);
            }
        }
        if let Some((s, lines)) = &self.end_card {
            if frame >= *s {
                let span = (self.end - s).max(1) as f32;
                let into = (frame - s) as f32;
                let a = ease(into / fade);
                shade(0.88 * a, Color32::from_rgb(12, 13, 16));
                let sizes = [150.0, 48.0, 40.0];
                let greys = [255, 200, 150];
                let l: Vec<(&str, f32, u8)> = lines
                    .iter()
                    .enumerate()
                    .map(|(i, t)| (t.as_str(), sizes[i.min(2)], greys[i.min(2)]))
                    .collect();
                card(a, &l, c.y - 110.0);
                // Out to black over the card's last 40 %.
                shade(ease((into - 0.6 * span) / (0.4 * span)), Color32::BLACK);
            }
        }
    }

    /// Finishes the pass: closes its video, keeps its audio.
    fn finish(&mut self, mut p: Pass) {
        if let Some(mut f) = p.ffmpeg.take() {
            drop(f.stdin.take());
            assert!(f.wait().unwrap().success(), "ffmpeg failed");
        }
        let (a, b) = (self.start * STEP * 2, p.end * STEP * 2);
        let audio = p.driver.audio[a..b.min(p.driver.audio.len())].to_vec();
        match p.kind {
            PassKind::Main => self.main_audio = Some(audio),
            PassKind::Right => self.right_audio = Some(audio),
        }
        println!("{:?} pass done", p.kind);
    }
}

/// What the engine reports after a frame, given to the UI as the app's audio thread does.
fn driver_reports(d: &Driver, ui: &mut UiState, morphs: &mut Vec<(RuntimeTarget, f32, f32, f32)>) {
    let e = &d.engine;
    e.seqs(|id, step, bank, queued| {
        ui.seq_steps.insert(id, step);
        ui.seq_banks.insert(id, (bank, queued));
    });
    e.clocks(|id, running, pos| cues::clock_report(ui, id, running, pos));
    e.lfos(|id, sync| {
        ui.lfo_status.insert(id, sync);
    });
    e.delays(|id, lock, ms| {
        ui.delay_status.insert(id, (lock, ms));
    });
    morphs.clear();
    e.param_morphs(|t, v, to, p| morphs.push((t, v, to, p)));
}

/// The engine run to `to` samples, its face reports and cue launches given to the UI at
/// `now`, and the output meter fed from the samples it made, as the app's status bar
/// feeds it each frame from the audio thread's peaks.
fn run_to(
    d: &mut Driver,
    ui: &mut UiState,
    morphs: &mut Vec<(RuntimeTarget, f32, f32, f32)>,
    to: usize,
    now: f64,
) {
    let from = d.audio.len();
    while d.samples() < to {
        let launched = d.block();
        if let Some(rep) = d.engine.take_face_report() {
            ui.live.accept(&rep, now);
        }
        if let Some(n) = launched {
            driver_reports(d, ui, morphs);
            let (state, id) = (d.state.clone(), d.cue_id);
            cues::launched(ui, &state, id, n);
        }
    }
    let made = &d.audio[from..];
    let mut peaks = [0.0f32; 2];
    let mut bad = false;
    for (i, s) in made.iter().enumerate() {
        bad |= !s.is_finite();
        peaks[i % 2] = peaks[i % 2].max(s.abs());
    }
    ui.meter.update(peaks, bad, (made.len() / 2) as f32 / SR);
    ui.live.master = ui.meter.level;
}

/// Morphs as the engine reports them: (target, value, to, progress).
type Morphs = [(RuntimeTarget, f32, f32, f32)];

/// The macro knob (module, param name) a morph drives, if it drives one.
fn morph_macro(t: RuntimeTarget) -> Option<(ModuleId, &'static str)> {
    match t {
        RuntimeTarget::Param {
            id,
            kind: "macro",
            index,
        } => {
            let info = kabl_modules::registry::info_for("macro")?;
            Some((id, info.params.get(usize::from(index))?.name))
        }
        _ => None,
    }
}

/// The face taps the engine is given. The engine reads one output per module instance, the
/// first target naming it, and at most `MAX_FACE_TAPS`; the rack asks for its cables' sources in
/// its own order, so of a macro module's outputs it often reads the first. Put first, in this
/// order: the macros the shot shows (`force`), then any a cue is moving now, then the UI's own
/// targets. A macro's output carries its knob's value, so its cables glow with it.
fn merged_taps(
    state: &PatchState,
    force: &[(ModuleId, String)],
    morphs: &Morphs,
    asked: Option<&FaceTargets>,
) -> Vec<FaceTarget> {
    let moving = morphs
        .iter()
        .filter(|m| m.3 < 1.0)
        .filter_map(|m| morph_macro(m.0))
        .map(|(id, p)| (id, p.to_string()));
    let first = force
        .iter()
        .cloned()
        .chain(moving)
        .filter_map(|(id, port)| {
            let (index, _, kind) = kabl_ui::displays::output_of(state, id, &port)?;
            Some(FaceTarget {
                module: id,
                port: index,
                kind,
                view: false,
            })
        });
    let ui = asked.map_or(&[][..], |a| &a.t[..usize::from(a.n)]);
    let mut out: Vec<FaceTarget> = Vec::new();
    for t in first.chain(ui.iter().copied()) {
        match out
            .iter()
            .position(|o| o.module == t.module && o.port == t.port)
        {
            Some(i) => out[i].view |= t.view,
            None if out.len() < MAX_FACE_TAPS => out.push(t),
            None => {}
        }
    }
    out
}

/// Gives the UI this frame's morphs as just reported, and only those.
fn fresh_morphs(ui: &mut UiState, morphs: &[(RuntimeTarget, f32, f32, f32)]) {
    ui.macro_live.clear();
    ui.param_live.clear();
    let now = std::time::Instant::now();
    for &(t, v, to, p) in morphs {
        ui.accept_morph(t, v, to, p, now);
    }
}

impl Pass {
    fn write(&mut self, rgba: &[u8]) {
        let f = self.ffmpeg.as_mut().expect("a video");
        f.stdin.as_mut().unwrap().write_all(rgba).unwrap();
    }

    /// Draws the real UI into `rect` at time `now`: the rack, or Perform.
    fn draw(&mut self, ctx: &egui::Context, rect: Rect, rack: bool, now: f64, dt: f32) {
        fresh_morphs(&mut self.ui, &self.morphs);
        self.ui.perform_open = !rack;
        self.ui.perform_tall = !rack;
        ctx.input_mut(|i| {
            i.time = now;
            i.stable_dt = dt;
            i.unstable_dt = dt;
        });
        ctx.layer_painter(egui::LayerId::background()).rect_filled(
            ctx.content_rect(),
            0.0,
            Color32::BLACK,
        );
        let mut ui = egui::Ui::new(
            ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(rect),
        );
        show(&mut self.editor, &mut self.ui, &mut ui);
        if self.film.is_some() {
            // The cards' own controls, which a film cannot frame past: their words only.
            ctx.graphics_mut(|g| {
                let list = g.entry(egui::LayerId::background());
                for i in 0..list.next_idx().0 {
                    list.mutate_shape(egui::layers::ShapeIdx(i), |s| {
                        if let egui::Shape::Text(t) = &s.shape {
                            if matches!(t.galley.text(), "Repair" | "Inspect internals") {
                                s.shape = egui::Shape::Noop;
                            }
                        }
                    });
                }
            });
        }
        self.forward();
    }

    /// Where the last draw put the hit `name`, world units.
    fn place(&self, name: &str) -> Pos2 {
        let r = self.ui.hits.get(name);
        let r = r.unwrap_or_else(|| panic!("{name} was not drawn on the rack"));
        let origin = self.ui.rack_canvas().min + self.ui.pan;
        ((r.center() - origin) / self.ui.zoom).to_pos2()
    }

    /// Shows the whole rack, or all of the composite it is inside (which it fits by itself on
    /// going in).
    fn settle(&mut self) {
        if let Some((zoom, pan)) = self.home {
            (self.ui.zoom, self.ui.pan) = (zoom, pan);
        } else if self.inside.is_none() {
            self.frame_on(self.whole);
        }
    }

    /// Sets the rack's zoom and pan for the film camera `cam` over a surface of `size`.
    fn aim(&mut self, cam: Cam, size: egui::Vec2) {
        let view = cam.view(size);
        let zoom = film_zoom(view, size);
        // Whole pixels, so every frame at this zoom rounds its text alike.
        let origin = (size / 2.0 - view.center().to_vec2() * zoom).round();
        self.ui.zoom = zoom;
        self.ui.pan = origin - self.ui.rack_canvas().min.to_vec2();
        self.ui.auto_fit = false;
        self.film = Some((cam, origin.to_pos2(), zoom));
    }

    /// The engine through the end of `self.frame`, the reports given to the UI at `now`.
    fn advance(&mut self, now: f64) {
        let to = (self.frame + 1) * STEP;
        run_to(&mut self.driver, &mut self.ui, &mut self.morphs, to, now);
        driver_reports(&self.driver, &mut self.ui, &mut self.morphs);
        self.mirror_macros();
    }

    /// The rack draws a knob from the document, which keeps the hand's value while a cue
    /// morphs the macro (Perform's rings read the morph). Copies the engine's current value of
    /// every macro a morph drives or holds into the document the rack draws from, and into the
    /// document's saved state, since a cue's value is not an unsaved edit. The engine never
    /// sees this document.
    fn mirror_macros(&mut self) {
        for &(t, v, _, _) in &self.morphs {
            let Some((id, param)) = morph_macro(t) else {
                continue;
            };
            let now = self
                .editor
                .state()
                .modules
                .get(&id)
                .and_then(|m| m.params.get(param));
            if now != Some(&v) {
                self.editor.set_param(id, param, v);
            }
            if let Some(m) = self
                .ui
                .doc
                .as_mut()
                .and_then(|d| d.saved.modules.get_mut(&id))
            {
                m.params.insert(param.to_string(), v);
            }
        }
    }

    /// The macro outputs the engine reports at `now` (fresh reports only), with their values:
    /// "Acid 0.63, Top 1.00".
    fn macro_taps(&self, now: f64) -> String {
        let state = &self.driver.state;
        let mut out: Vec<String> = Vec::new();
        for &(id, port) in self.ui.live.taps.keys() {
            let Some(tap) = self.ui.live.tap(id, port, now) else {
                continue;
            };
            if state.modules.get(&id).is_some_and(|m| m.kind == "macro") {
                let p = format!("m{}", port + 1);
                let name = state.label(id, &format!("name.{p}")).unwrap_or(&p);
                out.push(format!("{name} {:.2}", tap.last));
            }
        }
        out.sort();
        out.join(", ")
    }

    /// Commands the UI asked for: only the view ones (face taps, the probe) reach the engine,
    /// the face taps with the shot's macros put first (`merged_taps`).
    fn forward(&mut self) {
        for c in std::mem::take(&mut self.ui.launches) {
            match c {
                Command::Faces(t) => self.asked = t,
                Command::Inspect(_) => self.driver.engine.command(&c),
                _ => {}
            }
        }
        let want = merged_taps(
            &self.driver.state,
            &self.force,
            &self.morphs,
            self.asked.as_ref(),
        );
        if self.sent.as_ref() != Some(&want) {
            self.token += 1;
            let t = (!want.is_empty()).then(|| FaceTargets::new(self.token, &want));
            self.driver.engine.command(&Command::Faces(t));
            self.sent = Some(want);
        }
    }

    /// Places the rack camera on `world` inside the rack canvas of the last draw.
    fn frame_on(&mut self, world: Rect) {
        let canvas = self.ui.rack_canvas();
        if !canvas.is_positive() || !world.is_positive() {
            return;
        }
        let c = canvas.shrink(16.0);
        let zoom = (c.width() / world.width())
            .min(c.height() / world.height())
            .min(1.0);
        // Centred on what it frames, but kept on the patch where the view is larger than that.
        let half = c.size() / zoom / 2.0;
        let keep = |centre: f32, h: f32, lo: f32, hi: f32| {
            if 2.0 * h >= hi - lo {
                (lo + hi) / 2.0
            } else {
                centre.clamp(lo + h, hi - h)
            }
        };
        let whole = self.whole.union(world);
        let centre = Pos2::new(
            keep(world.center().x, half.x, whole.min.x, whole.max.x),
            keep(world.center().y, half.y, whole.min.y, whole.max.y),
        );
        self.ui.zoom = zoom;
        self.ui.pan = c.center() - canvas.min - centre.to_vec2() * zoom;
        self.ui.auto_fit = false;
    }

    fn to_screen(&self, world: Pos2) -> Pos2 {
        self.ui.rack_canvas().min + self.ui.pan + world.to_vec2() * self.ui.zoom
    }

    /// Reads where every module sits from the last draw (the whole rack, fitted).
    fn read_rects(&mut self) {
        let origin = self.ui.rack_canvas().min + self.ui.pan;
        let z = self.ui.zoom;
        let to_world = |r: Rect| {
            Rect::from_min_max(
                ((r.min - origin) / z).to_pos2(),
                ((r.max - origin) / z).to_pos2(),
            )
        };
        self.rects.clear();
        let mut whole = Rect::NOTHING;
        for (k, r) in &self.ui.hits {
            let at = if let Some(id) = k.strip_prefix("module:").and_then(|s| s.parse().ok()) {
                Shown::Module(id)
            } else if let Some(id) = k
                .strip_prefix("composite:")
                .and_then(|s| s.strip_suffix(":body"))
                .and_then(|s| s.parse().ok())
            {
                Shown::Card(id)
            } else {
                continue;
            };
            let wr = to_world(*r);
            self.rects.insert(at, wr);
            whole = whole.union(wr);
        }
        if let Some(cb) = self.ui.cable_bounds() {
            whole = whole.union(to_world(cb));
        }
        self.whole = whole.expand(8.0);
    }

    fn group_rect(&self, ids: &[Shown]) -> Rect {
        let mut r = Rect::NOTHING;
        for id in ids {
            match self.rects.get(id) {
                Some(m) => r = r.union(*m),
                None => panic!("{id:?} was not drawn on the rack"),
            }
        }
        r.expand(36.0)
    }
}

/// The screenshots that arrived this frame, without cloning the frame's other events.
fn screenshots(ctx: &egui::Context) -> Vec<std::sync::Arc<egui::ColorImage>> {
    ctx.input(|i| {
        i.raw
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
            .collect()
    })
}

impl eframe::App for Video {
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        raw.events.append(&mut self.pointer);
    }

    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        ctx.request_repaint();
        for image in screenshots(&ctx) {
            match self.wait.take() {
                Some(Wait::Ui) => {
                    let img = (*image).clone();
                    match &mut self.shot_tex {
                        Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                        None => {
                            self.shot_tex =
                                Some(ctx.load_texture("ui", img, egui::TextureOptions::LINEAR));
                        }
                    }
                    self.compose = true;
                }
                Some(Wait::Frame) if self.only.is_some() => {
                    let p = self.pass.as_mut().expect("a pass");
                    let (_, dir) = self.only.as_ref().unwrap();
                    save_still(&dir.join(format!("{:05}.png", p.frame)), &image, self.film);
                    p.frame += 1;
                }
                Some(Wait::Frame) => {
                    let p = self.pass.as_mut().expect("a pass");
                    let raw: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                    p.write(&raw);
                    p.frame += 1;
                    if (p.frame - self.start).is_multiple_of(FPS) {
                        println!(
                            "  {:?} {:.1} s of {:.1}",
                            p.kind,
                            (p.frame - self.start) as f32 / FPS as f32,
                            (p.end - self.start) as f32 / FPS as f32
                        );
                    }
                }
                None => {}
            }
            self.idle = 0;
        }
        if let Some(wait) = self.wait {
            // A shot may come from a pass after the one that asked for it: every pass until it
            // arrives draws the same picture.
            self.idle += 1;
            assert!(self.idle < 600, "screenshots stopped");
            let p = self.pass.as_mut().expect("a pass");
            match wait {
                Wait::Ui => {
                    let (rect, rack, now) = p.last.expect("the drawn UI");
                    p.draw(&ctx, rect, rack, now, 0.0);
                }
                Wait::Frame => {
                    let (frame, focus, mark, film) = (p.frame, p.focus, p.mark, p.film);
                    match self.film {
                        Some(_) => self.compose_film(&ctx, frame, film),
                        None => self.compose(&ctx, frame, focus, mark),
                    }
                }
            }
            return;
        }
        if self.pass.is_none() {
            if self.passes.is_empty() {
                if let Some(m) = self.main_audio.take() {
                    *self.result.borrow_mut() = Some((m, self.right_audio.take()));
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            let kind = self.passes.remove(0);
            self.pass = Some(self.open(kind));
        }
        if self.pass.as_ref().is_some_and(|p| p.frame >= p.end) {
            let p = self.pass.take().unwrap();
            self.finish(p);
            return;
        }
        let surface = self.surface();
        let (w, h) = (surface.x, surface.y);
        let now_of = |frame: usize| frame as f64 / FPS as f64;
        if self.compose {
            self.compose = false;
            let p = self.pass.as_ref().unwrap();
            let (frame, focus, mark, film) = (p.frame, p.focus, p.mark, p.film);
            match self.film {
                Some(_) => self.compose_film(&ctx, frame, film),
                None => self.compose(&ctx, frame, focus, mark),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            self.wait = Some(Wait::Frame);
            return;
        }
        // Stills: the engine runs undrawn up to a lead before the next one.
        if let Some((frames, _)) = &self.only {
            let p = self.pass.as_mut().unwrap();
            let next = frames.iter().find(|&&f| f >= p.frame).copied();
            let to = next.map_or(p.end, |f| f.saturating_sub(LEAD));
            if p.frame < to {
                while p.frame < to {
                    if next.is_some() {
                        p.advance(now_of(p.frame));
                        p.forward();
                    }
                    p.frame += 1;
                }
                return;
            }
        }
        if self.film.is_some() {
            let p = self.pass.as_mut().unwrap();
            if self.end_card.as_ref().is_some_and(|c| p.frame >= c.0) {
                p.advance(now_of(p.frame));
                self.compose = match &self.only {
                    Some((frames, _)) => frames.contains(&p.frame),
                    None => true,
                };
                if !self.compose {
                    p.frame += 1;
                }
                return;
            }
        }
        // The right pass writes black outside the split shots and draws nothing there.
        let shots = self.shots.clone();
        let si_of = |frame: usize| {
            shots
                .iter()
                .position(|s| (s.start..s.end).contains(&frame))
                .unwrap_or(shots.len() - 1)
        };
        let p = self.pass.as_mut().unwrap();
        if p.kind == PassKind::Right {
            let black: Vec<u8> = [0u8, 0, 0, 255].repeat((W * H) as usize);
            let mut n = 0;
            while p.frame < p.end && shots[si_of(p.frame)].shot.view != View::Split && n < 600 {
                p.advance(now_of(p.frame));
                p.forward();
                p.write(&black);
                p.frame += 1;
                n += 1;
            }
            if p.frame >= p.end || n > 0 {
                return;
            }
        }
        let si = si_of(p.frame);
        let shot = shots[si].shot.clone();
        let full = Rect::from_min_size(Pos2::ZERO, egui::vec2(w, h));
        let left = Rect::from_min_size(Pos2::ZERO, egui::vec2(w / 2.0, h));
        let right = Rect::from_min_max(Pos2::new(w / 2.0, 0.0), Pos2::new(w, h));
        // Probe: the whole rack, fitted by the UI, to learn where the modules sit.
        let probing = p.probe > 0;
        let (rect, rack) = if probing {
            (full, true)
        } else if self.film.is_some() && p.shot == Some(si) && p.warm < AIM {
            // Larger than the surface on every side: the app's bars are laid out outside it.
            (full.expand(BARS), true)
        } else {
            match (shot.view, p.kind) {
                (View::Rack, _) => (full, true),
                (View::Perform, _) => (full, false),
                (View::Split, PassKind::Main) => (left, true),
                (View::Split, PassKind::Right) => (right, false),
            }
        };
        if !probing && p.shot != Some(si) {
            p.shot = Some(si);
            p.warm = if self.film.is_some() { FILM_WARM } else { WARM };
            p.mark = None;
            if self.film.is_some() && p.inside != shot.inside {
                if p.inside.is_some() {
                    p.clicks.push("subpatch:back".into());
                }
                if let Some(name) = &shot.inside {
                    let of = |c: &kabl_core::Composite| c.parent.is_none() && &c.name == name;
                    let card = self.state.composites.iter().find(|(_, c)| of(c));
                    let (id, _) = card.unwrap_or_else(|| panic!("no composite {name}"));
                    p.clicks.push(format!("composite:{id}:open"));
                }
                p.inside = shot.inside.clone();
            }
            let one = |g: &str| match self.list_groups[g].as_slice() {
                &[Shown::Module(id)] => id,
                ids => panic!("select {g}: one module, not {ids:?}"),
            };
            p.ui.selected_module = shot.select.as_deref().map(one);
            p.ui.cable_view = if p.ui.selected_module.is_some() && !shot.all_cables {
                CableView::Focus
            } else {
                CableView::All
            };
            // The macros the shot shows: in its frame, push, selection or mark.
            let named = [&shot.frame, &shot.select]
                .into_iter()
                .chain(shot.push.iter().chain(&shot.pull).map(|m| &m.toward))
                .flatten()
                .filter_map(|g| self.group_macros.get(g))
                .chain(&shot.mark);
            p.force = named
                .map(|n| macro_knob(&self.state, n).unwrap_or_else(|e| panic!("{e}")))
                .collect();
            p.force.dedup();
        }
        let warming = probing || p.warm > 0;
        let now = now_of(p.frame);
        if !warming {
            p.advance(now);
            let (s, e) = (shots[si].start, shots[si].end);
            if p.frame == (s + e) / 2 && rack {
                println!(
                    "  shot {} frame {}: macro outputs read: {}",
                    si + 1,
                    p.frame,
                    p.macro_taps(now)
                );
            }
        }
        let dt = if warming { 0.0 } else { 1.0 / FPS as f32 };
        let film_shot = self.film.is_some() && !probing;
        if film_shot && p.warm < AIM {
            let bar = self.grid.bar(p.frame);
            let mut cam = Cam::on(&shot.camera, &p.places, bar);
            cam.high /= 1.0 + shot.bump * (1.0 - (bar * 4.0).fract() as f32).powi(3);
            p.aim(cam, surface);
        }
        p.draw(&ctx, rect, rack, now, dt);
        if probing {
            p.probe -= 1;
            if p.probe == 0 {
                p.read_rects();
                if let Some(font) = self.font.clone() {
                    ctx.add_font(egui::epaint::text::FontInsert::new(
                        WORDMARK,
                        egui::FontData::from_owned(font),
                        vec![egui::epaint::text::InsertFontFamily {
                            family: egui::FontFamily::Name(WORDMARK.into()),
                            priority: egui::epaint::text::FontPriority::Highest,
                        }],
                    ));
                }
            }
            return;
        }
        if film_shot && p.warm == AIM + 1 && !p.clicks.is_empty() {
            // A press and a release on the first of them, a draw each.
            let at =
                p.ui.hits
                    .get(&p.clicks[0])
                    .expect("a hit to click")
                    .center();
            let pressed = !std::mem::take(&mut p.pressed);
            p.pressed = pressed;
            self.pointer = vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ];
            if !pressed {
                p.clicks.remove(0);
                self.pointer.push(egui::Event::PointerGone);
                p.warm = FILM_WARM;
                p.home = None;
            }
            return;
        }
        if film_shot && p.warm > 0 {
            if p.warm > AIM {
                p.settle();
            } else if p.warm == AIM {
                p.home = Some((p.ui.zoom, p.ui.pan));
                if let Some((_, dir)) = &self.only {
                    // What a camera key can name here.
                    let names: String = p.ui.hits.iter().fold(String::new(), |s, (k, r)| {
                        let (at, size) = (p.place(k), r.size() / p.ui.zoom);
                        s + &format!("{k} {:.0} {:.0} {:.0} {:.0}\n", at.x, at.y, size.x, size.y)
                    });
                    std::fs::write(dir.join(format!("shot{:02}-places.txt", si + 1)), names)
                        .expect("the places");
                }
                p.places = shot.camera.iter().map(|k| p.place(&k.at)).collect();
            }
            p.warm -= 1;
            return;
        }
        if p.warm > 0 {
            // Place the camera on what the shot frames, in this view's canvas.
            if rack {
                let world = match shot.frame.as_deref() {
                    None | Some("whole") => p.whole,
                    Some(g) => p.group_rect(&self.list_groups[g]),
                };
                p.frame_on(world);
                let (_, toward) = shot.scale(0.0);
                p.focus = match toward {
                    Some(g) => p.to_screen(p.group_rect(&self.list_groups[g]).center()),
                    None => full.center(),
                };
                if let Some(name) = &shot.mark {
                    // The knob as the last draw placed it (at this shot's camera from the
                    // second warm draw on).
                    let (id, port) = macro_knob(&self.state, name).unwrap();
                    p.mark = p.ui.hits.get(&format!("knob:{id}.{port}")).copied();
                    assert!(
                        p.warm > 1 || p.mark.is_some(),
                        "the {name} knob is not drawn in this shot"
                    );
                }
            } else {
                p.focus = full.center();
            }
            p.warm -= 1;
            return;
        }
        if let Some((frames, _)) = &self.only {
            if !frames.contains(&p.frame) {
                p.frame += 1;
                return;
            }
        }
        p.last = Some((rect, rack, now));
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        self.wait = Some(Wait::Ui);
    }
}

// ---- the command line -------------------------------------------------------------------------

struct Args {
    list: ShotList,
    state: PatchState,
    score: Score,
    grid: Grid,
    cut: String,
    bars: (f64, Option<f64>),
    gain: Option<f64>,
    stills: Option<PathBuf>,
    /// Bars to make a still at, instead of a video.
    at: Option<Vec<f64>>,
    /// A film's font file, for its end card and caption.
    font: Option<Vec<u8>>,
}

fn args(a: &[String]) -> Args {
    let list: ShotList =
        serde_json::from_str(&std::fs::read_to_string(&a[0]).expect("shot list")).expect("json");
    let state = load_patch(&list);
    let score =
        parse_score(&std::fs::read_to_string(&a[1]).expect("score"), &list.slug).expect("score");
    let grid = Grid::from_bpm(bpm_of(&state));
    let song_end = grid.time(list.song_bars);
    assert!(
        (song_end - f64::from(score.secs)).abs() < 2e-3,
        "the score ends at {} s, the shot list's {} bars at {song_end} s",
        score.secs,
        list.song_bars
    );
    let flag = |name: &str| {
        a.iter()
            .position(|x| x == name)
            .and_then(|i| a.get(i + 1).cloned())
    };
    let cut = flag("--cut").unwrap_or_else(|| "full".into());
    let bars = flag("--bars")
        .map(|b| parse_bars(&b).expect("--bars A-B"))
        .unwrap_or_else(|| list.cuts.get(&cut).expect("no such cut").bars);
    Args {
        gain: flag("--gain").map(|g| g.parse().expect("--gain dB")),
        stills: flag("--stills").map(PathBuf::from),
        at: flag("--at").map(|s| {
            s.split(',')
                .map(|b| b.parse().expect("--at BARS"))
                .collect()
        }),
        font: flag("--font").map(|p| std::fs::read(p).expect("--font FILE")),
        list,
        state,
        score,
        grid,
        cut,
        bars,
    }
}

fn groups(list: &ShotList, state: &PatchState) -> BTreeMap<String, Vec<Shown>> {
    list.groups
        .iter()
        .map(|(k, g)| {
            let ids = resolve(g, state).unwrap_or_else(|e| panic!("group {k}: {e}"));
            (k.clone(), ids)
        })
        .collect()
}

/// A cut on frames: its shots, captions (`start, end, text`), title card (`start, end,
/// dissolve frames, card`) and end card (`start, lines`).
type Layout = (
    Vec<Placed>,
    Vec<(usize, usize, String)>,
    Option<(usize, usize, usize, Title)>,
    Option<(usize, Vec<String>)>,
);

/// Shots, captions, title and end card of `cut` on the frames `start..end`.
fn layout(a: &Args, start: usize, end: usize) -> Layout {
    let cut = &a.list.cuts[&a.cut];
    let g = a.grid;
    let shots = place(cut, g, start, end);
    assert!(!shots.is_empty(), "no shot in the window");
    let captions = cut
        .captions
        .iter()
        .map(|c| {
            (
                g.frame(c.bars.0),
                g.frame(c.bars.1),
                caption_text(&c.text, &a.state),
            )
        })
        .filter(|c| c.0 < end && c.1 > start)
        .collect();
    let title = cut.title.clone().map(|t| {
        let s = if t.bars.0 <= 0.0 {
            0
        } else {
            g.frame(t.bars.0)
        };
        let d = (t.dissolve_beats * g.beat_frames()).round() as usize;
        (s, g.frame(t.bars.1), d.max(1), t)
    });
    let end_card = cut
        .end
        .clone()
        .map(|e| (g.frame(e.bar), e.lines))
        .filter(|e| e.0 < end);
    (shots, captions, title, end_card)
}

fn video(a: &[String]) {
    let out = PathBuf::from(&a[2]);
    let a = args(a);
    let song_end = a.grid.time(a.list.song_bars);
    let (start, end) = window(
        a.grid,
        song_end,
        a.list.tail_secs,
        a.bars.0,
        a.bars.1,
        a.list.song_bars,
    );
    let full = start == 0 && end == frame_of(song_end + a.list.tail_secs);
    let (shots, captions, title, end_card) = layout(&a, start, end);
    let film = a.list.cuts[&a.cut].film;
    let window = film.map_or((W, H), Film::surface);
    let scratch = scratch_beside(&out).keep();
    println!(
        "cut {} bars {:?}: frames {start}..{end} ({:.2} s), scratch {}",
        a.cut,
        a.bars,
        (end - start) as f32 / FPS as f32,
        scratch.display()
    );
    // The gain is the whole song's: measured on an undrawn run unless the window is the song.
    let mut song: Option<Vec<f32>> = None;
    let mut gain = a.gain;
    if gain.is_none() && !full && film.is_none() {
        let s = render_song(&a.state, &a.score, a.list.tail_secs);
        let (i, tp, g) = measure_song(&s, &scratch);
        println!("whole song: {i:.2} LUFS, {tp:.2} dBTP; gain {g:+.2} dB");
        gain = Some(g);
        song = Some(s);
    }
    let title_frames = title.as_ref().map(|(s, e, d, _)| (*s, *e, *d));
    let split = shots.iter().any(|s| s.shot.view == View::Split);
    let mut passes = vec![PassKind::Main];
    if split {
        passes.push(PassKind::Right);
    }
    let app = Video {
        list_groups: groups(&a.list, &a.state),
        group_macros: a
            .list
            .groups
            .iter()
            .filter_map(|(k, g)| Some((k.clone(), g.knob_name.clone()?)))
            .collect(),
        state: a.state.clone(),
        score: a.score.clone(),
        grid: a.grid,
        shots: shots.clone(),
        captions: captions.clone(),
        title,
        end_card: end_card.clone(),
        start,
        end,
        film,
        font: a.font.clone(),
        only: a.at.as_ref().map(|at| {
            let dir = a.stills.clone().expect("--stills DIR with --at");
            std::fs::create_dir_all(&dir).unwrap();
            let mut frames: Vec<usize> = at.iter().map(|&b| a.grid.frame(b)).collect();
            frames.sort_unstable();
            (frames, dir)
        }),
        pointer: Vec::new(),
        passes,
        pass: None,
        wait: None,
        compose: false,
        shot_tex: None,
        idle: 0,
        scratch: scratch.clone(),
        user: tempfile::tempdir_in(&scratch).expect("a user folder"),
        main_audio: None,
        right_audio: None,
        result: Default::default(),
    };
    let result = app.result.clone();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([window.0 as f32, window.1 as f32])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "gantry video",
        opts,
        Box::new(move |cc| {
            cc.egui_ctx.set_pixels_per_point(1.0);
            Ok(Box::new(app))
        }),
    )
    .unwrap();
    let (main_audio, right_audio) = result.borrow_mut().take().expect("the render finished");
    if a.at.is_some() {
        println!("stills in {}", a.stills.unwrap().display());
        return;
    }
    // The same engine run, drawn or not: the samples must agree.
    let check = |name: &str, got: &[f32], want: &[f32]| {
        let n = got.len().min(want.len());
        let diff = got[..n]
            .iter()
            .zip(&want[..n])
            .fold(0.0f32, |m, (x, y)| m.max((x - y).abs()));
        println!(
            "{name}: {n} samples compared, largest difference {diff:e}{}",
            if diff == 0.0 { " (identical)" } else { "" }
        );
    };
    if let Some(s) = &song {
        check(
            "drawn run vs undrawn whole-song run",
            &main_audio,
            &s[start * STEP * 2..],
        );
    }
    if let Some(r) = &right_audio {
        check("right pass vs main pass", r, &main_audio);
    }
    // The fade under the end card only, and a film's first 5 ms: it starts mid-song.
    let fade = end_card.as_ref().map(|e| (e.0.max(start) - start) * STEP);
    let n = main_audio.len() / 2;
    let ramp = if film.is_some() { SR as usize / 200 } else { 0 };
    let shape = |k: usize| {
        let f = fade.map_or(1.0, |f0| {
            if k < f0 {
                1.0
            } else {
                1.0 - ease((k - f0) as f32 / (n - f0).max(1) as f32)
            }
        });
        if k < ramp {
            f * k as f32 / ramp as f32
        } else {
            f
        }
    };
    let gain = gain.unwrap_or_else(|| {
        // A film's gain is its own window's, as it is heard.
        let (what, heard) = if film.is_some() {
            let shaped = |(i, s): (usize, &f32)| s * shape(i / 2);
            (
                "window",
                main_audio.iter().enumerate().map(shaped).collect(),
            )
        } else {
            ("whole song", main_audio.clone())
        };
        let (i, tp, g) = measure_song(&heard, &scratch);
        println!("{what}: {i:.2} LUFS, {tp:.2} dBTP; gain {g:+.2} dB");
        g
    });
    // The mix: one gain.
    let lin = 10f32.powf(gain as f32 / 20.0);
    let mut mix = main_audio;
    for (i, s) in mix.iter_mut().enumerate() {
        *s *= lin * shape(i / 2);
    }
    let wav = out.with_extension("wav");
    write_wav(&wav, &mix);
    let (i, tp) = loudness(&wav);
    println!(
        "{}: gain {gain:+.2} dB, {i:.2} LUFS, {tp:.2} dBTP",
        wav.display()
    );
    // Mux: the right pass's right half over the split shots.
    let mut cmd = Proc::new("ffmpeg");
    cmd.args(["-y", "-loglevel", "error", "-i"])
        .arg(video_file(&scratch, PassKind::Main));
    if split {
        cmd.arg("-i").arg(video_file(&scratch, PassKind::Right));
    }
    cmd.arg("-i").arg(&wav);
    let on: Vec<String> = shots
        .iter()
        .filter(|s| s.shot.view == View::Split)
        .map(|s| format!("between(n,{},{})", s.start - start, s.end - start - 1))
        .collect();
    let graph = if split {
        format!(
            "[1:v]crop=960:1080:960:0[r];[0:v][r]overlay=960:0:enable='{}',format=yuv420p[v]",
            on.join("+")
        )
    } else {
        "[0:v]format=yuv420p[v]".into()
    };
    let audio_in = if split { 2 } else { 1 };
    cmd.args(["-filter_complex", &graph, "-map", "[v]"])
        .args(["-map", &format!("{audio_in}:a")]);
    cmd.args([
        "-c:v",
        "libx264",
        "-preset",
        "medium",
        "-crf",
        "18",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-b:a",
        "320k",
        "-ar",
        "48000",
        "-movflags",
        "+faststart",
        "-shortest",
    ])
    .arg(&out);
    assert!(cmd.status().expect("ffmpeg").success(), "mux failed");
    println!("wrote {}", out.display());
    // Stills of the finished video: just after each cut, mid-shot for long ones, mid-caption,
    // the title and the end card.
    let stills = a.stills.unwrap_or_else(|| {
        out.with_file_name(format!(
            "{}-stills",
            out.file_stem().unwrap().to_string_lossy()
        ))
    });
    std::fs::create_dir_all(&stills).unwrap();
    let mut keep: Vec<(usize, String)> = Vec::new();
    for (i, s) in shots.iter().enumerate() {
        let view = format!("{:?}", s.shot.view).to_lowercase();
        let what = s.shot.frame.clone().unwrap_or_else(|| "whole".into());
        let k = (s.start + 12).min(s.end - 1);
        keep.push((k, format!("shot{:02}-cut-{view}-{what}", i + 1)));
        if s.end - s.start > 4 * FPS {
            keep.push((
                (s.start + s.end) / 2,
                format!("shot{:02}-mid-{view}-{what}", i + 1),
            ));
        }
    }
    for (i, (s, e, _)) in captions.iter().enumerate() {
        keep.push(((s + e) / 2, format!("caption{:02}", i + 1)));
    }
    if let Some((s, e, d)) = title_frames {
        keep.push(((s.max(start) + e.saturating_sub(d)) / 2, "title".into()));
    }
    if let Some((s, _)) = &end_card {
        keep.push((s + (end - s) * 2 / 5, "end-card".into()));
    }
    keep.retain(|(k, _)| (start..end).contains(k));
    for (k, name) in keep {
        let t = (k - start) as f64 / FPS as f64 + 0.5 / FPS as f64;
        let file = stills.join(format!("{:05}-{name}.png", k));
        let ok = Proc::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-ss", &format!("{t:.4}"), "-i"])
            .arg(&out)
            .args(["-frames:v", "1"])
            .arg(&file)
            .status()
            .expect("ffmpeg")
            .success();
        assert!(ok, "still {name}");
    }
    println!("stills in {}", stills.display());
}

fn audio(a: &[String]) {
    let out = PathBuf::from(&a[2]);
    let a = args(a);
    let scratch = scratch_beside(&out);
    let song = render_song(&a.state, &a.score, a.list.tail_secs);
    let (i, tp, g) = measure_song(&song, scratch.path());
    let lin = 10f32.powf(g as f32 / 20.0);
    let mix: Vec<f32> = song.iter().map(|s| s * lin).collect();
    write_wav(&out, &mix);
    let (i2, tp2) = loudness(&out);
    println!(
        "whole song {:.2} s: {i:.2} LUFS, {tp:.2} dBTP; gain {g:+.2} dB -> {i2:.2} LUFS, {tp2:.2} dBTP ({})",
        song.len() as f32 / 2.0 / SR,
        out.display()
    );
}

fn list(a: &[String]) {
    let a = args(a);
    let song_end = a.grid.time(a.list.song_bars);
    let (start, end) = window(
        a.grid,
        song_end,
        a.list.tail_secs,
        a.bars.0,
        a.bars.1,
        a.list.song_bars,
    );
    println!(
        "{}: {} modules, {} cables; bar {:.4} s; song end {song_end:.3} s; cut {} frames {start}..{end}",
        a.list.slug,
        a.state.modules.len(),
        a.state.cables.len(),
        a.grid.bar_secs,
        a.cut
    );
    for (k, ids) in groups(&a.list, &a.state) {
        println!("group {k}: {ids:?}");
    }
    // Each macro output and the modules its cables reach.
    for (&id, m) in &a.state.modules {
        if m.kind != "macro" {
            continue;
        }
        for k in 1..=8 {
            let port = format!("m{k}");
            let name = a.state.label(id, &format!("name.{port}")).unwrap_or("-");
            let n = destinations(&a.state, id, &port);
            if !n.is_empty() {
                println!("macro {id} {port} {name}: {} cables to {n:?}", n.len());
            }
        }
    }
    let (shots, captions, title, end_card) = layout(&a, start, end);
    for s in &shots {
        println!(
            "shot frames {}..{} bar {} {:?} {:?}",
            s.start, s.end, s.shot.bar, s.shot.view, s.shot.frame
        );
    }
    for c in &captions {
        println!("caption frames {}..{}: {}", c.0, c.1, c.2);
    }
    if let Some((s, e, d, t)) = title {
        println!(
            "title frames {s}..{e} (dissolve {d}): {} / {}",
            t.text, t.sub
        );
    }
    if let Some((s, l)) = end_card {
        println!("end card from frame {s}: {l:?}");
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("video") if a.len() >= 4 => video(&a[1..]),
        Some("audio") if a.len() >= 4 => audio(&a[1..]),
        Some("list") if a.len() >= 3 => list(&a[1..]),
        _ => eprintln!(
            "usage: gantry_video video SHOTS.json SCORE.json OUT.mp4 [--cut C] [--bars A-B] \
             [--gain DB] [--stills DIR] [--at BARS] [--font FILE] | audio SHOTS.json SCORE.json OUT.wav \
             | list SHOTS.json SCORE.json [--cut C] [--bars A-B]"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOTS: &str = include_str!("../../docs/promo/gantry-video.json");

    fn grid() -> Grid {
        Grid::from_bpm(132.0)
    }

    #[test]
    fn bars_to_seconds_and_frames() {
        let g = grid();
        assert!((g.bar_secs - 1.818_181_8).abs() < 1e-6);
        assert_eq!(g.time(0.0), 0.5);
        // Bar 112, the song end: 0.5 + 112 * 240 / 132 s.
        assert!((g.time(112.0) - 204.136_363_6).abs() < 1e-6);
        assert_eq!(g.frame(0.0), 30);
        // Bar 31 at 56.8636 s is frame 3411.8 -> 3412; bar 48 at 87.7727 s -> 5266.
        assert_eq!(g.frame(31.0), 3412);
        assert_eq!(g.frame(48.0), 5266);
        assert!((g.beat_frames() - 27.272_727).abs() < 1e-5);
        assert_eq!(frame_of(-0.1), 0);
        assert!((g.bar(g.frame(40.0)) - 40.0).abs() < 0.005);
    }

    #[test]
    fn windows() {
        let g = grid();
        let end = g.time(112.0);
        // The whole song: from the first sample to the end of the 2.5 s tail.
        assert_eq!(window(g, end, 2.5, 0.0, None, 112.0), (0, 12398));
        assert_eq!(window(g, end, 2.5, 31.0, Some(48.0), 112.0), (3412, 5266));
        // A window reaching the song end takes the tail too.
        assert_eq!(window(g, end, 2.5, 100.0, Some(112.0), 112.0).1, 12398);
        assert_eq!(parse_bars("31-48"), Some((31.0, Some(48.0))));
        assert_eq!(parse_bars("96-"), Some((96.0, None)));
        assert_eq!(parse_bars("x"), None);
    }

    #[test]
    fn score_parsing() {
        let text = r#"{"other":{"secs":9,"hits":[],"cues":[]},
            "gantry":{"secs":204.13637,"hits":[[73.227,69,100],[80.5,69,0]],
            "cues":[[40,0.6],[51,6.864],[41,14.136]]}}"#;
        let s = parse_score(text, "gantry").unwrap();
        assert_eq!(s.secs, 204.13637);
        assert_eq!(s.hits, vec![(73.227, 69, 100), (80.5, 69, 0)]);
        // Cue n = cc - 39.
        assert_eq!(s.cues, vec![(0.6, 1), (6.864, 12), (14.136, 2)]);
        assert!(parse_score(text, "missing").is_err());
        assert!(parse_score(r#"{"g":{"secs":1,"hits":[],"cues":[[39,0.5]]}}"#, "g").is_err());
        assert!(parse_score(r#"{"g":{"secs":1,"hits":[],"cues":[[40,2],[41,1]]}}"#, "g").is_err());
    }

    #[test]
    fn shot_list_parses_and_covers_the_song() {
        let list: ShotList = serde_json::from_str(SHOTS).unwrap();
        assert_eq!(list.slug, "gantry");
        assert_eq!(list.song_bars, 112.0);
        let full = &list.cuts["full"];
        assert_eq!(full.bars, (0.0, None));
        assert_eq!(full.shots[0].bar, 0.0);
        // Every shot starts on a bar line, in order, inside the song.
        for w in full.shots.windows(2) {
            assert!(w[0].bar < w[1].bar);
        }
        for s in &full.shots {
            assert_eq!(s.bar.fract(), 0.0);
            assert!(s.bar < list.song_bars);
            if let Some(f) = &s.frame {
                assert!(f == "whole" || list.groups.contains_key(f), "{f}");
            }
        }
        for v in [View::Rack, View::Perform, View::Split] {
            assert!(full.shots.iter().any(|s| s.view == v), "{v:?}");
        }
        assert!(full.shots.iter().any(|s| s.push.is_some()));
        assert!(full.shots.iter().any(|s| s.pull.is_some()));
        assert!(full.shots.iter().any(|s| s.dim.is_some()));
        assert_eq!(full.end.as_ref().unwrap().bar, 112.0);
        assert_eq!(full.title.as_ref().unwrap().text, "kabl");
        let rough = &list.cuts["rough"];
        assert_eq!(rough.bars, (31.0, Some(48.0)));
        let g = grid();
        let placed = place(rough, g, g.frame(31.0), g.frame(48.0));
        assert_eq!(placed.len(), 4);
        assert_eq!(placed[0].start, 3412);
        assert_eq!(placed[1].start, g.frame(32.0));
        assert_eq!(placed[3].shot.view, View::Split);
        assert_eq!(placed[3].end, 5266);
        // Shots before the window are dropped, and the first shot in it reaches back to its start.
        let mid = place(full, g, g.frame(33.0), g.frame(41.0));
        assert_eq!(mid[0].start, g.frame(33.0));
        assert_eq!(mid[0].shot.frame.as_deref(), Some("acid_knob"));
        assert_eq!(mid.last().unwrap().shot.view, View::Split);
        // Push and pull ease from and to 1.
        let push = &full.shots[1];
        assert_eq!(push.scale(0.0).0, 1.0);
        assert!((push.scale(1.0).0 - 1.25).abs() < 1e-6);
        assert_eq!(push.scale(0.5).1, Some("drums"));
        let pull = full.shots.iter().find(|s| s.pull.is_some()).unwrap();
        assert!((pull.scale(0.0).0 - 1.3).abs() < 1e-6);
        assert!((pull.scale(1.0).0 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn groups_and_counts_come_from_the_patch() {
        let list: ShotList = serde_json::from_str(SHOTS).unwrap();
        let state = load_patch(&list);
        assert_eq!(bpm_of(&state), 132.0);
        let groups = groups(&list, &state);
        // "One knob, six destinations": Acid's cables, counted from the patch.
        let (knob, port) = macro_knob(&state, "Acid").unwrap();
        assert_eq!(state.modules[&knob].kind, "macro");
        assert_eq!(destinations(&state, knob, &port).len(), 6);
        assert!(macro_knob(&state, "Nope").is_err());
        // `"reach": false`: the knob's module alone.
        assert_eq!(groups["acid_knob"], vec![Shown::Module(knob)]);
        // The grouped rack: Acid's cables all land inside the Stab composite, so where they land
        // is its card.
        let card = |name: &str| {
            let (&c, _) = state
                .composites
                .iter()
                .find(|(_, c)| c.name == name)
                .unwrap();
            Shown::Card(c)
        };
        assert_eq!(groups["acid_close"], vec![card("Stab")]);
        // A macro group with its reach holds the knob and where its cables land.
        let climb = macro_knob(&state, "Climb").unwrap();
        assert!(groups["climb"].contains(&Shown::Module(climb.0)));
        assert!(destinations(&state, climb.0, &climb.1)
            .iter()
            .all(|&d| groups["climb"].contains(&shown(&state, d))));
        // Every split shot frames a group (the whole patch is unreadable in a 960 px half) of
        // modules and composite cards the top-level rack draws, and a selection is one module.
        let top = |s: &Shown| match *s {
            Shown::Module(id) => shown(&state, id) == *s,
            Shown::Card(c) => state.composites[&c].parent.is_none(),
        };
        for cut in list.cuts.values() {
            for s in &cut.shots {
                if s.view == View::Split {
                    let f = s.frame.as_deref().unwrap_or("whole");
                    assert!(groups.contains_key(f), "split frame {f}");
                    assert!(groups[f].iter().all(top), "split frame {f}");
                }
                if let Some(g) = &s.select {
                    assert!(matches!(groups[g][..], [Shown::Module(_)]), "select {g}");
                }
                if let Some(m) = &s.mark {
                    assert!(macro_knob(&state, m).is_ok(), "mark {m}");
                }
            }
        }
        // A module inside a composite is not drawn on the rack: a group names its composite.
        let inside = |ids: Vec<ModuleId>, composites: Vec<String>| Group {
            ids,
            composites,
            knob_name: None,
            knob: true,
            reach: true,
        };
        assert!(resolve(&inside(vec![80], vec![]), &state).is_err());
        assert!(resolve(&inside(vec![], vec!["Nope".into()]), &state).is_err());
        assert_eq!(
            resolve(&inside(vec![65], vec!["Stab".into()]), &state),
            Ok(vec![Shown::Module(65), card("Stab")])
        );
        assert_eq!(
            caption_text("{modules} modules, {cables} cables", &state),
            format!(
                "{} modules, {} cables",
                state.modules.len(),
                state.cables.len()
            )
        );
    }

    #[test]
    fn the_shown_macro_is_tapped_first() {
        let list: ShotList = serde_json::from_str(SHOTS).unwrap();
        let state = load_patch(&list);
        let (id, acid) = macro_knob(&state, "Acid").unwrap();
        let (_, climb) = macro_knob(&state, "Climb").unwrap();
        let target = |port: &str| {
            let (index, _, kind) = kabl_ui::displays::output_of(&state, id, port).unwrap();
            FaceTarget {
                module: id,
                port: index,
                kind,
                view: false,
            }
        };
        // The rack's own order: Climb's output first, then 15 others. The engine reads the
        // first target naming a module, so Acid's output would never be read.
        let mut ui = vec![target(&climb), target(&acid)];
        for k in 0..14u64 {
            ui.push(FaceTarget {
                module: 1000 + k,
                port: 0,
                kind: "vca",
                view: k == 3,
            });
        }
        let asked = FaceTargets::new(7, &ui);
        let untouched = merged_taps(&state, &[], &[], Some(&asked));
        assert_eq!(untouched, ui);
        let forced = merged_taps(&state, &[(id, acid.clone())], &[], Some(&asked));
        assert_eq!(forced[0], target(&acid));
        assert_eq!(forced[1], target(&climb));
        assert_eq!(forced.len(), MAX_FACE_TAPS);
        assert_eq!(forced.iter().filter(|t| **t == target(&acid)).count(), 1);
        // A macro a cue is moving comes next; one it only holds does not.
        let info = kabl_modules::registry::info_for("macro").unwrap();
        let index = info.params.iter().position(|p| p.name == climb).unwrap() as u16;
        let morph = |progress| {
            (
                RuntimeTarget::Param {
                    id,
                    kind: "macro",
                    index,
                },
                0.5,
                0.9,
                progress,
            )
        };
        assert_eq!(morph_macro(morph(0.5).0), Some((id, climb.as_str())));
        let moving = merged_taps(&state, &[], &[morph(0.5)], Some(&asked));
        assert_eq!(moving[0], target(&climb));
        let held = merged_taps(&state, &[(id, acid.clone())], &[morph(1.0)], None);
        assert_eq!(held, vec![target(&acid)]);
        assert_eq!(merged_taps(&state, &[], &[], None), vec![]);
    }

    #[test]
    fn gain_meets_the_loudness_or_the_peak() {
        // Loud enough with headroom: the gain reaches -14 LUFS.
        assert!((song_gain(-18.0, -6.0) - 4.0).abs() < 1e-9);
        // A peak in the way: the gain stops at -1 dBTP.
        assert!((song_gain(-18.0, -2.0) - 0.95).abs() < 1e-9);
        assert!((song_gain(-10.0, 0.5) - (-4.0)).abs() < 1e-9);
    }

    #[test]
    fn a_camera_sees_what_it_projects() {
        let cam = Cam {
            at: Pos2::new(500.0, 300.0),
            high: 400.0,
            turn: [-14.0, 24.0, -6.0],
        };
        let size = egui::vec2(1080.0, 1920.0);
        assert!((cam.project(cam.at, size) - Pos2::new(540.0, 960.0)).length() < 1e-3);
        for q in [
            Pos2::ZERO,
            Pos2::new(1080.0, 200.0),
            Pos2::new(300.0, 1920.0),
        ] {
            assert!((cam.project(cam.seen(q, size), size) - q).length() < 0.05);
            assert!(cam.view(size).contains(cam.seen(q, size)));
        }
        // Face on, the picture is `high` units tall.
        let flat = Cam {
            turn: [0.0; 3],
            ..cam
        };
        let top = flat.seen(Pos2::new(540.0, 0.0), size);
        assert!((top - Pos2::new(500.0, 100.0)).length() < 1e-3);
    }

    #[test]
    fn a_camera_travels_between_its_keys() {
        let key = |bar, high, go| Key {
            bar,
            at: String::new(),
            by: (10.0, 0.0),
            high,
            turn: [0.0; 3],
            go,
        };
        let keys = [key(40.0, 100.0, Go::Linear), key(42.0, 400.0, Go::Ease)];
        let places = [Pos2::ZERO, Pos2::new(100.0, 0.0)];
        assert_eq!(Cam::on(&keys, &places, 39.0).at, Pos2::new(10.0, 0.0));
        assert_eq!(Cam::on(&keys, &places, 40.0).high, 100.0);
        // Halfway the height is the ratio's middle.
        assert!((Cam::on(&keys, &places, 41.0).high - 200.0).abs() < 1e-3);
        let last = Cam::on(&keys, &places, 43.0);
        assert_eq!((last.at, last.high), (Pos2::new(110.0, 0.0), 400.0));
        for go in [Go::Ease, Go::In, Go::Out, Go::Linear] {
            assert_eq!((go.at(0.0), go.at(1.0)), (0.0, 1.0));
        }
    }

    #[test]
    fn a_film_draws_the_whole_view_on_its_surface() {
        let surface = egui::vec2(3840.0, 2160.0);
        for w in [220.0f32, 700.0, 2000.0] {
            let view = Rect::from_min_size(Pos2::ZERO, egui::vec2(w, w / 2.0));
            let z = film_zoom(view, surface);
            assert!(z * view.width() <= surface.x && z * view.height() <= surface.y);
            // At most one step of the ladder below the fit.
            assert!(z * 2f32.powf(0.26) * view.width() >= surface.x);
        }
    }

    #[test]
    fn the_shorts_keep_their_shape() {
        let list: ShotList =
            serde_json::from_str(include_str!("../../docs/promo/gantry-short.json")).unwrap();
        let state = load_patch(&list);
        let groups = groups(&list, &state);
        let g = grid();
        assert_eq!(list.cuts.len(), 4);
        for (name, cut) in &list.cuts {
            let film = cut.film.expect(name);
            let size = if name.ends_with("wide") {
                (1920, 1080)
            } else {
                (1080, 1920)
            };
            assert_eq!(film.size, size, "{name}");
            // On a tall picture above the bottom fifth, where a phone's player has its text.
            let lowest = if size.1 > size.0 { 0.75 } else { 0.9 };
            assert!((0.2..=lowest).contains(&film.caption), "{name}");
            let (a, b) = (cut.bars.0, cut.bars.1.unwrap());
            let secs = g.time(b) - g.time(a);
            assert!((12.0..=15.0).contains(&secs), "{name}: {secs} s");
            let end = cut.end.as_ref().expect(name);
            assert!((g.time(b) - g.time(end.bar) - 2.0).abs() < 0.02, "{name}");
            assert_eq!(end.lines, ["kabl", "by stcksmsh", "free, open source"]);
            // Cuts land on beats, one of them on the Drop's first kick at bar 40.
            assert_eq!(cut.shots[0].bar, a);
            assert!(cut.shots.iter().any(|s| s.bar == 40.0));
            for s in &cut.shots {
                assert_eq!((s.bar * 4.0).fract(), 0.0, "{name} {}", s.bar);
                assert_eq!(s.camera[0].bar, s.bar, "{name}");
                assert!(s.camera.windows(2).all(|k| k[0].bar < k[1].bar), "{name}");
                for f in s.frame.iter().chain(&s.select) {
                    assert!(groups.contains_key(f), "{name}: {f}");
                }
                if let Some(c) = &s.inside {
                    assert!(state.composites.values().any(|x| x.name == *c), "{c}");
                }
            }
            assert!(cut.captions.len() <= 1, "{name}");
        }
    }

    /// The OUT module's meter reads `live.master`, which the app fills
    /// from the peaks of each output block. The tool must do the same,
    /// or the meter stays blank for the whole video.
    #[test]
    fn the_output_meter_moves_in_a_loud_section() {
        let list: ShotList = serde_json::from_str(SHOTS).unwrap();
        let state = load_patch(&list);
        let none = Score {
            secs: 4.0,
            hits: vec![],
            cues: vec![],
        };
        let probe = Driver::new(&state, &none);
        let n = cues::cues(&state, probe.cue_id)
            .iter()
            .find(|c| c.name == "Drop" || c.name == "Peak")
            .expect("a loud cue")
            .n;
        let score = Score {
            secs: 4.0,
            hits: vec![],
            cues: vec![(0.0, n)],
        };
        let mut d = Driver::new(&state, &score);
        let mut ui = UiState::default();
        let mut morphs = Vec::new();
        for f in 1..=(3 * FPS) {
            run_to(
                &mut d,
                &mut ui,
                &mut morphs,
                f * STEP,
                f as f64 / FPS as f64,
            );
        }
        let floor = 10f32.powf(-48.0 / 20.0);
        assert!(
            ui.live.master.iter().all(|&l| l > floor),
            "{:?}",
            ui.live.master
        );
    }
}
