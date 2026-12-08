//! Offline render of a kabl patch driven by a bar-level cue score (`score.json`, schema
//! `kabl-score/1`): no audio device, no UI, deterministic. The `kabl-render` binary wraps
//! [`parse_score`] and [`render`].
//!
//! The score's events are played the way the editor plays them:
//! - `cue`: the cue's launch as the editor builds it (`crates/ui/src/cues.rs`: its banks, its
//!   picks' banks, its macro targets, its stored morph length), timed for the next bar from the
//!   middle of the bar before, so it lands on the event's downbeat. A cue at bar 0 is launched
//!   with its clock stopped, which arms it before the first sample.
//! - `macro`: a breakpoint ramp written with `PatchEngine::automate` once per block.
//! - `morph`: a composite snapshot recall as the editor's (`crates/ui/src/snapshots.rs`), its
//!   morph spread over the event's beats, starting in the block holding the downbeat.
//!
//! kabl has no global seed: random modules seed from their module ids, so a render is already
//! deterministic. The score's seed is checked against the caller's and reported, nothing more.

use basedrop::Collector;
use kabl_core::composite::MAX_MORPH_BEATS;
use kabl_core::{CompositeId, ModuleId, Op, ParamTarget, PatchState, PortRef};
use kabl_engine::graph::BLOCK;
use kabl_engine::morph::{MacroTarget, MorphPart, MorphTarget, MAX_MACRO_TARGETS, PART_TARGETS};
use kabl_engine::patch_engine::{Command, Launch, PatchEngine, Timing, MAX_TARGETS};
use kabl_engine::runtime::{runtime_changes, RuntimeTarget};
use kabl_modules::builtins::{Transport, CUES, MACROS};
use kabl_modules::{registry, ParamInfo, Taper};
use serde_json::Value;

/// The sample rates `render` accepts.
pub const SAMPLE_RATES: [u32; 3] = [44100, 48000, 96000];
/// Pulses (16ths) in a beat, as the editor counts morph lengths.
const PULSES_PER_BEAT: f32 = 4.0;
/// Part groups a cues module holds besides Sections (the editor's `cues::GROUPS`).
const GROUPS: usize = 4;
/// Voices the engine is built with, as the editor's.
const VOICES: usize = 8;

/// How a macro ramp moves from `from` (t = 0) to `to` (t = 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    /// t
    Lin,
    /// t², slow start
    Exp,
    /// 1 - (1 - t)², fast start
    Log,
    /// 3t² - 2t³ (smoothstep)
    Smooth,
}

impl Curve {
    fn at(self, t: f64) -> f64 {
        match self {
            Curve::Lin => t,
            Curve::Exp => t * t,
            Curve::Log => t * (2.0 - t),
            Curve::Smooth => t * t * (3.0 - 2.0 * t),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Launch cue `cue` (1-based).
    Cue { cue: usize },
    /// Ramp macro output `index` (0 = m1) of `module` (`None`: the patch's only macro module).
    Macro {
        index: u8,
        module: Option<ModuleId>,
        from: f32,
        to: f32,
        bars: u64,
        curve: Curve,
    },
    /// Recall `snapshot` of composite instance `composite`, morphing over `beats`.
    Morph {
        composite: CompositeId,
        snapshot: u64,
        beats: f32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// 0-based; the event happens on this bar's downbeat.
    pub bar: u64,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Score {
    pub tempo_bpm: f64,
    pub total_bars: u64,
    pub seed: u64,
    /// Sections are information only: their count.
    pub sections: usize,
    pub events: Vec<Event>,
}

impl Kind {
    fn name(&self) -> &'static str {
        match self {
            Kind::Cue { .. } => "cue",
            Kind::Macro { .. } => "macro",
            Kind::Morph { .. } => "morph",
        }
    }
}

fn whole(v: &Value) -> Option<u64> {
    v.as_u64()
}

/// An id written as a JSON number or a decimal string.
fn id(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

/// Parses `score.json`, checking everything that needs no patch. `seed` is the caller's
/// `--seed`, which the score's must equal.
pub fn parse_score(text: &str, seed: u64) -> Result<Score, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("score is not JSON: {e}"))?;
    let field = |k: &str| v.get(k).ok_or_else(|| format!("score has no \"{k}\""));
    if field("schema")?.as_str() != Some("kabl-score/1") {
        return Err(format!(
            "score schema is {}, expected \"kabl-score/1\"",
            field("schema")?
        ));
    }
    let tempo_bpm = number(field("tempo_bpm")?)
        .filter(|&t| t > 0.0)
        .ok_or("score tempo_bpm must be a positive number")?;
    let meter = field("meter")?;
    if meter
        .as_array()
        .map(|m| m.iter().map(whole).collect::<Vec<_>>())
        != Some(vec![Some(4), Some(4)])
    {
        return Err(format!("score meter {meter} is not supported: only [4, 4]"));
    }
    let total_bars = whole(field("total_bars")?)
        .filter(|&b| b > 0)
        .ok_or("score total_bars must be a whole number above 0")?;
    let score_seed = whole(field("seed")?).ok_or("score seed must be a whole number")?;
    if score_seed != seed {
        return Err(format!(
            "score seed {score_seed} does not match --seed {seed}"
        ));
    }
    let sections = match v.get("sections") {
        None => 0,
        Some(s) => s.as_array().ok_or("score sections must be a list")?.len(),
    };
    let mut events = Vec::new();
    for (i, e) in field("events")?
        .as_array()
        .ok_or("score events must be a list")?
        .iter()
        .enumerate()
    {
        let bar = e.get("bar").and_then(whole);
        let kind = e.get("type").and_then(Value::as_str).unwrap_or("?");
        let at = |msg: String| match bar {
            Some(b) => format!("score event {i} (bar {b}, {kind}): {msg}"),
            None => format!("score event {i} ({kind}): {msg}"),
        };
        let bar = bar.ok_or_else(|| at("bar must be a whole number".into()))?;
        if bar >= total_bars {
            return Err(at(format!("past the end of the score ({total_bars} bars)")));
        }
        let get = |k: &str| e.get(k).ok_or_else(|| at(format!("missing \"{k}\"")));
        let kind = match kind {
            "cue" => {
                let cue = whole(get("cue")?)
                    .filter(|c| (1..=CUES as u64).contains(c))
                    .ok_or_else(|| at(format!("unknown cue {}; cues are 1..{CUES}", e["cue"])))?;
                Kind::Cue { cue: cue as usize }
            }
            "macro" => {
                let m = whole(get("macro")?)
                    .filter(|m| (1..=MACROS as u64).contains(m))
                    .ok_or_else(|| at(format!("macro {} is not m1..m{MACROS}", e["macro"])))?;
                let unit = |k: &str| {
                    number(get(k)?)
                        .filter(|x| (0.0..=1.0).contains(x))
                        .ok_or_else(|| at(format!("\"{k}\" must be a number in 0..1")))
                };
                let (from, to) = (unit("from")?, unit("to")?);
                let bars = whole(get("bars")?)
                    .filter(|&b| b > 0)
                    .ok_or_else(|| at("\"bars\" must be a whole number above 0".into()))?;
                if bar + bars > total_bars {
                    return Err(at(format!(
                        "the ramp ends on bar {}, past the end of the score ({total_bars} bars)",
                        bar + bars
                    )));
                }
                let curve = match get("curve")?.as_str() {
                    Some("lin") => Curve::Lin,
                    Some("exp") => Curve::Exp,
                    Some("log") => Curve::Log,
                    Some("smooth") => Curve::Smooth,
                    _ => {
                        return Err(at(format!(
                            "unknown curve {}; use lin, exp, log or smooth",
                            e["curve"]
                        )))
                    }
                };
                let module = match e.get("module") {
                    None => None,
                    Some(m) => Some(id(m).ok_or_else(|| at(format!("bad module id {m}")))?),
                };
                Kind::Macro {
                    index: m as u8 - 1,
                    module,
                    from: from as f32,
                    to: to as f32,
                    bars,
                    curve,
                }
            }
            "morph" => {
                let composite = id(get("composite")?)
                    .ok_or_else(|| at(format!("bad composite id {}", e["composite"])))?;
                let snapshot = id(get("snapshot")?)
                    .ok_or_else(|| at(format!("bad snapshot id {}", e["snapshot"])))?;
                let beats = number(get("beats")?)
                    .filter(|b| (0.0..=MAX_MORPH_BEATS as f64).contains(b))
                    .ok_or_else(|| {
                        at(format!(
                            "\"beats\" must be a number in 0..{MAX_MORPH_BEATS}"
                        ))
                    })?;
                if bar as f64 * 4.0 + beats > total_bars as f64 * 4.0 {
                    return Err(at(format!(
                        "the morph runs past the end of the score ({total_bars} bars)"
                    )));
                }
                Kind::Morph {
                    composite,
                    snapshot,
                    beats: beats as f32,
                }
            }
            other => return Err(at(format!("unknown event type \"{other}\""))),
        };
        events.push(Event { bar, kind });
    }
    Ok(Score {
        tempo_bpm,
        total_bars,
        seed,
        sections,
        events,
    })
}

/// A cue as the editor reads it from the `cues` module (`crates/ui/src/cues.rs`, `cues()`).
#[derive(Clone, Debug)]
struct Cue {
    clock: Option<ModuleId>,
    targets: Vec<(ModuleId, u8)>,
    macros: Vec<MacroTarget>,
    morph_beats: f32,
}

fn key(n: usize, rest: &str) -> String {
    format!("cue{n}.{rest}")
}

fn exists(state: &PatchState, id: ModuleId, kind: &str) -> bool {
    state.modules.get(&id).is_some_and(|m| m.kind == kind)
}

/// Cue `n` of cues module `id`, `None` when it is not defined.
fn cue(state: &PatchState, id: ModuleId, n: usize) -> Option<Cue> {
    let m = state.modules.get(&id)?;
    if !m.params.contains_key(&key(n, "on")) {
        return None;
    }
    let under = |prefix: String| {
        let len = prefix.len();
        m.params
            .range(prefix.clone()..)
            .take_while(move |(k, _)| k.starts_with(&prefix))
            .map(move |(k, &v)| (&k[len..], v))
    };
    let targets = under(key(n, "seq."))
        .filter_map(|(k, v)| {
            let seq: ModuleId = k.parse().ok()?;
            (exists(state, seq, "seq") || exists(state, seq, "drum.grid"))
                .then_some((seq, v.round().clamp(0.0, 3.0) as u8))
        })
        .collect();
    let macros = under(key(n, "macro."))
        .filter_map(|(k, v)| {
            let (module, out) = k.split_once('.')?;
            let (module, out): (ModuleId, u8) = (module.parse().ok()?, out.parse().ok()?);
            (out < MACROS as u8 && exists(state, module, "macro")).then_some(MacroTarget {
                id: module,
                index: out,
                value: v.clamp(0.0, 1.0),
            })
        })
        .collect();
    Some(Cue {
        clock: m
            .params
            .get(&key(n, "clock"))
            .map(|&v| v as ModuleId)
            .filter(|&c| exists(state, c, "clock")),
        targets,
        macros,
        morph_beats: m
            .params
            .get(&key(n, "morph"))
            .map_or(0.0, |v| v.clamp(0.0, MAX_MORPH_BEATS)),
    })
}

/// The group of cue `n`: 0 (Sections) unless `cue<N>.group` names a part group that exists.
fn group_of(state: &PatchState, id: ModuleId, n: usize) -> usize {
    let Some(m) = state.modules.get(&id) else {
        return 0;
    };
    m.params
        .get(&key(n, "group"))
        .map(|&v| v.round() as usize)
        .filter(|&g| (1..=GROUPS).contains(&g) && m.params.contains_key(&format!("group{g}.on")))
        .unwrap_or(0)
}

/// The cue section `n` launches along with it in each part group, in group order.
fn picks(state: &PatchState, id: ModuleId, n: usize) -> Vec<(usize, usize)> {
    let Some(m) = state.modules.get(&id) else {
        return Vec::new();
    };
    if group_of(state, id, n) != 0 {
        return Vec::new();
    }
    (1..=GROUPS)
        .filter_map(|g| {
            let p = m.params.get(&key(n, &format!("pick.{g}")))?.round() as usize;
            (m.params.contains_key(&key(p, "on")) && group_of(state, id, p) == g).then_some((g, p))
        })
        .collect()
}

/// Cue `n` with its picks' targets merged in where it sets none itself, as the editor's
/// `merged`: a pick that would not fit one launch is left out whole. Returns the groups left
/// out.
fn merged(state: &PatchState, id: ModuleId, n: usize) -> Option<(Cue, Vec<usize>)> {
    let mut union = cue(state, id, n)?;
    let mut skipped = Vec::new();
    for (g, p) in picks(state, id, n) {
        let Some(pick) = cue(state, id, p) else {
            continue;
        };
        let targets: Vec<_> = pick
            .targets
            .iter()
            .filter(|&&(s, _)| !union.targets.iter().any(|&(u, _)| u == s))
            .copied()
            .collect();
        let macros: Vec<_> = pick
            .macros
            .iter()
            .filter(|m| {
                !union
                    .macros
                    .iter()
                    .any(|u| (u.id, u.index) == (m.id, m.index))
            })
            .copied()
            .collect();
        let fits = |have: usize, add: usize, max: usize| add == 0 || have + add <= max;
        if fits(union.targets.len(), targets.len(), MAX_TARGETS)
            && fits(union.macros.len(), macros.len(), MAX_MACRO_TARGETS)
        {
            union.targets.extend(targets);
            union.macros.extend(macros);
        } else {
            skipped.push(g);
        }
    }
    Some((union, skipped))
}

/// What a render did, for the report line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub frames: usize,
    /// Events applied: cue, macro, morph.
    pub cues: usize,
    pub macros: usize,
    pub morphs: usize,
    pub warnings: Vec<String>,
}

pub struct Rendered {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub report: Report,
}

struct Ramp {
    slot: usize,
    target: RuntimeTarget,
    from: f32,
    to: f32,
    /// Samples, rounded like the render's length, so a ramp ending on the last bar ends no
    /// later than the last block and writes `to`.
    start: f64,
    end: f64,
    curve: Curve,
    done: bool,
}

struct Recall {
    block: usize,
    composite: CompositeId,
    snapshot: u64,
    beats: f32,
    clock: ModuleId,
}

/// Everything the render does, checked against the patch.
struct Plan {
    /// Launches armed before the first block (cues at bar 0), with their clocks.
    first: Vec<Launch>,
    /// (block, launch): issued before that block.
    launches: Vec<(usize, Launch)>,
    ramps: Vec<Ramp>,
    recalls: Vec<Recall>,
    warnings: Vec<String>,
}

/// The sample of bar `bar`'s downbeat (fractional).
fn bar_sample(score: &Score, sr: u32, bar: f64) -> f64 {
    bar * 240.0 * sr as f64 / score.tempo_bpm
}

fn block_of(sample: f64) -> usize {
    (sample.max(0.0) / BLOCK as f64).floor() as usize
}

fn of_kind<'a>(state: &'a PatchState, kind: &'a str) -> impl Iterator<Item = ModuleId> + 'a {
    state
        .modules
        .iter()
        .filter(move |(_, m)| m.kind == kind)
        .map(|(&id, _)| id)
}

fn param_value(state: &PatchState, id: ModuleId, p: &ParamInfo) -> f32 {
    state.modules[&id]
        .params
        .get(p.name)
        .copied()
        .unwrap_or(p.default)
}

fn plan(state: &PatchState, score: &Score, sr: u32) -> Result<Plan, String> {
    let clocks: Vec<ModuleId> = of_kind(state, "clock").collect();
    let Some(&first_clock) = clocks.first() else {
        return Err("patch has no clock; the score needs one".into());
    };
    let bpm_info = &kabl_modules::builtins::CLOCK_INFO.params[0];
    for &c in &clocks {
        let bpm = param_value(state, c, bpm_info);
        if bpm != score.tempo_bpm as f32 {
            return Err(format!(
                "tempo mismatch: clock {c} runs at {bpm} bpm, the score at {} bpm",
                score.tempo_bpm
            ));
        }
    }
    let cue_modules: Vec<ModuleId> = of_kind(state, "cues").collect();
    let macro_modules: Vec<ModuleId> = of_kind(state, "macro").collect();
    let bar_len = bar_sample(score, sr, 1.0);
    let mut p = Plan {
        first: Vec::new(),
        launches: Vec::new(),
        ramps: Vec::new(),
        recalls: Vec::new(),
        warnings: Vec::new(),
    };
    // (module, index, start bar, end bar, event) of every ramp, for the overlap check.
    let mut lanes: Vec<(ModuleId, u8, u64, u64, usize)> = Vec::new();
    let mut slots: Vec<(ModuleId, u8)> = Vec::new();
    for (i, e) in score.events.iter().enumerate() {
        let at = |msg: String| format!("score event {i} (bar {}, {}): {msg}", e.bar, e.kind.name());
        match e.kind {
            Kind::Cue { cue: n } => {
                let &[cues] = &cue_modules[..] else {
                    return Err(at(match cue_modules.len() {
                        0 => "the patch has no cues module".into(),
                        k => format!("the patch has {k} cues modules; the score needs one"),
                    }));
                };
                let (cue, skipped) =
                    merged(state, cues, n).ok_or_else(|| at(format!("unknown cue {n}")))?;
                if !skipped.is_empty() {
                    p.warnings.push(at(format!(
                        "picks of groups {skipped:?} left out, over the launch limit"
                    )));
                }
                let clock = cue
                    .clock
                    .ok_or_else(|| at(format!("cue {n} has no reference clock")))?;
                if cue.targets.is_empty() && cue.macros.is_empty() {
                    return Err(at(format!("cue {n} sets no sequencer and no macro")));
                }
                let l = Launch::new(clock, Timing::NextBar, &cue.targets)
                    .with_macros(&cue.macros, cue.morph_beats * PULSES_PER_BEAT);
                if e.bar == 0 {
                    p.first.push(l);
                } else {
                    // Mid-bar before: the next bar from there is the event's.
                    let s = bar_sample(score, sr, e.bar as f64) - bar_len / 2.0;
                    p.launches.push((block_of(s), l));
                }
            }
            Kind::Macro {
                index,
                module,
                from,
                to,
                bars,
                curve,
            } => {
                let id = match (module, &macro_modules[..]) {
                    (Some(m), _) if exists(state, m, "macro") => m,
                    (Some(m), _) => return Err(at(format!("module {m} is not a macro module"))),
                    (None, [m]) => *m,
                    (None, []) => return Err(at("the patch has no macro module".into())),
                    (None, ms) => {
                        return Err(at(format!(
                            "the patch has {} macro modules ({ms:?}); name one with \"module\"",
                            ms.len()
                        )))
                    }
                };
                let end = e.bar + bars;
                if let Some(&(.., s, x, j)) = lanes
                    .iter()
                    .find(|&&(m, k, s, x, _)| (m, k) == (id, index) && s < end && e.bar < x)
                {
                    return Err(at(format!(
                        "ramp on m{} overlaps the ramp of event {j} (bars {s}..{x})",
                        index + 1
                    )));
                }
                lanes.push((id, index, e.bar, end, i));
                // One automation slot per macro output (at most 8 per macro module).
                let slot = match slots.iter().position(|&s| s == (id, index)) {
                    Some(s) => s,
                    None => {
                        slots.push((id, index));
                        slots.len() - 1
                    }
                };
                p.ramps.push(Ramp {
                    slot,
                    target: RuntimeTarget::Param {
                        id,
                        kind: "macro",
                        index: index as u16,
                    },
                    from,
                    to,
                    start: bar_sample(score, sr, e.bar as f64).round(),
                    end: bar_sample(score, sr, end as f64).round(),
                    curve,
                    done: false,
                });
            }
            Kind::Morph {
                composite,
                snapshot,
                beats,
            } => {
                let c = state
                    .composites
                    .get(&composite)
                    .ok_or_else(|| at(format!("unknown composite instance {composite}")))?;
                let s = c
                    .snapshots
                    .iter()
                    .find(|s| s.id == snapshot)
                    .ok_or_else(|| {
                        at(format!("composite {composite} has no snapshot {snapshot}"))
                    })?;
                // The snapshot's own clock, else the patch's first.
                let clock = s
                    .clock
                    .filter(|&k| exists(state, k, "clock"))
                    .unwrap_or(first_clock);
                p.recalls.push(Recall {
                    block: block_of(bar_sample(score, sr, e.bar as f64)),
                    composite,
                    snapshot,
                    beats,
                    clock,
                });
            }
        }
    }
    Ok(p)
}

/// Range and stepping of the param a control exposure aliases, as the editor's
/// `panels::param_info`: a module param, or a route's amount.
fn control_info(state: &PatchState, target: &PortRef) -> Option<(ParamTarget, f32, f32, bool)> {
    match target {
        PortRef::Param { id, param } => {
            let info = registry::info_for(&state.modules.get(id)?.kind)?;
            let p = info.params.iter().find(|p| p.name == param)?;
            Some((
                ParamTarget::Module {
                    id: *id,
                    param: param.clone(),
                },
                p.min,
                p.max,
                p.taper == Taper::Stepped,
            ))
        }
        PortRef::CableParam { cable, param }
            if param == kabl_engine::compile::DEPTH && state.cables.contains_key(cable) =>
        {
            Some((
                ParamTarget::Cable {
                    id: *cable,
                    param: param.clone(),
                },
                -1.0,
                1.0,
                false,
            ))
        }
        _ => None,
    }
}

/// What recalling a snapshot does to the engine.
enum Recalled {
    /// No control changes.
    Nothing,
    Morph(Vec<MorphPart>),
    /// A change only a compile can make: the new document, which jumps.
    Compile,
}

/// Recalls `r` on the document `doc` as the editor's `snapshots::recall` does: every exposed
/// control the snapshot holds a value for is set to it (clamped, a stepped one rounded, a
/// mapped one moving all its targets), and the runtime changes morph from where they are.
/// `doc` becomes the recalled document.
fn recall(doc: &mut PatchState, engine: &PatchEngine, r: &Recall, seq: u32) -> Recalled {
    let before = doc.clone();
    let c = &before.composites[&r.composite];
    let s = c.snapshots.iter().find(|s| s.id == r.snapshot).unwrap();
    let round =
        |v: f32, lo: f32, hi: f32, stepped: bool| if stepped { v.round() } else { v }.clamp(lo, hi);
    for (k, &v) in &s.values {
        let Some(e) = c.controls.get(k) else {
            continue;
        };
        let Some((target, lo, hi, stepped)) = control_info(&before, &e.target) else {
            continue;
        };
        let to = round(v, lo, hi, stepped);
        let mut writes: Vec<(ParamTarget, f32)> = match &e.mapping {
            Some(m) => {
                let shown = m.display.at(m.scales[0].position(to));
                e.moved_to(shown)
                    .unwrap_or_default()
                    .into_iter()
                    .zip(e.targets())
                    .filter_map(|((t, v), port)| {
                        let (_, lo, hi, stepped) = control_info(&before, port)?;
                        let v = round(v, lo, hi, stepped);
                        v.is_finite().then_some((t, v))
                    })
                    .collect()
            }
            None => Vec::new(),
        };
        writes.retain(|(t, _)| *t != target);
        writes.push((target, to));
        for (target, value) in writes {
            doc.apply(&Op::SetParam { target, value });
        }
    }
    let (Some(to), Some(from)) = (runtime_changes(&before, doc), runtime_changes(doc, &before))
    else {
        return Recalled::Compile;
    };
    if to.is_empty() {
        return Recalled::Nothing;
    }
    let mut moving = Vec::new();
    engine.param_morphs(|t, v, _, _| moving.push((t, v)));
    let targets: Vec<MorphTarget> = to
        .iter()
        .zip(&from)
        .filter(|((a, _), (b, _))| a == b)
        .map(|(&(target, to), &(_, from))| MorphTarget {
            target,
            from: moving
                .iter()
                .find(|(t, _)| *t == target)
                .map_or(from, |&(_, v)| v),
            to,
        })
        .collect();
    let n = targets.chunks(PART_TARGETS).len();
    Recalled::Morph(
        targets
            .chunks(PART_TARGETS)
            .enumerate()
            .map(|(i, chunk)| {
                let mut part = MorphPart {
                    seq,
                    last: i + 1 == n,
                    clock: r.clock,
                    pulses: r.beats * PULSES_PER_BEAT,
                    count: chunk.len() as u8,
                    targets: [chunk[0]; PART_TARGETS],
                };
                part.targets[..chunk.len()].copy_from_slice(chunk);
                part
            })
            .collect(),
    )
}

/// Renders `state` under `score` at `sr`: stereo, exactly `total_bars` bars long.
pub fn render(state: &PatchState, score: &Score, sr: u32) -> Result<Rendered, String> {
    if !SAMPLE_RATES.contains(&sr) {
        return Err(format!(
            "sample rate {sr} is not supported: use 44100, 48000 or 96000"
        ));
    }
    let mut plan = plan(state, score, sr)?;
    let frames = bar_sample(score, sr, score.total_bars as f64).round() as usize;
    let collector = Collector::new();
    let handle = collector.handle();
    let mut e = PatchEngine::new(&handle, state, sr as f32, VOICES)
        .map_err(|err| format!("patch does not compile: {err:?}"))?;
    let mut report = Report {
        frames,
        warnings: std::mem::take(&mut plan.warnings),
        ..Report::default()
    };
    // Cues at bar 0: armed on stopped clocks, which then run from the first sample.
    let mut stopped: Vec<ModuleId> = plan.first.iter().map(|l| l.clock).collect();
    stopped.sort_unstable();
    stopped.dedup();
    for &c in &stopped {
        e.transport(c, Transport::Stop);
    }
    for l in &plan.first {
        e.launch(l);
        report.cues += 1;
    }
    for &c in &stopped {
        e.transport(c, Transport::Run);
    }
    let mut doc = state.clone();
    let (mut left, mut right) = (Vec::with_capacity(frames), Vec::with_capacity(frames));
    let (mut l, mut r) = ([0f32; BLOCK], [0f32; BLOCK]);
    let mut seq = 0;
    for block in 0..frames.div_ceil(BLOCK) {
        let start = (block * BLOCK) as f64;
        for rc in plan.recalls.iter().filter(|rc| rc.block == block) {
            seq += 1;
            match recall(&mut doc, &e, rc, seq) {
                Recalled::Nothing => {}
                Recalled::Morph(parts) => {
                    for part in &parts {
                        e.command(&Command::Morph(*part));
                    }
                }
                Recalled::Compile => {
                    report.warnings.push(format!(
                        "snapshot {} of composite {} changes what only a recompile can: it jumps",
                        rc.snapshot, rc.composite
                    ));
                    let g = e
                        .build_swap(&handle, &doc)
                        .map_err(|err| format!("recalled patch does not compile: {err:?}"))?;
                    e.receive_swap(g);
                }
            }
            report.morphs += 1;
        }
        for (_, launch) in plan.launches.iter().filter(|(b, _)| *b == block) {
            e.launch(launch);
            report.cues += 1;
        }
        for ramp in plan.ramps.iter_mut().filter(|r| !r.done) {
            // The value at the block's end: the last block of the ramp writes `to`.
            let end = start + BLOCK as f64;
            if end <= ramp.start {
                continue;
            }
            let t = ((end - ramp.start) / (ramp.end - ramp.start)).clamp(0.0, 1.0);
            let v = ramp.from as f64 + (ramp.to - ramp.from) as f64 * ramp.curve.at(t);
            e.automate(ramp.slot, ramp.target, v as f32);
            if t >= 1.0 {
                ramp.done = true;
                report.macros += 1;
            }
        }
        e.process_block(&mut l, &mut r);
        let n = (frames - block * BLOCK).min(BLOCK);
        left.extend_from_slice(&l[..n]);
        right.extend_from_slice(&r[..n]);
    }
    Ok(Rendered {
        left,
        right,
        report,
    })
}
