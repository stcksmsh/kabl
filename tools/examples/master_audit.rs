//! Measures what every factory preset's master chain does to its mix (docs/presets/MASTER-AUDIT.md).
//!
//! ```sh
//! cargo run -p kabl-tools --example master_audit -- [preset ...]
//! cargo run -p kabl-tools --example master_audit -- --patches DIR --phrases FILE \
//!     --window FROM+SECS gantry
//! ```
//!
//! Every preset plays its clip input: the phrase (and, for the songs, the cue run) that its
//! generator's `phrases` command writes (`PP_RUN=1`, so the pieces play their whole run), with
//! every clock stopped at the start and run from 0.5 s, as the clips render. The run with no
//! preset named covers every folder under `patches/presets/` and rewrites the generated part of
//! MASTER-AUDIT.md; a run naming presets, or with `--patches`, `--phrases` or `--window`, only
//! prints its rows. `--window` measures `SECS` seconds from `FROM` (seconds from the render's
//! start) instead of the whole render.
//!
//! The master is read from the patch graph: from the `out` module upstream along audio inputs
//! (a compressor's sidechain does not count) to the final mix point, the first module where two
//! signals meet. A `join` of two mixers is that point when the mixers sum more than one source.
//! A preset with one part has no mixer there; the walk stops at the voice sum, where it reaches a
//! module the compiler instances per voice. In a one-part preset every stage up to the last
//! compressor, drive or bitcrusher after the voice sum shapes the voice and is part of the sound,
//! not master; a limiter is a master catch, so the voice stops at the first one. `split`, `join` and one-input `mixer`s are
//! wiring, not master.
//!
//! Each preset is rendered as stored (out), with the master's gain-riding and drive stages
//! bypassed and its linear stages kept (in), with the whole master bypassed (pre-master), and
//! with each part alone at the mix point through the whole master. Bypassed modules stay in the
//! rack, rewired around, so every module id and the noise seeded from it stay the same.
//! - pre-master peak: the sample peak of the pre-master render, dBFS.
//! - gain reduction: per 50 ms the least-squares gain of out against in; the reduction is the
//!   loosest 5 % of those gains (95th percentile) minus each, max and mean over the frames.
//! - drive residual: the part of out no single gain per 50 ms explains, median over the frames.
//! - crest factor: sample peak over RMS, in and out, both over the frames above -60 dBFS.
//! - intermodulation residual: out minus the sum of the parts alone, relative to out.
//! - voice GR: in a one-part preset, the gain reduction (max) of its voice compressors, measured
//!   at the voice's end: the pre-master render against it with the voice compressors bypassed.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use basedrop::Collector;
use kabl_core::{CableId, ModuleId, PatchState, PortRef};
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::KeyEvent;
use kabl_engine::patch_engine::{Command, PatchEngine, Timing};
use kabl_modules::builtins::Transport;
use kabl_modules::info::{PortDirection, PortType, Rate};
use kabl_modules::registry;
use kabl_ui::cues;

const SR: f32 = 48000.0;
/// The generators, `tools/examples/presets_<family>.rs`.
const FAMILIES: [&str; 7] = [
    "bass_lead",
    "groove",
    "keys_pluck",
    "pad",
    "piece",
    "pilot",
    "voice",
];
/// The first cue pad's CC in the phrases' cue runs (cue 1).
const CUE_CC: u64 = 40;
/// Gain-riding and drive stages: bypassed for the "in" render.
const DYNAMIC: [&str; 4] = ["compressor", "limiter", "drive", "bitcrusher"];
/// Stages that saturate or distort whatever passes them (the ladder's input stage is a tanh).
const SATURATING: [&str; 3] = ["drive", "bitcrusher", "filter.ladder"];
/// After a one-part preset's voice sum, these shape the voice: part of the sound, not master.
const VOICE: [&str; 3] = ["compressor", "drive", "bitcrusher"];
/// Measurement frame: 50 ms.
const FRAME: usize = 2400;
/// Frames under this level (dBFS RMS of the in render) are left out of every measure.
const GATE_DB: f64 = -60.0;

/// The verdict thresholds (docs/presets/MASTER-AUDIT.md explains each).
const MAX_PEAK_DB: f64 = -3.0;
const MAX_GR_MEAN_DB: f64 = 1.0;
const MAX_GR_MAX_DB: f64 = 3.0;
const MAX_CREST_DROP_DB: f64 = 2.0;
const MAX_IM_DB: f64 = -30.0;
/// A voice compressor reducing more than this is flagged "check by ear", neither ok nor FAIL.
const MAX_VOICE_GR_DB: f64 = 6.0;

const BEGIN: &str = "<!-- master_audit: generated, begin -->";
const END: &str = "<!-- master_audit: generated, end -->";

struct Hit(f32, u8, Option<u8>);

struct Input {
    family: String,
    secs: f32,
    hits: Vec<Hit>,
    /// (cue number, launch time in seconds).
    cues: Vec<(usize, f32)>,
}

/// Where the master starts, as read from the graph.
enum Mix {
    /// A mixer, or a join of two mixers, summing these parts: each part is the cables into one
    /// input port (of both mixers).
    Parts(String, Vec<Vec<CableId>>),
    /// One part: the walk reached a voice-rate module or a source.
    Single(String),
    /// Two signals meet in something that is not a sum.
    Ambiguous(String),
}

struct Master {
    mix: Mix,
    /// A one-part preset's voice stages after the voice sum, in signal order.
    voice: Vec<ModuleId>,
    /// The master's modules, from the mix point to the output.
    chain: Vec<ModuleId>,
}

fn ports(kind: &str, dir: PortDirection) -> Vec<&'static str> {
    let info = registry::info_for(kind).unwrap_or_else(|| panic!("unknown module kind {kind}"));
    info.ports
        .iter()
        .filter(|p| p.direction == dir && p.port_type == PortType::Audio && p.name != "sc")
        .map(|p| p.name)
        .collect()
}

/// The audio cables into `id` (sidechain left out): (cable, port, source module, source port).
fn audio_in(state: &PatchState, id: ModuleId) -> Vec<(CableId, String, ModuleId, String)> {
    let inputs = ports(&state.modules[&id].kind, PortDirection::Input);
    state
        .cables
        .iter()
        .filter_map(|(&c, cable)| match (&cable.from, &cable.to) {
            (PortRef::Module { id: from, port: fp }, PortRef::Module { id: to, port: tp })
                if *to == id && inputs.contains(&tp.as_str()) =>
            {
                Some((c, tp.clone(), *from, fp.clone()))
            }
            _ => None,
        })
        .collect()
}

fn label(state: &PatchState, id: ModuleId) -> String {
    format!("{}#{id}", state.modules[&id].kind)
}

fn sources(ins: &[(CableId, String, ModuleId, String)]) -> BTreeSet<ModuleId> {
    ins.iter().map(|i| i.2).collect()
}

/// The parts a mixer (or two, L and R) sums: the cables into each input port.
fn parts(state: &PatchState, mixers: &[ModuleId]) -> Vec<Vec<CableId>> {
    let mut by_port: BTreeMap<String, Vec<CableId>> = BTreeMap::new();
    for &m in mixers {
        for (c, port, _, _) in audio_in(state, m) {
            by_port.entry(port).or_default().push(c);
        }
    }
    by_port.into_values().collect()
}

/// The modules instanced per voice, by the compiler's rule (`voiced_modules` in
/// crates/engine/src/compile.rs): voice-rate modules a `midi.in` reaches through voice-rate
/// modules.
fn voiced(state: &PatchState) -> BTreeSet<ModuleId> {
    let voice_rate = |id: ModuleId| {
        registry::info_for(&state.modules[&id].kind).map(|i| i.rate) == Some(Rate::Voice)
    };
    let mut voiced: BTreeSet<ModuleId> = state
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "midi.in")
        .map(|(&id, _)| id)
        .collect();
    loop {
        let before = voiced.len();
        for c in state.cables.values() {
            if let (Some(from), Some(to)) = (c.from.module_id(), c.to.module_id()) {
                if voiced.contains(&from) && voice_rate(to) {
                    voiced.insert(to);
                }
            }
        }
        if voiced.len() == before {
            return voiced;
        }
    }
}

fn find_master(state: &PatchState) -> Result<Master, String> {
    let voiced = voiced(state);
    let outs: Vec<ModuleId> = state
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "out")
        .map(|(&id, _)| id)
        .collect();
    let [out] = outs[..] else {
        return Err(format!("{} out modules", outs.len()));
    };
    let mut chain = Vec::new();
    let mut seen = BTreeSet::new();
    let mut cur = out;
    let mix = loop {
        if !seen.insert(cur) {
            break Mix::Ambiguous(format!("a loop at {}", label(state, cur)));
        }
        let kind = state.modules[&cur].kind.as_str();
        let ins = audio_in(state, cur);
        let srcs = sources(&ins);
        if kind == "join" && srcs.len() == 2 {
            let pair: Vec<ModuleId> = srcs.into_iter().collect();
            if pair.iter().any(|&m| state.modules[&m].kind != "mixer") {
                break Mix::Ambiguous(format!(
                    "{} joins two chains: {} and {}",
                    label(state, cur),
                    label(state, pair[0]),
                    label(state, pair[1])
                ));
            }
            let summed: BTreeSet<ModuleId> = pair
                .iter()
                .flat_map(|&m| sources(&audio_in(state, m)))
                .collect();
            if summed.len() == 1 {
                cur = *summed.first().unwrap();
                continue;
            }
            break Mix::Parts(
                format!("{} + {}", label(state, pair[0]), label(state, pair[1])),
                parts(state, &pair),
            );
        }
        match srcs.len() {
            0 => break Mix::Single(format!("source {}", label(state, cur))),
            1 => {
                if cur != out && !matches!(kind, "split" | "join" | "mixer") {
                    chain.push(cur);
                }
                let src = *srcs.first().unwrap();
                if voiced.contains(&src) {
                    break Mix::Single(format!("voice sum after {}", label(state, src)));
                }
                cur = src;
            }
            _ if kind == "mixer" => break Mix::Parts(label(state, cur), parts(state, &[cur])),
            _ => {
                break Mix::Ambiguous(format!(
                    "{} takes {} signals and is not a mixer",
                    label(state, cur),
                    srcs.len()
                ))
            }
        }
    };
    chain.reverse();
    let voice = match mix {
        Mix::Single(_) => {
            let kinds: Vec<&str> = chain
                .iter()
                .map(|id| state.modules[id].kind.as_str())
                .collect();
            let k = voice_len(&kinds);
            chain.drain(..k).collect()
        }
        _ => Vec::new(),
    };
    Ok(Master { mix, voice, chain })
}

/// How many of a one-part chain's stages (in signal order from the voice sum) are voice: up to
/// the last `VOICE` kind, but never a limiter or anything after it, which stay master.
fn voice_len(kinds: &[&str]) -> usize {
    let stop = kinds
        .iter()
        .position(|&k| k == "limiter")
        .unwrap_or(kinds.len());
    kinds[..stop]
        .iter()
        .rposition(|k| VOICE.contains(k))
        .map_or(0, |k| k + 1)
}

/// `state` with each of `ids` taken out of the signal path: whatever its audio output fed now
/// takes its audio input's source. The modules stay in the rack.
fn bypass(state: &PatchState, ids: &[ModuleId]) -> Result<PatchState, String> {
    let mut s = state.clone();
    for &id in ids {
        let ins = audio_in(&s, id);
        let [(_, _, src, src_port)] = &ins[..] else {
            return Err(format!("{} has {} audio inputs", label(&s, id), ins.len()));
        };
        let outs = ports(&s.modules[&id].kind, PortDirection::Output);
        let [out_port] = outs[..] else {
            return Err(format!(
                "{} has {} audio outputs",
                label(&s, id),
                outs.len()
            ));
        };
        let new_from = PortRef::Module {
            id: *src,
            port: src_port.clone(),
        };
        for cable in s.cables.values_mut() {
            if matches!(&cable.from, PortRef::Module { id: f, port } if *f == id && port == out_port)
            {
                cable.from = new_from.clone();
            }
        }
    }
    Ok(s)
}

/// What `render` sends the engine, at a time.
enum Event {
    Clock(ModuleId, Transport),
    Command(Box<Command>),
}

/// Plays `input` as the clips do: clocks stopped, then run from 0.5 s; each cue launched at its
/// time (the first at once); the phrase's keys at their times. Clocks and cues go into one
/// time-ordered schedule, sent in the block they fall in.
fn render(state: &PatchState, input: &Input) -> Result<(Vec<f32>, Vec<f32>), String> {
    let collector = Collector::new();
    let mut engine = PatchEngine::new(&collector.handle(), state, SR, 8)
        .map_err(|e| format!("compile: {e:?}"))?;
    let mut events: Vec<(f32, Event)> = Vec::new();
    for (&id, _) in state.modules.iter().filter(|(_, m)| m.kind == "clock") {
        events.push((0.0, Event::Clock(id, Transport::Stop)));
        events.push((0.5, Event::Clock(id, Transport::Run)));
    }
    if let Some((&id, _)) = state.modules.iter().find(|(_, m)| m.kind == "cues") {
        for (i, &(n, at)) in input.cues.iter().enumerate() {
            let mut cmds = Vec::new();
            cues::launch_stored(&mut cmds, state, id, n)?;
            for mut cmd in cmds {
                if let (Command::Launch(la), 0) = (&mut cmd, i) {
                    la.timing = Timing::Now;
                }
                events.push((at, Event::Command(Box::new(cmd))));
            }
        }
    }
    // Stable, so a clock's stop stays ahead of its run and a cue's commands keep their order.
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut events = events.into_iter().peekable();
    let mut keys: Vec<&Hit> = input.hits.iter().collect();
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut keys = keys.into_iter().peekable();
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    for b in 1..=(input.secs * SR) as usize / BLOCK {
        let end = (b * BLOCK) as f32 / SR;
        while let Some((_, e)) = events.next_if(|e| e.0 < end) {
            match e {
                Event::Clock(id, t) => engine.transport(id, t),
                Event::Command(cmd) => engine.command(&cmd),
            }
        }
        while let Some(h) = keys.next_if(|h| h.0 < end) {
            engine.key(match h.2 {
                Some(velocity) => KeyEvent::On {
                    note: h.1,
                    velocity,
                },
                None => KeyEvent::Off { note: h.1 },
            });
        }
        engine.process_block(&mut l, &mut r);
        left.extend_from_slice(&l);
        right.extend_from_slice(&r);
    }
    Ok((left, right))
}

/// A stereo render, cut to the measured window.
type Audio = (Vec<f32>, Vec<f32>);

fn db(x: f64) -> f64 {
    10.0 * x.max(1e-30).log10()
}

fn peak(a: &Audio, i: std::ops::Range<usize>) -> f32 {
    a.0[i.clone()]
        .iter()
        .chain(&a.1[i])
        .fold(0.0f32, |m, s| m.max(s.abs()))
}

fn peak_db(a: &Audio) -> f64 {
    2.0 * db(peak(a, 0..a.0.len()) as f64)
}

fn energy(a: &Audio, i: std::ops::Range<usize>) -> f64 {
    a.0[i.clone()]
        .iter()
        .chain(&a.1[i])
        .map(|&s| (s as f64).powi(2))
        .sum()
}

fn percentile(v: &[f64], q: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s[((s.len() - 1) as f64 * q).round() as usize]
}

/// The measures of out against in (see the module doc).
struct Dynamics {
    gr_max: f64,
    gr_mean: f64,
    drive_db: f64,
    crest_in: f64,
    crest_out: f64,
}

fn dynamics(input: &Audio, output: &Audio) -> Option<Dynamics> {
    let n = input.0.len().min(output.0.len());
    let (mut gains, mut residuals) = (Vec::new(), Vec::new());
    let (mut e_in, mut e_out, mut count) = (0.0, 0.0, 0usize);
    // Peaks over the same gated frames as the RMS, so a click in a quiet frame cannot set the crest.
    let (mut p_in, mut p_out) = (0.0f32, 0.0f32);
    for f in 0..n / FRAME {
        let i = f * FRAME..(f + 1) * FRAME;
        let ei = energy(input, i.clone());
        if db(ei / (2 * FRAME) as f64) < GATE_DB {
            continue;
        }
        let eo = energy(output, i.clone());
        let cross: f64 = (0..2)
            .map(|ch| {
                let (a, b) = if ch == 0 {
                    (&input.0, &output.0)
                } else {
                    (&input.1, &output.1)
                };
                a[i.clone()]
                    .iter()
                    .zip(&b[i.clone()])
                    .map(|(&x, &y)| x as f64 * y as f64)
                    .sum::<f64>()
            })
            .sum();
        let g = cross / ei;
        if g > 0.0 {
            gains.push(2.0 * db(g));
            // |out - g in|^2 = |out|^2 - g cross for the least-squares g.
            residuals.push(db((eo - g * cross).max(0.0) / eo));
        }
        p_in = p_in.max(peak(input, i.clone()));
        p_out = p_out.max(peak(output, i));
        e_in += ei;
        e_out += eo;
        count += 2 * FRAME;
    }
    if gains.is_empty() {
        return None;
    }
    let loosest = percentile(&gains, 0.95);
    let gr: Vec<f64> = gains.iter().map(|g| (loosest - g).max(0.0)).collect();
    Some(Dynamics {
        gr_max: gr.iter().cloned().fold(0.0, f64::max),
        gr_mean: gr.iter().sum::<f64>() / gr.len() as f64,
        drive_db: percentile(&residuals, 0.5),
        crest_in: 2.0 * db(p_in as f64) - db(e_in / count as f64),
        crest_out: 2.0 * db(p_out as f64) - db(e_out / count as f64),
    })
}

/// out minus the sum of the parts, relative to out, dB.
fn intermodulation(output: &Audio, parts: &[Audio]) -> f64 {
    let (mut e_res, mut e_out) = (0.0, 0.0);
    for ch in 0..2 {
        let o = if ch == 0 { &output.0 } else { &output.1 };
        for (k, &y) in o.iter().enumerate() {
            let sum: f64 = parts
                .iter()
                .map(|p| (if ch == 0 { &p.0 } else { &p.1 })[k] as f64)
                .sum();
            e_res += (y as f64 - sum).powi(2);
            e_out += (y as f64).powi(2);
        }
    }
    db(e_res / e_out)
}

struct Row {
    slug: String,
    family: String,
    mix: String,
    voice: String,
    voice_gr: Option<f64>,
    chain: String,
    peak: Option<f64>,
    dynamics: Option<Dynamics>,
    saturating: Vec<String>,
    im: Option<f64>,
    verdict: String,
}

fn cell(v: Option<f64>) -> String {
    v.map_or("n/a".into(), |v| format!("{v:.1}"))
}

impl Row {
    fn new(slug: &str, family: &str) -> Row {
        Row {
            slug: slug.into(),
            family: family.into(),
            mix: String::new(),
            voice: "none".into(),
            voice_gr: None,
            chain: "none".into(),
            peak: None,
            dynamics: None,
            saturating: Vec::new(),
            im: None,
            verdict: String::new(),
        }
    }

    fn cells(&self) -> Vec<String> {
        let d = self.dynamics.as_ref();
        vec![
            self.slug.clone(),
            self.family.clone(),
            self.mix.clone(),
            self.voice.clone(),
            cell(self.voice_gr),
            self.chain.clone(),
            cell(self.peak),
            cell(d.map(|d| d.gr_max)),
            cell(d.map(|d| d.gr_mean)),
            cell(d.map(|d| d.crest_in)),
            cell(d.map(|d| d.crest_out)),
            cell(d.map(|d| d.crest_in - d.crest_out)),
            cell(d.map(|d| d.drive_db)),
            if self.saturating.is_empty() {
                "no".into()
            } else {
                self.saturating.join(", ")
            },
            self.im.map_or("n/a".into(), |v| {
                if v < -120.0 {
                    "< -120".into()
                } else {
                    format!("{v:.1}")
                }
            }),
            self.verdict.clone(),
        ]
    }
}

const HEAD: [&str; 16] = [
    "preset",
    "family",
    "mix point",
    "voice stages",
    "voice GR max dB",
    "master",
    "pre-master peak dBFS",
    "GR max dB",
    "GR mean dB",
    "crest in dB",
    "crest out dB",
    "crest drop dB",
    "drive residual dB",
    "drive/saturation",
    "IM residual dB",
    "verdict",
];

fn kinds(state: &PatchState, ids: &[ModuleId]) -> String {
    if ids.is_empty() {
        return "none".into();
    }
    ids.iter()
        .map(|id| state.modules[id].kind.as_str())
        .collect::<Vec<_>>()
        .join(" > ")
}

/// The master checks a row breaks.
fn fails(row: &Row, ambiguous: bool) -> Vec<&'static str> {
    let mut fails = Vec::new();
    if row.peak.is_some_and(|p| p > MAX_PEAK_DB) {
        fails.push("peak");
    }
    if let Some(d) = &row.dynamics {
        if d.gr_mean > MAX_GR_MEAN_DB {
            fails.push("GR mean");
        }
        if d.gr_max > MAX_GR_MAX_DB {
            fails.push("GR max");
        }
        if d.crest_in - d.crest_out > MAX_CREST_DROP_DB {
            fails.push("crest");
        }
    }
    if !row.saturating.is_empty() {
        fails.push("drive");
    }
    if row.im.is_some_and(|v| v > MAX_IM_DB) {
        fails.push("IM");
    }
    if ambiguous {
        fails.push("mix point ambiguous");
    }
    fails
}

/// "ok", "FAIL: ..." or "check by ear: ...", tagged "(one part)" and "(no master)" where they
/// apply. A voice compressor over `MAX_VOICE_GR_DB` is flagged whatever the master does.
fn verdict(fails: &[&str], one_part: bool, no_master: bool, voice_gr: Option<f64>) -> String {
    let tags: Vec<&str> = [(one_part, "one part"), (no_master, "no master")]
        .into_iter()
        .filter_map(|(on, t)| on.then_some(t))
        .collect();
    let tag = if tags.is_empty() {
        String::new()
    } else {
        format!(" ({})", tags.join(", "))
    };
    let ear = voice_gr
        .filter(|&g| g > MAX_VOICE_GR_DB)
        .map(|g| format!("check by ear: voice GR {g:.1} dB"));
    match (fails.is_empty(), ear) {
        (true, None) => format!("ok{tag}"),
        (true, Some(e)) => format!("{e}{tag}"),
        (false, None) => format!("FAIL{tag}: {}", fails.join(", ")),
        (false, Some(e)) => format!("FAIL{tag}: {}; {e}", fails.join(", ")),
    }
}

fn audit(slug: &str, state: &PatchState, input: &Input, window: Option<(f32, f32)>) -> Row {
    let mut row = Row::new(slug, &input.family);
    let master = match find_master(state) {
        Ok(m) => m,
        Err(e) => {
            row.verdict = format!("error: {e}");
            return row;
        }
    };
    let (mix, part_cables) = match &master.mix {
        Mix::Parts(m, p) => (m.clone(), Some(p.clone())),
        Mix::Single(m) => (format!("{m} (one part)"), None),
        Mix::Ambiguous(m) => (format!("ambiguous: {m}"), None),
    };
    row.mix = mix;
    row.voice = kinds(state, &master.voice);
    row.chain = kinds(state, &master.chain);
    row.saturating = master
        .chain
        .iter()
        .map(|id| state.modules[id].kind.clone())
        .filter(|k| SATURATING.contains(&k.as_str()))
        .collect();
    let cut = |a: Audio| -> Audio {
        match window {
            None => a,
            Some((from, secs)) => {
                let i = (from * SR) as usize;
                let j = (i + (secs * SR) as usize).min(a.0.len());
                (a.0[i.min(j)..j].to_vec(), a.1[i.min(j)..j].to_vec())
            }
        }
    };
    let result = (|| -> Result<(), String> {
        let out = cut(render(state, input)?);
        let pre = if master.chain.is_empty() {
            None
        } else {
            Some(cut(render(&bypass(state, &master.chain)?, input)?))
        };
        let comps: Vec<ModuleId> = master
            .voice
            .iter()
            .copied()
            .filter(|id| state.modules[id].kind == "compressor")
            .collect();
        if !comps.is_empty() {
            let mut ids = master.chain.clone();
            ids.extend(&comps);
            let voice_in = cut(render(&bypass(state, &ids)?, input)?);
            row.voice_gr = dynamics(&voice_in, pre.as_ref().unwrap_or(&out)).map(|d| d.gr_max);
        }
        let Some(pre) = pre else {
            row.peak = Some(peak_db(&out));
            return Ok(());
        };
        row.peak = Some(peak_db(&pre));
        let dynamic: Vec<ModuleId> = master
            .chain
            .iter()
            .copied()
            .filter(|id| DYNAMIC.contains(&state.modules[id].kind.as_str()))
            .collect();
        let inp = if dynamic.is_empty() {
            None
        } else if dynamic.len() == master.chain.len() {
            Some(pre.clone())
        } else {
            Some(cut(render(&bypass(state, &dynamic)?, input)?))
        };
        row.dynamics = match &inp {
            Some(i) => dynamics(i, &out),
            None => dynamics(&out, &out),
        };
        if let Some(cables) = part_cables {
            let mut alone = Vec::new();
            for keep in 0..cables.len() {
                let mut s = state.clone();
                for (k, part) in cables.iter().enumerate() {
                    if k != keep {
                        for c in part {
                            s.cables.remove(c);
                        }
                    }
                }
                alone.push(cut(render(&s, input)?));
            }
            row.im = Some(intermodulation(&out, &alone));
        }
        Ok(())
    })();
    if let Err(e) = result {
        row.verdict = format!("error: {e}");
        return row;
    }
    let no_master = master.chain.is_empty();
    // With no master there is nothing to hold to the master thresholds.
    let fails = if no_master {
        Vec::new()
    } else {
        fails(&row, matches!(master.mix, Mix::Ambiguous(_)))
    };
    let one_part = matches!(master.mix, Mix::Single(_));
    row.verdict = verdict(&fails, one_part, no_master, row.voice_gr);
    row
}

/// Runs every generator's `phrases` command into `dir` and reads the inputs back.
fn generator_inputs(root: &Path, dir: &Path) -> BTreeMap<String, Input> {
    let cargo = std::env::var("CARGO").expect("CARGO: run this with `cargo run`");
    let mut all = BTreeMap::new();
    for family in FAMILIES {
        let file = dir.join(format!("{family}.json"));
        let mut cmd = std::process::Command::new(&cargo);
        cmd.current_dir(root).env("PP_RUN", "1").args(["run", "-q"]);
        if !cfg!(debug_assertions) {
            cmd.arg("--release");
        }
        let status = cmd
            .args(["-p", "kabl-tools", "--example"])
            .arg(format!("presets_{family}"))
            .arg("--")
            .arg("phrases")
            .arg(&file)
            .status()
            .expect("run cargo");
        assert!(status.success(), "presets_{family} phrases: {status}");
        all.extend(read_inputs(&file, family));
    }
    all
}

fn read_inputs(file: &Path, family: &str) -> BTreeMap<String, Input> {
    let text = std::fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let v: serde_json::Value = serde_json::from_str(&text).expect("phrases json");
    let num = |x: &serde_json::Value| x.as_f64().expect("number");
    v.as_object()
        .expect("an object of presets")
        .iter()
        .map(|(slug, p)| {
            let hits = p["hits"]
                .as_array()
                .expect("hits")
                .iter()
                .map(|h| {
                    let v = num(&h[2]) as u8;
                    Hit(num(&h[0]) as f32, num(&h[1]) as u8, (v > 0).then_some(v))
                })
                .collect();
            // Only the presets that play a cue run have one.
            let cues = match p.get("cues") {
                None => Vec::new(),
                Some(c) => c
                    .as_array()
                    .expect("cues")
                    .iter()
                    .map(|c| {
                        let cc = c[0].as_u64().expect("cue cc");
                        ((cc - CUE_CC + 1) as usize, num(&c[1]) as f32)
                    })
                    .collect(),
            };
            let input = Input {
                family: family.into(),
                secs: num(&p["secs"]) as f32,
                hits,
                cues,
            };
            (slug.clone(), input)
        })
        .collect()
}

fn markdown(rows: &[Row]) -> String {
    let mut t = format!("| {} |\n|{}\n", HEAD.join(" | "), "---|".repeat(HEAD.len()));
    for r in rows {
        t += &format!("| {} |\n", r.cells().join(" | "));
    }
    let count = |p: &dyn Fn(&str) -> bool| rows.iter().filter(|r| p(&r.verdict)).count();
    let ok = count(&|v| v.starts_with("ok"));
    let fail = count(&|v| v.starts_with("FAIL"));
    let error = count(&|v| v.starts_with("error"));
    let ear: Vec<String> = rows
        .iter()
        .filter(|r| r.verdict.contains("check by ear"))
        .map(|r| format!("{} {}", r.slug, cell(r.voice_gr)))
        .collect();
    let both = count(&|v| v.starts_with("FAIL") && v.contains("check by ear"));
    format!(
        "{BEGIN}\n{} presets (every folder under `patches/presets/`): {ok} ok, {fail} FAIL, \
         {} check by ear ({both} of them also FAIL), {error} error.\n\n\
         Check by ear (voice GR max dB): {}.\n\n{t}{END}\n",
        rows.len(),
        ear.len(),
        if ear.is_empty() {
            "none".into()
        } else {
            ear.join(", ")
        }
    )
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut args = std::env::args().skip(1);
    let (mut patches, mut phrases, mut window, mut slugs) = (None, None, None, Vec::new());
    while let Some(a) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{a} needs a value"));
        match a.as_str() {
            "--patches" => patches = Some(PathBuf::from(value())),
            "--phrases" => phrases = Some(PathBuf::from(value())),
            "--window" => {
                let v = value();
                let (from, secs) = v.split_once('+').expect("--window FROM+SECS");
                window = Some((
                    from.parse::<f32>().expect("FROM in seconds"),
                    secs.parse::<f32>().expect("SECS in seconds"),
                ));
            }
            _ => slugs.push(a),
        }
    }
    let whole = slugs.is_empty() && patches.is_none() && phrases.is_none() && window.is_none();
    let patches = patches.unwrap_or_else(|| root.join("patches"));
    let presets = patches.join("presets");
    if slugs.is_empty() {
        slugs = std::fs::read_dir(&presets)
            .expect("presets dir")
            .map(|e| e.unwrap())
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        slugs.sort();
    }
    let inputs = match &phrases {
        Some(f) => read_inputs(f, "-"),
        None => {
            let dir = tempfile::tempdir().expect("temp dir");
            generator_inputs(&root, dir.path())
        }
    };
    println!("{}", HEAD.join(" | "));
    let mut rows = Vec::new();
    for slug in &slugs {
        let log = kabl_core::load(&presets.join(slug)).expect("load patch");
        let row = match inputs.get(slug) {
            Some(input) => audit(slug, log.state(), input, window),
            None => Row {
                verdict: "error: no generator writes a phrase for it".into(),
                ..Row::new(slug, "?")
            },
        };
        println!("{}", row.cells().join(" | "));
        rows.push(row);
    }
    if whole {
        let doc = root.join("docs/presets/MASTER-AUDIT.md");
        let old = match std::fs::read_to_string(&doc) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => panic!("{}: {e}", doc.display()),
        };
        let table = markdown(&rows);
        let new = match (old.find(BEGIN), old.find(END)) {
            (Some(b), Some(e)) => format!("{}{table}{}", &old[..b], &old[e + END.len() + 1..]),
            _ => format!("# Master-chain audit\n\n{table}"),
        };
        std::fs::write(&doc, new).expect("write MASTER-AUDIT.md");
        println!("wrote {}", doc.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn master_kinds(slug: &str) -> (String, String) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../patches/presets");
        let log = kabl_core::load(&root.join(slug)).expect("load patch");
        let state = log.state();
        let m = find_master(state).expect("master");
        (kinds(state, &m.voice), kinds(state, &m.chain))
    }

    #[test]
    fn one_part_dynamics_after_the_voice_are_voice() {
        assert_eq!(
            master_kinds("dry-cleaner"),
            ("phaser > compressor".into(), "delay > reverb".into())
        );
        assert_eq!(
            master_kinds("whiteout"),
            ("compressor > bitcrusher".into(), "delay > reverb".into())
        );
        assert_eq!(
            master_kinds("maw"),
            ("bitcrusher > compressor".into(), "none".into())
        );
    }

    #[test]
    fn a_limiter_after_the_voice_stays_master() {
        assert_eq!(voice_len(&["compressor", "limiter", "drive", "reverb"]), 1);
        assert_eq!(voice_len(&["limiter", "compressor"]), 0);
        assert_eq!(voice_len(&["chorus", "compressor", "delay", "limiter"]), 2);
    }

    #[test]
    fn multi_part_master_is_unchanged() {
        assert_eq!(master_kinds("gantry"), ("none".into(), "limiter".into()));
    }

    #[test]
    fn voice_gr_over_6_db_is_check_by_ear() {
        assert_eq!(verdict(&[], true, false, Some(6.0)), "ok (one part)");
        assert_eq!(
            verdict(&[], true, false, Some(6.1)),
            "check by ear: voice GR 6.1 dB (one part)"
        );
        assert_eq!(
            verdict(&["peak"], true, false, Some(9.4)),
            "FAIL (one part): peak; check by ear: voice GR 9.4 dB"
        );
        assert_eq!(verdict(&[], false, true, None), "ok (no master)");
        assert_eq!(verdict(&["IM"], false, false, None), "FAIL: IM");
    }

    #[test]
    fn crest_peak_uses_the_gated_frames() {
        // One frame at -40 dBFS, one under the gate holding a single click louder than it.
        let mut l = vec![0.01f32; FRAME];
        l.extend(vec![0.0; FRAME]);
        l[FRAME + 10] = 0.04;
        let a: Audio = (l.clone(), l);
        let d = dynamics(&a, &a).expect("a gated frame");
        assert!(d.crest_in.abs() < 0.01, "crest {}", d.crest_in);
    }
}
