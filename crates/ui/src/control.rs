//! D04 control layer: turns document changes into what the audio thread needs, without an
//! editor frame. Rules: docs/runtime-controls/design.md.
//!
//! - **One document.** `PatchEditor` stays the only authority. `Delivery` remembers the state
//!   the audio side converges to (`sent`) and diffs the document against it
//!   (`kabl_engine::runtime::runtime_changes`): runtime values when only those changed, else a
//!   compile. Mouse, CC, undo/redo, recipes and comparison restore all edit the document, so
//!   they all arrive the same way.
//! - **Order and bounds.** Graphs, values, commands and transport go through one FIFO in
//!   request order. What does not fit waits here: at most one graph (a newer one replaces it),
//!   one value per target (the newest) and up to `MAX_HELD_ACTIONS` commands, behind that
//!   graph. A graph subsumes every value before it. A command never overtakes a value or graph
//!   requested before it. At most `MAX_GRAPHS_QUEUED` graphs are in the queue at once. No
//!   waiting value is lost: `flush` retries it, and past `MAX_HELD` targets a compile replaces
//!   them. A command past `MAX_HELD_ACTIONS` is refused and reported.
//! - **MIDI without the editor.** `midi` applies CC mappings, pickup and buttons and delivers
//!   the result; `main.rs` calls it from its control thread, never from a frame.
//! - **Sound references.** What the audio side plays is the document with every Sound
//!   reference expanded (`kabl_engine::sound_ref::expand`); `sent` is that expansion. The
//!   editor's document, its undo log and every save keep the reference.
//! - **The keyboard plays one part.** Of the references whose note jacks are uncabled, only
//!   [`keys_part`] keeps its `midi.in`; the others are gated off. It follows the selection,
//!   which never enters the document, so a change costs one recompile and nothing in the log.
//! - **A broken preset is silent.** When the expansion does not compile, the presets are compiled
//!   one by one; those that fail are left out as missing ones are, and the rest plays
//!   ([`build`]). An error no preset has on its own is the document's.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::thread::JoinHandle;

use basedrop::{Handle, Owned};
use kabl_core::sound_ref::{
    Linked, Linker, DRY, KIT_KIND, MAX_INNER_ID, PAD_KIND, SLOT_KIND, SOUND_KIND,
};
use kabl_core::{ModuleId, Op, PatchState, PortRef};
use kabl_engine::compile::{compile_scoped, CompileError, CompiledPatch};
use kabl_engine::patch_engine::Command;
use kabl_engine::runtime::{runtime_changes, Feedback, ParamSet, RuntimeTarget, ToAudio};
use kabl_engine::sound_ref::namespaced;
use kabl_modules::builtins::Transport;

use crate::snapshots::MorphRequest;
use crate::{perform, PatchEditor, UiState};

/// Messages the control queue holds.
pub const QUEUE: usize = 256;
/// Graphs in the queue at once (the audio thread has not taken them yet).
pub const MAX_GRAPHS_QUEUED: u64 = 2;
/// Targets whose newest value may wait here; past it a compile carries them all.
pub const MAX_HELD: usize = 1024;
/// Commands and transport messages that may wait here; past it one is refused.
pub const MAX_HELD_ACTIONS: usize = 64;

/// What one `sync` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The document changed nothing the engine reads.
    Nothing,
    /// Runtime values, this many.
    Values(usize),
    /// A graph was compiled (it may still be waiting).
    Compiled,
    /// The compile failed: the audio side keeps its graph.
    Failed,
}

/// Running totals, for the stats file and the evidence.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub graphs: u64,
    pub values: u64,
    /// Values replaced by a newer one for the same target before they were sent.
    pub coalesced: u64,
    /// Compiles made because too many values waited.
    pub fallbacks: u64,
    pub failed: u64,
    /// Launch, preview, inspect or transport commands refused: `MAX_HELD_ACTIONS` already
    /// waited (the audio thread is not taking them).
    pub dropped_actions: u64,
}

/// A preset that is found but does not compile. The parts and drums on it are silent, as those on
/// a missing one are.
#[derive(Debug, Clone)]
pub struct BrokenPreset {
    pub name: String,
    pub error: String,
    /// The version that failed: the linker holds another one once the library is read again.
    linked: Arc<Linked>,
}

/// The popup that names a piece's broken presets: once per opened piece.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum BrokenNotice {
    /// The piece was opened and its first compile has not ended.
    #[default]
    Pending,
    Open,
    Closed,
}

/// The broken presets of a document, by the id its references hold.
pub type Broken = BTreeMap<String, BrokenPreset>;

/// The control side of the audio queues.
pub struct Delivery {
    tx: Option<rtrb::Producer<ToAudio>>,
    handle: Handle,
    pub feedback: Arc<Feedback>,
    sample_rate: f32,
    voice_count: usize,
    /// Last revision handed out.
    rev: u64,
    /// Compile attempts (probe reports name the graph they measured).
    pub generation: u64,
    /// The expanded document state the audio side converges to; `None` = compile next.
    sent: Option<PatchState>,
    /// The first graph played a document holding Sound references or drum kits, compiled by the
    /// caller without a choice of who has the keyboard: the next `deliver` compiles their
    /// expansion.
    expand_pending: bool,
    /// The part or kit the last expansion gave the keyboard (`keys_part`).
    keys: Option<ModuleId>,
    /// The selection and part `keys` was last worked out for: unchanged, with an unchanged
    /// document, it need not be worked out (and Sounds looked up) again.
    keys_for: Option<(Option<ModuleId>, Option<ModuleId>)>,
    /// The document's broken presets, as the last compile that failed found them.
    pub broken: Arc<Broken>,
    held_graph: Option<Owned<CompiledPatch>>,
    /// The newest value per target, with its send-order key: the revision of the oldest
    /// value it coalesced, so a coalesced edit keeps its place before a later command.
    held: BTreeMap<RuntimeTarget, (u64, ParamSet)>,
    /// The held graph is a Load whose clocks start stopped.
    held_stopped: bool,
    /// Commands and transport in request order, each with the revision current when it was
    /// requested: it goes after every waiting value up to that revision.
    held_actions: VecDeque<(u64, ToAudio)>,
    graphs_sent: u64,
    values_sent: u64,
    actions_sent: u64,
    pub compile_error: Option<String>,
    pub counts: Counts,
    /// A single structural compiler, outside the Core lock. Newer edits replace its next job.
    pub async_compile: bool,
    pub compile_delay_ms: u64,
    /// The song's code and settings. `None`: the open song of a single-document front end
    /// (`host::active_scope`); a plugin instance sets its own so instances never share code.
    pub scope: Option<kabl_modules::code::CodeScope>,
    /// Resolves the Sound references a document holds (`library::linker` unless set).
    pub linker: Arc<Linker>,
    compiling: Option<JoinHandle<Built<CompiledPatch>>>,
    next_compile: Option<CompileRequest>,
    compile_fresh: bool,
    compile_stopped: bool,
}

struct CompileRequest {
    doc: PatchState,
    references: Option<References>,
    generation: u64,
    rev: u64,
    fresh: bool,
    stopped: bool,
}

/// A document with Sound references or drum kits, and what it takes to expand it again.
struct References {
    doc: PatchState,
    broken: Arc<Broken>,
    selected: Option<ModuleId>,
    keys: Option<ModuleId>,
    linker: Arc<Linker>,
    sample_rate: f32,
    voice_count: usize,
    scope: kabl_modules::code::CodeScope,
}

/// What plays once the broken presets are left out.
struct Silenced {
    broken: Arc<Broken>,
    keys: Option<ModuleId>,
    expanded: PatchState,
}

/// What [`build`] made, and what it left out for that.
type Built<T> = (Result<T, String>, Option<Silenced>);

impl References {
    /// The broken presets with those found now, each compiled alone; `None` when no other one
    /// fails.
    fn find_broken(&self) -> Option<Arc<Broken>> {
        let mut broken = (*self.broken).clone();
        self.find_broken_in(&self.doc, &mut broken);
        (broken.len() > self.broken.len()).then(|| Arc::new(broken))
    }

    /// Adds the broken presets among the references of `doc`, a piece or a drum kit preset.
    fn find_broken_in(&self, doc: &PatchState, broken: &mut Broken) {
        let kits = kabl_engine::sound_ref::members(doc);
        let mut tried = BTreeSet::new();
        for (&id, m) in &doc.modules {
            let Some(sound) = doc.sounds.get(&id) else {
                continue;
            };
            if broken.contains_key(&sound.preset) {
                continue;
            }
            let Some(linked) = self.linker.link(&sound.preset) else {
                continue;
            };
            let mut alone = PatchState::new();
            alone.modules.insert(id, m.clone());
            alone.sounds.insert(id, sound.clone());
            if m.kind == SLOT_KIND {
                // A slot plays its hit only in a kit.
                let Some(kit) = kits.iter().find(|(_, slots)| slots.contains(&id)) else {
                    continue;
                };
                alone.modules.insert(*kit.0, doc.modules[kit.0].clone());
                let cables = doc.cables.iter().filter(|(_, c)| {
                    let slots = matches!(&c.to, PortRef::Module { port, .. } if port == "slots");
                    slots && c.from.module_id() == Some(id) && c.to.module_id() == Some(*kit.0)
                });
                alone.cables.extend(cables.map(|(&id, c)| (id, c.clone())));
            }
            // A part that plays dry leaves some of the preset's modules out.
            let dry = m.params.get(DRY).is_some_and(|&v| v >= 0.5);
            if !tried.insert((&sound.preset, &m.kind, dry)) {
                continue;
            }
            let Err(mut error) = self.compiles(&alone, broken) else {
                continue;
            };
            if linked.kit.is_some() {
                // The fault may be in a drum the kit preset names, and not in the kit preset.
                self.find_broken_in(&linked.state, broken);
                match self.compiles(&alone, broken) {
                    Ok(()) => continue,
                    Err(own) => error = own,
                }
            }
            log::warn!(target: "graph", "preset {} does not compile: {error}; what plays it is silent", sound.preset);
            let found = BrokenPreset {
                name: linked.name.clone(),
                error: in_words(&error),
                linked,
            };
            broken.insert(sound.preset.clone(), found);
        }
    }

    /// Whether `doc` compiles without the `broken` presets; the live graph's settings are left
    /// alone.
    fn compiles(&self, doc: &PatchState, broken: &Broken) -> Result<(), CompileError> {
        let scope = self.scope.detached();
        let expanded = expand_without(doc, broken, &self.linker, None);
        compile_scoped(&expanded, self.sample_rate, self.voice_count, &scope).map(|_| ())
    }
}

/// `error` for the user: the ids it holds are those of the expansion, which nothing shows.
fn in_words(error: &CompileError) -> String {
    match error {
        CompileError::Composite(message) => message.clone(),
        CompileError::UnknownKind { kind, .. } => format!("unknown module \"{kind}\""),
        CompileError::UnknownPort { kind, port, .. } => {
            format!("a cable uses \"{port}\", which the module \"{kind}\" does not have")
        }
        CompileError::UnknownParam { param, .. } => {
            format!("a cable moves \"{param}\", which its module does not have")
        }
        CompileError::CableRoute { .. } => {
            "a cable that moves a setting of another cable cannot work".into()
        }
        CompileError::MissingModule { .. } => "a cable leads to a module that is missing".into(),
        CompileError::Cycle(_) => "its modules cannot be put in order".into(),
        CompileError::TooManyPorts { kind, what, .. } => {
            format!("the module \"{kind}\" has too many {what}")
        }
    }
}

/// `make` of the expanded document. When that fails because of presets, `make` of the expansion
/// without them, and what that is.
fn build<T>(
    expanded: &PatchState,
    references: Option<&References>,
    mut make: impl FnMut(&PatchState) -> Result<T, String>,
) -> Built<T> {
    let error = match make(expanded) {
        Ok(made) => return (Ok(made), None),
        Err(error) => error,
    };
    let Some((r, broken)) = references.and_then(|r| Some((r, r.find_broken()?))) else {
        return (Err(error), None);
    };
    let keys = keys_part_with(&r.doc, r.selected, r.keys, &r.linker, &broken);
    let expanded = expand_without(&r.doc, &broken, &r.linker, keys);
    let made = make(&expanded);
    let silenced = Silenced {
        broken,
        keys,
        expanded,
    };
    (made, Some(silenced))
}

/// `doc` with nothing for the references to a broken preset to play, as if it were missing.
pub(crate) fn without<'a>(doc: &'a PatchState, broken: &Broken) -> Cow<'a, PatchState> {
    if broken.is_empty() {
        return Cow::Borrowed(doc);
    }
    let mut doc = doc.clone();
    doc.sounds.retain(|_, s| !broken.contains_key(&s.preset));
    Cow::Owned(doc)
}

/// The expansion of `doc` with the parts and drums on a broken preset as silent as those on a
/// missing one, the drums of a drum kit preset included.
pub(crate) fn expand_without(
    doc: &PatchState,
    broken: &Broken,
    linker: &Linker,
    keys: Option<ModuleId>,
) -> PatchState {
    let mut out = kabl_engine::sound_ref::expand_for(&without(doc, broken), linker, keys);
    // The document's own references are gone, so these came in with a drum kit preset.
    let drums = out.sounds.iter();
    let drums = drums.filter(|(_, s)| broken.contains_key(&s.preset));
    for slot in drums.map(|(&id, _)| id).collect::<Vec<_>>() {
        drop_hit(&mut out, slot);
    }
    out
}

/// Takes the copy of its hit from `slot` of the expanded `p`. The pad stays, hearing nothing, for
/// the chokes of the other drums go through it.
fn drop_hit(p: &mut PatchState, slot: ModuleId) {
    let copy = namespaced(slot, 0)..namespaced(slot, MAX_INNER_ID);
    let mut ops = Vec::new();
    for (&id, m) in p.modules.range_mut(copy) {
        if m.kind != PAD_KIND {
            ops.push(Op::RemoveModule { id });
            continue;
        }
        m.params.insert("listen".into(), 0.0);
        let at_pad = |port: &PortRef| {
            port.module_id() == Some(id)
                && !matches!(port, PortRef::Module { port, .. } if port == "mask")
        };
        let cables = p.cables.iter();
        let cables = cables.filter(|(_, c)| at_pad(&c.from) || at_pad(&c.to));
        ops.extend(cables.map(|(&id, _)| Op::Disconnect { id }));
    }
    p.apply(&Op::Group { ops });
}

/// The parts of `doc` on a drum kit preset, and that preset.
pub(crate) fn kit_presets<'a>(
    doc: &'a PatchState,
    linker: &'a Linker,
) -> impl Iterator<Item = (ModuleId, Arc<Linked>)> + 'a {
    let parts = doc.sounds.iter();
    let parts = parts.filter(|(id, _)| doc.modules.get(id).is_some_and(|m| m.kind == SOUND_KIND));
    parts.filter_map(|(&id, s)| {
        let preset = linker.link(&s.preset)?;
        preset.kit.is_some().then_some((id, preset))
    })
}

impl Delivery {
    /// `playing`: the document the audio thread's first graph was compiled from, at revision
    /// and generation 1.
    pub fn code_scope(&self) -> kabl_modules::code::CodeScope {
        self.scope
            .clone()
            .unwrap_or_else(kabl_modules::code::host::active_scope)
    }

    pub fn new(
        tx: Option<rtrb::Producer<ToAudio>>,
        handle: Handle,
        feedback: Arc<Feedback>,
        sample_rate: f32,
        voice_count: usize,
        playing: Option<&PatchState>,
    ) -> Self {
        Delivery {
            tx,
            handle,
            feedback,
            sample_rate,
            voice_count,
            rev: 1,
            generation: 1,
            sent: playing.filter(|p| !has_references(p)).cloned(),
            expand_pending: playing.is_some_and(has_references),
            keys: None,
            keys_for: None,
            broken: Arc::default(),
            held_graph: None,
            held: BTreeMap::new(),
            held_stopped: false,
            held_actions: VecDeque::new(),
            graphs_sent: 0,
            values_sent: 0,
            actions_sent: 0,
            compile_error: None,
            scope: None,
            linker: crate::library::linker(),
            counts: Counts::default(),
            async_compile: false,
            compile_delay_ms: 0,
            compiling: None,
            next_compile: None,
            compile_fresh: false,
            compile_stopped: false,
        }
    }

    /// `make` of what the audio side plays for `doc` before any `deliver`, for a caller that
    /// builds the first engine itself: the expansion with the keyboard on `keys` (the part
    /// `deliver` gave it for this `doc`, as `UiState::keys_part`) while that is still an uncabled
    /// reference, else on the default part. When `make` fails for a broken preset, it is called
    /// again without it. The first `deliver` of an unchanged `doc` then compiles nothing.
    pub fn adopt<T>(
        &mut self,
        doc: &PatchState,
        keys: Option<ModuleId>,
        make: impl FnMut(&PatchState) -> Result<T, String>,
    ) -> Result<T, String> {
        // `deliver` already chose `keys` for this document, so it holds as a selection would.
        self.keys = keys_part_with(doc, keys, None, &self.linker, &self.broken);
        let playing = self.expanded(doc).into_owned();
        self.expand_pending = false;
        let references = self.references(doc, keys);
        let (made, silenced) = build(&playing, references.as_ref(), make);
        self.sent = Some(playing);
        self.silence(silenced);
        made
    }

    /// Whether `doc` can play, its broken presets left out. Nothing that plays changes.
    pub fn check(&self, doc: &PatchState) -> Result<(), String> {
        let scope = self.code_scope().detached();
        let references = self.references(doc, None);
        let make = |p: &PatchState| {
            compile_scoped(p, self.sample_rate, self.voice_count, &scope)
                .map(|_| ())
                .map_err(|e| e.to_string())
        };
        build(&self.expanded(doc), references.as_ref(), make).0
    }

    fn references(&self, doc: &PatchState, selected: Option<ModuleId>) -> Option<References> {
        has_references(doc).then(|| References {
            doc: doc.clone(),
            broken: self.broken.clone(),
            selected,
            keys: self.keys,
            linker: self.linker.clone(),
            sample_rate: self.sample_rate,
            voice_count: self.voice_count,
            scope: self.code_scope(),
        })
    }

    /// Takes over what a compile left out.
    fn silence(&mut self, silenced: Option<Silenced>) {
        if let Some(s) = silenced {
            self.broken = s.broken;
            self.sent = Some(s.expanded);
            self.keys = s.keys;
            // `deliver` tells the UI who has the keyboard now.
            self.keys_for = None;
        }
    }

    /// Lets go of the broken presets `doc` no longer uses and of those the library has read again
    /// since, which the next compile tries again; whether there was one.
    fn recheck_broken(&mut self, doc: &PatchState) -> bool {
        if self.broken.is_empty() {
            return false;
        }
        let on = |p: &PatchState, id: &String| p.sounds.values().any(|s| s.preset == *id);
        let mut kept = (*self.broken).clone();
        kept.retain(|id, b| {
            let used =
                on(doc, id) || kit_presets(doc, &self.linker).any(|(_, kit)| on(&kit.state, id));
            let same = |l: Arc<Linked>| Arc::ptr_eq(&l, &b.linked);
            used && self.linker.link(id).is_some_and(same)
        });
        let changed = kept.len() < self.broken.len();
        if changed {
            self.broken = Arc::new(kept);
        }
        changed
    }

    fn compiling(&self) -> bool {
        self.compiling.is_some() || self.next_compile.is_some()
    }

    /// Brings the audio side to `doc`. `fresh`: a Load (compiled, no state carried);
    /// `stopped`: its clocks start stopped.
    pub fn sync(&mut self, doc: &PatchState, fresh: bool, stopped: bool) -> Outcome {
        self.sync_skipping(doc, fresh, stopped, &[])
    }

    /// `sync`, holding no value for a target in `skip` when it sends values (a snapshot
    /// recall's morph moves those, FACES.md section 3.2). `sent` still records them, so a later
    /// diff does not send them either. A compile ignores `skip`: the graph plays the document.
    pub fn sync_skipping(
        &mut self,
        doc: &PatchState,
        fresh: bool,
        stopped: bool,
        skip: &[RuntimeTarget],
    ) -> Outcome {
        self.expand_pending = false;
        let raw = doc;
        let expanded = self.expanded(raw);
        let doc: &PatchState = &expanded;
        let changes = match &self.sent {
            _ if self.compiling() => None,
            Some(sent) if !fresh => runtime_changes(sent, doc),
            _ => None,
        };
        self.sent = Some(doc.clone());
        let outcome = match changes {
            Some(v) if v.is_empty() => Outcome::Nothing,
            Some(v) if self.held.len() + v.len() <= MAX_HELD => {
                for (target, value) in &v {
                    if skip.contains(target) {
                        // An older value still waiting would land the target before its morph.
                        self.held.remove(target);
                        continue;
                    }
                    self.rev += 1;
                    let s = ParamSet {
                        rev: self.rev,
                        target: *target,
                        value: *value,
                    };
                    let order = match self.held.get(target) {
                        Some(&(order, _)) => {
                            self.counts.coalesced += 1;
                            order
                        }
                        None => self.rev,
                    };
                    self.held.insert(*target, (order, s));
                }
                self.counts.values += v.len() as u64;
                Outcome::Values(v.len())
            }
            other => {
                if other.is_some() {
                    self.counts.fallbacks += 1;
                }
                self.compile(doc, raw, fresh, stopped)
            }
        };
        self.flush();
        outcome
    }

    /// What the engine plays for `doc`: `doc` itself when it holds no Sound reference or drum kit,
    /// else its expansion. Reads Sound files through the linker; never call it on the audio thread.
    fn expanded<'a>(&self, doc: &'a PatchState) -> Cow<'a, PatchState> {
        if has_references(doc) {
            Cow::Owned(expand_without(doc, &self.broken, &self.linker, self.keys))
        } else {
            Cow::Borrowed(doc)
        }
    }

    /// `doc` is the expanded document, `raw` the one it was expanded from.
    fn compile(
        &mut self,
        doc: &PatchState,
        raw: &PatchState,
        mut fresh: bool,
        mut stopped: bool,
    ) -> Outcome {
        // A waiting Load this edit replaces keeps its meaning: no state carried across
        // documents, and its clocks stopped when it was loaded stopped (review RC-02). A new
        // Load has its own (RC-04).
        if !fresh && (self.held_graph.as_ref().is_some_and(|g| g.fresh) || self.compile_fresh) {
            fresh = true;
            stopped |= self.held_stopped || self.compile_stopped;
        }
        self.generation += 1;
        self.rev += 1;
        let references = self.references(raw, self.keys_for.and_then(|k| k.0));
        if self.async_compile && self.tx.is_some() {
            // Keep a failure visible until a replacement actually compiles.
            self.held_graph = None;
            self.held.clear();
            self.next_compile = Some(CompileRequest {
                doc: doc.clone(),
                references,
                generation: self.generation,
                rev: self.rev,
                fresh,
                stopped,
            });
            self.compile_fresh = fresh;
            self.compile_stopped = stopped;
            self.start_compile();
            return Outcome::Compiled;
        }
        let started = std::time::Instant::now();
        let scope = self.code_scope();
        let make = |p: &PatchState| {
            compile_scoped(p, self.sample_rate, self.voice_count, &scope).map_err(|e| e.to_string())
        };
        let (made, silenced) = build(doc, references.as_ref(), make);
        self.silence(silenced);
        let mut g = match made {
            Ok(g) => g,
            Err(err) => {
                log::warn!(target: "graph", "compile failed generation={} error={err}; audio keeps the previous graph", self.generation);
                self.compile_error = Some(err);
                self.counts.failed += 1;
                return Outcome::Failed;
            }
        };
        log::debug!(
            target: "graph",
            "compiled generation={} rev={} fresh={fresh} modules={} took_us={}",
            self.generation,
            self.rev,
            doc.modules.len(),
            started.elapsed().as_micros()
        );
        self.compile_error = None;
        g.generation = self.generation;
        g.rev = self.rev;
        g.fresh = fresh;
        if stopped {
            let mut clocks = Vec::new();
            g.clocks(|id, _, _| clocks.push(id));
            for id in clocks {
                g.transport(id, Transport::Stop);
            }
        }
        // The graph carries every value before it; a replaced waiting graph is freed here.
        self.held.clear();
        self.held_graph = Some(Owned::new(&self.handle, g));
        self.held_stopped = stopped;
        self.counts.graphs += 1;
        Outcome::Compiled
    }

    fn start_compile(&mut self) {
        if self.compiling.is_some() {
            return;
        }
        if let Some(request) = self.next_compile.take() {
            let sample_rate = self.sample_rate;
            let voice_count = self.voice_count;
            let delay = self.compile_delay_ms;
            // The open song's code and settings; the graph being built is the live one.
            let scope = self.code_scope();
            self.compiling = Some(
                std::thread::Builder::new()
                    .name("kabl-graph-compile".into())
                    .spawn(move || {
                        if delay != 0 {
                            std::thread::sleep(std::time::Duration::from_millis(delay));
                        }
                        let make = |p: &PatchState| {
                            compile_scoped(p, sample_rate, voice_count, &scope)
                                .map_err(|e| e.to_string())
                        };
                        let (made, silenced) =
                            build(&request.doc, request.references.as_ref(), make);
                        let mut graph = match made {
                            Ok(graph) => graph,
                            Err(e) => return (Err(e), silenced),
                        };
                        graph.generation = request.generation;
                        graph.rev = request.rev;
                        graph.fresh = request.fresh;
                        if request.stopped {
                            let mut clocks = Vec::new();
                            graph.clocks(|id, _, _| clocks.push(id));
                            for id in clocks {
                                graph.transport(id, Transport::Stop);
                            }
                        }
                        (Ok(graph), silenced)
                    })
                    .expect("spawn graph compiler"),
            );
            self.held_stopped = request.stopped;
        }
    }

    fn poll_compile(&mut self) {
        if !self.compiling.as_ref().is_some_and(JoinHandle::is_finished) {
            return;
        }
        let result = self.compiling.take().unwrap().join();
        if self.next_compile.is_some() {
            self.start_compile();
            return; // The newer document subsumes the completed graph.
        }
        self.compile_fresh = false;
        self.compile_stopped = false;
        let result = result.map(|(made, silenced)| {
            self.silence(silenced);
            made
        });
        match result {
            Ok(Ok(graph)) => {
                self.compile_error = None;
                self.held_graph = Some(Owned::new(&self.handle, graph));
                self.held.clear();
                self.counts.graphs += 1;
            }
            Ok(Err(err)) => {
                self.compile_error = Some(err);
                self.counts.failed += 1;
            }
            Err(_) => {
                self.compile_error = Some("graph compiler panicked".into());
                self.counts.failed += 1;
            }
        }
    }

    /// Sends what waits, in order, as far as the queue takes it. Returns how many messages
    /// still wait.
    pub fn flush(&mut self) -> usize {
        self.poll_compile();
        if self.compiling() {
            return self.waiting();
        }
        let queued = self.graphs_queued();
        let Some(tx) = self.tx.as_mut() else {
            // No audio: nothing will take them.
            self.held_graph = None;
            self.held.clear();
            self.held_actions.clear();
            return 0;
        };
        if let Some(g) = self.held_graph.take() {
            if queued >= MAX_GRAPHS_QUEUED {
                self.held_graph = Some(g);
                return self.waiting();
            }
            match tx.push(ToAudio::Graph(g)) {
                Ok(()) => self.graphs_sent += 1,
                Err(rtrb::PushError::Full(ToAudio::Graph(g))) => {
                    self.held_graph = Some(g);
                    return self.waiting();
                }
                Err(_) => unreachable!("pushed a graph"),
            }
        }
        // Values and actions merged by revision: an action goes after every value requested
        // before it (ties: the value, which was requested first).
        let mut order: Vec<(u64, ParamSet)> = self.held.values().copied().collect();
        order.sort_by_key(|&(key, _)| key);
        let mut values = order.into_iter().peekable();
        loop {
            let action_first = match (values.peek(), self.held_actions.front()) {
                (_, None) => false,
                (None, Some(_)) => true,
                (Some((key, _)), Some((rev, _))) => rev < key,
            };
            if action_first {
                let (rev, a) = self.held_actions.pop_front().expect("peeked");
                match tx.push(a) {
                    Ok(()) => self.actions_sent += 1,
                    Err(rtrb::PushError::Full(a)) => {
                        self.held_actions.push_front((rev, a));
                        break;
                    }
                }
            } else {
                let Some((_, s)) = values.next() else {
                    break;
                };
                if tx.push(ToAudio::Set(s)).is_err() {
                    break;
                }
                self.values_sent += 1;
                self.held.remove(&s.target);
            }
        }
        self.waiting()
    }

    /// The last revision handed out (a value or a graph).
    pub fn rev(&self) -> u64 {
        self.rev
    }

    /// Graphs in the queue the audio thread has not taken yet.
    pub fn graphs_queued(&self) -> u64 {
        self.graphs_sent - Feedback::get(&self.feedback.graphs_taken)
    }

    /// Messages waiting to be sent.
    pub fn waiting(&self) -> usize {
        self.held_graph.is_some() as usize
            + self.held.len()
            + self.held_actions.len()
            + self.compiling() as usize
    }

    /// Messages requested and not yet taken by the audio thread: waiting here or in the
    /// queue (0 = the audio side has everything).
    pub fn pending(&self) -> u64 {
        self.waiting() as u64 + self.graphs_queued() + self.values_sent
            - Feedback::get(&self.feedback.sets_taken)
            + self.actions_sent
            - Feedback::get(&self.feedback.actions_taken)
    }

    /// Queues a runtime command behind everything requested before it (`flush` sends it);
    /// false when there is no audio or `MAX_HELD_ACTIONS` already wait.
    pub fn command(&mut self, c: Command) -> bool {
        self.action(ToAudio::Command(c))
    }

    /// Queues a transport command like `command`.
    pub fn transport(&mut self, (id, t): (ModuleId, Transport)) -> bool {
        self.action(ToAudio::Transport(id, t))
    }

    fn action(&mut self, a: ToAudio) -> bool {
        if self.tx.is_none() || self.held_actions.len() >= MAX_HELD_ACTIONS {
            return false;
        }
        self.held_actions.push_back((self.rev, a));
        true
    }
}

/// Whether `doc` holds a module only its expansion plays: a Sound reference, a drum kit or a slot.
fn has_references(doc: &PatchState) -> bool {
    doc.modules
        .values()
        .any(|m| matches!(m.kind.as_str(), SOUND_KIND | KIT_KIND | SLOT_KIND))
}

/// A Sound reference or inline drum kit the keyboard may play: nothing is cabled to its note
/// jacks, nor to the `gate` or `open` of a slot.
pub(crate) fn uncabled(doc: &PatchState, id: ModuleId) -> bool {
    let slots = match doc.modules.get(&id).map(|m| m.kind.as_str()) {
        Some(SOUND_KIND) if doc.sounds.contains_key(&id) => BTreeSet::new(),
        Some(KIT_KIND) => kabl_engine::sound_ref::members(doc)
            .remove(&id)
            .unwrap_or_default(),
        _ => return false,
    };
    !doc.cables.values().any(|c| match &c.to {
        PortRef::Module { id: to, port } if *to == id => {
            matches!(port.as_str(), "gate" | "pitch" | "velocity")
                || port.starts_with("gate.")
                || port.starts_with("open.")
        }
        PortRef::Module { id: to, port } => {
            matches!(port.as_str(), "gate" | "open") && slots.contains(to)
        }
        _ => false,
    })
}

/// The part or inline drum kit the keyboard plays: `selected` when it is uncabled, else `last`
/// while it still is and plays something, else the first uncabled one in rack order that does
/// (for a kit: a slot has a hit), else none. Sounds resolve through `library::linker`.
pub fn keys_part(
    doc: &PatchState,
    selected: Option<ModuleId>,
    last: Option<ModuleId>,
) -> Option<ModuleId> {
    keys_part_with(
        doc,
        selected,
        last,
        &crate::library::linker(),
        &Broken::new(),
    )
}

/// [`keys_part`] with `linker` resolving the Sounds, of which the `broken` ones do not play.
fn keys_part_with(
    doc: &PatchState,
    selected: Option<ModuleId>,
    last: Option<ModuleId>,
    linker: &Linker,
    broken: &Broken,
) -> Option<ModuleId> {
    let doc = &*without(doc, broken);
    let mute: BTreeSet<ModuleId> = match broken.is_empty() {
        true => BTreeSet::new(),
        false => kit_presets(doc, linker)
            .filter(|(_, kit)| {
                let kit = without(&kit.state, broken);
                !kit.modules.iter().any(|(&id, m)| {
                    m.kind == KIT_KIND && kabl_engine::sound_ref::plays(&kit, linker, id)
                })
            })
            .map(|(id, _)| id)
            .collect(),
    };
    // A part or kit with nothing to play stays silent; only one the user picks may hold the keys.
    let plays = |id: ModuleId| {
        uncabled(doc, id) && !mute.contains(&id) && kabl_engine::sound_ref::plays(doc, linker, id)
    };
    selected
        .filter(|&id| uncabled(doc, id))
        .or(last.filter(|&id| plays(id)))
        .or_else(|| {
            doc.modules
                .iter()
                .filter(|(&id, _)| plays(id))
                .min_by_key(|(&id, m)| crate::names::rack_order(m.pos, id))
                .map(|(&id, _)| id)
        })
}

impl Drop for Delivery {
    fn drop(&mut self) {
        if let Some(worker) = self.compiling.take() {
            let _ = worker.join();
        }
    }
}

/// Delivers what the editor and the UI state ask for: document changes (when the editor is
/// dirty), then snapshot morphs (when the changes went as values; otherwise the recall jumps),
/// then queued launches, previews, inspection and transport commands. A command the queue
/// refuses is reported, never counted as done.
pub fn deliver(editor: &mut PatchEditor, ui_state: &mut UiState, d: &mut Delivery) -> Outcome {
    // A recall morphs only when every one of its parts fits behind what already waits; one
    // that does not is not skipped, so `sync` sends its values (a jump). Nothing else queues
    // an action between here and the parts.
    let mut room = match d.tx {
        Some(_) => MAX_HELD_ACTIONS - d.held_actions.len(),
        None => 0,
    };
    let morphs: Vec<MorphRequest> = std::mem::take(&mut ui_state.morphs)
        .into_iter()
        .filter(|r| {
            let fits = r.parts.len() <= room;
            if fits {
                room -= r.parts.len();
            }
            fits
        })
        .collect();
    let skip: Vec<RuntimeTarget> = morphs.iter().flat_map(|r| r.targets.clone()).collect();
    let dirty = editor.take_dirty();
    if d.recheck_broken(editor.state()) {
        d.expand_pending = true;
        d.keys_for = None;
    }
    let keys_for = Some((ui_state.selected_module, ui_state.keys_part));
    if has_references(editor.state()) && (dirty || d.keys_for != keys_for) {
        ui_state.keys_part = keys_part_with(
            editor.state(),
            ui_state.selected_module,
            ui_state.keys_part,
            &d.linker,
            &d.broken,
        );
        d.keys_for = Some((ui_state.selected_module, ui_state.keys_part));
        if ui_state.keys_part != d.keys {
            d.keys = ui_state.keys_part;
            d.expand_pending = true;
        }
    }
    let out = if dirty || d.expand_pending {
        if let Some(s) = ui_state.open_scope.take() {
            match d.scope {
                Some(_) => d.scope = Some(s),
                None => kabl_modules::code::host::set_active_scope(s),
            }
        }
        let fresh = std::mem::take(&mut ui_state.loaded);
        if fresh {
            ui_state.broken_notice = BrokenNotice::Pending;
        }
        let stopped = std::mem::take(&mut ui_state.load_stopped);
        let out = d.sync_skipping(editor.state(), fresh, stopped, &skip);
        // On the compile path the graph already plays the targets: the recalls jump.
        if matches!(out, Outcome::Nothing | Outcome::Values(_)) {
            for c in morphs.into_iter().flat_map(|r| r.parts) {
                let queued = d.command(Command::Morph(c));
                debug_assert!(queued, "room was checked before sync");
            }
        }
        out
    } else {
        Outcome::Nothing
    };
    let mut refused = 0;
    for c in std::mem::take(&mut ui_state.launches) {
        if !d.command(c) {
            refused += 1;
        }
    }
    for t in std::mem::take(&mut ui_state.transport) {
        if !d.transport(t) {
            refused += 1;
        }
    }
    d.flush();
    if !d.compiling() {
        ui_state.broken = d.broken.clone();
        if d.keys_for.is_none() && !d.broken.is_empty() {
            ui_state.keys_part = d.keys;
        }
        if d.broken.is_empty() {
            ui_state.broken_notice = BrokenNotice::Closed;
        } else if ui_state.broken_notice == BrokenNotice::Pending {
            ui_state.broken_notice = BrokenNotice::Open;
        }
    }
    // Module settings that could not be loaded or saved: said once, like a stand-in warning.
    let scope = d.code_scope();
    scope.set_audio_running(d.tx.is_some());
    scope.collect();
    let notes = scope.take_notes();
    if !notes.is_empty() {
        for n in &notes {
            log::warn!(target: "control", "{n}");
        }
        ui_state.last_message = Some(notes.join(" | "));
    }
    if refused > 0 {
        d.counts.dropped_actions += refused;
        let reason = if d.tx.is_some() {
            format!("{MAX_HELD_ACTIONS} already wait for the audio thread")
        } else {
            "audio unavailable or restarting".into()
        };
        log::warn!(target: "control", "{refused} action(s) not delivered: {reason}");
        ui_state.last_message = Some(format!("{refused} action(s) refused: {reason}"));
    }
    out
}

/// MIDI CC messages `(channel, controller, value)`, with no editor frame: mappings with soft
/// takeover, buttons, a pending learn, then delivery. `now` in seconds on one steady clock.
pub fn midi(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    d: &mut Delivery,
    events: &[(u8, u8, u8)],
    now: f64,
) -> Outcome {
    perform::apply_cc(editor, ui_state, events, now);
    deliver(editor, ui_state, d)
}
