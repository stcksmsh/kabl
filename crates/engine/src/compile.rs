//! The flat-schedule compiler (brief section 7): turns a `kabl_core::PatchState` into a
//! `CompiledPatch` that can be `process_block`-ed, generalizing what `patch_demo.rs` hand-wired
//! for one fixed topology. See docs/decisions.md for the full design writeup, including two
//! decisions made here that aren't in the brief verbatim:
//!
//! - **Voice-rate output feeding a global-rate input averages across voice instances** (sum,
//!   then divide by voice count — not a raw sum). Brief foundational decision 4 ("voice-rate
//!   subgraph instanced per voice; global-rate subgraph shared") implies *some* combination but
//!   doesn't spell out the mechanism; averaging (not summing) is the concrete rule chosen so a
//!   1-note and an 8-note chord of the same patch come out comparably loud instead of the chord
//!   being 8x louder — the same reasoning a real polyphonic synth's voice-sum stage uses. This
//!   is why `patch_demo.rs`'s 4-input `mixer` standing in for "voice bus" isn't what this
//!   compiler's test patch uses: a single voice-rate chain connected straight to `out` is the
//!   correct, simpler shape once the compiler averages automatically. `mixer` remains available
//!   for combining genuinely different signals, not for polyphony.
//! - **Cycles get brief section 7.1's implicit 1-block delay.** A DFS over the cable graph
//!   (`kabl_core::PatchState.cables`, module-id order for determinism) classifies each cable as a
//!   tree/forward/cross edge or a *back* edge (destination already on the current DFS stack).
//!   Removing every back edge from the schedule-ordering graph leaves a DAG (standard result: any
//!   cycle must contain a back edge w.r.t. any one DFS of it), so Kahn's algorithm always
//!   completes — `CompileError::Cycle` is now an unreachable safety net, not the normal outcome.
//!   Each back-edge cable instead reads a *delay buffer*: a separate buffer holding its source's
//!   output from the *previous* `process_block()` call, refreshed by a `Step::CopyToDelay` at the
//!   end of the schedule. First block after compile sees silence on that input (no history yet).
//!   Delay buffers are pinned live-forever in `coalesce_buffers` (their whole point is surviving
//!   past the block that writes them) and, like module state, are carried across `recompile()`:
//!   each delay buffer is keyed by what it holds (`DelaySlotKey` — its source port, plus a lane
//!   for a voice-rate source) rather than where it physically lives, so `recompile()` can find the
//!   same feedback loop's slot in the freshly-compiled patch and copy its last value forward. A
//!   cable that stops being a DFS back edge (or is removed) simply drops its slot; a newly-cyclic
//!   edge starts silent, same as any first compile. See decisions.md "Cycle handling: implicit
//!   1-block delay" and "Cycle handling: carrying delay-buffer memory across recompile".
//! - **Buffer-pool reuse** (brief section 7.4): `coalesce_buffers` remaps every buffer to a
//!   smaller set of physical slots via greedy linear-scan register allocation over each buffer's
//!   `[first_def, last_use]` schedule-step interval, run once at compile time after the schedule
//!   is built. See that function's own doc comment for the algorithm and its pinned-live-forever
//!   exceptions (`silence_buf`, `out_left`, `out_right`, every delay buffer).
//! - **Params are a compile-time base plus block-rate modulation.** Each param's base comes from
//!   `ModuleState.params` (or `ParamInfo.default`). A cable into `PortRef::Param` is a
//!   modulation route. Per block, the compiler normalizes the base into the param's taper
//!   (`ParamInfo::to_norm`), adds `source[0] × amount / source full scale` for every
//!   non-bypassed route, clamps once to 0..1, and converts back (`ParamInfo::from_norm`, which
//!   rounds `Stepped` params). Evaluation is block rate (one value per `BLOCK` samples) for every
//!   param, whatever the destination module does with it. Routes take part in scheduling and
//!   cycle handling like any cable: a feedback route reads its source one block late.
//!
//! `process_block` is now allocation-free (brief section 3), proven by
//! `tests/compile_rt_safety.rs` running it inside `assert_no_alloc!` the same way spike S1 does.
//! It got there by replacing the original correctness-first pass's per-call `Vec`s (copying
//! inputs out of the buffer pool, building `Signal`/output-slice arrays fresh each block) with
//! fixed-size stack arrays sized to `MAX_INPUTS`/`MAX_OUTPUTS`/`MAX_PARAMS` — constants derived
//! from the largest counts among the known built-ins (`drum.pad`: 6 inputs; `macro`: 8
//! outputs; `seq`: 655 params). `compile()` (control-thread, allowed to allocate/return
//! errors) rejects any module whose port/param counts exceed those bounds with
//! `CompileError::TooManyPorts`, so a future built-in that needs more headroom fails loudly at
//! compile time instead of the audio thread silently truncating or panicking. `CompiledPatch` is
//! wired into a real audio thread via `patch_engine.rs::PatchEngine` and `crates/standalone`/
//! `crates/ui`'s live playback.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;

use kabl_cables::{Carry, Node as CableNode, Settings as CableSettings};
use kabl_core::{CableId, ModuleId, PatchState, PortRef};
use kabl_modules::builtins::{
    Arp, AudioIn, Change, Clock, Delay, DelayLock, DrumGrid, DrumPad, EnvAdsr, KeySettings, Lfo,
    LfoSync, MidiIn, MidiNote, Noise, OscWt, Random, Seq, Tempo, Transport,
};
use kabl_modules::code::{CodeModule, CodeScope};
use kabl_modules::module::{Push, QualityConfig, QualityTier};
use kabl_modules::ModuleView;
use kabl_modules::{
    registry, Module, ModuleInfo, ParamInfo, PortDirection, PortInfo, PortType, ProcessIo, Rate,
    Signal, StateBuf,
};

use crate::facetap::{FaceReport, FaceTaps, FaceTargets, NO_SLOT};
use crate::graph::BLOCK;
use crate::keyboard::Action;
use crate::probe::{ProbeReport, ProbeStatus, ProbeTarget, Tap, PROBE_LANES};
use crate::runtime::RuntimeTarget;

pub type BufIdx = usize;

/// `process_block`'s per-step input scratch is a fixed-size stack array sized to these, not a
/// `Vec`, so building it every block doesn't allocate; params live in a per-step vector built at
/// compile time. Set to the largest count any of the known built-ins actually has (`drum.pad`:
/// 6 inputs; `seq`: 655 params) — `compile()` checks every module against these bounds and
/// returns `CompileError::TooManyPorts` rather than silently truncating if a future built-in
/// needs more. Code modules keep their own, lower input limit (`kabl_modules::code::MAX_INPUTS`),
/// which the SDK repeats.
const MAX_INPUTS: usize = 6;
/// Output arity the audio-thread match in `process_block` handles directly (0–8; `macro`'s 8
/// outputs is the largest). Bump alongside a new match arm if a module ever needs more, not just
/// this constant.
const MAX_OUTPUTS: usize = kabl_modules::code::MAX_OUTPUTS;
const MAX_PARAMS: usize = 655;

/// Route amount when a `PortRef::Param` cable has no stored `amount` (+25 % of knob travel, the
/// UI's default on drop). A stored value always wins.
pub const DEFAULT_ROUTE_AMOUNT: f32 = 0.25;

/// The destination name of a route into another route's amount (`PortRef::CableParam`): the
/// depth of an LFO, envelope or macro routing. Only a route that ends on a knob has one.
pub const DEPTH: &str = "amount";

#[derive(Debug)]
pub enum CompileError {
    Composite(String),
    UnknownKind {
        id: ModuleId,
        kind: String,
    },
    UnknownPort {
        id: ModuleId,
        kind: &'static str,
        port: String,
    },
    /// A modulation route names a param the destination module doesn't have.
    UnknownParam {
        id: ModuleId,
        param: String,
    },
    /// A route into a cable's parameter that cannot be compiled: it names a cable or a param
    /// that does not exist, targets its own parameters, or closes a loop of such routes.
    CableRoute {
        cable: CableId,
        reason: String,
    },
    /// A cable references a module id that isn't in the patch.
    MissingModule {
        cable: CableId,
        id: ModuleId,
    },
    /// Modules left over after topo-sorting everything with in-degree 0 repeatedly. Should not
    /// happen in practice: every cycle's back edges (found via DFS) are excluded from this
    /// ordering graph before Kahn's algorithm runs, which is proven to leave a DAG (see module
    /// doc). Kept as a defensive fallback rather than an `unreachable!`/`panic!`, since a compiler
    /// bug should fail loudly with a `Result`, not take down the caller.
    Cycle(Vec<ModuleId>),
    /// A module's input/output/param count exceeds `MAX_INPUTS`/`MAX_OUTPUTS`/`MAX_PARAMS` — the
    /// fixed-size scratch `process_block` uses to stay allocation-free can't hold it. Caught here
    /// at compile time (control thread, safe to fail loudly) rather than truncating data or
    /// panicking on the audio thread.
    TooManyPorts {
        id: ModuleId,
        kind: String,
        what: &'static str,
        count: usize,
        max: usize,
    },
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CompileError::Composite(message) => f.write_str(message),
            CompileError::UnknownKind { id, kind } => {
                write!(f, "module {id} has unknown kind \"{kind}\"")
            }
            CompileError::UnknownPort { id, kind, port } => {
                write!(f, "module {id} (\"{kind}\") has no port named \"{port}\"")
            }
            CompileError::UnknownParam { id, param } => {
                write!(f, "module {id} has no param named \"{param}\"")
            }
            CompileError::CableRoute { cable, reason } => {
                write!(f, "route {cable} into a cable parameter: {reason}")
            }
            CompileError::MissingModule { cable, id } => {
                write!(f, "cable {cable} references missing module {id}")
            }
            CompileError::Cycle(ids) => {
                write!(
                    f,
                    "internal error: modules {ids:?} left over after topo sort despite back-edge \
                     removal — this should be unreachable, please report it"
                )
            }
            CompileError::TooManyPorts {
                id,
                kind,
                what,
                count,
                max,
            } => {
                write!(
                    f,
                    "module {id} (\"{kind}\") has {count} {what}, but the compiler's fixed \
                     scratch space only supports up to {max} — bump the relevant MAX_* constant \
                     in compile.rs"
                )
            }
        }
    }
}

impl std::error::Error for CompileError {}

#[derive(Clone, Copy)]
enum InputSource {
    Silence,
    Buffer(BufIdx),
}

/// One modulated param of one `Step::Process`: base in knob travel plus every active route.
struct ParamMod {
    index: usize,
    info: ParamInfo,
    base_norm: f32,
    routes: Vec<Route>,
}

/// One modulation route into a param: `buf` times `scale` (signed amount / source full scale),
/// where each `depth` entry (a route into this route's amount) adds `buffer[0] * scale` to the
/// scale, in the same unit.
struct Route {
    buf: BufIdx,
    scale: f32,
    depth: Vec<(BufIdx, f32)>,
}

const NO_DEPTH: u32 = u32::MAX;

enum Step {
    Process {
        module_index: usize,
        inputs: Vec<InputSource>,
        output_bufs: Vec<BufIdx>,
        /// Base values; a modulated entry is overwritten every block from its `ParamMod`.
        params: Vec<Signal<'static>>,
        mods: Vec<ParamMod>,
    },
    /// Voice-rate output -> global-rate input: sum `sources` (one per voice) into `dest`.
    SumVoices { sources: Vec<BufIdx>, dest: BufIdx },
    /// Stereo cable into a mono input: `dest` = `(a + b) / 2`. Exactly the input when `a == b`.
    Average { a: BufIdx, b: BufIdx, dest: BufIdx },
    /// Cycle-breaking (brief section 7.1): copy `src`'s current-block content into `dest` (a
    /// pinned delay buffer) for a delayed cable's reader to pick up on the *next* `process_block`
    /// call. Placed at the end of the schedule so this block's own `Step::Process` reads (earlier
    /// in `steps`) still see last block's value.
    CopyToDelay { src: BufIdx, dest: BufIdx },
    /// A functional cable (`kabl_cables`): `src` through the pattern and probability of the
    /// patch's reference clock (module instance `clock`) into `out`, which the cable's reader
    /// takes instead of `src`.
    Cable {
        clock: usize,
        src: BufIdx,
        out: BufIdx,
        node: Box<CableNode>,
        /// Routes into this cable's probability, morph or glide, read at each pulse.
        mods: Vec<CableMod>,
    },
}

/// One route into a parameter of a functional cable: `src` times `scale` is added to the
/// parameter's slot (in its own unit) at each pulse. `scale` is the signed amount times the
/// slot's range over the source's full scale, so an amount means the same thing as for a module
/// param: a fraction of the destination's travel.
#[derive(Clone, Copy)]
struct CableMod {
    slot: usize,
    src: BufIdx,
    scale: f32,
}

/// A `ParamSlot::modi` for a param no route modulates.
const NO_MOD: u32 = u32::MAX;
/// How long a runtime value ramps (`runtime.rs`, smoothing): the crossfade a rebuild used to
/// give every edit.
pub const RAMP_MS: f32 = crate::swap::CROSSFADE_MS;

/// Where one param of one instance lives: `steps[step]`, `params[index]`, and its `mods[modi]`
/// when routes modulate it.
#[derive(Clone, Copy)]
struct ParamSlot {
    id: ModuleId,
    index: u16,
    step: u32,
    modi: u32,
    /// `runtime::ramped`: a runtime value ramps in a playing graph (else it is set).
    ramped: bool,
}

/// Where one route of one instance lives: `steps[step]`, `mods[modi].routes[route]`.
#[derive(Clone, Copy)]
struct RouteSlot {
    cable: CableId,
    step: u32,
    modi: u32,
    route: u32,
    /// `NO_DEPTH`: the route's own amount. Else `routes[route].depth[depth]`, the amount of a
    /// route into that route's amount.
    depth: u32,
    full_scale: f32,
}

/// The scale a route slot writes: a param route's, one of its depth routes', or a cable route's.
fn slot_scale<'a>(steps: &'a mut [Step], slot: &RouteSlot) -> Option<&'a mut f32> {
    match &mut steps[slot.step as usize] {
        Step::Process { mods, .. } => {
            let r = &mut mods[slot.modi as usize].routes[slot.route as usize];
            Some(if slot.depth == NO_DEPTH {
                &mut r.scale
            } else {
                &mut r.depth[slot.depth as usize].1
            })
        }
        Step::Cable { mods, .. } => Some(&mut mods[slot.modi as usize].scale),
        _ => None,
    }
}

/// Slots `lo..hi` of `param_slots` (a param) or `route_slots` (a route): one target.
#[derive(Clone, Copy, PartialEq)]
enum RampOn {
    Param(u32, u32),
    Route(u32, u32),
}

/// A runtime value moving from `from` to `to` in `left` more blocks: knob travel (`to_norm`)
/// for a param, the route's scale for a route. The last block writes `exact`, the value the
/// compiler would have used, so a settled ramp leaves the graph bit-identical to a compile.
#[derive(Clone, Copy)]
struct Ramp {
    on: RampOn,
    from: f32,
    to: f32,
    exact: f32,
    left: u16,
}

/// A value for slots `lo..hi`: an exact destination value or a position in knob travel.
#[derive(Clone, Copy)]
enum Val {
    Exact(f32),
    Norm(f32),
}

/// Writes `v` into param slots `lo..hi`. No allocation.
fn write_param(
    steps: &mut [Step],
    slots: &[ParamSlot],
    modules: &[Box<dyn Module>],
    lo: u32,
    hi: u32,
    v: Val,
) {
    for slot in &slots[lo as usize..hi as usize] {
        let Step::Process {
            module_index,
            params,
            mods,
            ..
        } = &mut steps[slot.step as usize]
        else {
            continue;
        };
        let info = &modules[*module_index].info().params[slot.index as usize];
        let i = slot.index as usize;
        match v {
            Val::Exact(raw) => {
                params[i] = Signal::Scalar(raw);
                if slot.modi != NO_MOD {
                    mods[slot.modi as usize].base_norm = info.to_norm(raw);
                }
            }
            Val::Norm(n) if slot.modi != NO_MOD => mods[slot.modi as usize].base_norm = n,
            Val::Norm(n) => params[i] = Signal::Scalar(info.from_norm(n)),
        }
    }
}

/// Writes a route scale into route slots `lo..hi`: `Exact(amount)` (divided by each source's
/// full scale, as the compiler does) or `Norm(scale)`. No allocation.
fn write_route(steps: &mut [Step], slots: &[RouteSlot], lo: u32, hi: u32, v: Val) {
    for slot in &slots[lo as usize..hi as usize] {
        let scale = match v {
            Val::Exact(amount) => amount / slot.full_scale,
            Val::Norm(scale) => scale,
        };
        if let Some(s) = slot_scale(steps, slot) {
            *s = scale;
        }
    }
}

/// Reassigns buffer indices so buffers whose live ranges don't overlap share the same physical
/// slot — the buffer-pool reuse this compiler originally shipped without (see the module doc's
/// "No buffer-pool reuse yet" note, now stale). Standard greedy linear-scan register allocation:
/// sort buffers by the step that first defines them, then for each one either reuse a physical
/// slot whose previous occupant's last use is already behind this buffer's first def, or hand out
/// a fresh slot. `steps.len()` buffers is small (tens to low hundreds for any real patch), so the
/// O(n log n) sort plus O(n) scan here is not worth agonizing over.
///
/// A buffer's live range is `[step that produces it, last step that reads it]`, both in schedule
/// order. `pinned` buffers get "live forever" instead (never eligible for reuse, and nothing else
/// may ever be assigned their slot):
/// - `silence_buf`: a shared sentinel every unconnected input reads, potentially from any step at
///   any point, not something with a normal single-producer lifetime.
/// - `out_left`/`out_right`: read by the caller (`left()`/`right()`) *after* every step in
///   `process_block` has already run — a live range ending at "the last step" would still let
///   something else's buffer overwrite it before the caller gets to read it.
/// - every delay buffer (brief section 7.1's cycle-breaking, see module doc): its value must
///   survive from one `process_block()` call to the *next* one, not just to the end of this
///   block's schedule — reuse within a single block's live-range analysis has no way to know
///   that.
///
/// Reuse within a single step (a buffer last-read by a step that also defines the buffer taking
/// its slot) is deliberately *not* attempted, even though `process_block`'s copy-inputs-before-
/// writing-outputs ordering would make it safe — correctness here shouldn't depend on a subtle
/// invariant of a separate function that could change later. One buffer's worth of slack is a
/// trivial cost next to that fragility.
fn coalesce_buffers(
    steps: &[Step],
    buffer_count: usize,
    pinned: &[BufIdx],
) -> (Vec<BufIdx>, usize) {
    let mut first_def = vec![0usize; buffer_count];
    let mut last_use = vec![0usize; buffer_count];

    for (step_idx, step) in steps.iter().enumerate() {
        match step {
            Step::Process {
                inputs,
                output_bufs,
                mods,
                ..
            } => {
                for src in inputs {
                    if let InputSource::Buffer(idx) = src {
                        last_use[*idx] = last_use[*idx].max(step_idx);
                    }
                }
                for r in mods.iter().flat_map(|m| &m.routes) {
                    for idx in std::iter::once(r.buf).chain(r.depth.iter().map(|d| d.0)) {
                        last_use[idx] = last_use[idx].max(step_idx);
                    }
                }
                for &out_idx in output_bufs {
                    first_def[out_idx] = step_idx;
                    last_use[out_idx] = last_use[out_idx].max(step_idx);
                }
            }
            Step::SumVoices { sources, dest } => {
                for &src in sources {
                    last_use[src] = last_use[src].max(step_idx);
                }
                first_def[*dest] = step_idx;
                last_use[*dest] = last_use[*dest].max(step_idx);
            }
            Step::Average { a, b, dest } => {
                last_use[*a] = last_use[*a].max(step_idx);
                last_use[*b] = last_use[*b].max(step_idx);
                first_def[*dest] = step_idx;
                last_use[*dest] = last_use[*dest].max(step_idx);
            }
            Step::CopyToDelay { src, dest } => {
                last_use[*src] = last_use[*src].max(step_idx);
                first_def[*dest] = step_idx;
                last_use[*dest] = last_use[*dest].max(step_idx);
            }
            Step::Cable { src, out, mods, .. } => {
                for m in mods {
                    last_use[m.src] = last_use[m.src].max(step_idx);
                }
                last_use[*src] = last_use[*src].max(step_idx);
                first_def[*out] = step_idx;
                last_use[*out] = last_use[*out].max(step_idx);
            }
        }
    }

    for &pinned in pinned {
        first_def[pinned] = 0;
        last_use[pinned] = usize::MAX;
    }

    let mut order: Vec<BufIdx> = (0..buffer_count).collect();
    order.sort_by_key(|&i| (first_def[i], i));

    let mut remap = vec![0 as BufIdx; buffer_count];
    let mut active: Vec<(BufIdx, usize)> = Vec::new(); // (physical slot, last_use)
    let mut free: Vec<BufIdx> = Vec::new();
    let mut next_physical: BufIdx = 0;

    for old_idx in order {
        let def = first_def[old_idx];
        active.retain(|&(phys, lu)| {
            if lu < def {
                free.push(phys);
                false
            } else {
                true
            }
        });
        let phys = free.pop().unwrap_or_else(|| {
            let p = next_physical;
            next_physical += 1;
            p
        });
        remap[old_idx] = phys;
        active.push((phys, last_use[old_idx]));
    }

    (remap, next_physical)
}

/// First io slot of the input port `name`.
fn input_port_index(info: &ModuleInfo, name: &str) -> Option<usize> {
    info.port_slot(PortDirection::Input, name)
}

/// First io slot of the output port `name`.
fn output_port_index(info: &ModuleInfo, name: &str) -> Option<usize> {
    info.port_slot(PortDirection::Output, name)
}

/// The io slots of `dir` in order, each with its port and the channel of that port it carries
/// (a width-2 port yields two entries).
fn port_slots(info: &ModuleInfo, dir: PortDirection) -> Vec<(&'static PortInfo, u8)> {
    info.ports
        .iter()
        .filter(|p| p.direction == dir)
        .flat_map(|p| (0..p.width).map(move |c| (p, c)))
        .collect()
}

/// Identifies one delay buffer (brief section 7.1's cycle-breaking) by what it holds, independent
/// of its physical buffer index — a delayed cable's source port, plus a lane for a voice-rate
/// source (`None` for global-rate/summed). Stable across recompile as long as the same cable stays
/// a DFS back edge, which is what lets `recompile()` carry a feedback loop's one-block memory
/// forward instead of resetting it to silence. Summed (voice-source-into-global-sink) delay
/// buffers are intentionally not carried: they're a derived sum recomputed by `Step::SumVoices`
/// every block from the per-lane delay buffers, which are themselves already carried.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct DelaySlotKey {
    from_id: ModuleId,
    from_port_idx: usize,
    lane: Option<usize>,
    /// Channel of a doubled module's output (0 for everything else).
    ch: u8,
}

pub struct CompiledPatch {
    modules: Vec<Box<dyn Module>>,
    /// `(module index, voice)` of every `midi.in` instance. Every `midi.in` in the patch
    /// receives every note, voice for voice (see `note_on`).
    midi_ins: Vec<(usize, usize)>,
    /// Module index of every `audio.in` instance (global rate: one per module).
    audio_ins: Vec<usize>,
    /// Parallel to `modules`: which `(ModuleId, voice index)` each instance came from — `None`
    /// voice index for global-rate modules. Used for state carry-over on recompile.
    module_origin: Vec<(ModuleId, Option<usize>)>,
    /// Parallel to `modules`: 1 for the second instance of a module run once per channel, else 0.
    module_channel: Vec<u8>,
    steps: Vec<Step>,
    buffers: Vec<[f32; BLOCK]>,
    /// Every delay buffer's physical index, keyed by what it holds rather than where it lives —
    /// lets `recompile()` find "the same" delay buffer in the new compile and copy its value
    /// across, instead of every feedback loop resetting to silence on every edit. See
    /// `DelaySlotKey`'s doc and module doc's "Cycle handling" section.
    delay_slots: HashMap<DelaySlotKey, BufIdx>,
    out_left: BufIdx,
    out_right: BufIdx,
    sample_rate: f32,
    voice_count: usize,
    /// A freshly loaded patch: `carry_state` copies nothing into it, so it starts like a
    /// startup load (empty delay lines, clocks running) even where module ids match.
    pub fresh: bool,
    /// The `out` module whose inputs are the output (the last in schedule order), if any.
    output: Option<ModuleId>,
    /// Set by whoever builds graphs (the UI counts its rebuilds), carried into probe reports
    /// so a measurement names the graph it came from. 0 when nobody set it.
    pub generation: u64,
    /// The selected-signal tap (`probe.rs`); inactive unless `PatchEngine` sets a target.
    tap: Tap,
    /// The face-display taps (`facetap.rs`); inactive unless `PatchEngine` sets targets.
    faces: FaceTaps,
    /// The telemetry feed (`telemetry.rs`); off unless `PatchEngine` has a ring.
    #[cfg(feature = "av")]
    pub(crate) telemetry: crate::telemetry::Feed,
    /// Modules (with kinds) and cable endpoints of the source patch: equal between two
    /// graphs when only values changed. A measurement window only continues across a swap
    /// that keeps it.
    topology: u64,
    /// The document revision this graph was compiled from (`runtime.rs`): a runtime value
    /// applies only when it is newer. 0 = unversioned (tests, offline renders).
    pub rev: u64,
    /// Rendered at least one block: runtime values ramp from here on (before, they are set).
    started: bool,
    /// Every param of every instance, sorted by (module, param, step): where a runtime value
    /// lands.
    param_slots: Vec<ParamSlot>,
    /// Every compiled route, sorted by (cable, step).
    route_slots: Vec<RouteSlot>,
    /// `(cable, step)` of every functional-cable node, sorted.
    cable_steps: Vec<(CableId, u32)>,
    /// Runtime values moving toward their target, one per target (`runtime.rs`, smoothing).
    /// Its capacity, set at compile, is every rampable target of the graph, so any number of
    /// targets can ramp at once and a push never allocates.
    ramps: Vec<Ramp>,
    /// The host overlay per automation lane, `AUTOMATION_SLOTS` long (allocated at compile).
    automation: Box<[Option<(RuntimeTarget, f32)>]>,
    /// The lanes `automation` holds a value for, so a UI set checks the bound lanes only.
    /// Capacity `AUTOMATION_SLOTS`, set at compile: a push never allocates.
    automated: Vec<u16>,
    /// Blocks a ramp takes (`RAMP_MS`).
    ramp_blocks: u16,
    /// Module index of every `tempo` instance.
    tempos: Vec<usize>,
    /// `(module index, id)` of the reference clock the tempo modules read, if any.
    tempo_clock: Option<(usize, ModuleId)>,
    /// The host position of the last `host_clock` call.
    host: Option<(f64, f64, bool)>,
}

/// `CompiledPatch::topology` of `patch`.
fn topology_of(patch: &PatchState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for (id, m) in &patch.modules {
        (id, &m.kind).hash(&mut h);
    }
    for (id, c) in &patch.cables {
        (id, format!("{:?}{:?}", c.from, c.to)).hash(&mut h);
    }
    h.finish()
}

enum CableTo {
    Port(String),
    /// Modulation route into a param: `scale` is the signed amount already divided by the
    /// source's nominal full scale.
    Param {
        index: usize,
        amount: f32,
    },
    /// Modulation route into the amount of another route (a route into a knob): adds
    /// `source * amount` to that amount.
    Depth {
        target: CableId,
        amount: f32,
    },
    /// Modulation route into a parameter (`slot`) of another cable.
    CableParam {
        target: CableId,
        slot: usize,
        amount: f32,
    },
}

/// The module each compiled cable ends on for scheduling: its own destination, or, for a route
/// into a cable's parameter, where that cable ends. A cable missing from the result is not
/// compiled: a bypassed route, or a route into one. Rejects what cannot compile, with the fix:
/// an unknown cable or param, a route into its own parameters, a loop of routes.
fn cable_dests(patch: &PatchState) -> Result<BTreeMap<CableId, ModuleId>, CompileError> {
    let mut dests = BTreeMap::new();
    for (&id, first) in &patch.cables {
        if route_bypassed(first) {
            continue;
        }
        let (mut cur, mut path) = (id, vec![id]);
        let dest = loop {
            let c = &patch.cables[&cur];
            let PortRef::CableParam {
                cable: target,
                param,
            } = &c.to
            else {
                break c.to.module_id();
            };
            let fail = |reason: String| Err(CompileError::CableRoute { cable: cur, reason });
            if param != DEPTH && kabl_cables::mod_slot(param).is_none() {
                return fail(format!(
                    "\"{param}\" is not a parameter a route can move. Route into \"prob\", \
                     \"morph\", \"glide_ms\" or \"amount\", or remove this route."
                ));
            }
            if *target == cur {
                return fail(format!(
                    "it targets its own \"{param}\"; a route cannot modulate itself. Point it \
                     at another cable or remove it."
                ));
            }
            if path.contains(target) {
                let from = path.iter().position(|p| p == target).unwrap_or(0);
                let ring: Vec<String> = path[from..].iter().map(|c| format!("cable {c}")).collect();
                return fail(format!(
                    "{} modulate each other in a loop. Remove or redirect one of these routes.",
                    ring.join(" -> ")
                ));
            }
            let Some(next) = patch.cables.get(target) else {
                return fail(format!(
                    "it targets cable {target}, which is not in the patch. Remove this route."
                ));
            };
            if param == DEPTH && !matches!(next.to, PortRef::Param { .. }) {
                return fail(format!(
                    "cable {target} does not move a knob, so it has no amount to move. Route \
                     into the amount of a route that ends on a knob, or remove this route."
                ));
            }
            if route_bypassed(next) {
                break None;
            }
            (cur, path) = (*target, [path, vec![*target]].concat());
        };
        if let Some(dest) = dest {
            dests.insert(id, dest);
        }
    }
    Ok(dests)
}

/// How many cables a route into cable parameters is chained through before it reaches a plain
/// cable: 0 for a plain cable. A route runs after the routes that move its own parameters.
fn route_depth(patch: &PatchState, mut id: CableId) -> usize {
    let mut depth = 0;
    while let Some(PortRef::CableParam { cable, .. }) = patch.cables.get(&id).map(|c| &c.to) {
        (id, depth) = (*cable, depth + 1);
    }
    depth
}

struct CableInfo {
    cable: CableId,
    from_id: ModuleId,
    from_port: String,
    to: CableTo,
    /// This cable is a DFS back edge (brief section 7.1): its reader gets last block's value from
    /// a delay buffer instead of this block's live value, and it's excluded from the
    /// topo-ordering graph. See module doc.
    delayed: bool,
    /// Pattern and probability, when the cable is functional.
    settings: Option<CableSettings>,
}

/// A route with `bypass` set contributes nothing and is left out of the compiled graph; its
/// settings stay in the patch.
fn route_bypassed(c: &kabl_core::CableState) -> bool {
    c.to.is_route() && c.params.get("bypass").is_some_and(|&b| b >= 0.5)
}

#[derive(Default)]
struct BufMaps {
    /// `(module, output, lane, channel)`.
    voice: HashMap<(ModuleId, usize, usize, u8), BufIdx>,
    global: HashMap<(ModuleId, usize, u8), BufIdx>,
    summed: HashMap<(ModuleId, usize, u8), BufIdx>,
}

/// Where a cable's signal comes from: one or two `(output port, channel)` pairs. Width is a
/// property of the source port, fixed here at compile time.
#[derive(Clone, Copy)]
struct Src {
    left: (usize, u8),
    /// `None`: a mono source.
    right: Option<(usize, u8)>,
}

/// The io slots of the first width-2 port of `dir`, if any.
fn stereo_pair(info: &ModuleInfo, dir: PortDirection) -> Option<(usize, usize)> {
    let at = info
        .ports
        .iter()
        .filter(|p| p.direction == dir)
        .scan(0, |at, p| {
            let first = *at;
            *at += usize::from(p.width);
            Some((first, p.width))
        })
        .find(|&(_, w)| w == 2)?
        .0;
    Some((at, at + 1))
}

/// One incoming cable's source, resolved.
#[derive(Clone, Copy)]
struct SrcInfo {
    src: Src,
    is_voice: bool,
    full_scale: f32,
    port_type: PortType,
}

/// Which signal a reader takes from a cable: a channel of a stereo source (a mono source is the
/// same buffer for both) or the average of both channels.
#[derive(Clone, Copy)]
enum Want {
    Left,
    Right,
    Mix,
}

/// The buffer cable `c` delivers to a reader in `lane`: `want` applied to the source, each channel
/// through its own copy of the cable's node when the cable is functional (same seed, so both
/// channels gate alike).
#[allow(clippy::too_many_arguments)]
fn read_cable(
    w: &mut Wiring,
    c: &CableInfo,
    s: &SrcInfo,
    want: Want,
    dest_is_voice: bool,
    lane: usize,
    carry: Carry,
    clock: Option<usize>,
    sample_rate: f32,
    mods: Vec<(CableId, f32, CableMod)>,
) -> BufIdx {
    let one = |w: &mut Wiring, from: (usize, u8), mods| {
        let b = w.source_buf(c.from_id, from, s.is_voice, dest_is_voice, lane, c.delayed);
        w.through_cable(c, b, carry, clock, sample_rate, mods)
    };
    match (s.src.right, want) {
        (None, _) | (Some(_), Want::Left) => one(w, s.src.left, mods),
        (Some(r), Want::Right) => one(w, r, mods),
        (Some(r), Want::Mix) => {
            let a = one(w, s.src.left, mods.clone());
            let b = one(w, r, mods);
            w.average(a, b)
        }
    }
}

/// Modules with a stereo pair are stereo themselves; every other module with an audio input
/// runs once per channel when a stereo signal reaches that input.
fn follows_channels(info: &ModuleInfo) -> bool {
    stereo_pair(info, PortDirection::Input).is_none()
        && stereo_pair(info, PortDirection::Output).is_none()
}

/// Buffer and step bookkeeping while `compile` wires modules. `live` holds this block's output
/// buffers, `delay` the one-block-late copies read by feedback cables.
struct Wiring {
    buffers: Vec<[f32; BLOCK]>,
    steps: Vec<Step>,
    voice_count: usize,
    live: BufMaps,
    delay: BufMaps,
    /// `(cable, step)` of every functional-cable node, for runtime values.
    cable_steps: Vec<(CableId, u32)>,
    /// Route slots of the routes into functional cables' parameters.
    cable_route_slots: Vec<RouteSlot>,
    /// `Step::Average` outputs by input pair.
    averaged: HashMap<(BufIdx, BufIdx), BufIdx>,
}

impl Wiring {
    fn new_buf(&mut self) -> BufIdx {
        self.buffers.push([0.0; BLOCK]);
        self.buffers.len() - 1
    }

    /// `src` as the reader of cable `c` sees it: through the cable's node when it is functional
    /// and the patch has a clock to lock to, else unchanged.
    fn through_cable(
        &mut self,
        c: &CableInfo,
        src: BufIdx,
        carry: Carry,
        clock: Option<usize>,
        sample_rate: f32,
        mods: Vec<(CableId, f32, CableMod)>,
    ) -> BufIdx {
        let (Some(settings), Some(clock)) = (c.settings, clock) else {
            return src;
        };
        let out = self.new_buf();
        let step = self.steps.len() as u32;
        self.cable_steps.push((c.cable, step));
        for (k, &(cable, full_scale, _)) in mods.iter().enumerate() {
            self.cable_route_slots.push(RouteSlot {
                cable,
                step,
                modi: k as u32,
                route: 0,
                depth: NO_DEPTH,
                full_scale,
            });
        }
        self.steps.push(Step::Cable {
            clock,
            src,
            out,
            node: Box::new(CableNode::new(settings, c.cable, carry, sample_rate)),
            mods: mods.into_iter().map(|m| m.2).collect(),
        });
        out
    }

    /// The buffer a reader in `lane` sees for source output `(from_id, out_idx)`. Voice → voice
    /// is per lane, global → anything is shared, voice → global is the average over voices
    /// (a `SumVoices` step, created once per source).
    fn source_buf(
        &mut self,
        from_id: ModuleId,
        (out_idx, ch): (usize, u8),
        src_is_voice: bool,
        dest_is_voice: bool,
        lane: usize,
        delayed: bool,
    ) -> BufIdx {
        let maps = if delayed {
            &mut self.delay
        } else {
            &mut self.live
        };
        if !src_is_voice {
            return maps.global[&(from_id, out_idx, ch)];
        }
        if dest_is_voice {
            return maps.voice[&(from_id, out_idx, lane, ch)];
        }
        if let Some(&b) = maps.summed.get(&(from_id, out_idx, ch)) {
            return b;
        }
        let sources: Vec<BufIdx> = (0..self.voice_count)
            .map(|v| maps.voice[&(from_id, out_idx, v, ch)])
            .collect();
        self.buffers.push([0.0; BLOCK]);
        let dest = self.buffers.len() - 1;
        self.steps.push(Step::SumVoices { sources, dest });
        let maps = if delayed {
            &mut self.delay
        } else {
            &mut self.live
        };
        maps.summed.insert((from_id, out_idx, ch), dest);
        dest
    }

    /// `(a + b) / 2` of two channel buffers: the mono reading of a stereo cable. One step per
    /// pair; the same buffer twice (a broadcast mono signal) needs none.
    fn average(&mut self, a: BufIdx, b: BufIdx) -> BufIdx {
        if a == b {
            return a;
        }
        if let Some(&d) = self.averaged.get(&(a, b)) {
            return d;
        }
        let dest = self.new_buf();
        self.steps.push(Step::Average { a, b, dest });
        self.averaged.insert((a, b), dest);
        dest
    }
}

pub fn compile(
    patch: &PatchState,
    sample_rate: f32,
    voice_count: usize,
) -> Result<CompiledPatch, CompileError> {
    // A compile with no scope of its own (checks, previews) must not take over the live
    // graph's settings cells, so it works on a detached copy of the open song's scope.
    let scope = kabl_modules::code::host::active_scope().detached();
    compile_scoped(patch, sample_rate, voice_count, &scope)
}

/// [`compile`] for a song whose code modules are the exact blobs `scope` names (D12: songs
/// sharing a process, as kabl instances do in a plug-in host, never see each other's code).
/// A kind the scope does not list resolves as it does for [`compile`].
pub fn compile_scoped(
    patch: &PatchState,
    sample_rate: f32,
    voice_count: usize,
    scope: &CodeScope,
) -> Result<CompiledPatch, CompileError> {
    compile_inner(patch, sample_rate, voice_count, true, scope)
}

/// Every voice-rate module instanced per voice, whatever drives it (the compiler before
/// single-instance chains). The reference `tests/single_instance.rs` compares against.
pub fn compile_per_voice(
    patch: &PatchState,
    sample_rate: f32,
    voice_count: usize,
) -> Result<CompiledPatch, CompileError> {
    compile_inner(
        patch,
        sample_rate,
        voice_count,
        false,
        &CodeScope::default(),
    )
}

/// What the graph analysis hands the rest of the compile: every module's kind and info, where
/// each cable lands, the cables ending at each module, and the run order.
struct Schedule {
    metas: BTreeMap<ModuleId, ModuleMeta>,
    dests: BTreeMap<CableId, ModuleId>,
    cables_by_dest: BTreeMap<ModuleId, Vec<CableInfo>>,
    order: Vec<ModuleId>,
}

struct ModuleMeta {
    kind: String,
    info: &'static ModuleInfo,
}

/// Stage 1 of the compile: resolve every module kind, find the feedback cables (each gets an
/// implicit one-block delay), collect the cables per destination and order the modules with
/// Kahn's algorithm. Nothing here depends on sample rate or voice count.
fn schedule(patch: &PatchState, scope: &CodeScope) -> Result<Schedule, CompileError> {
    validate_composites_scoped(patch, scope).map_err(CompileError::Composite)?;
    let mut metas: BTreeMap<ModuleId, ModuleMeta> = BTreeMap::new();
    for (&id, mstate) in &patch.modules {
        let info = registry::info_for_in(scope, &mstate.kind).ok_or_else(|| {
            CompileError::UnknownKind {
                id,
                kind: mstate.kind.clone(),
            }
        })?;
        metas.insert(
            id,
            ModuleMeta {
                kind: mstate.kind.clone(),
                info,
            },
        );
    }

    let dests = cable_dests(patch)?;
    // Cables a live route moves the parameters of: they get a node even with no pattern.
    let modulated: std::collections::BTreeSet<CableId> = patch
        .cables
        .iter()
        .filter(|(id, _)| dests.contains_key(id))
        .filter_map(|(_, c)| match &c.to {
            PortRef::CableParam { cable, param } if param != DEPTH => Some(*cable),
            _ => None,
        })
        .collect();

    // Brief section 7.1: find a feedback-arc set via DFS over the cable graph (cable-id order —
    // `patch.cables` is a `BTreeMap`, so this is deterministic) so a cycle gets an implicit
    // 1-block delay instead of failing to compile. Any cycle must contain at least one DFS back
    // edge (destination still on the current recursion stack); removing every back edge found by
    // one DFS run always leaves the graph acyclic, so Kahn's algorithm below is guaranteed to
    // consume every module. See module doc.
    let mut adj_by_cable: BTreeMap<ModuleId, Vec<(CableId, ModuleId)>> = BTreeMap::new();
    for (&cable_id, cstate) in &patch.cables {
        if route_bypassed(cstate) {
            continue;
        }
        let (Some(from_id), Some(&to_id)) = (cstate.from.module_id(), dests.get(&cable_id)) else {
            continue;
        };
        for id in [from_id, to_id] {
            if !metas.contains_key(&id) {
                return Err(CompileError::MissingModule {
                    cable: cable_id,
                    id,
                });
            }
        }
        adj_by_cable
            .entry(from_id)
            .or_default()
            .push((cable_id, to_id));
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Color {
        White,
        Gray,
        Black,
    }
    fn mark_back_edges(
        id: ModuleId,
        adj: &BTreeMap<ModuleId, Vec<(CableId, ModuleId)>>,
        color: &mut BTreeMap<ModuleId, Color>,
        delayed: &mut std::collections::BTreeSet<CableId>,
    ) {
        color.insert(id, Color::Gray);
        if let Some(children) = adj.get(&id) {
            for &(cable_id, to_id) in children {
                match color[&to_id] {
                    Color::Gray => {
                        delayed.insert(cable_id);
                    }
                    Color::White => mark_back_edges(to_id, adj, color, delayed),
                    Color::Black => {}
                }
            }
        }
        color.insert(id, Color::Black);
    }
    let mut color: BTreeMap<ModuleId, Color> = metas.keys().map(|&id| (id, Color::White)).collect();
    let mut delayed_cables: std::collections::BTreeSet<CableId> = Default::default();
    for &id in metas.keys() {
        if color[&id] == Color::White {
            mark_back_edges(id, &adj_by_cable, &mut color, &mut delayed_cables);
        }
    }

    // Cables terminating at each module, keyed by destination id. Jack cables and modulation
    // routes both order the schedule (a route's source must run before the param is read).
    let mut cables_by_dest: BTreeMap<ModuleId, Vec<CableInfo>> = BTreeMap::new();
    let mut edges: BTreeMap<ModuleId, Vec<ModuleId>> = BTreeMap::new();
    let mut indegree: BTreeMap<ModuleId, usize> = metas.keys().map(|&id| (id, 0)).collect();

    for (&cable_id, cstate) in &patch.cables {
        if route_bypassed(cstate) {
            continue;
        }
        let PortRef::Module {
            id: from_id,
            port: from_port,
        } = &cstate.from
        else {
            return Err(CompileError::UnknownPort {
                id: cstate.from.module_id().unwrap_or_default(),
                kind: "source",
                port: "<param used as a cable source>".into(),
            });
        };
        let Some(&dest) = dests.get(&cable_id) else {
            continue;
        };
        let (to_id, to) = match &cstate.to {
            PortRef::CableParam { cable, param } if param == DEPTH => (
                dest,
                CableTo::Depth {
                    target: *cable,
                    amount: cstate
                        .params
                        .get("amount")
                        .copied()
                        .unwrap_or(DEFAULT_ROUTE_AMOUNT),
                },
            ),
            PortRef::CableParam { cable, param } => (
                dest,
                CableTo::CableParam {
                    target: *cable,
                    slot: kabl_cables::mod_slot(param).expect("checked by cable_dests"),
                    amount: cstate
                        .params
                        .get("amount")
                        .copied()
                        .unwrap_or(DEFAULT_ROUTE_AMOUNT),
                },
            ),
            PortRef::Module { id, port } => (*id, CableTo::Port(port.clone())),
            PortRef::Param { id, param } => {
                let info = metas[id].info;
                let index = info
                    .params
                    .iter()
                    .position(|p| p.name == param)
                    .ok_or_else(|| CompileError::UnknownParam {
                        id: *id,
                        param: param.clone(),
                    })?;
                let amount = cstate
                    .params
                    .get("amount")
                    .copied()
                    .unwrap_or(DEFAULT_ROUTE_AMOUNT);
                (*id, CableTo::Param { index, amount })
            }
        };
        let delayed = delayed_cables.contains(&cable_id);
        if !delayed {
            edges.entry(*from_id).or_default().push(to_id);
            *indegree.entry(to_id).or_insert(0) += 1;
        }
        cables_by_dest.entry(to_id).or_default().push(CableInfo {
            cable: cable_id,
            from_id: *from_id,
            from_port: from_port.clone(),
            to,
            delayed,
            settings: (kabl_cables::is_functional(&cstate.params) || modulated.contains(&cable_id))
                .then(|| CableSettings::from_params(&cstate.params)),
        });
    }

    // Kahn's algorithm, BTreeMap/sorted throughout for a deterministic schedule.
    // Clocks first: a launch boundary a clock finds in this block arms the sequencers before
    // they run it (see `process_block_with`).
    let mut queue: VecDeque<ModuleId> = indegree
        .iter()
        .filter(|&(_, &d)| d == 0)
        .map(|(&id, _)| id)
        .collect();
    queue
        .make_contiguous()
        .sort_by_key(|id| metas[id].kind != "clock");
    let mut order = Vec::with_capacity(metas.len());
    while let Some(id) = queue.pop_front() {
        order.push(id);
        if let Some(succs) = edges.get(&id) {
            for &succ in succs {
                let d = indegree.get_mut(&succ).unwrap();
                *d -= 1;
                if *d == 0 {
                    queue.push_back(succ);
                }
            }
        }
    }
    if order.len() != metas.len() {
        let remaining: Vec<ModuleId> = metas
            .keys()
            .copied()
            .filter(|id| !order.contains(id))
            .collect();
        return Err(CompileError::Cycle(remaining));
    }
    Ok(Schedule {
        metas,
        dests,
        cables_by_dest,
        order,
    })
}

/// Rewrites every buffer index in `steps` through `remap` (the result of [`coalesce_buffers`]).
fn apply_remap(steps: &mut [Step], remap: &[BufIdx]) {
    for step in steps {
        match step {
            Step::Process {
                inputs,
                output_bufs,
                mods,
                ..
            } => {
                for src in inputs.iter_mut() {
                    if let InputSource::Buffer(idx) = src {
                        *idx = remap[*idx];
                    }
                }
                for route in mods.iter_mut().flat_map(|m| m.routes.iter_mut()) {
                    route.buf = remap[route.buf];
                    for d in route.depth.iter_mut() {
                        d.0 = remap[d.0];
                    }
                }
                for out_idx in output_bufs.iter_mut() {
                    *out_idx = remap[*out_idx];
                }
            }
            Step::SumVoices { sources, dest } => {
                for src in sources.iter_mut() {
                    *src = remap[*src];
                }
                *dest = remap[*dest];
            }
            Step::Average { a, b, dest } => {
                *a = remap[*a];
                *b = remap[*b];
                *dest = remap[*dest];
            }
            Step::CopyToDelay { src, dest } => {
                *src = remap[*src];
                *dest = remap[*dest];
            }
            Step::Cable { src, out, mods, .. } => {
                for m in mods.iter_mut() {
                    m.src = remap[m.src];
                }
                *src = remap[*src];
                *out = remap[*out];
            }
        }
    }
}

/// Refreshes every delay buffer from this block's live value, for the *next* `process_block()`
/// call to read. Keys are sorted, not raw `HashMap` iteration order, to keep the schedule
/// deterministic (matters for reproducing `buffer_count()` across identical compiles).
fn push_delay_copies<K: Copy + Ord + std::hash::Hash>(
    steps: &mut Vec<Step>,
    live: &HashMap<K, BufIdx>,
    delay: &HashMap<K, BufIdx>,
) {
    let mut keys: Vec<K> = delay.keys().copied().collect();
    keys.sort();
    for key in keys {
        steps.push(Step::CopyToDelay {
            src: live[&key],
            dest: delay[&key],
        });
    }
}

/// Stage 2b of the compile: which modules get an instance per voice. Voice-rate modules need
/// one only when a `midi.in` reaches them (see the comments in the body for chains driven by
/// global modules and for noise).
fn voiced_modules(
    patch: &PatchState,
    metas: &BTreeMap<ModuleId, ModuleMeta>,
    dests: &BTreeMap<CableId, ModuleId>,
    single_instance: bool,
) -> std::collections::BTreeSet<ModuleId> {
    // Voice-rate modules only need an instance per voice when a `midi.in` reaches them. A chain
    // driven only by global modules (a sequencer, a drone) would play the same samples in every
    // voice, so it runs once, as a global instance; the voice average of identical lanes is that
    // lane exactly.
    let mut voiced: std::collections::BTreeSet<ModuleId> = metas
        .iter()
        .filter(|(_, m)| m.kind == "midi.in" || (!single_instance && m.info.rate == Rate::Voice))
        .map(|(&id, _)| id)
        .collect();
    loop {
        let before = voiced.len();
        for (id, c) in patch.cables.iter().filter(|(_, c)| !route_bypassed(c)) {
            let (Some(from), Some(&to)) = (c.from.module_id(), dests.get(id)) else {
                continue;
            };
            if voiced.contains(&from) && metas[&to].info.rate == Rate::Voice {
                voiced.insert(to);
            }
        }
        if voiced.len() == before {
            break;
        }
    }
    // Noise is the one voice-rate source whose lanes differ (each is seeded by its lane), so a
    // noise chain that only feeds MIDI voice chains runs per voice: every voice gets its own
    // stream, and a chord adds in power, not amplitude. Backwards from the voiced modules: a
    // voice-rate module with a noise upstream whose every consumer is voiced becomes voiced. A
    // chain that also feeds anything unvoiced stays one instance (lane 0), so that path keeps
    // its level instead of becoming a voice average of independent streams.
    if single_instance {
        let live: Vec<(ModuleId, ModuleId)> = patch
            .cables
            .iter()
            .filter(|(_, c)| !route_bypassed(c))
            .filter_map(|(id, c)| Some((c.from.module_id()?, *dests.get(id)?)))
            .collect();
        let mut noisy: std::collections::BTreeSet<ModuleId> = metas
            .iter()
            .filter(|(_, m)| m.kind == "noise")
            .map(|(&id, _)| id)
            .collect();
        loop {
            let before = noisy.len();
            for &(from, to) in &live {
                if noisy.contains(&from) && metas[&to].info.rate == Rate::Voice {
                    noisy.insert(to);
                }
            }
            if noisy.len() == before {
                break;
            }
        }
        loop {
            let before = voiced.len();
            for &id in &noisy {
                if voiced.contains(&id) {
                    continue;
                }
                let mut consumers = live.iter().filter(|c| c.0 == id).peekable();
                if consumers.peek().is_some() && consumers.all(|c| voiced.contains(&c.1)) {
                    voiced.insert(id);
                }
            }
            if voiced.len() == before {
                break;
            }
        }
    }
    voiced
}

/// Stage 4a of the compile, per module: the module must fit the fixed per-step arrays.
fn check_limits(
    id: ModuleId,
    kind: &str,
    inputs: usize,
    outputs: usize,
    params: usize,
) -> Result<(), CompileError> {
    if inputs > MAX_INPUTS {
        return Err(CompileError::TooManyPorts {
            id,
            kind: kind.to_string(),
            what: "input ports",
            count: inputs,
            max: MAX_INPUTS,
        });
    }
    if outputs > MAX_OUTPUTS {
        return Err(CompileError::TooManyPorts {
            id,
            kind: kind.to_string(),
            what: "output ports",
            count: outputs,
            max: MAX_OUTPUTS,
        });
    }
    if params > MAX_PARAMS {
        return Err(CompileError::TooManyPorts {
            id,
            kind: kind.to_string(),
            what: "params",
            count: params,
            max: MAX_PARAMS,
        });
    }
    Ok(())
}

/// Where a source port's channels come from: width 2 for a stereo pair alias (`out_st`) or an
/// audio output of a doubled module.
fn resolve_src(
    metas: &BTreeMap<ModuleId, ModuleMeta>,
    doubled: &std::collections::BTreeSet<ModuleId>,
    from_id: ModuleId,
    from_port: &str,
) -> Option<(Src, PortType)> {
    let info = metas[&from_id].info;
    let i = output_port_index(info, from_port)?;
    let (port, _) = info.slot_port(PortDirection::Output, i)?;
    let port_type = port.port_type;
    if port.width == 2 {
        return Some((
            Src {
                left: (i, 0),
                right: Some((i + 1, 0)),
            },
            port_type,
        ));
    }
    let right = (port_type == PortType::Audio && doubled.contains(&from_id)).then_some((i, 1));
    Some((
        Src {
            left: (i, 0),
            right,
        },
        port_type,
    ))
}

/// What the per-module wiring reads and never changes.
struct WireCtx<'a> {
    patch: &'a PatchState,
    sample_rate: f32,
    voice_count: usize,
    metas: &'a BTreeMap<ModuleId, ModuleMeta>,
    cables_by_dest: &'a BTreeMap<ModuleId, Vec<CableInfo>>,
    order: &'a [ModuleId],
    voiced: &'a std::collections::BTreeSet<ModuleId>,
    doubled: &'a std::collections::BTreeSet<ModuleId>,
    reference_clock: Option<ModuleId>,
    silence_buf: BufIdx,
    scope: &'a CodeScope,
}

/// Everything the per-module wiring builds up, passed in and handed back whole.
struct Built {
    w: Wiring,
    param_slots: Vec<ParamSlot>,
    route_slots: Vec<RouteSlot>,
    modules: Vec<Box<dyn Module>>,
    module_origin: Vec<(ModuleId, Option<usize>)>,
    module_channel: Vec<u8>,
    midi_ins: Vec<(usize, usize)>,
    audio_ins: Vec<usize>,
    out_left: BufIdx,
    out_right: BufIdx,
    out_module: Option<ModuleId>,
}

/// Stage 4 of the compile: instance every module in run order, wire its input cables (routes
/// into cable parameters first) and record its params, routes and output buffers in `built`.
fn wire_modules(cx: &WireCtx, built: Built) -> Result<Built, CompileError> {
    let WireCtx {
        patch,
        sample_rate,
        voice_count,
        metas,
        cables_by_dest,
        order,
        voiced,
        doubled,
        reference_clock,
        silence_buf,
        scope,
    } = *cx;
    let Built {
        mut w,
        mut param_slots,
        mut route_slots,
        mut modules,
        mut module_origin,
        mut module_channel,
        mut midi_ins,
        mut audio_ins,
        mut out_left,
        mut out_right,
        mut out_module,
    } = built;
    let resolve =
        |doubled: &std::collections::BTreeSet<ModuleId>,
         from_id: ModuleId,
         from_port: &str|
         -> Option<(Src, PortType)> { resolve_src(metas, doubled, from_id, from_port) };

    for &id in order {
        let meta = &metas[&id];
        let mstate = &patch.modules[&id];
        let is_voice = voiced.contains(&id);
        let n_lanes = if is_voice { voice_count } else { 1 };

        let params: Vec<f32> = meta
            .info
            .params
            .iter()
            .map(|p| mstate.params.get(p.name).copied().unwrap_or(p.default))
            .collect();

        let input_ports = port_slots(meta.info, PortDirection::Input);
        let output_ports = port_slots(meta.info, PortDirection::Output);

        check_limits(
            id,
            &meta.kind,
            input_ports.len(),
            output_ports.len(),
            params.len(),
        )?;

        let n_ch: u8 = if doubled.contains(&id) { 2 } else { 1 };
        let empty = Vec::new();
        let incoming = cables_by_dest.get(&id).unwrap_or(&empty);
        // Clocks are scheduled first, so the reference clock (lowest id) exists by now.
        let clock_index =
            reference_clock.and_then(|cid| module_origin.iter().position(|&o| o == (cid, None)));
        // Resolve every incoming cable's source port once (validates names too).
        let mut sources = Vec::with_capacity(incoming.len());
        for cable in incoming {
            if let CableTo::Port(port) = &cable.to {
                if input_port_index(meta.info, port).is_none() {
                    return Err(CompileError::UnknownPort {
                        id,
                        kind: "destination",
                        port: port.clone(),
                    });
                }
            }
            let (src, port_type) =
                resolve(doubled, cable.from_id, &cable.from_port).ok_or_else(|| {
                    CompileError::UnknownPort {
                        id: cable.from_id,
                        kind: "source",
                        port: cable.from_port.clone(),
                    }
                })?;
            let (lo, hi) = port_type.nominal_range();
            sources.push(SrcInfo {
                src,
                is_voice: voiced.contains(&cable.from_id),
                full_scale: lo.abs().max(hi.abs()),
                port_type,
            });
        }

        for (lane, ch) in (0..n_lanes).flat_map(|l| (0..n_ch).map(move |c| (l, c))) {
            // Routes into cable parameters first, deepest chain first, so a cable's own routes
            // are wired before the cable that reads them.
            let mut cable_mods: BTreeMap<CableId, Vec<(CableId, f32, CableMod)>> = BTreeMap::new();
            let mut routed: Vec<usize> = (0..incoming.len())
                .filter(|&k| {
                    matches!(
                        incoming[k].to,
                        CableTo::CableParam { .. } | CableTo::Depth { .. }
                    )
                })
                .collect();
            routed.sort_by_key(|&k| std::cmp::Reverse(route_depth(patch, incoming[k].cable)));
            // Routes into a route's amount, by the route they move: (cable, source buffer,
            // amount / source full scale, source full scale).
            let mut depth_mods: BTreeMap<CableId, Vec<(CableId, BufIdx, f32, f32)>> =
                BTreeMap::new();
            for k in routed {
                let c = &incoming[k];
                if let CableTo::Depth { target, amount } = c.to {
                    let s = sources[k];
                    let full_scale = s.full_scale;
                    let own = cable_mods.remove(&c.cable).unwrap_or_default();
                    let buf = read_cable(
                        &mut w,
                        c,
                        &s,
                        Want::Mix,
                        is_voice,
                        lane,
                        Carry::Scale,
                        clock_index,
                        sample_rate,
                        own,
                    );
                    depth_mods.entry(target).or_default().push((
                        c.cable,
                        buf,
                        amount / full_scale,
                        full_scale,
                    ));
                    continue;
                }
                let CableTo::CableParam {
                    target,
                    slot,
                    amount,
                } = c.to
                else {
                    continue;
                };
                let s = sources[k];
                let full_scale = s.full_scale;
                let carry = if s.port_type == PortType::Pitch {
                    Carry::Hold
                } else {
                    Carry::Scale
                };
                let own = cable_mods.remove(&c.cable).unwrap_or_default();
                let src = read_cable(
                    &mut w,
                    c,
                    &s,
                    Want::Mix,
                    is_voice,
                    lane,
                    carry,
                    clock_index,
                    sample_rate,
                    own,
                );
                let range = kabl_cables::mod_range(slot);
                cable_mods.entry(target).or_default().push((
                    c.cable,
                    full_scale / range,
                    CableMod {
                        slot,
                        src,
                        scale: amount * range / full_scale,
                    },
                ));
            }
            let mut lane_inputs = Vec::with_capacity(input_ports.len());
            for &(port, side) in input_ports.iter() {
                // A stereo port takes its own channel of the cable; a doubled module's audio port
                // takes its own channel; every other port takes the cable's mono reading (a
                // stereo cable averages).
                let found = incoming
                    .iter()
                    .position(|c| matches!(&c.to, CableTo::Port(p) if p == port.name))
                    .map(|k| {
                        let want = match (port.width, n_ch, port.port_type) {
                            (2, _, _) => [Want::Left, Want::Right][usize::from(side)],
                            (_, 2, PortType::Audio) => [Want::Left, Want::Right][usize::from(ch)],
                            _ => Want::Mix,
                        };
                        (k, want)
                    });
                lane_inputs.push(match found {
                    None => InputSource::Silence,
                    Some((k, want)) => {
                        let s = sources[k];
                        let c = &incoming[k];
                        let carry = match s.port_type {
                            PortType::Audio => Carry::Audio,
                            PortType::Pitch => Carry::Hold,
                            _ => Carry::Scale,
                        };
                        let own = cable_mods.get(&c.cable).cloned().unwrap_or_default();
                        InputSource::Buffer(read_cable(
                            &mut w,
                            c,
                            &s,
                            want,
                            is_voice,
                            lane,
                            carry,
                            clock_index,
                            sample_rate,
                            own,
                        ))
                    }
                });
            }
            let mut mods: Vec<ParamMod> = Vec::new();
            let first_route = route_slots.len();
            for (k, c) in incoming.iter().enumerate() {
                let CableTo::Param { index, amount } = c.to else {
                    continue;
                };
                let s = sources[k];
                let full_scale = s.full_scale;
                let carry = if s.port_type == PortType::Pitch {
                    Carry::Hold
                } else {
                    Carry::Scale
                };
                let own = cable_mods.remove(&c.cable).unwrap_or_default();
                let buf = read_cable(
                    &mut w,
                    c,
                    &s,
                    Want::Mix,
                    is_voice,
                    lane,
                    carry,
                    clock_index,
                    sample_rate,
                    own,
                );
                let mut route = Route {
                    buf,
                    scale: amount / full_scale,
                    depth: Vec::new(),
                };
                let depth_slots: Vec<(CableId, f32)> = depth_mods
                    .remove(&c.cable)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(cable, dbuf, scale, dfs)| {
                        route.depth.push((dbuf, scale / full_scale));
                        (cable, dfs * full_scale)
                    })
                    .collect();
                let m = match mods.iter().position(|m| m.index == index) {
                    Some(k) => k,
                    None => {
                        let info = meta.info.params[index];
                        mods.push(ParamMod {
                            index,
                            info,
                            base_norm: info.to_norm(params[index]),
                            routes: Vec::new(),
                        });
                        mods.len() - 1
                    }
                };
                let route_ix = mods[m].routes.len() as u32;
                route_slots.push(RouteSlot {
                    cable: c.cable,
                    step: 0,
                    modi: m as u32,
                    route: route_ix,
                    depth: NO_DEPTH,
                    full_scale,
                });
                for (d, (cable, full_scale)) in depth_slots.into_iter().enumerate() {
                    route_slots.push(RouteSlot {
                        cable,
                        step: 0,
                        modi: m as u32,
                        route: route_ix,
                        depth: d as u32,
                        full_scale,
                    });
                }
                mods[m].routes.push(route);
            }

            // `split` and `join` are wiring: each output slot is the input slot's buffer. No
            // instance, no step.
            if matches!(meta.kind.as_str(), "split" | "join") {
                for (slot, src) in lane_inputs.iter().enumerate() {
                    let buf = match src {
                        InputSource::Buffer(b) => *b,
                        InputSource::Silence => silence_buf,
                    };
                    if is_voice {
                        w.live.voice.insert((id, slot, lane, ch), buf);
                    } else {
                        w.live.global.insert((id, slot, ch), buf);
                    }
                }
                continue;
            }

            let mut lane_outputs = Vec::with_capacity(output_ports.len());
            for (out_idx, &(port, _)) in output_ports.iter().enumerate() {
                let buf = w.new_buf();
                lane_outputs.push(buf);
                // The second instance of a doubled module only publishes its audio outputs.
                if ch > 0 && port.port_type != PortType::Audio {
                    continue;
                }
                if is_voice {
                    w.live.voice.insert((id, out_idx, lane, ch), buf);
                } else {
                    w.live.global.insert((id, out_idx, ch), buf);
                }
            }

            if meta.kind == "out" {
                out_module = Some(id);
                // The output module has no ports of its own: it writes the patch's output (its
                // input times its Level) into two hidden buffers, which the engine reads.
                debug_assert!(lane_outputs.is_empty());
                out_left = w.new_buf();
                out_right = w.new_buf();
                lane_outputs.push(out_left);
                lane_outputs.push(out_right);
            }

            let mut instance = registry::create_in(scope, &meta.kind)
                .expect("kind already validated when building `metas`");
            // The first instance of a code module serves the song's saved settings for it.
            if lane == 0 && ch == 0 {
                if let Some(code) = instance.as_any_mut().downcast_mut::<CodeModule>() {
                    code.count_as_placement();
                    scope.attach(id, &meta.kind, code);
                }
            }
            if let Some(seq) = instance.as_any_mut().downcast_mut::<Seq>() {
                seq.seed(id);
            }
            if let Some(g) = instance.as_any_mut().downcast_mut::<DrumGrid>() {
                g.seed(id);
            }
            if let Some(arp) = instance.as_any_mut().downcast_mut::<Arp>() {
                arp.seed(id);
            }
            if let Some(noise) = instance.as_any_mut().downcast_mut::<Noise>() {
                noise.seed(id, lane);
            }
            if let Some(random) = instance.as_any_mut().downcast_mut::<Random>() {
                random.seed(id, lane);
            }
            if let Some(midi) = instance.as_any_mut().downcast_mut::<MidiIn>() {
                midi.configure(&params);
            }
            if let Some(wt) = instance.as_any_mut().downcast_mut::<OscWt>() {
                let slot = params[OscWt::USER_PARAM].round() as u64;
                wt.set_user(patch.tables.get(&slot).and_then(|t| {
                    kabl_modules::wavetable::WaveTable::from_canonical_cached(&t.wav).ok()
                }));
            }
            let module_index = modules.len();
            modules.push(instance);
            module_origin.push((id, if is_voice { Some(lane) } else { None }));
            module_channel.push(ch);
            if meta.kind == "midi.in" {
                midi_ins.push((module_index, lane));
            }
            if meta.kind == "audio.in" {
                audio_ins.push(module_index);
            }

            let step = w.steps.len() as u32;
            for r in &mut route_slots[first_route..] {
                r.step = step;
            }
            for (index, info) in meta.info.params.iter().enumerate() {
                param_slots.push(ParamSlot {
                    id,
                    index: index as u16,
                    step,
                    modi: mods
                        .iter()
                        .position(|m| m.index == index)
                        .map_or(NO_MOD, |k| k as u32),
                    ramped: crate::runtime::ramped(meta.info.kind, info),
                });
            }
            w.steps.push(Step::Process {
                module_index,
                inputs: lane_inputs,
                output_bufs: lane_outputs,
                params: params.iter().map(|&v| Signal::Scalar(v)).collect(),
                mods,
            });
        }
    }
    Ok(Built {
        w,
        param_slots,
        route_slots,
        modules,
        module_origin,
        module_channel,
        midi_ins,
        audio_ins,
        out_left,
        out_right,
        out_module,
    })
}

fn compile_inner(
    patch: &PatchState,
    sample_rate: f32,
    voice_count: usize,
    single_instance: bool,
    scope: &CodeScope,
) -> Result<CompiledPatch, CompileError> {
    let Schedule {
        metas,
        dests,
        cables_by_dest,
        order,
    } = schedule(patch, scope)?;

    // Channels. A source port is width 2 when it is a stereo pair alias (`out_st`) or an audio
    // output of a module that runs once per channel; a module runs once per channel when an audio
    // input of it is fed by a width-2 source (it follows the signal's width). Widths only grow, so
    // iterating until nothing changes settles them, feedback loops included.
    let resolve =
        |doubled: &std::collections::BTreeSet<ModuleId>,
         from_id: ModuleId,
         from_port: &str|
         -> Option<(Src, PortType)> { resolve_src(&metas, doubled, from_id, from_port) };
    let mut doubled: std::collections::BTreeSet<ModuleId> = Default::default();
    loop {
        let before = doubled.len();
        for (&to_id, cables) in &cables_by_dest {
            let info = metas[&to_id].info;
            if !follows_channels(info) {
                continue;
            }
            for c in cables {
                let CableTo::Port(name) = &c.to else {
                    continue;
                };
                let audio_in = info.ports.iter().any(|p| {
                    p.direction == PortDirection::Input
                        && p.name == name
                        && p.port_type == PortType::Audio
                });
                if audio_in
                    && resolve(&doubled, c.from_id, &c.from_port)
                        .is_some_and(|(s, _)| s.right.is_some())
                {
                    doubled.insert(to_id);
                }
            }
        }
        if doubled.len() == before {
            break;
        }
    }

    let voiced = voiced_modules(patch, &metas, &dests, single_instance);

    let mut w = Wiring {
        buffers: Vec::new(),
        steps: Vec::new(),
        voice_count,
        live: BufMaps::default(),
        delay: BufMaps::default(),
        cable_steps: Vec::new(),
        cable_route_slots: Vec::new(),
        averaged: HashMap::new(),
    };
    let silence_buf = w.new_buf();

    // Delay buffers for every delayed cable's source port (brief section 7.1), pre-created before
    // the topo-order wiring loop below: a delayed cable's source can be scheduled *after* its
    // reader now that the edge no longer constrains ordering, so the reader can't wait for the
    // source's normal output-buffer bookkeeping to exist yet.
    let mut delayed_sources: std::collections::BTreeSet<(ModuleId, String)> = Default::default();
    for cables in cables_by_dest.values() {
        for c in cables {
            if c.delayed {
                delayed_sources.insert((c.from_id, c.from_port.clone()));
            }
        }
    }
    for (from_id, from_port) in delayed_sources {
        let (src, _) =
            resolve(&doubled, from_id, &from_port).ok_or_else(|| CompileError::UnknownPort {
                id: from_id,
                kind: "source",
                port: from_port.clone(),
            })?;
        for (out_idx, ch) in std::iter::once(src.left).chain(src.right) {
            if voiced.contains(&from_id) {
                for lane in 0..voice_count {
                    if !w.delay.voice.contains_key(&(from_id, out_idx, lane, ch)) {
                        let b = w.new_buf();
                        w.delay.voice.insert((from_id, out_idx, lane, ch), b);
                    }
                }
            } else if !w.delay.global.contains_key(&(from_id, out_idx, ch)) {
                let b = w.new_buf();
                w.delay.global.insert((from_id, out_idx, ch), b);
            }
        }
    }

    let reference_clock = metas
        .iter()
        .find(|(_, m)| m.kind == "clock")
        .map(|(&id, _)| id);
    let Built {
        w,
        mut param_slots,
        mut route_slots,
        mut modules,
        module_origin,
        module_channel,
        midi_ins,
        audio_ins,
        mut out_left,
        mut out_right,
        out_module,
    } = wire_modules(
        &WireCtx {
            patch,
            sample_rate,
            voice_count,
            metas: &metas,
            cables_by_dest: &cables_by_dest,
            order: &order,
            voiced: &voiced,
            doubled: &doubled,
            reference_clock,
            silence_buf,
            scope,
        },
        Built {
            w,
            param_slots: Vec::new(),
            route_slots: Vec::new(),
            modules: Vec::new(),
            module_origin: Vec::new(),
            module_channel: Vec::new(),
            midi_ins: Vec::new(),
            audio_ins: Vec::new(),
            out_left: silence_buf,
            out_right: silence_buf,
            out_module: None,
        },
    )?;

    let Wiring {
        buffers,
        mut steps,
        live,
        delay,
        mut cable_steps,
        cable_route_slots,
        ..
    } = w;
    route_slots.extend(cable_route_slots);
    let voice_output_buf = live.voice;
    let global_output_buf = live.global;
    let voice_delay_buf = delay.voice;
    let global_delay_buf = delay.global;

    push_delay_copies(&mut steps, &voice_output_buf, &voice_delay_buf);
    push_delay_copies(&mut steps, &global_output_buf, &global_delay_buf);

    let quality = QualityConfig {
        tier: QualityTier::Live,
    };
    for m in &mut modules {
        m.prepare(sample_rate, BLOCK, &quality);
    }

    let mut delay_slots: HashMap<DelaySlotKey, BufIdx> = HashMap::new();
    for (&(from_id, from_port_idx, lane, ch), &buf) in &voice_delay_buf {
        delay_slots.insert(
            DelaySlotKey {
                from_id,
                from_port_idx,
                lane: Some(lane),
                ch,
            },
            buf,
        );
    }
    for (&(from_id, from_port_idx, ch), &buf) in &global_delay_buf {
        delay_slots.insert(
            DelaySlotKey {
                from_id,
                from_port_idx,
                lane: None,
                ch,
            },
            buf,
        );
    }

    let mut pinned = vec![silence_buf, out_left, out_right];
    pinned.extend(voice_delay_buf.values().copied());
    pinned.extend(global_delay_buf.values().copied());
    let (remap, physical_count) = coalesce_buffers(&steps, buffers.len(), &pinned);
    apply_remap(&mut steps, &remap);
    out_left = remap[out_left];
    out_right = remap[out_right];
    for buf in delay_slots.values_mut() {
        *buf = remap[*buf];
    }
    let buffers = vec![[0.0; BLOCK]; physical_count];
    param_slots.sort_by_key(|p| (p.id, p.index, p.step));
    route_slots.sort_by_key(|r| (r.cable, r.step));
    cable_steps.sort_unstable();
    // One ramp per target: distinct ramped params and distinct routes.
    let rampable = param_slots
        .iter()
        .filter(|p| p.ramped)
        .map(|p| (p.id, p.index))
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        + route_slots
            .iter()
            .map(|r| r.cable)
            .collect::<std::collections::BTreeSet<_>>()
            .len();

    let instances = modules.len();
    let tempos = (0..instances)
        .filter(|&i| modules[i].as_any().is::<Tempo>())
        .collect();
    let tempo_clock = reference_clock.and_then(|cid| {
        let i = module_origin.iter().position(|&o| o == (cid, None))?;
        Some((i, cid))
    });
    #[cfg(feature = "av")]
    let telemetry = crate::telemetry::Feed::new(
        module_origin
            .iter()
            .zip(&module_channel)
            .zip(&modules)
            .map(|((&origin, &channel), m)| (origin, channel, m.info().kind)),
        voice_count,
        sample_rate,
        |id| cables_by_dest.values().flatten().any(|c| c.from_id == id),
    );
    Ok(CompiledPatch {
        modules,
        midi_ins,
        audio_ins,
        module_origin,
        module_channel,
        steps,
        buffers,
        delay_slots,
        out_left,
        out_right,
        sample_rate,
        voice_count,
        fresh: false,
        output: out_module,
        generation: 0,
        tap: Tap::default(),
        faces: FaceTaps::new(instances),
        #[cfg(feature = "av")]
        telemetry,
        topology: topology_of(patch),
        rev: 0,
        started: false,
        param_slots,
        route_slots,
        cable_steps,
        automation: vec![None; crate::patch_engine::AUTOMATION_SLOTS].into_boxed_slice(),
        automated: Vec::with_capacity(crate::patch_engine::AUTOMATION_SLOTS),
        ramps: Vec::with_capacity(rampable),
        ramp_blocks: ((RAMP_MS / 1000.0 * sample_rate / BLOCK as f32).round() as u16).max(1),
        tempos,
        tempo_clock,
        host: None,
    })
}

impl CompiledPatch {
    /// Host reset: clear DSP history without allocating or changing accepted parameters.
    pub fn reset(&mut self) {
        // Complete any parameter ramps before clearing transient DSP state.
        while let Some(ramp) = self.ramps.pop() {
            self.write(ramp.on, Val::Exact(ramp.exact));
        }
        for module in &mut self.modules {
            module.reset();
        }
        for buffer in &mut self.buffers {
            buffer.fill(0.0);
        }
        for slot in self.automated.drain(..) {
            self.automation[slot as usize] = None;
        }
        self.started = false;
        self.tap.reset_window();
        self.faces.reset_window();
    }

    /// Host clock affects all clocks without changing document tempo or Free-mode state.
    pub fn host_clock(&mut self, position: Option<(f64, f64, bool)>) {
        self.host = position;
        for module in &mut self.modules {
            if let Some(clock) = module.as_any_mut().downcast_mut::<Clock>() {
                clock.host(position);
            }
        }
    }

    /// Reapply overlays to new graphs; unchanged values must not restart smoothing ramps.
    pub fn automate(&mut self, slot: usize, target: RuntimeTarget, value: f32) {
        // One lane per target: only this lane's cached value needs replacing, so the
        // `AUTOMATION_SLOTS`-long scan of `set_runtime` stays off the per-change path.
        if self.automation[slot] != Some((target, value)) {
            self.set_runtime_with(target, value, self.started, false);
            if self.automation[slot].is_none() {
                self.automated.push(slot as u16);
            }
            self.automation[slot] = Some((target, value));
        }
    }

    /// The info of a param target, when it resolves in this graph.
    pub fn runtime_info(&self, target: RuntimeTarget) -> Option<&'static kabl_modules::ParamInfo> {
        let RuntimeTarget::Param { id, kind, index } = target else {
            return None;
        };
        let lo = self
            .param_slots
            .partition_point(|s| (s.id, s.index) < (id, index));
        let slot = self
            .param_slots
            .get(lo)
            .filter(|s| (s.id, s.index) == (id, index))?;
        let Step::Process { module_index, .. } = &self.steps[slot.step as usize] else {
            return None;
        };
        let info = self.modules[*module_index].info();
        (info.kind == kind).then(|| info.params.get(index as usize))?
    }

    /// The stored base value of a param target, as the module reads it now.
    pub fn runtime_value(&self, target: RuntimeTarget) -> Option<f32> {
        let RuntimeTarget::Param { id, kind, index } = target else {
            return None;
        };
        let lo = self
            .param_slots
            .partition_point(|s| (s.id, s.index) < (id, index));
        let slot = *self
            .param_slots
            .get(lo)
            .filter(|s| (s.id, s.index) == (id, index))?;
        let Step::Process {
            module_index,
            params,
            mods,
            ..
        } = &self.steps[slot.step as usize]
        else {
            return None;
        };
        let info = self.modules[*module_index].info();
        if info.kind != kind {
            return None;
        }
        let p = &info.params[index as usize];
        Some(if slot.modi != NO_MOD {
            p.from_norm(mods[slot.modi as usize].base_norm)
        } else {
            match params[index as usize] {
                Signal::Scalar(v) => v,
                Signal::Buffer(b) => b[0],
            }
        })
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn voice_count(&self) -> usize {
        self.voice_count
    }

    /// Physical buffer-pool size after `coalesce_buffers`' reuse pass — exposed so tests (and
    /// anyone curious) can observe that reuse is actually happening, not just trust it silently.
    pub fn buffer_count(&self) -> usize {
        self.buffers.len()
    }

    /// Counts executed module instances and steps for offline profiling.
    pub fn profile_counts(&self) -> (usize, usize, usize) {
        (
            self.modules.len(),
            self.module_origin
                .iter()
                .filter(|(_, v)| v.is_some())
                .count(),
            self.steps.len(),
        )
    }

    /// The `out` module this graph plays (with several, the last in schedule order; the others
    /// are not heard).
    pub fn output_module(&self) -> Option<ModuleId> {
        self.output
    }

    /// Module instance at `(id, voice)` — `voice` ignored for global-rate modules. `None` if no
    /// module with that origin exists in this compiled patch (id not in the source `PatchState`,
    /// or `voice` out of range).
    pub fn module_mut(&mut self, id: ModuleId, voice: Option<usize>) -> Option<&mut dyn Module> {
        let index = self
            .module_origin
            .iter()
            .position(|&(origin_id, origin_voice)| origin_id == id && origin_voice == voice)?;
        Some(self.modules[index].as_mut())
    }

    /// Calls `f(id, step)` for every `seq` module: the step it is playing (0-based). No
    /// allocation, for the audio thread to publish to the UI.
    pub fn seq_steps(&self, mut f: impl FnMut(ModuleId, usize)) {
        for (m, &(id, _)) in self.modules.iter().zip(&self.module_origin) {
            if let Some(seq) = m.as_any().downcast_ref::<Seq>() {
                f(id, seq.step());
            }
        }
    }

    /// Audio-thread call: a transport command to `clock` module `id`. No allocation; an unknown
    /// id or a module of another kind is ignored.
    pub fn transport(&mut self, id: ModuleId, t: Transport) {
        if let Some(c) = self
            .module_mut(id, None)
            .and_then(|m| m.as_any_mut().downcast_mut::<Clock>())
        {
            c.command(t);
        }
    }

    /// Calls `f(id, lock, target ms)` for every `delay` module. No allocation.
    pub fn delays(&self, mut f: impl FnMut(ModuleId, DelayLock, f32)) {
        for (m, &(id, _)) in self.modules.iter().zip(&self.module_origin) {
            if let Some(d) = m.as_any().downcast_ref::<Delay>() {
                let (lock, ms) = d.status();
                f(id, lock, ms);
            }
        }
    }

    /// Calls `f(id, sync state)` for every `lfo` instance (voice 0 of a per-voice one). No
    /// allocation.
    pub fn lfos(&self, mut f: impl FnMut(ModuleId, LfoSync)) {
        for (m, &(id, v)) in self.modules.iter().zip(&self.module_origin) {
            if let Some(l) = m
                .as_any()
                .downcast_ref::<Lfo>()
                .filter(|_| v.unwrap_or(0) == 0)
            {
                f(id, l.status());
            }
        }
    }

    /// What `tempo` modules read, at the start of a block: `(beats, bpm, running)` of the
    /// reference clock, else of the host, else `None` (120 bpm). A clock in a host follows the
    /// host, so the host's numbers are the clock's. Runs before any module, so the clock's
    /// position is this block's start. No allocation.
    ///
    /// Hook for a Sound played in a Loop or Piece: this is where the playing patch's clock
    /// replaces the Sound's own.
    fn tempo_source(&self) -> Option<(f64, f64, bool)> {
        if self.host.is_some() {
            return self.host;
        }
        let (index, id) = self.tempo_clock?;
        let clock = self.modules[index].as_any().downcast_ref::<Clock>()?;
        // What the clock ran its last block at, modulation included.
        let bpm = self.running_param(id, 0)? as f64;
        let swing = self.running_param(id, 1).unwrap_or(0.0) as f64;
        Some((unswung_beats(clock.position(), swing), bpm, clock.running()))
    }

    /// The value param `index` of module `id` has in its step's param table: what the module
    /// last ran with, modulation included (`param_value` gives the knob). No allocation.
    fn running_param(&self, id: ModuleId, index: usize) -> Option<f32> {
        let slot = self
            .param_slots
            .iter()
            .find(|s| s.id == id && s.index as usize == index)?;
        let Step::Process { params, .. } = &self.steps[slot.step as usize] else {
            return None;
        };
        Some(match params[index] {
            Signal::Scalar(v) => v,
            Signal::Buffer(b) => b[0],
        })
    }

    /// Calls `f(id, running, position in 16ths)` for every `clock` module. No allocation.
    pub fn clocks(&self, mut f: impl FnMut(ModuleId, bool, f64)) {
        for (m, &(id, _)) in self.modules.iter().zip(&self.module_origin) {
            if let Some(c) = m.as_any().downcast_ref::<Clock>() {
                f(id, c.running(), c.position());
            }
        }
    }

    /// Voices with an envelope (`env.adsr`) that is not idle: the voices sounding, whether keys
    /// or a sequencer drive them. A voice's amp and filter envelopes, and the second channel's
    /// copies, count once (they share a voice lane); a global-rate envelope counts as voice 0.
    /// No allocation.
    pub fn active_envelopes(&self) -> usize {
        let mut lanes = 0u64;
        for (m, &(_, lane)) in self.modules.iter().zip(&self.module_origin) {
            if m.as_any()
                .downcast_ref::<EnvAdsr>()
                .is_some_and(EnvAdsr::active)
            {
                lanes |= 1 << lane.unwrap_or(0).min(63);
            }
        }
        lanes.count_ones() as usize
    }

    /// Calls `f(id, step, playing bank, armed bank)` for every `seq` module. No allocation.
    pub fn seqs(&self, mut f: impl FnMut(ModuleId, usize, usize, Option<usize>)) {
        for (m, &(id, _)) in self.modules.iter().zip(&self.module_origin) {
            if let Some(seq) = m.as_any().downcast_ref::<Seq>() {
                f(id, seq.step(), seq.bank(), seq.armed());
            } else if let Some(grid) = m.as_any().downcast_ref::<DrumGrid>() {
                f(id, grid.step(), grid.pattern(), grid.armed());
            }
        }
    }

    /// The global `clock` module `id`, if this graph has one.
    pub fn clock(&self, id: ModuleId) -> Option<&Clock> {
        let i = self.module_origin.iter().position(|&o| o == (id, None))?;
        self.modules[i].as_any().downcast_ref::<Clock>()
    }

    /// A queued edit replacing a stopped Load must retain its transport intent. This is
    /// deliberately limited to clocks present in both graphs; a different Load starts from
    /// its own compiled policy. Runs on the audio thread without allocating.
    pub fn inherit_stopped_clocks(&mut self, previous: &Self) {
        for i in 0..self.module_origin.len() {
            let (id, lane) = self.module_origin[i];
            if lane.is_none() && previous.clock(id).is_some_and(|c| !c.running()) {
                self.transport(id, Transport::Stop);
            }
        }
    }

    /// A selection made after a queued Load belongs to that graph, even if an edit replaces
    /// it before the fade starts. Pending graphs have not rendered yet.
    pub fn inherit_armed_seqs(&mut self, previous: &Self) {
        previous.seqs(|id, _, _, armed| {
            if let Some(bank) = armed {
                self.arm_bank(id, bank, 0);
            }
        });
    }

    /// Audio thread: runs `f` on the `seq` module `id`, if this graph has one. No allocation.
    pub fn with_seq(&mut self, id: ModuleId, f: impl FnOnce(&mut Seq)) {
        if let Some(s) = self
            .module_mut(id, None)
            .and_then(|m| m.as_any_mut().downcast_mut::<Seq>())
        {
            f(s);
        }
    }

    /// Audio thread: arms bank `bank` of the `seq`, or pattern `bank` of the `drum.grid`,
    /// `id`, from sample `from` of the next block. No allocation.
    pub fn arm_bank(&mut self, id: ModuleId, bank: usize, from: usize) {
        if let Some(m) = self.module_mut(id, None) {
            if let Some(s) = m.as_any_mut().downcast_mut::<Seq>() {
                s.arm(bank, from);
            } else if let Some(g) = m.as_any_mut().downcast_mut::<DrumGrid>() {
                g.arm(bank, from);
            }
        }
    }

    /// Audio thread: drops the arm of the `seq` or `drum.grid` `id`. No allocation.
    pub fn cancel_bank(&mut self, id: ModuleId) {
        if let Some(m) = self.module_mut(id, None) {
            if let Some(s) = m.as_any_mut().downcast_mut::<Seq>() {
                s.cancel();
            } else if let Some(g) = m.as_any_mut().downcast_mut::<DrumGrid>() {
                g.cancel();
            }
        }
    }

    /// Audio thread: drops every arm. No allocation.
    pub fn cancel_banks(&mut self) {
        for m in &mut self.modules {
            if let Some(s) = m.as_any_mut().downcast_mut::<Seq>() {
                s.cancel();
            } else if let Some(g) = m.as_any_mut().downcast_mut::<DrumGrid>() {
                g.cancel();
            }
        }
    }

    /// Audio thread: runs `f` on every `arp` module. No allocation.
    pub fn for_each_arp(&mut self, mut f: impl FnMut(&mut Arp)) {
        for m in &mut self.modules {
            if let Some(a) = m.as_any_mut().downcast_mut::<Arp>() {
                f(a);
            }
        }
    }

    /// Audio thread: runs `f` on every `midi.note` module. No allocation.
    pub fn for_each_midi_note(&mut self, mut f: impl FnMut(&mut MidiNote)) {
        for m in &mut self.modules {
            if let Some(d) = m.as_any_mut().downcast_mut::<MidiNote>() {
                f(d);
            }
        }
    }

    /// Audio thread: runs `f` on every `drum.pad` module. No allocation.
    pub fn for_each_drum_pad(&mut self, mut f: impl FnMut(&mut DrumPad)) {
        for m in &mut self.modules {
            if let Some(d) = m.as_any_mut().downcast_mut::<DrumPad>() {
                f(d);
            }
        }
    }

    /// Audio thread: runs `f` on every `seq` module. No allocation.
    pub fn for_each_seq(&mut self, mut f: impl FnMut(&mut Seq)) {
        for m in &mut self.modules {
            if let Some(s) = m.as_any_mut().downcast_mut::<Seq>() {
                f(s);
            }
        }
    }

    #[inline]
    pub fn process_block(&mut self) {
        self.process_block_with(&[]);
    }

    /// `process_block`, arming the sequencers of `launches` whose boundary a clock reaches in
    /// this block, at the boundary's sample offset (clocks are scheduled before sequencers).
    #[inline]
    pub fn process_block_with(&mut self, launches: &[PendingLaunch]) {
        self.started = true;
        if !self.tempos.is_empty() {
            let source = self.tempo_source();
            for &i in &self.tempos {
                if let Some(t) = self.modules[i].as_any_mut().downcast_mut::<Tempo>() {
                    t.follow(source);
                }
            }
        }
        if !self.ramps.is_empty() {
            self.run_ramps();
        }
        for step in &mut self.steps {
            match step {
                Step::Process {
                    module_index,
                    inputs,
                    output_bufs,
                    params,
                    mods,
                } => {
                    // Fixed-size stack scratch, not `Vec` — `compile()` already rejected any
                    // module whose input/param count exceeds MAX_INPUTS/MAX_PARAMS, so these
                    // never need to grow. Copy inputs out (Copy type, cheap) before taking any
                    // mutable borrow below, so there's no aliasing between input reads and
                    // output writes.
                    let mut input_data = [[0.0f32; BLOCK]; MAX_INPUTS];
                    for (slot, src) in input_data.iter_mut().zip(inputs.iter()) {
                        *slot = match src {
                            InputSource::Buffer(idx) => self.buffers[*idx],
                            InputSource::Silence => [0.0; BLOCK],
                        };
                    }
                    let mut input_signals = [Signal::Scalar(0.0); MAX_INPUTS];
                    for ((slot, data), src) in input_signals
                        .iter_mut()
                        .zip(input_data.iter())
                        .zip(inputs.iter())
                    {
                        // An unpatched input is a held zero, as `Signal` documents: modules
                        // tell a patched sidechain from none by `is_scalar`.
                        *slot = match src {
                            InputSource::Silence => Signal::Scalar(0.0),
                            InputSource::Buffer(_) => Signal::Buffer(&data[..]),
                        };
                    }
                    let input_signals = &input_signals[..inputs.len()];

                    // Block-rate modulation in knob-travel space: base + Σ source × scale,
                    // clamped once inside `from_norm`. A non-finite source leaves the base.
                    for m in mods.iter() {
                        let mut n = m.base_norm;
                        for r in &m.routes {
                            let mut scale = r.scale;
                            for &(buf, k) in &r.depth {
                                scale += self.buffers[buf][0] * k;
                            }
                            n += self.buffers[r.buf][0] * scale;
                        }
                        if !n.is_finite() {
                            n = m.base_norm;
                        }
                        params[m.index] = Signal::Scalar(m.info.from_norm(n));
                    }
                    let param_signals = &params[..];

                    // Disjoint mutable output slices, built straight into a stack array sized to
                    // the exact arity (no `Vec`). `get_disjoint_mut` returns an error (not UB) if
                    // two indices in `output_bufs` were somehow equal — a genuine safety net, not
                    // just an assumption, since every output buffer is freshly allocated per port
                    // and never reused across steps in this compiler pass. `compile()` already
                    // rejected any module with more than MAX_OUTPUTS output ports, so the `_` arm
                    // below is unreachable, not a latent panic.
                    match output_bufs.as_slice() {
                        [] => {
                            let mut outputs: [&mut [f32]; 0] = [];
                            let mut io =
                                ProcessIo::new(input_signals, &mut outputs, param_signals, BLOCK);
                            self.modules[*module_index].process(&mut io);
                        }
                        &[a] => {
                            let [x] = self.buffers.get_disjoint_mut([a]).expect("disjoint");
                            let mut outputs = [&mut x[..]];
                            let mut io =
                                ProcessIo::new(input_signals, &mut outputs, param_signals, BLOCK);
                            self.modules[*module_index].process(&mut io);
                        }
                        &[a, b] => {
                            let [x, y] = self.buffers.get_disjoint_mut([a, b]).expect("disjoint");
                            let mut outputs = [&mut x[..], &mut y[..]];
                            let mut io =
                                ProcessIo::new(input_signals, &mut outputs, param_signals, BLOCK);
                            self.modules[*module_index].process(&mut io);
                        }
                        &[a, b, c] => {
                            let [x, y, z] =
                                self.buffers.get_disjoint_mut([a, b, c]).expect("disjoint");
                            let mut outputs = [&mut x[..], &mut y[..], &mut z[..]];
                            let mut io =
                                ProcessIo::new(input_signals, &mut outputs, param_signals, BLOCK);
                            self.modules[*module_index].process(&mut io);
                        }
                        &[a, b, c, d] => {
                            let [x, y, z, w] = self
                                .buffers
                                .get_disjoint_mut([a, b, c, d])
                                .expect("disjoint");
                            let mut outputs = [&mut x[..], &mut y[..], &mut z[..], &mut w[..]];
                            let mut io =
                                ProcessIo::new(input_signals, &mut outputs, param_signals, BLOCK);
                            self.modules[*module_index].process(&mut io);
                        }
                        &[a, b, c, d, e] => {
                            let [x0, x1, x2, x3, x4] = self
                                .buffers
                                .get_disjoint_mut([a, b, c, d, e])
                                .expect("disjoint");
                            let mut outputs = [
                                &mut x0[..],
                                &mut x1[..],
                                &mut x2[..],
                                &mut x3[..],
                                &mut x4[..],
                            ];
                            let mut io =
                                ProcessIo::new(input_signals, &mut outputs, param_signals, BLOCK);
                            self.modules[*module_index].process(&mut io);
                        }
                        &[a, b, c, d, e, f] => {
                            let [x0, x1, x2, x3, x4, x5] = self
                                .buffers
                                .get_disjoint_mut([a, b, c, d, e, f])
                                .expect("disjoint");
                            let mut outputs = [
                                &mut x0[..],
                                &mut x1[..],
                                &mut x2[..],
                                &mut x3[..],
                                &mut x4[..],
                                &mut x5[..],
                            ];
                            let mut io =
                                ProcessIo::new(input_signals, &mut outputs, param_signals, BLOCK);
                            self.modules[*module_index].process(&mut io);
                        }
                        &[a, b, c, d, e, f, g] => {
                            let [x0, x1, x2, x3, x4, x5, x6] = self
                                .buffers
                                .get_disjoint_mut([a, b, c, d, e, f, g])
                                .expect("disjoint");
                            let mut outputs = [
                                &mut x0[..],
                                &mut x1[..],
                                &mut x2[..],
                                &mut x3[..],
                                &mut x4[..],
                                &mut x5[..],
                                &mut x6[..],
                            ];
                            let mut io =
                                ProcessIo::new(input_signals, &mut outputs, param_signals, BLOCK);
                            self.modules[*module_index].process(&mut io);
                        }
                        &[a, b, c, d, e, f, g, h] => {
                            let [x0, x1, x2, x3, x4, x5, x6, x7] = self
                                .buffers
                                .get_disjoint_mut([a, b, c, d, e, f, g, h])
                                .expect("disjoint");
                            let mut outputs = [
                                &mut x0[..],
                                &mut x1[..],
                                &mut x2[..],
                                &mut x3[..],
                                &mut x4[..],
                                &mut x5[..],
                                &mut x6[..],
                                &mut x7[..],
                            ];
                            let mut io =
                                ProcessIo::new(input_signals, &mut outputs, param_signals, BLOCK);
                            self.modules[*module_index].process(&mut io);
                        }
                        _ => unreachable!(
                            "compile() rejects modules with more than MAX_OUTPUTS output ports"
                        ),
                    }
                    // The selected tap reads this instance's output now, before any later step
                    // can reuse the slot (`coalesce_buffers`).
                    if self.tap.found {
                        if let Some(lane) = self.tap.lane_of(*module_index) {
                            if let Some(&b) = output_bufs.get(self.tap.port) {
                                self.tap.feed(lane, &self.buffers[b]);
                            }
                        }
                    }
                    if self.faces.active() {
                        let slot = self.faces.slot_of(*module_index);
                        if slot != NO_SLOT {
                            if let Some(&b) = output_bufs.get(self.faces.port_of(slot)) {
                                self.faces.feed(slot, *module_index, &self.buffers[b]);
                            }
                        }
                    }
                    #[cfg(feature = "av")]
                    if self.telemetry.on {
                        self.telemetry.feed(
                            *module_index,
                            self.modules[*module_index].as_ref(),
                            &input_data,
                            param_signals,
                            output_bufs,
                            &self.buffers,
                        );
                    }
                    if !launches.is_empty() {
                        arm_launches(
                            &mut self.modules,
                            &self.module_origin,
                            *module_index,
                            launches,
                        );
                    }
                }
                Step::SumVoices { sources, dest } => {
                    let mut sum = [0f32; BLOCK];
                    for &src in sources.iter() {
                        let buf = self.buffers[src];
                        for i in 0..BLOCK {
                            sum[i] += buf[i];
                        }
                    }
                    // Average, not raw sum: a 1-voice and an N-voice chord playing the same
                    // patch should be comparably loud, not N times louder — see module doc.
                    // `sources.len()` is a power-of-2-friendly divide only incidentally; the
                    // point is "don't scale with polyphony," not a specific curve.
                    let scale = 1.0 / sources.len() as f32;
                    for s in sum.iter_mut() {
                        *s *= scale;
                    }
                    self.buffers[*dest] = sum;
                }
                Step::Average { a, b, dest } => {
                    let (a, b) = (self.buffers[*a], self.buffers[*b]);
                    let out = &mut self.buffers[*dest];
                    for i in 0..BLOCK {
                        out[i] = (a[i] + b[i]) * 0.5;
                    }
                }
                Step::CopyToDelay { src, dest } => {
                    self.buffers[*dest] = self.buffers[*src];
                }
                Step::Cable {
                    clock,
                    src,
                    out,
                    node,
                    mods,
                } => {
                    let input = self.buffers[*src];
                    match self.modules[*clock].as_any().downcast_ref::<Clock>() {
                        Some(c) => {
                            let ticks = c.block_ticks();
                            // The pulse in effect at the block's first sample: the one before
                            // the first this block starts, else the latest started. A new epoch
                            // starts at tick 0 (`Clock::process`), so `checked_sub` gives `None`
                            // there and the node keeps the old epoch's level until that pulse.
                            let current = match ticks.first() {
                                Some(&(_, tick, _)) => tick.checked_sub(1),
                                None => c.next_tick().1.checked_sub(1),
                            };
                            if mods.is_empty() {
                                node.process(&input, &mut self.buffers[*out], current, ticks);
                            } else {
                                // Each pulse reads its routes at its own sample.
                                let mut o = self.buffers[*out];
                                let bufs = &self.buffers;
                                node.process_mod(&input, &mut o, current, ticks, |i| {
                                    let mut m = kabl_cables::Mods::default();
                                    for r in mods.iter() {
                                        m.add(r.slot, r.scale * bufs[r.src][i]);
                                    }
                                    m
                                });
                                self.buffers[*out] = o;
                            }
                        }
                        None => self.buffers[*out] = input,
                    }
                }
            }
        }
    }

    /// Hands this block's outside audio (the host's input) to every `audio.in`. No allocation.
    pub fn feed_audio(&mut self, left: &[f32; BLOCK], right: &[f32; BLOCK]) {
        for &index in &self.audio_ins {
            if let Some(m) = self.modules[index].as_any_mut().downcast_mut::<AudioIn>() {
                m.feed(left, right);
            }
        }
    }

    /// Starts a note on `voice` in every `midi.in` of this patch. No allocation. With several
    /// `midi.in` modules, each one plays every note (deterministic, like MIDI thru); a patch
    /// with none ignores notes.
    pub fn note_on(&mut self, voice: usize, semitones: f32, velocity: f32) {
        for &(index, v) in &self.midi_ins {
            if v == voice {
                if let Some(m) = self.modules[index].as_any_mut().downcast_mut::<MidiIn>() {
                    m.note_on(semitones, velocity);
                }
            }
        }
    }

    /// Releases `voice` in every `midi.in`. No allocation.
    pub fn note_off(&mut self, voice: usize) {
        for &(index, v) in &self.midi_ins {
            if v == voice {
                if let Some(m) = self.modules[index].as_any_mut().downcast_mut::<MidiIn>() {
                    m.note_off();
                }
            }
        }
    }

    /// Every `midi.in` module (its voice-0 instance) and its keyboard settings. No allocation.
    pub fn keyboards(&self, mut f: impl FnMut(ModuleId, KeySettings)) {
        for &(index, lane) in &self.midi_ins {
            if lane == 0 {
                if let Some(m) = self.modules[index].as_any().downcast_ref::<MidiIn>() {
                    f(self.module_origin[index].0, m.settings());
                }
            }
        }
    }

    /// Carries out a keyboard action on voice `voice` of the `midi.in` module `id` (every voice
    /// for `Expression`), at sample `offset` of the next block. No allocation.
    pub fn key_action(&mut self, id: ModuleId, a: Action, offset: usize) {
        let (voice, change) = match a {
            Action::Play {
                voice,
                pitch,
                velocity,
                glide,
                glide_from,
                retrigger,
            } => (
                Some(voice),
                Change::Play {
                    pitch,
                    velocity,
                    glide,
                    from: glide_from,
                    retrigger,
                },
            ),
            Action::Release { voice } => (Some(voice), Change::Release),
            Action::Expression { bend, wheel } => (None, Change::Expression { bend, wheel }),
        };
        for &(index, lane) in &self.midi_ins {
            if voice.is_some_and(|v| v != lane) || self.module_origin[index].0 != id {
                continue;
            }
            if let Some(m) = self.modules[index].as_any_mut().downcast_mut::<MidiIn>() {
                m.schedule(offset, change);
            }
        }
    }

    /// Points the tap at `target` (`None`: off) and starts a new window. Linear in the number
    /// of instances, no allocation: called by `PatchEngine` on the audio thread when the target
    /// or the measured graph changes, never per block.
    pub fn set_probe(&mut self, target: Option<ProbeTarget>) {
        let mut tap = Tap {
            target,
            ..Tap::default()
        };
        if let Some(t) = target {
            for (index, (&(id, voice), m)) in
                self.module_origin.iter().zip(&self.modules).enumerate()
            {
                if id != t.module || m.info().kind != t.kind || self.module_channel[index] > 0 {
                    continue;
                }
                let outputs = m.info().slots(PortDirection::Output);
                if t.port as usize >= outputs {
                    continue;
                }
                if tap.n < PROBE_LANES {
                    tap.modules[tap.n] = index as u32;
                    tap.n += 1;
                }
                tap.total += 1;
                tap.voiced = voice.is_some();
            }
            tap.port = t.port as usize;
            tap.found = tap.n > 0;
        }
        self.tap = tap;
    }

    /// Continues `old`'s open window in this graph when only values changed (same modules and
    /// cables) and the target resolved to the same lanes and port, so a run of swaps (a knob
    /// being turned rebuilds every frame) never restarts the measurement; marks the window as
    /// spanning a fade. After a wiring change the window starts over: what was measured before
    /// it is not this patch. No allocation.
    pub fn continue_probe_from(&mut self, old: &CompiledPatch) {
        let (o, t) = (&old.tap, &mut self.tap);
        if old.topology == self.topology
            && o.found
            && t.found
            && o.target == t.target
            && o.n == t.n
            && o.port == t.port
        {
            t.acc = o.acc;
            t.prev = o.prev;
            t.samples = o.samples;
            t.blocks = o.blocks;
            t.fading = true;
        }
    }

    /// Hands `at` to every instance of module `id` (`Module::push`). Linear in the number of
    /// instances, no allocation.
    pub fn push(&mut self, id: ModuleId, at: Option<Push>) {
        for (m, _) in self
            .modules
            .iter_mut()
            .zip(&self.module_origin)
            .filter(|(_, &(origin, _))| origin == id)
        {
            m.push(at);
        }
    }

    /// Points the face taps at `targets` (`None`: off) and starts a new window. Linear in the
    /// number of instances, no allocation: called on the audio thread when the targets or the
    /// measured graph change, never per block.
    pub fn set_faces(&mut self, targets: Option<FaceTargets>) {
        let it = self
            .module_origin
            .iter()
            .zip(&self.modules)
            .zip(&self.module_channel)
            .map(|((&(id, _), m), &ch)| {
                let info = m.info();
                let outputs = info.slots(PortDirection::Output);
                // The second channel of a module is not a face lane: no id names it.
                (if ch > 0 { ModuleId::MAX } else { id }, info.kind, outputs)
            });
        self.faces.set(targets, it);
    }

    /// Continues `old`'s open face window in this graph when only values changed. No allocation.
    pub fn continue_faces_from(&mut self, old: &CompiledPatch) {
        let same = old.topology == self.topology;
        self.faces.continue_from(&old.faces, same);
    }

    /// After a block: counts it into the face window and, once it has `window_blocks` blocks,
    /// returns its report. No allocation.
    pub fn faces_block_end(&mut self, window_blocks: u32, fading: bool) -> Option<FaceReport> {
        let generation = self.generation;
        let modules = &self.modules;
        self.faces
            .block_end(window_blocks, fading, generation, |i, v| modules[i].view(v))
    }

    /// The tap's target, if any.
    pub fn probe_target(&self) -> Option<ProbeTarget> {
        self.tap.target
    }

    /// After a block: counts it into the window (`fading`: it was part of a crossfade) and,
    /// once the window has `window_blocks` blocks, returns its report and starts the next.
    /// No allocation.
    pub fn probe_block_end(
        &mut self,
        window_blocks: u32,
        fading: bool,
        seq: u64,
    ) -> Option<ProbeReport> {
        let t = self.tap.target?;
        let tap = &mut self.tap;
        tap.blocks += 1;
        tap.samples += BLOCK as u32;
        tap.fading |= fading;
        if tap.blocks < window_blocks.max(1) {
            return None;
        }
        let report = ProbeReport {
            token: t.token,
            generation: self.generation,
            seq,
            end_sample: 0,
            status: if tap.found {
                ProbeStatus::Measured
            } else {
                ProbeStatus::NotInGraph
            },
            fading: tap.fading,
            samples: tap.samples,
            lanes: tap.n as u8,
            lanes_total: tap.total.min(u16::MAX as usize) as u16,
            voiced: tap.voiced,
            lane: tap.acc,
            view: {
                // The voice that was loudest in this window.
                let mut view = ModuleView::default();
                let loudest =
                    (0..tap.n).max_by(|&a, &b| tap.acc[a].peak.total_cmp(&tap.acc[b].peak));
                if let (true, Some(lane)) = (tap.found, loudest) {
                    self.modules[tap.modules[lane] as usize].view(&mut view);
                }
                view
            },
        };
        tap.reset_window();
        Some(report)
    }

    /// Audio thread: applies a runtime value (`runtime.rs`) when `target` resolves in this
    /// graph: module `id` compiled as the same kind, or the compiled route of that cable.
    /// `ramp` (the graph is playing): a continuous param the module does not smooth itself, and
    /// a route amount, move there over `RAMP_MS` in knob travel (a scale for a route); anything
    /// else is set now. A target already ramping starts
    /// again from where it is. Returns whether the target resolved. No allocation.
    pub fn set_runtime(&mut self, target: RuntimeTarget, value: f32, ramp: bool) -> bool {
        self.set_runtime_with(target, value, ramp, true)
    }

    /// A value the engine itself drives (a morph): the host-automation overlay of the target
    /// stays as it is, so a steady host value does not take it back. `ramp` as in
    /// `set_runtime`.
    pub fn drive_runtime(&mut self, target: RuntimeTarget, value: f32, ramp: bool) -> bool {
        self.set_runtime_with(target, value, ramp, false)
    }

    fn set_runtime_with(
        &mut self,
        target: RuntimeTarget,
        value: f32,
        ramp: bool,
        forget_automation: bool,
    ) -> bool {
        if let RuntimeTarget::Cable { cable, slot } = target {
            // Pattern data is read when a pulse plays, like sequencer steps: set, never ramped.
            let lo = self.cable_steps.partition_point(|s| s.0 < cable);
            let mut found = false;
            for &(_, step) in self.cable_steps[lo..].iter().take_while(|s| s.0 == cable) {
                if let Step::Cable { node, .. } = &mut self.steps[step as usize] {
                    node.settings.set(slot as usize, value);
                    found = true;
                }
            }
            return found;
        }
        if forget_automation {
            let automation = &mut self.automation;
            self.automated.retain(|&slot| {
                let cached = &mut automation[slot as usize];
                let forget = cached.is_some_and(|(t, _)| t == target);
                if forget {
                    *cached = None;
                }
                !forget
            });
        }
        let (on, from, to) = match target {
            RuntimeTarget::Cable { .. } => return false,
            RuntimeTarget::Param { id, kind, index } => {
                let lo = self
                    .param_slots
                    .partition_point(|s| (s.id, s.index) < (id, index));
                let hi = self
                    .param_slots
                    .partition_point(|s| (s.id, s.index) <= (id, index));
                if lo == hi {
                    return false;
                }
                let slot = self.param_slots[lo];
                let Step::Process {
                    module_index,
                    params,
                    mods,
                    ..
                } = &self.steps[slot.step as usize]
                else {
                    return false;
                };
                let info = self.modules[*module_index].info();
                if info.kind != kind {
                    return false;
                }
                let on = RampOn::Param(lo as u32, hi as u32);
                if !ramp || !slot.ramped {
                    self.drop_ramp(on);
                    write_param(
                        &mut self.steps,
                        &self.param_slots,
                        &self.modules,
                        lo as u32,
                        hi as u32,
                        Val::Exact(value),
                    );
                    return true;
                }
                let p = &info.params[slot.index as usize];
                let now = if slot.modi != NO_MOD {
                    mods[slot.modi as usize].base_norm
                } else {
                    match params[slot.index as usize] {
                        Signal::Scalar(v) => p.to_norm(v),
                        Signal::Buffer(b) => p.to_norm(b[0]),
                    }
                };
                (on, now, p.to_norm(value))
            }
            RuntimeTarget::Route { cable } => {
                let lo = self.route_slots.partition_point(|s| s.cable < cable);
                let hi = self.route_slots.partition_point(|s| s.cable <= cable);
                if lo == hi {
                    return false;
                }
                let on = RampOn::Route(lo as u32, hi as u32);
                if !ramp {
                    self.drop_ramp(on);
                    write_route(
                        &mut self.steps,
                        &self.route_slots,
                        lo as u32,
                        hi as u32,
                        Val::Exact(value),
                    );
                    return true;
                }
                let slot = self.route_slots[lo];
                let Some(&mut now) = slot_scale(&mut self.steps, &slot) else {
                    return false;
                };
                (on, now, value / slot.full_scale)
            }
        };
        let r = Ramp {
            on,
            from,
            to,
            exact: value,
            left: self.ramp_blocks,
        };
        match self.ramps.iter().position(|x| x.on == on) {
            Some(i) => self.ramps[i] = r,
            // Capacity is every rampable target, one ramp each: this push never allocates.
            None if self.ramps.len() < self.ramps.capacity() => self.ramps.push(r),
            // Unreachable by construction; setting beats allocating on the audio thread.
            None => self.write(on, Val::Exact(value)),
        }
        true
    }

    /// Writes `v` to the slots of `on`. No allocation.
    fn write(&mut self, on: RampOn, v: Val) {
        match on {
            RampOn::Param(lo, hi) => {
                write_param(&mut self.steps, &self.param_slots, &self.modules, lo, hi, v)
            }
            RampOn::Route(lo, hi) => write_route(&mut self.steps, &self.route_slots, lo, hi, v),
        }
    }

    /// Forgets the ramp of `on`, if any (a value set directly replaces it).
    fn drop_ramp(&mut self, on: RampOn) {
        if let Some(i) = self.ramps.iter().position(|r| r.on == on) {
            self.ramps.swap_remove(i);
        }
    }

    /// Start of a block: every ramp moves one block; a finished one writes its exact value and
    /// goes. No allocation; work is at most one per rampable target.
    fn run_ramps(&mut self) {
        let mut i = 0;
        while i < self.ramps.len() {
            let r = &mut self.ramps[i];
            r.left -= 1;
            let done = r.left == 0;
            let v = if done {
                Val::Exact(r.exact)
            } else {
                let t = r.left as f32 / self.ramp_blocks as f32;
                Val::Norm(r.to + (r.from - r.to) * t)
            };
            let on = r.on;
            self.write(on, v);
            if done {
                self.ramps.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// The current base value of param `index` of module `id` (its first instance), as the
    /// graph uses it this block before modulation. For tests and evidence.
    pub fn param_value(&self, id: ModuleId, index: usize) -> Option<f32> {
        let slot = self
            .param_slots
            .iter()
            .find(|s| s.id == id && s.index as usize == index)?;
        let Step::Process {
            module_index,
            params,
            mods,
            ..
        } = &self.steps[slot.step as usize]
        else {
            return None;
        };
        Some(if slot.modi != NO_MOD {
            self.modules[*module_index].info().params[index]
                .from_norm(mods[slot.modi as usize].base_norm)
        } else {
            match params[index] {
                Signal::Scalar(v) => v,
                Signal::Buffer(b) => b[0],
            }
        })
    }

    /// `param_value` for every instance (voice lanes in order). Allocates: tests and evidence.
    pub fn param_values(&self, id: ModuleId, index: usize) -> Vec<f32> {
        self.param_slots
            .iter()
            .filter(|s| s.id == id && s.index as usize == index)
            .filter_map(|s| match &self.steps[s.step as usize] {
                Step::Process { params, .. } if s.modi == NO_MOD => match params[index] {
                    Signal::Scalar(v) => Some(v),
                    Signal::Buffer(b) => Some(b[0]),
                },
                Step::Process {
                    module_index, mods, ..
                } => Some(
                    self.modules[*module_index].info().params[index]
                        .from_norm(mods[s.modi as usize].base_norm),
                ),
                _ => None,
            })
            .collect()
    }

    /// The signed amount of route `cable` as the graph uses it (its first instance), if
    /// compiled. For tests and evidence.
    pub fn route_amount(&self, cable: CableId) -> Option<f32> {
        let slot = self.route_slots.iter().find(|s| s.cable == cable)?;
        let scale = match &self.steps[slot.step as usize] {
            Step::Process { mods, .. } => {
                let r = &mods[slot.modi as usize].routes[slot.route as usize];
                if slot.depth == NO_DEPTH {
                    r.scale
                } else {
                    r.depth[slot.depth as usize].1
                }
            }
            Step::Cable { mods, .. } => mods[slot.modi as usize].scale,
            _ => return None,
        };
        Some(scale * slot.full_scale)
    }

    /// Runtime values still ramping.
    pub fn ramps(&self) -> usize {
        self.ramps.len()
    }

    /// Rendered at least one block.
    pub fn started(&self) -> bool {
        self.started
    }

    pub fn left(&self) -> &[f32; BLOCK] {
        &self.buffers[self.out_left]
    }

    pub fn right(&self) -> &[f32; BLOCK] {
        &self.buffers[self.out_right]
    }
}

/// Beats from a clock position in 16ths: swing stretches the first 16th of each pair to `1 + s`
/// and shrinks the second to `1 - s` (see `clock`), so undo that to get even time.
fn unswung_beats(position: f64, swing_pct: f64) -> f64 {
    let s = (swing_pct / 200.0).clamp(0.0, 0.5);
    let pair = (position / 2.0).floor() * 2.0;
    let w = position - pair;
    let t = if w < 1.0 {
        w * (1.0 + s)
    } else {
        1.0 + s + (w - 1.0) * (1.0 - s)
    };
    (pair + t) / 4.0
}

/// A sequencer bank change waiting for a boundary of a reference clock: the pulse
/// `(epoch, tick)` of `clock` (see `Clock::next_tick`). Any pulse of a later epoch (a Restart)
/// counts as reached too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PendingLaunch {
    pub seq: ModuleId,
    pub bank: u8,
    pub clock: ModuleId,
    pub at: (u32, u64),
}

impl PendingLaunch {
    /// The pulse `(epoch, tick)` is at or past the boundary.
    pub fn reached_by(&self, (epoch, tick): (u32, u64)) -> bool {
        epoch != self.at.0 || tick >= self.at.1
    }
}

/// After module `index` ran: if it is a clock that started a boundary pulse of some launch in
/// this block, arm that launch's sequencer from the pulse's sample offset.
fn arm_launches(
    modules: &mut [Box<dyn Module>],
    origin: &[(ModuleId, Option<usize>)],
    index: usize,
    launches: &[PendingLaunch],
) {
    let Some(clock) = modules[index].as_any().downcast_ref::<Clock>() else {
        return;
    };
    let id = origin[index].0;
    let mut ticks = [(0u32, 0u64, 0u32); 4];
    let n = clock.block_ticks().len().min(ticks.len());
    ticks[..n].copy_from_slice(&clock.block_ticks()[..n]);
    for l in launches.iter().filter(|l| l.clock == id) {
        let Some(&(_, _, offset)) = ticks[..n].iter().find(|t| l.reached_by((t.0, t.1))) else {
            continue;
        };
        let Some(si) = origin.iter().position(|&o| o == (l.seq, None)) else {
            continue;
        };
        if let Some(seq) = modules[si].as_any_mut().downcast_mut::<Seq>() {
            seq.arm(l.bank as usize, offset as usize);
        } else if let Some(grid) = modules[si].as_any_mut().downcast_mut::<DrumGrid>() {
            grid.arm(l.bank as usize, offset as usize);
        }
    }
}

/// Minimal `HashMap`-backed `StateWriter`/`StateReader`, for state carry-over between two
/// `CompiledPatch`es on recompile (brief section 7.5). Same pattern every built-in module's own
/// tests already use locally; factored out here since the compiler needs it generically across
/// arbitrary module kinds, not just to test one module in isolation.
#[derive(Default)]
pub struct HashMapState(pub HashMap<String, f32>);

impl kabl_modules::StateWriter for HashMapState {
    fn write_f32(&mut self, key: &str, value: f32) {
        self.0.insert(key.to_string(), value);
    }
}

impl kabl_modules::StateReader for HashMapState {
    fn read_f32(&self, key: &str) -> Option<f32> {
        self.0.get(key).copied()
    }
}

/// Compiles `patch` fresh, then carries state over from `old` for every `(ModuleId, voice)`
/// present in both — brief section 7.5, generalizing what S1's spike hand-rolled
/// (`CompiledGraph::recompiled_with_depth` cloning phase/filter state directly) across arbitrary
/// module kinds via each module's own `save_state`/`load_state`.
pub fn recompile(
    old: &mut CompiledPatch,
    patch: &PatchState,
    sample_rate: f32,
    voice_count: usize,
) -> Result<CompiledPatch, CompileError> {
    let mut new_patch = compile(patch, sample_rate, voice_count)?;
    carry_state(old, &mut new_patch);
    Ok(new_patch)
}

/// The state-transfer half of `recompile`: for every `(ModuleId, voice)` present in both
/// graphs with the same kind, copies module state from `old` into `new_patch`, plus every
/// feedback delay slot present in both. Allocation-free (fixed-size `StateBuf`, linear origin
/// search, `HashMap` lookups only), so `PatchEngine` runs it on the audio thread at the moment a
/// new graph starts its crossfade, from the graph that is actually playing.
pub fn carry_state(old: &mut CompiledPatch, new_patch: &mut CompiledPatch) {
    if new_patch.fresh {
        return;
    }
    for (new_index, &origin) in new_patch.module_origin.iter().enumerate() {
        // A module that changed between one instance and one per voice (a `midi.in` cable came
        // or went) carries from voice 0, or into every voice. A second channel that is new
        // starts from the first channel's state, so a mono chain turned stereo does not click.
        let ch = new_patch.module_channel[new_index];
        let fallback = (origin.0, if origin.1.is_some() { None } else { Some(0) });
        let find = |o: (ModuleId, Option<usize>), ch: u8| {
            old.module_origin
                .iter()
                .zip(&old.module_channel)
                .position(|(&x, &c)| x == o && c == ch)
        };
        let Some(old_index) = find(origin, ch)
            .or_else(|| find(fallback, ch))
            .or_else(|| find(origin, 0))
            .or_else(|| find(fallback, 0))
        else {
            continue;
        };
        let old_module = &old.modules[old_index];
        let new_module = &mut new_patch.modules[new_index];
        if old_module.info().kind != new_module.info().kind {
            continue;
        }
        let mut state = StateBuf::default();
        old_module.save_state(&mut state);
        new_module.load_state(&state);
        new_module.carry_from(old_module.as_ref());
    }
    // Carry a feedback loop's one-block memory across too (brief section 7.1's delay buffers) —
    // for every delay slot present in both the old and new compile (same source port still a DFS
    // back edge), copy its last-known value forward instead of the new compile's default silence.
    // A slot only in `old` (the cable stopped being delayed, or was removed) is simply dropped; a
    // slot only in `new` (a newly-cyclic edge) starts silent, same as any other fresh compile.
    for (key, &new_buf) in &new_patch.delay_slots {
        // A source that changed between one instance and per voice: voice 0 / every voice.
        let fallback = DelaySlotKey {
            lane: if key.lane.is_some() { None } else { Some(0) },
            ..*key
        };
        if let Some(&old_buf) = old
            .delay_slots
            .get(key)
            .or_else(|| old.delay_slots.get(&fallback))
        {
            new_patch.buffers[new_buf] = old.buffers[old_buf];
        }
    }
}

/// Control-thread flattening validation. Leaves are already materialized in document ID order.
pub fn validate_composites(patch: &PatchState) -> Result<(), String> {
    validate_composites_scoped(patch, &CodeScope::default())
}

/// [`validate_composites`] against the interfaces of the code blobs `scope` names, so a song
/// validates against its own modules whatever other songs in the process registered.
pub fn validate_composites_scoped(patch: &PatchState, scope: &CodeScope) -> Result<(), String> {
    kabl_core::composite::validate(patch)?;
    for (&id, c) in &patch.composites {
        for (e, target) in c
            .ports
            .values()
            .chain(c.controls.values())
            .flat_map(|e| e.targets().map(move |t| (e, t)))
        {
            // A cable parameter is one a route can move (see `cable_dests`).
            if let PortRef::CableParam { cable, param } = target {
                let movable = patch.cables.get(cable).is_some_and(|c| {
                    if param == DEPTH {
                        matches!(c.to, PortRef::Param { .. })
                    } else {
                        kabl_cables::mod_slot(param).is_some()
                    }
                });
                if !movable {
                    return Err(format!(
                        "Composite {id}: missing interface target {target:?}"
                    ));
                }
                continue;
            }
            let Some(m) = target.module_id().and_then(|id| patch.modules.get(&id)) else {
                return Err(format!(
                    "Composite {id}: missing interface target {target:?}"
                ));
            };
            let info = registry::info_for_in(scope, &m.kind)
                .ok_or_else(|| format!("Composite {id}: missing built-in {}", m.kind))?;
            let valid = match target {
                // A port feeding several targets is a public input, so each target is one.
                PortRef::Module { port, .. } => info.ports.iter().any(|p| {
                    p.name == port && (e.also.is_empty() || p.direction == PortDirection::Input)
                }),
                PortRef::Param { param, .. } => info.params.iter().any(|p| p.name == param),
                PortRef::CableParam { .. } => unreachable!("handled above"),
            };
            if !valid {
                return Err(format!(
                    "Composite {id}: missing interface target {target:?}"
                ));
            }
        }
    }
    Ok(())
}
