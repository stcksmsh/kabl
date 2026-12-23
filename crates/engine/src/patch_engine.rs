//! Generalizes spike S1's `swap.rs::Engine` (crossfade + `basedrop` deferred-drop) to the real
//! compiler's `CompiledPatch`: arbitrary topology and voice count instead of S1's fixed 2-node
//! mono graph with a single `cable_depth` knob.
//!
//! A separate `PatchEngine` type rather than generalizing `swap::Engine` in place: the two wrap
//! genuinely different shapes, not just different type parameters of the same shape.
//! `CompiledGraph` is mono, takes `sample_rate` as a `process_block` argument, and rebuilds via
//! `recompiled_with_depth(new_depth: f32)` (one knob). `CompiledPatch` is stereo, owns its
//! `sample_rate` internally, and rebuilds via `recompile(&mut old, &PatchState, sample_rate,
//! voice_count)` (a whole patch, arbitrary changes). Forcing both through one generic/trait would
//! mean abstracting over a mono-vs-stereo output shape and a one-knob-vs-whole-patch rebuild
//! signature for exactly two call sites — the "don't design for hypothetical future
//! requirements" case, not a real shared shape. The crossfade is linear here, not S1's
//! equal-power curve: see `process_block` and decisions.md "Live-edit crossfade is linear".
//!
//! **State carry happens on the audio thread, when a fade starts.** `receive_swap` (or the
//! promotion of a queued `pending` graph) runs `compile::carry_state` from the graph that is
//! actually playing at that instant: `incoming` if a fade is in flight, else `active`.
//! `carry_state` is allocation-free, so this needs no lock. A control-thread snapshot taken at
//! build time would be stale by the time a queued graph starts: notes released in between would
//! come back, envelopes would jump back in time.
//!
//! **MIDI reaches every running graph.** `note_on`/`note_off` apply to `active` and `incoming`.
//! A `pending` graph gets them through `carry_state` when its fade starts.
//!
//! `process_block` is allocation-free — `CompiledPatch::process_block` already is (see
//! `compile.rs`), and this wrapper adds no allocation of its own. Proven the same way as
//! `compile.rs`'s own RT-safety claim and spike S1's: `tests/patch_engine_swap.rs` runs the
//! audio-thread path inside `assert_no_alloc!`.

use basedrop::{Handle, Owned};
use kabl_core::PatchState;

use crate::compile::{carry_state, compile_scoped, CompileError, CompiledPatch, PendingLaunch};
use crate::facetap::{FaceReport, FaceTargets};
use crate::graph::BLOCK;
use crate::keyboard::{Action, KeyEvent, Keyboard, MidiEvent, Source};
use crate::morph::{MacroTarget, MorphPart, Morphs, Pending, MAX_DRIVEN, MAX_MACRO_TARGETS};
use crate::probe::{ProbeReport, ProbeTarget, WINDOW_SECS};
use crate::runtime::{Feedback, ParamSet, ToAudio};
use crate::swap::CROSSFADE_MS;
use kabl_modules::builtins::KeySettings;
use kabl_modules::code::CodeScope;
use kabl_modules::module::Push;

pub struct PatchEngine {
    active: Owned<CompiledPatch>,
    incoming: Option<(Owned<CompiledPatch>, usize)>,
    /// A swap that arrived while another was still crossfading in (brief section 7.6's
    /// overlapping-swap gap, see `receive_swap`). Held until the in-flight fade completes, then
    /// started as an ordinary fade from the now-promoted `active` — never dropped, never
    /// discontinuous, just delayed by at most one crossfade's worth of latency. Only one slot: a
    /// second overlapping arrival replaces it (last-request-wins), since nothing here needs an
    /// unbounded queue of edits that are about to be superseded anyway.
    pending: Option<Owned<CompiledPatch>>,
    crossfade_samples: usize,
    voice_count: usize,
    /// Launches waiting for their clock boundary, at most one per sequencer. Lives here, not in
    /// a graph, so graph swaps neither lose nor replay it (docs/composition-batch/design.md).
    launches: [Option<PendingLaunch>; MAX_PENDING],
    /// Timed launches for a fresh Load still waiting behind a fade. They must not tick or
    /// expire against the outgoing document before the loaded graph starts rendering.
    deferred_launches: [Option<PendingLaunch>; MAX_PENDING],
    /// A preview requested for that fresh document waits until it alone is active.
    deferred_preview: Option<Command>,
    /// Cue macro morphs, outside the graphs for the same reason (`morph.rs`).
    morphs: Morphs,
    /// The last host value of each automation lane: tells a new one from a repeat, and is
    /// re-applied to every graph received or reset, so the host need only send changes.
    /// Allocated once at construction (`AUTOMATION_SLOTS` long).
    automated: Box<[Option<(crate::runtime::RuntimeTarget, f32)>]>,
    /// The lanes `automated` holds a value for, so re-applying costs the bound lanes only.
    /// Capacity `AUTOMATION_SLOTS`, set at construction: a push never allocates.
    live: Vec<u16>,
    /// Each slot's index in `live`, while it is there: a release costs O(1).
    live_at: Box<[u16]>,
    /// `launches` packed, for `process_block_with`.
    packed: [PendingLaunch; MAX_PENDING],
    /// One keyboard per `midi.in` of the playing graph, outside the graphs like the launches
    /// (docs/sound-palette-batch/keyboard.md).
    keyboards: [Option<Keyboard>; MAX_KEYBOARDS],
    /// Keys the preview holds (bit n = MIDI note n). The keyboards own release: a key held by
    /// both the controller and the preview on one channel is released only when both have
    /// let go (docs/find-play-save/README.md, docs/midi-timing/design.md section 7).
    held_preview: u128,
    /// Who last moved the mod wheel the `drum.pad`s follow: only its loss brings it to rest.
    pad_wheel_from: Option<Source>,
    /// Blocks until the preview's notes release; 0 = no preview running.
    preview_blocks: u32,
    /// The selected signal (D03): measured in the graph fading in, else the active one.
    probe: Option<ProbeTarget>,
    probe_window: u32,
    probe_seq: u64,
    /// The outputs the face displays read, measured in the same graph as the probe.
    faces: Option<FaceTargets>,
    face_report: Option<FaceReport>,
    /// The telemetry ring, fed by the same graph as the probe.
    #[cfg(feature = "av")]
    telemetry: crate::telemetry::Link,
    /// Samples rendered since this engine started (reports carry it as their time).
    rendered: u64,
    /// The outside audio for the next block (`set_audio_in`); silence until a host sets it.
    audio_in: [[f32; BLOCK]; 2],
    /// `rendered` when the keyboards last matched the graph (`sync_once`).
    synced: Option<u64>,
    /// The last finished window, until the callback takes it.
    report: Option<ProbeReport>,
    /// Revision of the newest graph received: an older one arriving later is refused.
    newest_rev: u64,
    /// Revision of the newest fresh graph (a Load) received: graphs of an older document take
    /// no runtime values (review R-05).
    fresh_rev: u64,
    /// The hand on a module (`push`), for the edit that replaces a queued Load.
    hand: Option<(kabl_core::ModuleId, Push)>,
}

/// Most notes one preview plays (a chord).
pub const MAX_PREVIEW_NOTES: usize = 4;
/// Longest preview, in seconds: the audio thread releases it after this whatever the UI does.
pub const MAX_PREVIEW_SECS: f32 = 10.0;

/// Most `midi.in` modules with a keyboard of their own; any beyond get no notes.
pub const MAX_KEYBOARDS: usize = 8;

pub const MAX_PENDING: usize = 32;
/// Host automation lanes an engine holds (the plugin's slot parameters).
pub const AUTOMATION_SLOTS: usize = 1024;
/// Sequencers one launch command can name.
pub const MAX_TARGETS: usize = 16;

/// When a launch lands, on its reference clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    Now,
    NextStep,
    NextBar,
    /// The next line of two bars (32 sixteenths from the clock's start).
    NextTwoBars,
}

/// Pulses per bar: 16 sixteenths, 4/4.
pub const BAR_TICKS: u64 = 16;

/// A launch command from the UI: bank per sequencer (`targets[..count]`), timed on `clock`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launch {
    pub clock: kabl_core::ModuleId,
    pub timing: Timing,
    pub targets: [(kabl_core::ModuleId, u8); MAX_TARGETS],
    pub count: usize,
    /// Macro targets of the cue, and the morph length in pulses (16ths; 0 = jump).
    pub macros: [MacroTarget; MAX_MACRO_TARGETS],
    pub macro_count: usize,
    pub morph_pulses: f32,
}

impl Launch {
    pub fn new(
        clock: kabl_core::ModuleId,
        timing: Timing,
        targets: &[(kabl_core::ModuleId, u8)],
    ) -> Self {
        let mut t = [(0, 0); MAX_TARGETS];
        let count = targets.len().min(MAX_TARGETS);
        t[..count].copy_from_slice(&targets[..count]);
        Launch {
            clock,
            timing,
            targets: t,
            count,
            macros: [MacroTarget {
                id: 0,
                index: 0,
                value: 0.0,
            }; MAX_MACRO_TARGETS],
            macro_count: 0,
            morph_pulses: 0.0,
        }
    }

    /// Adds the macro targets of the cue (at most `MAX_MACRO_TARGETS`) and the morph length.
    pub fn with_macros(mut self, macros: &[MacroTarget], morph_pulses: f32) -> Self {
        self.macro_count = macros.len().min(MAX_MACRO_TARGETS);
        self.macros[..self.macro_count].copy_from_slice(&macros[..self.macro_count]);
        self.morph_pulses = morph_pulses.max(0.0);
        self
    }
}

/// A runtime command from the UI to the audio thread. Never in the op log, so undo, redo,
/// reload and graph swaps cannot replay one.
/// Unboxed on purpose: the audio thread drops what it pops, and must not free memory.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Launch(Launch),
    /// Part of a snapshot recall's morph (`morph.rs`).
    Morph(MorphPart),
    /// Cancel one sequencer's pending launch, or every one.
    Cancel(Option<kabl_core::ModuleId>),
    /// Cancel the pending morph of macro output `index` of module `id`, if any; morphs of other
    /// targets and a morph already running are kept. Recall morphs land.
    CancelMacro {
        id: kabl_core::ModuleId,
        index: u8,
    },
    /// Audition: press `notes[..count]` at `velocity` through the keyboards, release them
    /// after `blocks` blocks (at most `MAX_PREVIEW_SECS`). Replaces a preview still running.
    Preview {
        notes: [u8; MAX_PREVIEW_NOTES],
        count: u8,
        velocity: u8,
        blocks: u32,
    },
    /// Release the preview's notes now (those the controller doesn't also hold).
    PreviewStop,
    /// Measure this output (`None`: stop measuring). View only: no effect on the sound.
    Inspect(Option<ProbeTarget>),
    /// Read these outputs for the live displays on module faces (`None`: stop). View only.
    Faces(Option<FaceTargets>),
    /// A hand holds what this module shows, in every voice (`None`: it lets go).
    Push {
        module: kabl_core::ModuleId,
        at: Option<Push>,
    },
}

const NO_LAUNCH: PendingLaunch = PendingLaunch {
    seq: 0,
    bank: 0,
    clock: 0,
    at: (0, 0),
};

impl PatchEngine {
    /// Audio-thread host reset: retain the newest accepted graph/values; clear voices,
    /// launches, previews, feedback and effects. Retired graphs go to basedrop.
    pub fn reset(&mut self) {
        if let Some((incoming, _)) = self.incoming.take() {
            self.active = incoming;
        }
        if let Some(pending) = self.pending.take() {
            self.active = pending;
        }
        self.active.reset();
        #[cfg(feature = "av")]
        if self.telemetry.tx.is_some() {
            self.active.telemetry.start(true, 0);
        }
        self.launches.fill(None);
        self.deferred_launches.fill(None);
        self.morphs.clear();
        self.deferred_preview = None;
        self.held_preview = 0;
        self.preview_blocks = 0;
        self.keyboards = Default::default();
        self.synced = None;
        self.rendered = 0;
        self.report = None;
        self.sync_keyboards();
        // Host lanes outlive a reset: the host sends a value only when it changes.
        Self::reapply(&self.automated, &self.live, &mut self.active);
    }

    /// Control-thread call: compiles `patch` and wraps it for deferred drop. Allocates.
    pub fn new(
        handle: &Handle,
        patch: &PatchState,
        sample_rate: f32,
        voice_count: usize,
    ) -> Result<Self, CompileError> {
        // The live engine of the open song: its code and settings.
        let scope = kabl_modules::code::host::active_scope();
        Self::new_scoped(handle, patch, sample_rate, voice_count, &scope)
    }

    /// [`PatchEngine::new`] for a song whose code modules are the blobs `scope` names, so two
    /// engines in one process (two kabl instances in a host) never share each other's code.
    pub fn new_scoped(
        handle: &Handle,
        patch: &PatchState,
        sample_rate: f32,
        voice_count: usize,
        scope: &CodeScope,
    ) -> Result<Self, CompileError> {
        let compiled = compile_scoped(patch, sample_rate, voice_count, scope)?;
        let mut e = PatchEngine {
            active: Owned::new(handle, compiled),
            incoming: None,
            pending: None,
            crossfade_samples: (CROSSFADE_MS / 1000.0 * sample_rate).round() as usize,
            voice_count,
            launches: [None; MAX_PENDING],
            deferred_launches: [None; MAX_PENDING],
            deferred_preview: None,
            morphs: Morphs::default(),
            automated: vec![None; AUTOMATION_SLOTS].into_boxed_slice(),
            live: Vec::with_capacity(AUTOMATION_SLOTS),
            live_at: vec![0; AUTOMATION_SLOTS].into_boxed_slice(),
            packed: [NO_LAUNCH; MAX_PENDING],
            keyboards: Default::default(),
            held_preview: 0,
            pad_wheel_from: None,
            preview_blocks: 0,
            probe: None,
            probe_window: 1,
            probe_seq: 0,
            faces: None,
            face_report: None,
            #[cfg(feature = "av")]
            telemetry: Default::default(),
            rendered: 0,
            audio_in: [[0.0; BLOCK]; 2],
            synced: None,
            report: None,
            newest_rev: 0,
            fresh_rev: 0,
            hand: None,
        };
        e.probe_window = window_blocks(sample_rate);
        e.sync_keyboards();
        Ok(e)
    }

    /// An engine playing an already compiled graph.
    pub fn with_compiled(handle: &Handle, compiled: CompiledPatch, voice_count: usize) -> Self {
        let crossfade_samples = (CROSSFADE_MS / 1000.0 * compiled.sample_rate()).round() as usize;
        let mut e = PatchEngine {
            active: Owned::new(handle, compiled),
            incoming: None,
            pending: None,
            crossfade_samples,
            voice_count,
            launches: [None; MAX_PENDING],
            deferred_launches: [None; MAX_PENDING],
            deferred_preview: None,
            morphs: Morphs::default(),
            automated: vec![None; AUTOMATION_SLOTS].into_boxed_slice(),
            live: Vec::with_capacity(AUTOMATION_SLOTS),
            live_at: vec![0; AUTOMATION_SLOTS].into_boxed_slice(),
            packed: [NO_LAUNCH; MAX_PENDING],
            keyboards: Default::default(),
            held_preview: 0,
            pad_wheel_from: None,
            preview_blocks: 0,
            probe: None,
            probe_window: 1,
            probe_seq: 0,
            faces: None,
            face_report: None,
            #[cfg(feature = "av")]
            telemetry: Default::default(),
            rendered: 0,
            audio_in: [[0.0; BLOCK]; 2],
            synced: None,
            report: None,
            newest_rev: 0,
            fresh_rev: 0,
            hand: None,
        };
        e.newest_rev = e.active.rev;
        e.probe_window = window_blocks(e.active.sample_rate());
        e.sync_keyboards();
        e
    }

    /// Audio-thread call: a key event from the MIDI controller on channel 1, at the start of
    /// the next block (the pre-D06 entry point). No allocation.
    pub fn key(&mut self, e: KeyEvent) {
        self.key_at(MidiEvent::new(Source::Controller, 0, e), 0);
    }

    /// Audio-thread call: `e` at sample `offset` (0..BLOCK) of the next block. Events of one
    /// block come in time order (`Timeline` does this). No allocation.
    pub fn key_at(&mut self, e: MidiEvent, offset: usize) {
        if e.event == KeyEvent::AllOff
            || (e.source == Source::Preview && e.event == KeyEvent::SourceLost)
        {
            self.held_preview = 0;
            self.preview_blocks = 0;
        }
        self.send_key(e, offset);
    }

    /// Audio-thread call: starts a preview (replacing one still running). No allocation.
    pub fn preview(&mut self, notes: &[u8], velocity: u8, blocks: u32) {
        self.preview_stop();
        let max = (MAX_PREVIEW_SECS * self.active.sample_rate() / BLOCK as f32) as u32;
        self.preview_blocks = blocks.clamp(1, max.max(1));
        for &note in notes.iter().take(MAX_PREVIEW_NOTES) {
            let note = note & 0x7F;
            self.held_preview |= bit(note);
            let on = KeyEvent::On {
                note,
                velocity: velocity.clamp(1, 127),
            };
            self.send_key(MidiEvent::new(Source::Preview, 0, on), 0);
        }
    }

    /// Audio-thread call: releases the preview's keys (a key the controller also holds keeps
    /// sounding). No allocation.
    pub fn preview_stop(&mut self) {
        self.preview_blocks = 0;
        let held = std::mem::take(&mut self.held_preview);
        for note in 0..128u8 {
            if held & bit(note) != 0 {
                let off = MidiEvent::new(Source::Preview, 0, KeyEvent::Off { note });
                self.send_key(off, 0);
            }
        }
    }

    /// Keys the preview holds right now (bit n = note n), for tests and the UI.
    pub fn preview_keys(&self) -> u128 {
        self.held_preview
    }

    /// Bend (-1..1) and wheel (0..1) of the keyboard of `midi.in` `id`, for tests and the UI.
    pub fn expression(&self, id: kabl_core::ModuleId) -> Option<(f32, f32)> {
        self.keyboards
            .iter()
            .flatten()
            .find(|kb| kb.id == id)
            .map(Keyboard::expression)
    }

    /// Every keyboard gets `e`; each decides from its channel and what it holds
    /// (`Keyboard::midi`).
    fn send_key(&mut self, e: MidiEvent, offset: usize) {
        self.sync_once();
        let ms = (self.rendered + offset as u64) * 1000 / self.active.sample_rate() as u64;
        let PatchEngine {
            keyboards,
            active,
            incoming,
            pad_wheel_from,
            ..
        } = self;
        for kb in keyboards.iter_mut().flatten() {
            let id = kb.id;
            kb.at(ms);
            kb.midi(e, &mut |a| act(active, incoming, id, a, offset));
        }
        let pad_wheel = match e.event {
            KeyEvent::Wheel(v) => {
                *pad_wheel_from = Some(e.source);
                Some(v)
            }
            KeyEvent::ResetControllers => Some(0),
            KeyEvent::SourceLost if *pad_wheel_from == Some(e.source) => Some(0),
            _ => None,
        };
        active.for_each_arp(|a| arp_key(a, e));
        active.for_each_midi_note(|d| note_key(d, e, offset));
        active.for_each_drum_pad(|d| pad_key(d, e, offset, pad_wheel));
        if let Some((g, _)) = incoming.as_mut() {
            g.for_each_arp(|a| arp_key(a, e));
            g.for_each_midi_note(|d| note_key(d, e, offset));
            g.for_each_drum_pad(|d| pad_key(d, e, offset, pad_wheel));
        }
    }

    /// Keys physically down (the most any keyboard holds) and voices sounding (all keyboards).
    pub fn keys(&self) -> (usize, usize) {
        let kbs = self.keyboards.iter().flatten();
        (
            kbs.clone().map(Keyboard::keys_held).max().unwrap_or(0),
            kbs.map(Keyboard::voices_sounding).sum(),
        )
    }

    /// Matches the keyboards to the `midi.in` modules of the graph playing (fading in, else
    /// active): a new module gets a keyboard, a deleted one's keyboard releases and goes, and
    /// changed settings apply (a mode change releases). `fresh`: a Load, every keyboard
    /// starts over. No allocation.
    fn sync(&mut self, fresh: bool) {
        if fresh {
            // Every keyboard starts over, so nobody holds a key.
            self.held_preview = 0;
            self.preview_blocks = 0;
        }
        let PatchEngine {
            keyboards,
            active,
            incoming,
            voice_count,
            ..
        } = self;
        let mut found = [(0, KeySettings::default()); MAX_KEYBOARDS];
        let mut n = 0;
        {
            let graph: &CompiledPatch = match incoming {
                Some((g, _)) => g,
                None => active,
            };
            graph.keyboards(|id, s| {
                if n < MAX_KEYBOARDS {
                    found[n] = (id, s);
                    n += 1;
                }
            });
        }
        let found = &found[..n];
        for slot in keyboards.iter_mut() {
            if let Some(kb) = slot {
                if fresh || !found.iter().any(|&(id, _)| id == kb.id) {
                    let id = kb.id;
                    kb.event(KeyEvent::AllOff, &mut |a| act(active, incoming, id, a, 0));
                    *slot = None;
                }
            }
        }
        for &(id, s) in found {
            match keyboards.iter_mut().flatten().find(|kb| kb.id == id) {
                Some(kb) => kb.set_settings(s, &mut |a| act(active, incoming, id, a, 0)),
                None => {
                    if let Some(slot) = keyboards.iter_mut().find(|k| k.is_none()) {
                        *slot = Some(Keyboard::new(id, s, *voice_count));
                    }
                }
            }
        }
    }

    fn sync_keyboards(&mut self) {
        self.sync(false);
    }

    /// `sync_keyboards` at most once per block: settings only change when a block runs
    /// (`midi.in` reads its params in `process`) or a graph arrives (`receive_swap` syncs).
    fn sync_once(&mut self) {
        if self.synced != Some(self.rendered) {
            self.sync_keyboards();
            self.synced = Some(self.rendered);
        }
    }

    pub fn crossfade_samples(&self) -> usize {
        self.crossfade_samples
    }

    /// True while any fade is in flight or queued — includes a `pending` swap waiting on the
    /// current one to finish, not just the one actively blending.
    pub fn is_swapping(&self) -> bool {
        self.incoming.is_some() || self.pending.is_some()
    }

    /// Direct access to the active graph — for control-thread setup (e.g. triggering MIDI notes
    /// via `as_any_mut` downcasting) before the audio thread starts pulling blocks. Not meant to
    /// be called once real-time processing has started; nothing here prevents it, but nothing
    /// needs it to be prevented yet either (no standalone binary/audio callback exists to misuse
    /// it from).
    pub fn active_mut(&mut self) -> &mut CompiledPatch {
        &mut self.active
    }

    /// Control-thread call: compiles `patch` and wraps it for deferred drop. Allocates — never
    /// call from the audio thread. Hand the result to the audio thread through a channel
    /// (`rtrb`, brief section 7.6) and install it with `receive_swap`, which carries state.
    pub fn build_swap(
        &self,
        handle: &Handle,
        patch: &PatchState,
    ) -> Result<Owned<CompiledPatch>, CompileError> {
        let scope = kabl_modules::code::host::active_scope();
        self.build_swap_scoped(handle, patch, &scope)
    }

    /// [`PatchEngine::build_swap`] with the song's [`CodeScope`].
    pub fn build_swap_scoped(
        &self,
        handle: &Handle,
        patch: &PatchState,
        scope: &CodeScope,
    ) -> Result<Owned<CompiledPatch>, CompileError> {
        let new_patch = compile_scoped(patch, self.active.sample_rate(), self.voice_count, scope)?;
        Ok(Owned::new(handle, new_patch))
    }

    /// Same-thread convenience for tests and offline rendering: wrap and install `new_patch`.
    pub fn finish_swap(&mut self, handle: &Handle, new_patch: CompiledPatch) {
        self.receive_swap(Owned::new(handle, new_patch));
    }

    /// Audio-thread call: installs a graph built by `build_swap`. No allocation.
    ///
    /// No fade in flight: carries state from `active` and starts the crossfade now. Fade in
    /// flight (brief section 7.6's overlapping swaps): queues `new_patch` in `pending` instead of
    /// restarting the fade (which would click). A newer arrival replaces an older pending one
    /// (last request wins; the replaced graph is dropped through `basedrop`, not freed here).
    pub fn receive_swap(&mut self, mut new_patch: Owned<CompiledPatch>) {
        // Compiled from an older document revision than a graph already received: it would
        // undo newer edits. Refused (dropped through `basedrop`, not freed here).
        if new_patch.rev < self.newest_rev {
            return;
        }
        self.newest_rev = new_patch.rev;
        let explicit_load = new_patch.fresh;
        if explicit_load {
            self.fresh_rev = new_patch.rev;
            self.hand = None;
        }
        // An edit that replaces a queued fresh load is built on the loaded patch, so it must not
        // carry from the old one either.
        if let Some(p) = &self.pending {
            if !new_patch.fresh {
                if p.fresh {
                    new_patch.inherit_stopped_clocks(p);
                    if let Some((id, at)) = self.hand {
                        new_patch.push(id, Some(at));
                    }
                }
                new_patch.inherit_armed_seqs(p);
                new_patch.fresh = p.fresh;
            }
        }
        // A Load drops pending launches: the loaded sequencers start on their startup banks.
        if explicit_load {
            self.launches = [None; MAX_PENDING];
            self.deferred_launches = [None; MAX_PENDING];
            self.morphs.clear();
            self.deferred_preview = None;
            self.preview_stop();
        }
        Self::reapply(&self.automated, &self.live, &mut new_patch);
        if self.incoming.is_some() {
            self.pending = Some(new_patch);
        } else {
            carry_state(&mut self.active, &mut new_patch);
            let fresh = new_patch.fresh;
            self.move_probe(&mut new_patch);
            self.incoming = Some((new_patch, 0));
            self.sync(fresh);
            self.synced = Some(self.rendered);
        }
    }

    /// Audio-thread call: the measurement moves to `new`, the graph fading in, keeping the
    /// open window when the same lanes are measured there. `active` is always the graph that
    /// was measured until now (a fade starts from it, and a promoted graph has just become
    /// it). No allocation.
    fn move_probe(&mut self, new: &mut CompiledPatch) {
        if self.probe.is_some() {
            new.set_probe(self.probe);
            new.continue_probe_from(&self.active);
            self.active.set_probe(None);
        }
        if self.faces.is_some() {
            new.set_faces(self.faces);
            new.continue_faces_from(&self.active);
            self.active.set_faces(None);
        }
        #[cfg(feature = "av")]
        if self.telemetry.tx.is_some() {
            // A loaded graph starts from rest, an edited one carries the notes of the one before.
            new.telemetry.start(new.fresh, self.rendered);
            self.active.telemetry.on = false;
        }
    }

    /// Sends telemetry to `tx` from the next block on, starting with the table of the playing
    /// graph (`None`: stop). Replacing a ring whose consumer is gone frees it, so do that off
    /// the audio thread.
    #[cfg(feature = "av")]
    pub fn telemetry(&mut self, tx: Option<rtrb::Producer<kabl_telemetry::Record>>) {
        let attached = tx.is_some();
        self.telemetry.tx = tx;
        self.active.telemetry.on = false;
        // An edited graph fading in carries the notes of the one before.
        let carried = self.incoming.as_ref().is_some_and(|(g, _)| !g.fresh);
        let g: &mut CompiledPatch = match self.incoming.as_mut() {
            Some((g, _)) => g,
            None => &mut self.active,
        };
        let silent = !carried && !g.started();
        if attached {
            g.telemetry.start(silent, self.rendered);
        } else {
            g.telemetry.on = false;
        }
    }

    /// Audio-thread call: the next block's first sample belongs to `mono_ns` (CLOCK_MONOTONIC).
    /// No allocation.
    #[cfg(feature = "av")]
    pub fn telemetry_clock(&mut self, mono_ns: u64) {
        let sample_rate = self.active.sample_rate();
        self.telemetry.clock(self.rendered, mono_ns, sample_rate);
    }

    /// Telemetry events lost to a full ring since the engine started.
    #[cfg(feature = "av")]
    pub fn telemetry_dropped(&self) -> u64 {
        self.telemetry.dropped
    }

    /// Audio-thread call: read `targets` for the face displays from now on (`None`: stop).
    /// No allocation.
    pub fn face_taps(&mut self, targets: Option<FaceTargets>) {
        self.faces = targets;
        self.face_report = None;
        match self.incoming.as_mut() {
            Some((g, _)) => {
                self.active.set_faces(None);
                g.set_faces(targets);
            }
            None => self.active.set_faces(targets),
        }
    }

    /// Audio-thread call: the last finished face window, if one is waiting.
    pub fn take_face_report(&mut self) -> Option<FaceReport> {
        self.face_report.take()
    }

    /// Audio-thread call: measure `target` from now on (`None`: stop). No allocation.
    pub fn inspect(&mut self, target: Option<ProbeTarget>) {
        self.probe = target;
        self.report = None;
        match self.incoming.as_mut() {
            Some((g, _)) => {
                self.active.set_probe(None);
                g.set_probe(target);
            }
            None => self.active.set_probe(target),
        }
    }

    /// Audio-thread call: the last finished measurement window, if one is waiting.
    /// Current audio sample clock; control hosts use it to age queued probe reports.
    pub fn rendered_samples(&self) -> u64 {
        self.rendered
    }

    pub fn take_probe_report(&mut self) -> Option<ProbeReport> {
        self.report.take()
    }

    /// Audio-thread call: note-on for `voice` in every running graph. No allocation.
    pub fn note_on(&mut self, voice: usize, semitones: f32, velocity: f32) {
        self.active.note_on(voice, semitones, velocity);
        if let Some((g, _)) = self.incoming.as_mut() {
            g.note_on(voice, semitones, velocity);
        }
    }

    /// Audio-thread call: `CompiledPatch::seq_steps` of the graph fading in, else the active one.
    pub fn seq_steps(&self, f: impl FnMut(kabl_core::ModuleId, usize)) {
        match &self.incoming {
            Some((g, _)) => g.seq_steps(f),
            None => self.active.seq_steps(f),
        }
    }

    /// Audio-thread call: `CompiledPatch::delays` of the graph fading in, else the active one.
    pub fn delays(
        &self,
        f: impl FnMut(kabl_core::ModuleId, kabl_modules::builtins::DelayLock, f32),
    ) {
        match &self.incoming {
            Some((g, _)) => g.delays(f),
            None => self.active.delays(f),
        }
    }

    /// Audio-thread call: a clock transport command to every running graph (a `pending` graph
    /// gets it through `carry_state`). Stop turns the launches pending on that clock into
    /// selections: armed now, they start on the sequencers' next edges (Run). Toggle becomes
    /// Run or Stop from the clock's state in the graph playing. No allocation.
    pub fn transport(&mut self, id: kabl_core::ModuleId, t: kabl_modules::builtins::Transport) {
        use kabl_modules::builtins::Transport;
        if let Some(g) = self.pending.as_mut().filter(|g| g.fresh) {
            let t = match (t, g.clock(id)) {
                (Transport::Toggle, Some(c)) if c.running() => Transport::Stop,
                (Transport::Toggle, Some(_)) => Transport::Run,
                (Transport::Toggle, None) => return,
                (t, _) => t,
            };
            g.transport(id, t);
            if t == Transport::Stop {
                for slot in self.deferred_launches.iter_mut() {
                    if let Some(l) = slot.filter(|l| l.clock == id) {
                        *slot = None;
                        g.arm_bank(l.seq, l.bank as usize, 0);
                    }
                }
            }
            return;
        }
        let playing = match &self.incoming {
            Some((g, _)) => g,
            None => &self.active,
        };
        let t = match (t, playing.clock(id)) {
            (Transport::Toggle, Some(c)) if c.running() => Transport::Stop,
            (Transport::Toggle, Some(_)) => Transport::Run,
            (Transport::Toggle, None) => return,
            (t, _) => t,
        };
        if !self.incoming.as_ref().is_some_and(|(g, _)| g.fresh) {
            self.active.transport(id, t);
        }
        if let Some((g, _)) = self.incoming.as_mut() {
            g.transport(id, t);
        }
        if let Some(g) = self.pending.as_mut() {
            g.transport(id, t);
        }
        if t == kabl_modules::builtins::Transport::Stop {
            for slot in self.launches.iter_mut() {
                if let Some(l) = slot.filter(|l| l.clock == id) {
                    *slot = None;
                    arm_scoped(
                        &mut self.active,
                        &mut self.incoming,
                        &mut self.pending,
                        l.seq,
                        l.bank as usize,
                    );
                }
            }
        }
    }

    /// Audio-thread call: a bank launch. Each target replaces its sequencer's pending launch.
    /// Now, or a stopped reference clock: armed at once (a selection while stopped). Otherwise
    /// queued for the clock's next step or bar. An unknown clock drops the command. No
    /// allocation.
    pub fn launch(&mut self, l: &Launch) {
        let graph = match (&self.pending, &self.incoming) {
            (Some(g), _) if g.fresh => g,
            (_, Some((g, _))) => g,
            _ => &self.active,
        };
        let Some(clock) = graph.clock(l.clock) else {
            return;
        };
        let (epoch, next) = clock.next_tick();
        let at = match l.timing {
            _ if !clock.running() => None,
            Timing::Now => None,
            Timing::NextStep => Some((epoch, next)),
            Timing::NextBar => Some((epoch, next.div_ceil(BAR_TICKS) * BAR_TICKS)),
            Timing::NextTwoBars => Some((epoch, next.div_ceil(2 * BAR_TICKS) * 2 * BAR_TICKS)),
        };
        // A cue waiting behind a fresh Load is not playing yet: its macros are not scheduled.
        if !self.pending.as_ref().is_some_and(|g| g.fresh) {
            for &m in &l.macros[..l.macro_count.min(MAX_MACRO_TARGETS)] {
                self.morphs.schedule(Pending {
                    target: crate::morph::target(m.id, m.index),
                    from: None,
                    to: m.value,
                    pulses: l.morph_pulses,
                    clock: l.clock,
                    at,
                });
            }
        }
        for &(seq, bank) in &l.targets[..l.count.min(MAX_TARGETS)] {
            self.cancel(Some(seq));
            match at {
                None => match self.pending.as_mut().filter(|g| g.fresh) {
                    Some(g) => g.arm_bank(seq, bank as usize, 0),
                    None => arm_scoped(
                        &mut self.active,
                        &mut self.incoming,
                        &mut self.pending,
                        seq,
                        bank as usize,
                    ),
                },
                Some(at) => {
                    let slots = if self.pending.as_ref().is_some_and(|g| g.fresh) {
                        &mut self.deferred_launches
                    } else {
                        &mut self.launches
                    };
                    if let Some(slot) = slots.iter_mut().find(|s| s.is_none()) {
                        *slot = Some(PendingLaunch {
                            seq,
                            bank,
                            clock: l.clock,
                            at,
                        });
                    }
                }
            }
        }
    }

    /// Audio-thread call: applies a UI command. No allocation.
    pub fn command(&mut self, c: &Command) {
        match c {
            Command::Launch(l) => self.launch(l),
            // Like a cue's macros, a recall waiting behind a fresh Load does not morph; unlike
            // them it edited the document, so it lands in every graph, the Load's too.
            Command::Morph(p) if self.pending.as_ref().is_some_and(|g| g.fresh) => {
                self.morphs.land_part(p)
            }
            Command::Morph(p) => self.morphs.part(p),
            Command::Cancel(s) => self.cancel(*s),
            Command::CancelMacro { id, index } => {
                self.morphs.cancel_target(crate::morph::target(*id, *index))
            }
            Command::Preview {
                notes,
                count,
                velocity,
                blocks,
            } => {
                if self.pending.as_ref().is_some_and(|g| g.fresh)
                    || self.incoming.as_ref().is_some_and(|(g, _)| g.fresh)
                {
                    self.deferred_preview = Some(*c);
                } else {
                    let n = (*count as usize).min(MAX_PREVIEW_NOTES);
                    self.preview(&notes[..n], *velocity, *blocks);
                }
            }
            Command::PreviewStop => {
                self.deferred_preview = None;
                self.preview_stop();
            }
            Command::Inspect(t) => self.inspect(*t),
            Command::Faces(t) => self.face_taps(*t),
            Command::Push { module, at } => self.push(*module, *at),
        }
        // At once, so the land table only ever holds what one command or one clear drops.
        self.write_lands();
    }

    /// Audio-thread call: a hand on every voice of module `id`; a live edit carries it along. In
    /// the graphs before a fresh Load the id may name another module: there it lets go. No
    /// allocation.
    fn push(&mut self, id: kabl_core::ModuleId, mut at: Option<Push>) {
        match at {
            Some(at) => self.hand = Some((id, at)),
            None => self.hand = self.hand.filter(|&(held, _)| held != id),
        }
        let incoming = self.incoming.as_mut().map(|(g, _)| g);
        for g in [self.pending.as_mut(), incoming, Some(&mut self.active)] {
            let Some(g) = g else { continue };
            g.push(id, at);
            if g.fresh {
                at = None;
            }
        }
    }

    /// Audio-thread call: drops the pending launch and the arm of sequencer `seq`, or of every
    /// sequencer. No allocation.
    pub fn cancel(&mut self, seq: Option<kabl_core::ModuleId>) {
        if seq.is_none() {
            self.morphs.cancel_pending();
        }
        for slot in self.launches.iter_mut() {
            if slot.is_some_and(|l| seq.is_none_or(|s| s == l.seq)) {
                *slot = None;
            }
        }
        for slot in self.deferred_launches.iter_mut() {
            if slot.is_some_and(|l| seq.is_none_or(|s| s == l.seq)) {
                *slot = None;
            }
        }
        let disarm = |g: &mut CompiledPatch| match seq {
            Some(id) => g.cancel_bank(id),
            None => g.cancel_banks(),
        };
        if let Some(g) = self.pending.as_mut().filter(|g| g.fresh) {
            disarm(g);
            return;
        }
        if let Some((g, _)) = self.incoming.as_mut().filter(|(g, _)| g.fresh) {
            disarm(g);
            if let Some(g) = self.pending.as_mut() {
                disarm(g);
            }
            return;
        }
        disarm(&mut self.active);
        if let Some((g, _)) = self.incoming.as_mut() {
            disarm(g);
        }
        if let Some(g) = self.pending.as_mut() {
            disarm(g);
        }
    }

    /// Audio-thread call: envelopes not idle in the graph fading in, else the active one (the
    /// status bar's voices). No allocation.
    pub fn active_envelopes(&self) -> usize {
        match &self.incoming {
            Some((g, _)) => g,
            None => &self.active,
        }
        .active_envelopes()
    }

    /// Audio-thread call: `f(id, step, playing bank, queued bank)` for every sequencer of the
    /// graph fading in, else the active one; queued = a pending launch or an arm. No allocation.
    pub fn seqs(&self, mut f: impl FnMut(kabl_core::ModuleId, usize, usize, Option<usize>)) {
        let graph = match &self.incoming {
            Some((g, _)) => g,
            None => &self.active,
        };
        graph.seqs(|id, step, bank, armed| {
            let queued = self
                .launches
                .iter()
                .flatten()
                .find(|l| l.seq == id)
                .map(|l| l.bank as usize)
                .or(armed);
            f(id, step, bank, queued)
        });
    }

    /// Audio-thread call: `CompiledPatch::lfos` of the graph fading in, else the active one.
    pub fn lfos(&self, f: impl FnMut(kabl_core::ModuleId, kabl_modules::builtins::LfoSync)) {
        match &self.incoming {
            Some((g, _)) => g.lfos(f),
            None => self.active.lfos(f),
        }
    }

    /// Audio-thread call: `CompiledPatch::clocks` of the graph fading in, else the active one.
    /// Audio-thread call: `f(macro module, output index, value, target, progress)` for every
    /// macro a morph is driving or holds.
    pub fn morphs(&self, mut f: impl FnMut(kabl_core::ModuleId, u8, f32, f32, f32)) {
        self.morphs.report(|t, v, to, p| {
            if let crate::runtime::RuntimeTarget::Param {
                id,
                kind: "macro",
                index,
            } = t
            {
                f(id, index as u8, v, to, p);
            }
        });
    }

    /// Audio-thread call: `f(target, value, to, progress)` for every param a morph is driving
    /// or holds.
    pub fn param_morphs(&self, f: impl FnMut(crate::runtime::RuntimeTarget, f32, f32, f32)) {
        self.morphs.report(f);
    }

    /// Starts and moves the morphs and writes the values into every graph. A recall target
    /// ramps to each block's value in a playing graph. No allocation.
    fn drive_morphs(&mut self) {
        self.write_lands();
        let mut out = [(
            crate::runtime::RuntimeTarget::Route { cable: 0 },
            0.0,
            false,
        ); MAX_DRIVEN];
        let graph = match &self.incoming {
            Some((g, _)) => g,
            None => &self.active,
        };
        let n = self.morphs.step(graph, &mut out);
        for &(t, v, ramp_it) in &out[..n] {
            let ramp = |g: &CompiledPatch| ramp_it && g.started();
            let r = ramp(&self.active);
            let mut hit = self.active.drive_runtime(t, v, r);
            if let Some((g, _)) = &mut self.incoming {
                let r = ramp(g);
                hit |= g.drive_runtime(t, v, r);
            }
            if let Some(g) = &mut self.pending {
                let r = ramp(g);
                hit |= g.drive_runtime(t, v, r);
            }
            if !hit {
                self.morphs.release(t);
            }
        }
        self.write_lands();
    }

    /// Writes the values of recall morphs that were dropped (`Morphs::land`) into every graph.
    fn write_lands(&mut self) {
        let (active, incoming, pending) = (&mut self.active, &mut self.incoming, &mut self.pending);
        self.morphs.take_lands(|t, v| {
            active.drive_runtime(t, v, false);
            if let Some((g, _)) = incoming {
                g.drive_runtime(t, v, false);
            }
            if let Some(g) = pending {
                g.drive_runtime(t, v, false);
            }
        });
    }

    pub fn clocks(&self, f: impl FnMut(kabl_core::ModuleId, bool, f64)) {
        match &self.incoming {
            Some((g, _)) => g.clocks(f),
            None => self.active.clocks(f),
        }
    }

    /// Audio-thread call: note-off for `voice` in every running graph. No allocation.
    pub fn note_off(&mut self, voice: usize) {
        self.active.note_off(voice);
        if let Some((g, _)) = self.incoming.as_mut() {
            g.note_off(voice);
        }
    }

    /// The host's audio input for the next `process_block`, read by `audio.in` modules. Stays
    /// until replaced: a host with no input calls it with zeros, or not at all (silence).
    pub fn set_audio_in(&mut self, left: &[f32; BLOCK], right: &[f32; BLOCK]) {
        self.audio_in = [*left, *right];
    }

    /// Audio-thread call: must not allocate or deallocate. Runs the active graph, and — while a
    /// swap is in flight — the incoming graph too, blending with an equal-power curve. Stereo,
    /// unlike `swap::Engine::process_block` (S1's graph was mono).
    #[inline]
    pub fn process_block(&mut self, out_left: &mut [f32; BLOCK], out_right: &mut [f32; BLOCK]) {
        // Settings changed by a runtime value (mode, channel) apply before this block, not
        // only at the next key.
        self.sync_once();
        self.drive_morphs();
        if self.preview_blocks > 0 {
            self.preview_blocks -= 1;
            if self.preview_blocks == 0 {
                self.preview_stop();
            }
        }
        let mut n = 0;
        for l in self.launches.iter().flatten() {
            self.packed[n] = *l;
            n += 1;
        }
        let [in_l, in_r] = &self.audio_in;
        self.active.feed_audio(in_l, in_r);
        if let Some((g, _)) = self.incoming.as_mut() {
            g.feed_audio(in_l, in_r);
        }
        let launches = &self.packed[..n];
        // A fresh incoming document owns its launches. The outgoing graph can share ids,
        // but must not arm the new document's bank during the fade.
        let active_launches = if self.incoming.as_ref().is_some_and(|(g, _)| g.fresh) {
            &[][..]
        } else {
            launches
        };
        self.active.process_block_with(active_launches);
        let old_left = *self.active.left();
        let old_right = *self.active.right();

        let mut finished = false;
        if let Some((new_patch, elapsed)) = self.incoming.as_mut() {
            new_patch.process_block_with(launches);
            let new_left = *new_patch.left();
            let new_right = *new_patch.right();

            for i in 0..BLOCK {
                let pos = *elapsed + i;
                if pos >= self.crossfade_samples {
                    out_left[i] = new_left[i];
                    out_right[i] = new_right[i];
                } else {
                    // Linear (gains sum to 1), not equal-power: both graphs start from the same
                    // carried state, so they are strongly correlated, and equal-power would
                    // swell an unchanged signal by up to +41 % mid-fade on every edit.
                    let g_new = pos as f32 / self.crossfade_samples as f32;
                    let g_old = 1.0 - g_new;
                    out_left[i] = old_left[i] * g_old + new_left[i] * g_new;
                    out_right[i] = old_right[i] * g_old + new_right[i] * g_new;
                }
            }
            *elapsed += BLOCK;
            finished = *elapsed >= self.crossfade_samples;
        } else {
            *out_left = old_left;
            *out_right = old_right;
        }

        // A launch whose boundary passed was armed in every running graph this block. One whose
        // clock is gone from the playing graph is dropped.
        if n > 0 {
            let graph = match &self.incoming {
                Some((g, _)) => g,
                None => &self.active,
            };
            for slot in self.launches.iter_mut() {
                if let Some(l) = slot {
                    let done = graph
                        .clock(l.clock)
                        .is_none_or(|c| l.reached_by(c.next_tick()) && c.next_tick() != l.at);
                    if done {
                        *slot = None;
                    }
                }
            }
        }

        #[cfg(feature = "av")]
        {
            let g: &mut CompiledPatch = match self.incoming.as_mut() {
                Some((g, _)) => g,
                None => &mut self.active,
            };
            let generation = g.generation;
            g.telemetry
                .block_end(&mut self.telemetry, generation, self.rendered);
        }
        self.rendered += BLOCK as u64;
        if self.probe.is_some() {
            let fading = self.incoming.is_some();
            let g: &mut CompiledPatch = match self.incoming.as_mut() {
                Some((g, _)) => g,
                None => &mut self.active,
            };
            if let Some(mut r) = g.probe_block_end(self.probe_window, fading, self.probe_seq) {
                r.end_sample = self.rendered;
                self.report = Some(r);
                self.probe_seq += 1;
            }
        }

        if self.faces.is_some() {
            let fading = self.incoming.is_some();
            let g: &mut CompiledPatch = match self.incoming.as_mut() {
                Some((g, _)) => g,
                None => &mut self.active,
            };
            // Twice as often as the probe: a scope that updates at 40 Hz looks live.
            if let Some(mut r) = g.faces_block_end((self.probe_window / 2).max(1), fading) {
                r.end_sample = self.rendered;
                match self.face_report.as_mut() {
                    Some(unread) => unread.update(&r),
                    None => self.face_report = Some(r),
                }
            }
        }

        if finished {
            // Move, not clone: drops the old `active` in place. `Owned::drop` only queues the
            // node on the collector (atomic pointer swap) — no deallocation happens here.
            // `finished` is only set while `incoming` is `Some`; the block is the end of the
            // function, so the `else` is unreachable and returning is harmless.
            let Some((new_patch, _)) = self.incoming.take() else {
                return;
            };
            self.active = new_patch;
            // A swap queued while this fade was in flight (see `receive_swap`) starts now, from
            // the graph that was just promoted — same as any other fresh `receive_swap`, just
            // deferred instead of dropped or stepped on.
            if let Some(mut pending) = self.pending.take() {
                carry_state(&mut self.active, &mut pending);
                let fresh = pending.fresh;
                self.move_probe(&mut pending);
                self.incoming = Some((pending, 0));
                self.sync(fresh);
                if fresh {
                    self.launches =
                        std::mem::replace(&mut self.deferred_launches, [None; MAX_PENDING]);
                }
            } else if let Some(Command::Preview {
                notes,
                count,
                velocity,
                blocks,
            }) = self.deferred_preview.take()
            {
                self.preview(
                    &notes[..(count as usize).min(MAX_PREVIEW_NOTES)],
                    velocity,
                    blocks,
                );
            }
        }
    }
}

/// Blocks per probe window at `sample_rate` (at least one).
fn window_blocks(sample_rate: f32) -> u32 {
    ((WINDOW_SECS * sample_rate / BLOCK as f32).ceil() as u32).max(1)
}

fn bit(note: u8) -> u128 {
    1u128 << (note & 0x7F)
}

/// Every arpeggiator hears every source; its `channel` param picks the MIDI channel (default all).
fn arp_key(a: &mut kabl_modules::builtins::Arp, e: MidiEvent) {
    let heard = a.hears(e.channel);
    match e.event {
        KeyEvent::On { note, velocity } if heard => a.note_on(note, velocity),
        KeyEvent::Off { note } if heard => a.note_off(note),
        KeyEvent::Sustain(down) if heard => a.sustain(down),
        KeyEvent::AllOff | KeyEvent::NotesOff | KeyEvent::SourceLost => a.clear(),
        _ => {}
    }
}

/// Every `midi.note` hears every source; its `channel` param picks the MIDI channel.
fn note_key(d: &mut kabl_modules::builtins::MidiNote, e: MidiEvent, offset: usize) {
    if let KeyEvent::On { note, velocity } = e.event {
        d.note_on(offset, e.channel, note, velocity);
    }
}

/// Every `drum.pad` hears every source on every channel. `wheel` is what `e` sets the wheel to.
fn pad_key(
    d: &mut kabl_modules::builtins::DrumPad,
    e: MidiEvent,
    offset: usize,
    wheel: Option<u8>,
) {
    if let KeyEvent::On { note, velocity } = e.event {
        d.note_on(offset, note, velocity);
    }
    if let Some(v) = wheel {
        d.set_wheel(v);
    }
}

/// A keyboard action in every running graph, at `offset` of the next block.
fn act(
    active: &mut CompiledPatch,
    incoming: &mut Option<(Owned<CompiledPatch>, usize)>,
    id: kabl_core::ModuleId,
    a: Action,
    offset: usize,
) {
    active.key_action(id, a, offset);
    if let Some((g, _)) = incoming.as_mut() {
        g.key_action(id, a, offset);
    }
}

/// Arms the target document, excluding an outgoing graph during a fresh Load fade.
fn arm_scoped(
    active: &mut CompiledPatch,
    incoming: &mut Option<(Owned<CompiledPatch>, usize)>,
    pending: &mut Option<Owned<CompiledPatch>>,
    seq: kabl_core::ModuleId,
    bank: usize,
) {
    if let Some(g) = pending.as_mut().filter(|g| g.fresh) {
        g.arm_bank(seq, bank, 0);
        return;
    }
    if let Some((g, _)) = incoming.as_mut().filter(|(g, _)| g.fresh) {
        g.arm_bank(seq, bank, 0);
        if let Some(g) = pending.as_mut() {
            g.arm_bank(seq, bank, 0);
        }
        return;
    }
    active.arm_bank(seq, bank, 0);
    if let Some((g, _)) = incoming.as_mut() {
        g.arm_bank(seq, bank, 0);
    }
    if let Some(g) = pending.as_mut() {
        g.arm_bank(seq, bank, 0);
    }
}

/// Control-thread end of the graph handoff queue (see `swap_channel`).
pub struct SwapSender {
    tx: rtrb::Producer<Owned<CompiledPatch>>,
    /// Newest graph that didn't fit in the queue yet. A newer `send` replaces it: only the
    /// latest edit matters, and the replaced graph is dropped here, on the control thread.
    unsent: Option<Owned<CompiledPatch>>,
}

/// Bounded single-producer/single-consumer queue of compiled graphs from the control thread to
/// the audio thread. The audio side calls `PatchEngine::drain_swaps` every callback.
pub fn swap_channel(capacity: usize) -> (SwapSender, rtrb::Consumer<Owned<CompiledPatch>>) {
    let (tx, rx) = rtrb::RingBuffer::new(capacity);
    (SwapSender { tx, unsent: None }, rx)
}

impl SwapSender {
    /// Queues `graph`, or holds it (replacing any older held graph) if the queue is full.
    /// Returns true if a graph is still held; call `flush` again later.
    pub fn send(&mut self, graph: Owned<CompiledPatch>) -> bool {
        self.unsent = Some(graph);
        self.flush()
    }

    /// Retries the held graph. Returns true if it is still held.
    pub fn flush(&mut self) -> bool {
        if let Some(graph) = self.unsent.take() {
            if let Err(rtrb::PushError::Full(graph)) = self.tx.push(graph) {
                self.unsent = Some(graph);
            }
        }
        self.unsent.is_some()
    }
}

impl PatchEngine {
    /// Audio-thread call: installs every graph waiting in the queue, in order (each one after
    /// the first replaces the previous as `pending`). No allocation.
    pub fn drain_swaps(&mut self, rx: &mut rtrb::Consumer<Owned<CompiledPatch>>) {
        while let Ok(graph) = rx.pop() {
            self.receive_swap(graph);
        }
    }

    /// Audio-thread call: a runtime value (`runtime.rs`) to every graph of the current
    /// document compiled from an older revision: `active` and `incoming` (ramped when playing)
    /// and `pending` (set, it has not started). A graph of a document a Load replaced takes
    /// nothing. Returns whether it resolved in any of them. No allocation.
    /// Host playback is transient, independent of document revision and undo history.
    /// The host calls it only when a lane's value or target changes: the engine keeps the
    /// value and re-applies it to graphs it receives later (`receive_swap`, `reset`).
    pub fn automate(&mut self, slot: usize, target: crate::runtime::RuntimeTarget, value: f32) {
        if slot >= AUTOMATION_SLOTS {
            return;
        }
        self.active.automate(slot, target, value);
        if let Some((g, _)) = &mut self.incoming {
            g.automate(slot, target, value);
        }
        if let Some(g) = &mut self.pending {
            g.automate(slot, target, value);
        }
        // Only a new host value takes a macro from a cue: the host sends the same one every
        // block, and a recompiled graph sees it again.
        if self.automated[slot] != Some((target, value)) {
            if self.automated[slot].is_none() && self.live.len() < self.live.capacity() {
                self.live_at[slot] = self.live.len() as u16;
                self.live.push(slot as u16);
            }
            self.automated[slot] = Some((target, value));
            self.morphs.release(target);
        }
    }

    /// Audio-thread call: the lane no longer drives anything, so its last value is not
    /// re-applied to later graphs. No allocation.
    pub fn release_slot(&mut self, slot: usize) {
        if slot < AUTOMATION_SLOTS && self.automated[slot].take().is_some() {
            let i = self.live_at[slot] as usize;
            self.live.swap_remove(i);
            if let Some(&moved) = self.live.get(i) {
                self.live_at[moved as usize] = i as u16;
            }
        }
    }

    fn reapply(
        automated: &[Option<(crate::runtime::RuntimeTarget, f32)>],
        live: &[u16],
        graph: &mut CompiledPatch,
    ) {
        for &slot in live {
            if let Some((target, value)) = automated[slot as usize] {
                graph.automate(slot as usize, target, value);
            }
        }
    }

    pub fn host_clock(&mut self, position: Option<(f64, f64, bool)>) {
        self.active.host_clock(position);
        if let Some((g, _)) = &mut self.incoming {
            g.host_clock(position);
        }
        if let Some(g) = &mut self.pending {
            g.host_clock(position);
        }
    }

    pub fn set(&mut self, s: &ParamSet) -> bool {
        let mut hit = false;
        let fresh_rev = self.fresh_rev;
        let mut apply = |g: &mut CompiledPatch| {
            if s.rev > g.rev && g.rev >= fresh_rev {
                let ramp = g.started();
                hit |= g.set_runtime(s.target, s.value, ramp);
            }
        };
        apply(&mut self.active);
        if let Some((g, _)) = self.incoming.as_mut() {
            apply(g);
        }
        if let Some(g) = self.pending.as_mut() {
            apply(g);
        }
        if hit {
            self.morphs.release(s.target);
            // A document edit does not take a lane's target from the host: its value applies
            // again, as it did when the host sent it every block.
            for &slot in &self.live {
                if let Some((target, value)) = self.automated[slot as usize] {
                    if target == s.target {
                        self.active.automate(slot as usize, target, value);
                        if let Some((g, _)) = self.incoming.as_mut() {
                            g.automate(slot as usize, target, value);
                        }
                        if let Some(g) = self.pending.as_mut() {
                            g.automate(slot as usize, target, value);
                        }
                    }
                }
            }
        }
        hit
    }

    /// Audio-thread call: takes at most `max` messages from the control queue, in order:
    /// graphs through `receive_swap`, values through `set`, commands and transport. Reports in `fb`. Bounded work: the
    /// rest waits for the next callback. No allocation.
    pub fn drain(&mut self, rx: &mut rtrb::Consumer<ToAudio>, max: usize, fb: &Feedback) {
        use std::sync::atomic::Ordering::Relaxed;
        for _ in 0..max {
            let Ok(m) = rx.pop() else {
                break;
            };
            match m {
                ToAudio::Graph(g) => {
                    let rev = g.rev;
                    self.receive_swap(g);
                    fb.graphs_taken.fetch_add(1, Relaxed);
                    if self.newest_rev == rev {
                        fb.applied_rev.fetch_max(rev, Relaxed);
                    } else {
                        fb.stale_graphs.fetch_add(1, Relaxed);
                    }
                }
                ToAudio::Set(s) => {
                    fb.sets_taken.fetch_add(1, Relaxed);
                    if self.set(&s) {
                        fb.applied_rev.fetch_max(s.rev, Relaxed);
                    } else {
                        fb.unresolved.fetch_add(1, Relaxed);
                    }
                }
                ToAudio::Command(c) => {
                    self.command(&c);
                    fb.actions_taken.fetch_add(1, Relaxed);
                }
                ToAudio::Transport(id, t) => {
                    self.transport(id, t);
                    fb.actions_taken.fetch_add(1, Relaxed);
                }
            }
        }
    }
}
