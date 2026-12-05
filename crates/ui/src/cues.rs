//! Section cues in the editor. A cue lives on a `cues` module as presentation params (never
//! audio): `cue<N>.on`, `cue<N>.clock` (reference clock id), `cue<N>.timing` (absent = next
//! bar), `cue<N>.seq.<id>` (bank per sequencer; absent = that sequencer keeps playing), and a
//! label `cue<N>` for its name. Editing a cue is an ordinary undoable edit; launching one is a
//! runtime command. See docs/composition-batch/design.md.
//!
//! A cue can also move macros: `cue<N>.macro.<id>.<k>` (macro module `id`, output `k` = 0..7)
//! holds the value that macro heads to, absent = left where it is, and `cue<N>.morph` the
//! morph length in beats (absent or 0 = jump). The engine moves them (`kabl_engine::morph`).
//!
//! Groups: `group<G>.on` (G = 1..=4) makes part group G exist, named by label `group<G>`.
//! `cue<N>.group` puts cue N in group G; absent, or naming a group that does not exist, means
//! group 0 (Sections, which always exists). A key naming a missing group is kept, not dropped.

use kabl_core::{ModuleId, Op, ParamTarget, PatchState};
use kabl_engine::morph::{MacroTarget, MAX_MACRO_TARGETS};
use kabl_engine::patch_engine::{Command, Launch, Timing, BAR_TICKS, MAX_TARGETS};
use kabl_modules::builtins::CUES;

use crate::banks::TIMINGS;
use crate::{PatchEditor, UiState};

#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    /// 1..=CUES.
    pub n: usize,
    pub name: String,
    pub clock: Option<ModuleId>,
    pub timing: Timing,
    /// (sequencer, bank) for sequencers that still exist.
    pub targets: Vec<(ModuleId, usize)>,
    /// (macro module, output 0..7, value 0..1) for macros that still exist.
    pub macros: Vec<(ModuleId, u8, f32)>,
    /// Morph length in beats as stored; 0 = none set, a click morphs over
    /// `DEFAULT_MORPH_BEATS`.
    pub morph_beats: f32,
}

/// A part group (1..=GROUPS) that exists on a cues module.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub g: usize,
    pub name: String,
}

/// The cue last launched in a group (runtime, never saved): the one its pads show playing once
/// its clock reaches `at`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Active {
    pub n: usize,
    pub clock: ModuleId,
    /// Clock position (16ths since its restart) the launch lands on; `None` = landed at once.
    pub at: Option<f64>,
}

/// Most part groups a cues module holds, besides Sections (group 0).
pub const GROUPS: usize = 4;

/// Pulses (16ths) in a beat.
pub const PULSES_PER_BEAT: f32 = 4.0;
/// Longest morph the editor offers, in beats (four bars).
pub const MAX_MORPH_BEATS: f32 = 16.0;
/// Morph a click gives a cue with no morph length of its own, in beats.
pub const DEFAULT_MORPH_BEATS: f32 = 4.0;

/// The morph a click on a cue with stored length `beats` runs, in beats.
pub fn click_morph_beats(beats: f32) -> f32 {
    if beats > 0.0 {
        beats
    } else {
        DEFAULT_MORPH_BEATS
    }
}

/// The editor's readout for a stored morph length.
pub fn morph_readout(beats: f32) -> String {
    if beats > 0.0 {
        format!("{beats:.1} beats")
    } else {
        format!("default ({DEFAULT_MORPH_BEATS:.0} beats)")
    }
}

fn key(n: usize, rest: &str) -> String {
    format!("cue{n}.{rest}")
}

pub fn label_key(n: usize) -> String {
    format!("cue{n}")
}

fn group_on(g: usize) -> String {
    format!("group{g}.on")
}

pub fn group_label_key(g: usize) -> String {
    format!("group{g}")
}

fn set(id: ModuleId, param: String, value: Option<f32>) -> Op {
    let target = ParamTarget::Module { id, param };
    match value {
        Some(value) => Op::SetParam { target, value },
        None => Op::UnsetParam { target },
    }
}

/// The cues defined on `cues` module `id`, in order.
pub fn cues(state: &PatchState, id: ModuleId) -> Vec<Cue> {
    let Some(m) = state.modules.get(&id) else {
        return Vec::new();
    };
    let exists = |c: ModuleId, kind: &str| state.modules.get(&c).is_some_and(|m| m.kind == kind);
    (1..=CUES)
        .filter(|&n| m.params.contains_key(&key(n, "on")))
        .map(|n| {
            let prefix = key(n, "seq.");
            let targets = m
                .params
                .range(prefix.clone()..)
                .take_while(|(k, _)| k.starts_with(&prefix))
                .filter_map(|(k, &v)| {
                    let seq: ModuleId = k[prefix.len()..].parse().ok()?;
                    (exists(seq, "seq") || exists(seq, "drum.grid"))
                        .then_some((seq, v.round().clamp(0.0, 3.0) as usize))
                })
                .collect();
            let mprefix = key(n, "macro.");
            let macros = m
                .params
                .range(mprefix.clone()..)
                .take_while(|(k, _)| k.starts_with(&mprefix))
                .filter_map(|(k, &v)| {
                    let (module, out) = k[mprefix.len()..].split_once('.')?;
                    let (module, out): (ModuleId, u8) = (module.parse().ok()?, out.parse().ok()?);
                    (out < kabl_modules::builtins::MACROS as u8 && exists(module, "macro"))
                        .then_some((module, out, v.clamp(0.0, 1.0)))
                })
                .collect();
            Cue {
                n,
                macros,
                morph_beats: m
                    .params
                    .get(&key(n, "morph"))
                    .map_or(0.0, |v| v.clamp(0.0, MAX_MORPH_BEATS)),
                name: state
                    .label(id, &label_key(n))
                    .map_or_else(|| format!("Cue {n}"), str::to_string),
                clock: m
                    .params
                    .get(&key(n, "clock"))
                    .map(|&v| v as ModuleId)
                    .filter(|&c| exists(c, "clock")),
                timing: m
                    .params
                    .get(&key(n, "timing"))
                    .and_then(|&v| TIMINGS.get(v.round() as usize))
                    .map_or(Timing::NextBar, |t| t.0),
                targets,
            }
        })
        .collect()
}

/// The group of cue `n` on cues module `id`: 0 (Sections) unless `cue<N>.group` names a part
/// group that exists.
pub fn group_of(state: &PatchState, id: ModuleId, n: usize) -> usize {
    let Some(m) = state.modules.get(&id) else {
        return 0;
    };
    m.params
        .get(&key(n, "group"))
        .map(|&v| v.round() as usize)
        .filter(|&g| (1..=GROUPS).contains(&g) && m.params.contains_key(&group_on(g)))
        .unwrap_or(0)
}

/// The part groups that exist on cues module `id`, in order.
pub fn groups(state: &PatchState, id: ModuleId) -> Vec<Group> {
    let Some(m) = state.modules.get(&id) else {
        return Vec::new();
    };
    (1..=GROUPS)
        .filter(|&g| m.params.contains_key(&group_on(g)))
        .map(|g| Group {
            g,
            name: state
                .label(id, &group_label_key(g))
                .map_or_else(|| format!("Group {g}"), str::to_string),
        })
        .collect()
}

/// Adds the first free part group, named. One undo step. `None` when all exist.
pub fn add_group(editor: &mut PatchEditor, id: ModuleId) -> Option<usize> {
    let m = editor.state().modules.get(&id)?;
    let g = (1..=GROUPS).find(|&g| !m.params.contains_key(&group_on(g)))?;
    editor.edit(vec![
        set(id, group_on(g), Some(1.0)),
        Op::SetLabel {
            id,
            key: group_label_key(g),
            text: Some(format!("Group {g}")),
        },
    ]);
    Some(g)
}

pub fn rename_group(editor: &mut PatchEditor, id: ModuleId, g: usize, text: &str) {
    let text = text.trim();
    let text = if text.is_empty() {
        format!("Group {g}")
    } else {
        text.to_string()
    };
    editor.set_label(id, &group_label_key(g), Some(text));
}

/// Puts cue `n` in group `g` (0 = Sections).
pub fn set_group(editor: &mut PatchEditor, id: ModuleId, n: usize, g: usize) {
    editor.edit(vec![set(id, key(n, "group"), (g != 0).then_some(g as f32))]);
}

/// Removes part group `g` (its flag and name) and moves every cue in it to Sections. One undo
/// step.
pub fn delete_group(editor: &mut PatchEditor, id: ModuleId, g: usize) {
    let Some(m) = editor.state().modules.get(&id) else {
        return;
    };
    if !m.params.contains_key(&group_on(g)) {
        return;
    }
    let mut ops: Vec<Op> = (1..=CUES)
        .map(|n| key(n, "group"))
        .filter(|k| m.params.get(k).is_some_and(|v| v.round() as usize == g))
        .map(|k| set(id, k, None))
        .collect();
    ops.push(set(id, group_on(g), None));
    ops.push(Op::SetLabel {
        id,
        key: group_label_key(g),
        text: None,
    });
    editor.edit(ops);
}

/// Adds the first free cue, named, on the first clock, holding what every sequencer plays now
/// (`playing`: sequencer → bank). One undo step. `None` when all `CUES` exist.
pub fn add(
    editor: &mut PatchEditor,
    id: ModuleId,
    playing: &dyn Fn(ModuleId) -> usize,
) -> Option<usize> {
    let state = editor.state();
    let m = state.modules.get(&id)?;
    let n = (1..=CUES).find(|&n| !m.params.contains_key(&key(n, "on")))?;
    let mut ops = vec![set(id, key(n, "on"), Some(1.0))];
    if let Some((&clock, _)) = state.modules.iter().find(|(_, m)| m.kind == "clock") {
        ops.push(set(id, key(n, "clock"), Some(clock as f32)));
    }
    for (&s, _) in state.modules.iter().filter(|(_, m)| m.kind == "seq") {
        ops.push(set(
            id,
            key(n, &format!("seq.{s}")),
            Some(playing(s) as f32),
        ));
    }
    ops.push(Op::SetLabel {
        id,
        key: label_key(n),
        text: Some(format!("Cue {n}")),
    });
    editor.edit(ops);
    Some(n)
}

/// Removes cue `n` (params and name). One undo step.
pub fn delete(editor: &mut PatchEditor, id: ModuleId, n: usize) {
    let Some(m) = editor.state().modules.get(&id) else {
        return;
    };
    let prefix = format!("cue{n}.");
    let mut ops: Vec<Op> = m
        .params
        .keys()
        .filter(|k| k.starts_with(&prefix))
        .map(|k| set(id, k.clone(), None))
        .collect();
    ops.push(Op::SetLabel {
        id,
        key: label_key(n),
        text: None,
    });
    editor.edit(ops);
}

/// Bank for sequencer `seq` in cue `n`, or `None` = keep playing.
pub fn set_target(
    editor: &mut PatchEditor,
    id: ModuleId,
    n: usize,
    seq: ModuleId,
    bank: Option<usize>,
) {
    editor.edit(vec![set(
        id,
        key(n, &format!("seq.{seq}")),
        bank.map(|b| b as f32),
    )]);
}

/// Target of macro `k` of module `module` in cue `n`; `None` = the cue leaves it alone.
pub fn set_macro(
    editor: &mut PatchEditor,
    id: ModuleId,
    n: usize,
    module: ModuleId,
    k: u8,
    value: Option<f32>,
) {
    editor.edit(vec![set(
        id,
        key(n, &format!("macro.{module}.{k}")),
        value.map(|v| v.clamp(0.0, 1.0)),
    )]);
}

/// Morph length of cue `n` in beats (0 = jump).
pub fn set_morph(editor: &mut PatchEditor, id: ModuleId, n: usize, beats: f32) {
    let beats = beats.clamp(0.0, MAX_MORPH_BEATS);
    editor.edit(vec![set(
        id,
        key(n, "morph"),
        (beats > 0.0).then_some(beats),
    )]);
}

/// The macros of module `id` a cue offers: the first four, and any further one that is routed,
/// pinned to Perform or named, so an unused `m5`..`m8` does not crowd the cue.
pub fn active_macros(state: &PatchState, id: ModuleId) -> Vec<u8> {
    (0..kabl_modules::builtins::MACROS as u8)
        .filter(|&k| {
            let port = format!("m{}", k + 1);
            k < 4
                || crate::perform::is_pinned(state, id, &port)
                || state.label(id, &format!("name.{port}")).is_some()
                || state.cables.values().any(|c| {
                    matches!(&c.from, kabl_core::PortRef::Module { id: i, port: p }
                        if *i == id && *p == port)
                })
        })
        .collect()
}

/// "Store current": cue `n` takes the value of every macro as `now` gives it, one undo step.
/// Targets of macros that no longer exist are kept out.
pub fn store_macros(
    editor: &mut PatchEditor,
    id: ModuleId,
    n: usize,
    now: &dyn Fn(ModuleId, u8) -> f32,
) {
    let ops: Vec<Op> = editor
        .state()
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "macro")
        .flat_map(|(&module, _)| {
            active_macros(editor.state(), module)
                .into_iter()
                .map(move |k| (module, k))
        })
        .map(|(module, k)| {
            set(
                id,
                key(n, &format!("macro.{module}.{k}")),
                Some(now(module, k).clamp(0.0, 1.0)),
            )
        })
        .collect();
    editor.edit(ops);
}

pub fn set_clock(editor: &mut PatchEditor, id: ModuleId, n: usize, clock: ModuleId) {
    editor.edit(vec![set(id, key(n, "clock"), Some(clock as f32))]);
}

pub fn set_timing(editor: &mut PatchEditor, id: ModuleId, n: usize, timing: Timing) {
    let i = TIMINGS.iter().position(|t| t.0 == timing).unwrap_or(2);
    editor.edit(vec![set(
        id,
        key(n, "timing"),
        (i != 2).then_some(i as f32),
    )]);
}

pub fn rename(editor: &mut PatchEditor, id: ModuleId, n: usize, text: &str) {
    let text = text.trim();
    let text = if text.is_empty() {
        format!("Cue {n}")
    } else {
        text.to_string()
    };
    editor.set_label(id, &label_key(n), Some(text));
}

/// Moves cue `from` to cue `to`'s place in the list, shifting the cues between: each cue keeps
/// its name, settings and MIDI button, under its new number. One undo step. Returns the moves
/// (old number, new number); empty when nothing moves.
pub fn reorder(
    editor: &mut PatchEditor,
    id: ModuleId,
    from: usize,
    to: usize,
) -> Vec<(usize, usize)> {
    let state = editor.state();
    let Some(m) = state.modules.get(&id) else {
        return Vec::new();
    };
    let slots: Vec<usize> = cues(state, id).iter().map(|c| c.n).collect();
    let (Some(i), Some(j)) = (
        slots.iter().position(|&n| n == from),
        slots.iter().position(|&n| n == to),
    ) else {
        return Vec::new();
    };
    if i == j {
        return Vec::new();
    }
    let mut order = slots.clone();
    let moved = order.remove(i);
    order.insert(j, moved);
    let btn = |n: usize| format!("{}cue.{n}", crate::perform::BTN_PREFIX);
    // A cue's own keys, without its number: `cue<N>.rest` → "rest", its button → "".
    let owned = |n: usize| -> Vec<(String, f32)> {
        let prefix = format!("cue{n}.");
        m.params
            .iter()
            .filter_map(|(k, &v)| {
                let rest = if *k == btn(n) {
                    String::new()
                } else {
                    k.strip_prefix(&prefix)?.to_string()
                };
                Some((rest, v))
            })
            .collect()
    };
    let full = |n: usize, rest: &str| {
        if rest.is_empty() {
            btn(n)
        } else {
            key(n, rest)
        }
    };
    let (mut unsets, mut sets, mut moves) = (Vec::new(), Vec::new(), Vec::new());
    for (&dst, &src) in slots.iter().zip(&order) {
        if src == dst {
            continue;
        }
        moves.push((src, dst));
        let incoming = owned(src);
        for (rest, _) in owned(dst) {
            if !incoming.iter().any(|(r, _)| *r == rest) {
                unsets.push(set(id, full(dst, &rest), None));
            }
        }
        for (rest, v) in incoming {
            sets.push(set(id, full(dst, &rest), Some(v)));
        }
        sets.push(Op::SetLabel {
            id,
            key: label_key(dst),
            text: state.label(id, &label_key(src)).map(str::to_string),
        });
    }
    unsets.extend(sets);
    editor.edit(unsets);
    moves
}

/// Queues the launch of cue `n`, as a click does: its macros morph over the cue's own length,
/// or `DEFAULT_MORPH_BEATS` when it has none. Errors on a cue with no clock or no sequencer.
pub fn launch(
    out: &mut Vec<Command>,
    state: &PatchState,
    id: ModuleId,
    n: usize,
) -> Result<(), String> {
    launch_with(out, state, id, n, Morph::Click)
}

/// Queues the launch of cue `n` with its macros morphing over the stored length exactly, 0
/// jumping: for scripted renders, which must sound as they did before clicks had a default.
pub fn launch_stored(
    out: &mut Vec<Command>,
    state: &PatchState,
    id: ModuleId,
    n: usize,
) -> Result<(), String> {
    launch_with(out, state, id, n, Morph::Stored)
}

/// The second click of a double-click on cue `n`: its macros jump to their targets at the
/// cue's launch time, replacing the morph the first click queued or started. The banks are
/// left to the first click's launch, so a sequencer is not armed (and restarted) twice.
pub fn jump(
    out: &mut Vec<Command>,
    state: &PatchState,
    id: ModuleId,
    n: usize,
) -> Result<(), String> {
    launch_with(out, state, id, n, Morph::Jump)
}

enum Morph {
    Click,
    Stored,
    /// Macros only, no morph.
    Jump,
}

fn launch_with(
    out: &mut Vec<Command>,
    state: &PatchState,
    id: ModuleId,
    n: usize,
    morph: Morph,
) -> Result<(), String> {
    let cue = cues(state, id)
        .into_iter()
        .find(|c| c.n == n)
        .ok_or("no such cue")?;
    let clock = cue
        .clock
        .ok_or_else(|| format!("{}: choose a reference clock first", cue.name))?;
    if cue.targets.is_empty() && cue.macros.is_empty() {
        return Err(format!(
            "{}: nothing is set, no sequencer or macro",
            cue.name
        ));
    }
    let (targets, beats): (Vec<(ModuleId, u8)>, f32) = match morph {
        Morph::Jump if cue.macros.is_empty() => return Ok(()),
        Morph::Jump => (Vec::new(), 0.0),
        Morph::Click | Morph::Stored => (
            cue.targets
                .iter()
                .take(MAX_TARGETS)
                .map(|&(s, b)| (s, b as u8))
                .collect(),
            match morph {
                Morph::Click => click_morph_beats(cue.morph_beats),
                _ => cue.morph_beats,
            },
        ),
    };
    let macros: Vec<MacroTarget> = cue
        .macros
        .iter()
        .take(MAX_MACRO_TARGETS)
        .map(|&(id, index, value)| MacroTarget { id, index, value })
        .collect();
    out.push(Command::Launch(
        Launch::new(clock, cue.timing, &targets).with_macros(&macros, beats * PULSES_PER_BEAT),
    ));
    Ok(())
}

/// How cue `n` stands against what the sequencers report (`bank_of`: playing, queued):
/// `(active, queued)`. Active: every target plays its bank now, so it stays what you hear
/// while another cue waits for the bar. Queued: once what is queued lands, every target will
/// play its bank, and one of them is still waiting (a cue sharing only some banks with the
/// queued one is not shown as queued). A cue is never both: queued wins.
pub fn standing(cue: &Cue, bank_of: &dyn Fn(ModuleId) -> (usize, Option<usize>)) -> (bool, bool) {
    if cue.targets.is_empty() {
        return (false, false);
    }
    let lands = |&(s, b): &(ModuleId, usize)| {
        let (playing, queued) = bank_of(s);
        queued.unwrap_or(playing) == b
    };
    let waiting = cue.targets.iter().any(|&(s, b)| bank_of(s).1 == Some(b));
    let queued = waiting && cue.targets.iter().all(lands);
    let playing = cue.targets.iter().all(|&(s, b)| bank_of(s).0 == b);
    (playing && !queued, queued)
}

/// `standing` for the drawn cues: a cue with no sequencer has no banks to show it playing, so
/// it counts as active once it was the last one launched (`last`).
pub fn standing_now(
    cue: &Cue,
    bank_of: &dyn Fn(ModuleId) -> (usize, Option<usize>),
    last: Option<usize>,
) -> (bool, bool) {
    if cue.targets.is_empty() {
        (last == Some(cue.n), false)
    } else {
        standing(cue, bank_of)
    }
}

/// Records cue `n` of module `id` as just launched: the module's last cue and the active cue of
/// its group, replacing only that group's. It lands where the engine schedules it: the next
/// tick or line on its clock as last reported, at once for `Now` or a stopped clock.
pub fn launched(ui: &mut UiState, state: &PatchState, id: ModuleId, n: usize) {
    ui.last_cue.insert(id, n);
    let Some((clock, timing)) = cues(state, id)
        .into_iter()
        .find(|c| c.n == n)
        .and_then(|c| c.clock.map(|k| (k, c.timing)))
    else {
        return;
    };
    let running = ui.clock_running.get(&clock).copied().unwrap_or(true);
    let at = ui
        .clock_pos
        .get(&clock)
        .filter(|_| running)
        .and_then(|&pos| {
            let next = pos.floor() + 1.0;
            let line = |ticks: u64| (next / ticks as f64).ceil() * ticks as f64;
            match timing {
                Timing::Now => None,
                Timing::NextStep => Some(next),
                Timing::NextBar => Some(line(BAR_TICKS)),
                Timing::NextTwoBars => Some(line(2 * BAR_TICKS)),
            }
        });
    ui.cue_active
        .insert((id, group_of(state, id, n)), Active { n, clock, at });
}

/// Takes a clock report: the clock's run state and position. A Restart (the position going
/// back) starts a new epoch, which every boundary waiting on the clock has passed, as the
/// engine counts it, so those cues land. A Stop freezes the position and so the wait: the
/// engine's morphs wait for the next tick too (only sequencer launches arm on Stop, and a cue
/// with sequencers reads them from the banks).
pub fn clock_report(ui: &mut UiState, clock: ModuleId, running: bool, pos: f64) {
    let back = ui.clock_pos.get(&clock).is_some_and(|&p| pos < p);
    for a in ui.cue_active.values_mut().filter(|a| a.clock == clock) {
        if back || a.at.is_some_and(|at| pos >= at) {
            a.at = None;
        }
    }
    ui.clock_running.insert(clock, running);
    ui.clock_pos.insert(clock, pos);
}

/// Drops the queued cues `queued` of module `id`: their sequencer launches, and their groups no
/// longer count them as active. A cue without sequencers can only be dropped with a full
/// Cancel (the engine cancels morphs only all at once), which drops every pending launch and
/// morph in the patch, so then every cue still waiting, in any module or group, is dropped too.
pub fn cancel(ui: &mut UiState, id: ModuleId, queued: &[&Cue]) {
    if queued.iter().any(|c| c.targets.is_empty()) {
        ui.launches.push(Command::Cancel(None));
        let pos = &ui.clock_pos;
        ui.cue_active.retain(|_, a| {
            a.at.is_none_or(|at| pos.get(&a.clock).is_some_and(|&p| p >= at))
        });
    }
    for c in queued {
        for &(s, _) in &c.targets {
            ui.launches.push(Command::Cancel(Some(s)));
        }
        ui.cue_active.retain(|&(m, _), a| m != id || a.n != c.n);
    }
}

/// `standing_now` for every cue of module `id`, with at most one cue playing and one queued in
/// each group. A cue with no sequencer is queued from its launch until its clock reaches the
/// boundary, then playing while it is its group's active cue. Cues that set the same banks (a
/// piece whose scenes differ only in their macros) all stand the same against the sequencers,
/// so a tie goes to the group's active cue, and to none when that is not one of them. An active
/// cue that no longer exists or has left its group counts as none.
pub fn standing_all(
    state: &PatchState,
    id: ModuleId,
    all: &[Cue],
    bank_of: &dyn Fn(ModuleId) -> (usize, Option<usize>),
    ui: &UiState,
) -> Vec<(bool, bool)> {
    let group: Vec<usize> = all.iter().map(|c| group_of(state, id, c.n)).collect();
    let active = |g: usize| {
        ui.cue_active
            .get(&(id, g))
            .filter(|a| all.iter().zip(&group).any(|(c, &cg)| c.n == a.n && cg == g))
    };
    let landed = |a: &Active| {
        a.at.is_none_or(|at| ui.clock_pos.get(&a.clock).is_none_or(|&p| p >= at))
    };
    let raw: Vec<(bool, bool)> = all
        .iter()
        .zip(&group)
        .map(|(c, &g)| {
            let a = active(g);
            let (p, q) = standing_now(c, bank_of, a.filter(|a| landed(a)).map(|a| a.n));
            let waiting = c.targets.is_empty() && a.is_some_and(|a| a.n == c.n && !landed(a));
            (p, q || waiting)
        })
        .collect();
    let tie = |g: usize, f: fn(&(bool, bool)) -> bool| {
        raw.iter()
            .zip(&group)
            .filter(|&(s, &sg)| sg == g && f(s))
            .count()
            > 1
    };
    all.iter()
        .zip(&group)
        .zip(&raw)
        .map(|((c, &g), &(p, q))| {
            let is_active = active(g).is_some_and(|a| a.n == c.n);
            (
                p && (!tie(g, |s| s.0) || is_active),
                q && (!tie(g, |s| s.1) || is_active),
            )
        })
        .collect()
}

/// Ops removing every cue and launch-setting reference to module `removed` (a sequencer's cue
/// entries, a cue's or a sequencer's reference clock), for deleting it in the same undo step.
pub fn references_to(state: &PatchState, removed: ModuleId) -> Vec<Op> {
    let mut ops = Vec::new();
    let seq_suffix = format!(".seq.{removed}");
    let macro_part = format!(".macro.{removed}.");
    for (&id, m) in &state.modules {
        for (k, &v) in &m.params {
            let refers = match m.kind.as_str() {
                "cues" => {
                    k.ends_with(&seq_suffix)
                        || k.contains(&macro_part)
                        || (k.ends_with(".clock") && v as ModuleId == removed)
                }
                "seq" => k == crate::banks::LAUNCH_CLOCK && v as ModuleId == removed,
                _ => false,
            };
            if refers && id != removed {
                ops.push(set(id, k.clone(), None));
            }
        }
    }
    ops
}
