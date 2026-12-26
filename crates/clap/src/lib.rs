//! Production instrument. REAPER owns audio/MIDI; no device backend is started here.
mod automation;
mod notes;
mod schedule;
mod sound_state;
mod state_bridge;
mod tail;

use basedrop::{Collector, Handle, Owned};
#[cfg(test)]
use kabl_engine::keyboard::{MidiEvent, Source};
use kabl_engine::{
    patch_engine::PatchEngine,
    runtime::{Feedback, ToAudio},
    timeline::Timeline,
};
use kabl_ui::{control::Delivery, PatchEditor, UiState};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, EguiEditor, EguiNiceSettings, EguiState, NiceEguiApp, RepaintNotifier,
};
use sound_state::SoundState;
use std::{
    num::NonZeroU32,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread::JoinHandle,
};

const VOICES: usize = 8;
type PreparedSession = (
    Owned<Session>,
    Delivery,
    rtrb::Consumer<[u8; 3]>,
    rtrb::Consumer<RuntimeReport>,
    rtrb::Producer<automation::BankChange>,
);
// Fixed 256-slot queue (about 640 KiB, allocated once). Inline probe and face snapshots keep
// audio allocation-free.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy)]
enum RuntimeReport {
    Clock(u64, bool, f64),
    Seq(u64, usize, usize, Option<usize>),
    Delay(u64, kabl_modules::builtins::DelayLock, f32),
    Lfo(u64, kabl_modules::builtins::LfoSync),
    Morph(kabl_engine::runtime::RuntimeTarget, f32, f32, f32),
    Probe(kabl_engine::probe::ProbeReport),
    Faces(kabl_engine::facetap::FaceReport),
}

#[derive(Params)]
struct SlotParam {
    #[id = "slot"]
    value: FloatParam,
}

#[derive(Params)]
struct InstrumentParams {
    #[id = "output_gain"]
    gain: FloatParam,
    #[nested(array)]
    slots: Box<[SlotParam]>,
    #[id = "host_clock"]
    host_clock: BoolParam,
}
/// Parameter indices: 0 is the output gain, `1..=SLOTS` the slots, then the host clock.
const HOST_CLOCK: usize = automation::SLOTS + 1;
const PARAMS: usize = automation::SLOTS + 2;

/// A state load replaces this entire session, including the old command queue. Destruction
/// of the old session (graphs, queue storage and feedback Arc) is deferred, never on audio.
struct Session {
    engine: PatchEngine,
    rx: rtrb::Consumer<ToAudio>,
    feedback: Arc<Feedback>,
    epoch: u64,
    gain: f32,
    host_clock: bool,
    slot_values: automation::PerSlot<f32>,
    /// CCs and button note-ons, as MIDI bytes, for the control worker.
    cc: rtrb::Producer<[u8; 3]>,
    held_ccs: notes::HeldCcs,
    reports: rtrb::Producer<RuntimeReport>,
    bank: automation::Bank,
    /// The slots of `bank` with a target, so the audio thread need not count them.
    bound: usize,
    banks: rtrb::Consumer<automation::BankChange>,
}
impl Session {
    fn set_bank(&mut self, bank: automation::Bank) {
        self.bound = bank.iter().filter(|r| r.is_some()).count();
        self.bank = bank;
    }
}

struct Control {
    patch: kabl_core::PatchState,
    rejected: Option<kabl_core::PatchState>,
    editor: PatchEditor,
    view: UiState,
    delivery: Delivery,
    handle: Handle,
    /// This instance's code modules and their settings: never shared with another instance
    /// of the plugin in the same process.
    scope: kabl_modules::code::CodeScope,
    rate: f32,
    tx: rtrb::Producer<Owned<Session>>,
    epoch: u64,
    cc: rtrb::Consumer<[u8; 3]>,
    reports: rtrb::Consumer<RuntimeReport>,
    lanes: automation::Lanes,
    /// The "Exposed to DAW" setting.
    expose: automation::Expose,
    /// "Free hidden slots" was asked for and waits for its confirmation.
    free_asked: bool,
    /// Slots that took a target since the bank was last published: the audio thread starts
    /// them from their target's document value.
    fresh: automation::Mask,
    banks: rtrb::Producer<automation::BankChange>,
    bank_dirty: bool,
    published_bank: automation::Bank,
    /// The editor's key strip into the audio path (`notes`).
    ui_notes: rtrb::Producer<kabl_engine::keyboard::KeyEvent>,
    // Last: all queued Owned values and Handles must drop before collector storage.
    collector: CollectorGuard,
}

struct CollectorGuard(Option<Collector>);
impl CollectorGuard {
    fn collect(&mut self) {
        self.0.as_mut().unwrap().collect();
    }
    fn cleanup(&mut self) -> bool {
        let Some(mut collector) = self.0.take() else {
            return true;
        };
        collector.collect();
        match collector.try_cleanup() {
            Ok(()) => true,
            Err(collector) => {
                self.0 = Some(collector);
                false
            }
        }
    }
}
impl Drop for CollectorGuard {
    fn drop(&mut self) {
        if !self.cleanup() {
            eprintln!("kabl: collector still has outstanding ownership at shutdown");
        }
    }
}

impl Control {
    /// Only a successfully prepared document becomes persistent sound state. Metadata-only
    /// edits also pass through sync; a failed document never becomes accepted on the next tick.
    fn receive_reports(&mut self, now: f64, sample_clock: u64) {
        self.view.inspect.audio = true;
        self.view.inspect.rebuilt(
            self.delivery.generation,
            self.delivery.compile_error.clone(),
            self.editor.state(),
            now,
        );
        for _ in 0..256 {
            let Ok(report) = self.reports.pop() else {
                break;
            };
            match report {
                RuntimeReport::Clock(id, running, pos) => {
                    kabl_ui::cues::clock_report(&mut self.view, id, running, pos);
                }
                RuntimeReport::Seq(id, step, bank, queued) => {
                    self.view.seq_steps.insert(id, step);
                    self.view.seq_banks.insert(id, (bank, queued));
                }
                RuntimeReport::Delay(id, lock, ms) => {
                    self.view.delay_status.insert(id, (lock, ms));
                }
                RuntimeReport::Lfo(id, sync) => {
                    self.view.lfo_status.insert(id, sync);
                }
                RuntimeReport::Morph(t, value, to, progress) => {
                    let kabl_engine::runtime::RuntimeTarget::Param {
                        id,
                        kind: "macro",
                        index,
                    } = t
                    else {
                        continue;
                    };
                    let live = kabl_ui::MacroLive {
                        value,
                        to,
                        progress,
                    };
                    self.view
                        .macro_live
                        .insert((id, index as u8), (live, std::time::Instant::now()));
                }
                RuntimeReport::Probe(report) => {
                    let age =
                        sample_clock.saturating_sub(report.end_sample) as f64 / self.rate as f64;
                    self.view.inspect.accept(report, now, age);
                }
                RuntimeReport::Faces(report) => self.view.live.accept(&report, now),
            }
        }
    }
    fn clear_reports(&mut self) {
        self.view.clock_running.clear();
        self.view.seq_steps.clear();
        self.view.seq_banks.clear();
        self.view.delay_status.clear();
        self.view.lfo_status.clear();
        self.view.macro_live.clear();
        self.view.live.taps.clear();
        self.view.inspect.reset_audio_session(0.0);
    }
    fn pump(&mut self) -> bool {
        if self.view.loaded {
            // A browser document owns new queues too. Old bank/base updates must never
            // cross into reused module identities, even when audio was paused.
            if self.tx.slots() == 0 {
                self.view.last_message = Some("State queue full; previous sound retained".into());
                return false;
            }
            // A song the editor's browser opened brings its own scope.
            // Installed only once the session is published: a failed prepare keeps the
            // previous sound's scope.
            let scope = (self.view.open_scope.clone()).unwrap_or_else(|| self.scope.clone());
            let prepared = prepare(
                self.editor.state(),
                self.rate,
                &self.handle,
                self.epoch,
                1.0,
                &scope,
            );
            let (mut session, delivery, cc, reports, banks) = match prepared {
                Ok(prepared) => prepared,
                Err(error) => {
                    self.view.last_message = Some(error);
                    return false;
                }
            };
            if self.view.load_stopped {
                for (&id, module) in &self.editor.state().modules {
                    if module.kind == "clock" {
                        session
                            .engine
                            .transport(id, kabl_modules::builtins::Transport::Stop);
                    }
                }
            }
            self.tx.push(session).expect("checked state queue capacity");
            self.scope = scope;
            self.view.open_scope = None;
            self.delivery = delivery;
            self.cc = cc;
            self.reports = reports;
            self.banks = banks;
            self.published_bank = automation::per_slot(|_| None);
            for lane in self.lanes.iter_mut() {
                lane.retired |= lane.target.is_some();
                lane.target = None;
            }
            self.patch = self.editor.state().clone();
            self.fresh = automation::Mask::default();
            self.fill_with(|_| true);
            self.bank_dirty = true;
            self.editor.take_dirty();
            self.rejected = None;
            self.clear_reports();
            self.view.loaded = false;
            self.view.broken_notice = Default::default();
            self.view.load_stopped = false;
            self.view.launches.clear();
            self.view.transport.clear();
            self.view.takeover.clear();
            self.view.button_rearm = true;
            self.view.learn = None;
            // Neither the selection nor the keyboard's part is saved: a loaded document starts
            // on the default part.
            self.view.selected_module = None;
            self.view.keys_part = None;
            return true;
        }
        let changed = self.patch != *self.editor.state();
        if changed && self.rejected.as_ref() != Some(self.editor.state()) {
            if let Err(error) = sound_state::validate_patch_in(self.editor.state(), &self.scope) {
                self.rejected = Some(self.editor.state().clone());
                self.editor.take_dirty();
                self.view.last_message = Some(error);
                self.delivery.flush();
                return false;
            }
            // Standalone deliberately permits existing runtime controls after a failed graph.
            // Plugin recall requires the entire candidate to compile before accepting it.
            if self.rejected.is_some() {
                if let Err(error) = self.delivery.check(self.editor.state()) {
                    self.rejected = Some(self.editor.state().clone());
                    self.editor.take_dirty();
                    self.view.last_message = Some(error);
                    self.delivery.flush();
                    return false;
                }
            }
            self.editor.mark_dirty();
        } else if changed {
            self.editor.take_dirty();
            self.delivery.flush();
            return false;
        }
        let out = kabl_ui::control::deliver(&mut self.editor, &mut self.view, &mut self.delivery);
        if out == kabl_ui::control::Outcome::Failed {
            self.rejected = Some(self.editor.state().clone());
            return false;
        }
        if changed {
            let previous = std::mem::replace(&mut self.patch, self.editor.state().clone());
            automation::retire_missing(&self.patch, &self.scope, &mut self.lanes);
            // Modules added by this edit bring new targets, and so do controls it moved into
            // an exposed category (a pinned advanced control).
            let expose = self.expose;
            let scope = self.scope.clone();
            self.fill_with(|t| {
                previous
                    .modules
                    .get(&t.module)
                    .is_none_or(|m| m.kind != t.kind)
                    || !expose.shows(automation::category_in(&previous, &scope, t))
            });
            self.bank_dirty = true;
            self.rejected = None;
        }
        self.publish_bank();
        changed
    }

    /// Sends the audio thread the slots whose target changed, all in one commit.
    fn publish_bank(&mut self) {
        if !self.bank_dirty {
            return;
        }
        let next = automation::bank_in(&self.patch, &self.scope, &self.lanes, &self.expose);
        let changes =
            automation::bank_changes(&self.patch, &self.published_bank, &next, self.fresh);
        if let Ok(chunk) = self.banks.write_chunk_uninit(changes.len()) {
            chunk.fill_from_iter(changes);
            self.bank_dirty = false;
            self.published_bank = next;
            self.fresh = automation::Mask::default();
        }
    }

    /// Puts the exposed targets `keep` accepts on never-used slots (`automation::fill`).
    fn fill_with(&mut self, keep: impl Fn(&automation::Target) -> bool) {
        let filled = automation::fill(
            &self.patch,
            &self.scope,
            &mut self.lanes,
            &self.expose,
            keep,
        );
        for &slot in &filled {
            self.fresh.set(slot);
        }
        self.bank_dirty |= !filled.is_empty();
    }
    /// Exposed targets with no slot, so the host does not see them.
    #[cfg(test)]
    fn unexposed(&self) -> Vec<automation::Target> {
        automation::unexposed(&self.patch, &self.scope, &self.lanes, &self.expose)
    }
    /// The inspected control and why the host does not see it, for the editor's hint
    /// (`UiState::not_exposed`); `None` when it is exposed or nothing is inspected.
    fn not_exposed(&self) -> Option<((u64, String), &'static str)> {
        let (module, param) = self.view.inspected.clone()?;
        let why = automation::why_unexposed_in(
            &self.patch,
            &self.scope,
            &self.lanes,
            &self.expose,
            module,
            &param,
        )?;
        Some(((module, param), why.reason()))
    }

    /// Turns one category of "Exposed to DAW" on or off. Bound slots keep their numbers: off
    /// hides them, on shows them again, and only targets with no slot take new ones.
    fn set_exposed(&mut self, category: automation::Category, on: bool) {
        let flag = match category {
            automation::Category::Pinned => &mut self.expose.pinned,
            automation::Category::Face => &mut self.expose.face,
            automation::Category::Advanced => &mut self.expose.advanced,
            automation::Category::Sequencer => &mut self.expose.sequencer,
        };
        if *flag == on {
            return;
        }
        *flag = on;
        self.bank_dirty = true;
        if on {
            let patch = self.patch.clone();
            let scope = self.scope.clone();
            self.fill_with(|t| automation::category_in(&patch, &scope, t) == category);
        }
    }

    /// "Free hidden slots", first step: only asks. Nothing changes until `confirm_free`.
    fn ask_free(&mut self) {
        self.free_asked = true;
    }
    fn cancel_free(&mut self) {
        self.free_asked = false;
    }
    /// Frees the hidden slots when that was asked for, and gives the targets waiting for a
    /// slot the freed ones. Returns how many slots were freed.
    fn confirm_free(&mut self) -> usize {
        if !std::mem::take(&mut self.free_asked) {
            return 0;
        }
        let freed =
            automation::free_hidden(&self.patch, &self.scope, &mut self.lanes, &self.expose);
        self.fill_with(|_| true);
        freed
    }
}

/// The code scope for a state being loaded. A plugin has no dialog at this point (the host
/// restores a project, often with no editor open), so the one-time Open/Cancel of the app
/// cannot be asked: code the user has already refused in the app (a remembered Cancel) opens as
/// stand-ins, and everything else runs in the same sandbox the app uses (no files, no network,
/// budgeted time). Kinds nothing provides become stand-ins, so a project always opens.
fn open_code(
    code: Option<&kabl_core::embedded::Embedded>,
    patch: &kabl_core::PatchState,
    trust: &std::collections::BTreeMap<String, bool>,
) -> kabl_modules::code::CodeScope {
    use kabl_standalone::code_load;
    let scope = match code {
        Some(code) => {
            let refused = kabl_ui::code_notice::gate(&kabl_ui::code_notice::entries(code), trust)
                == kabl_ui::code_notice::Gate::Refuse;
            if refused {
                code_load::decline(code, patch)
            } else {
                code_load::register(code, patch)
            }
        }
        None => kabl_modules::code::CodeScope::new(),
    };
    let mut scope = code_load::stand_in_missing_in(patch, &scope);
    // A kind the state brings no code for but that is installed in the process (a state saved
    // before it embedded code): pin the version registered now, so another instance
    // registering a different version later cannot change this one's sound or its next save.
    for m in patch.modules.values() {
        if scope.key(&m.kind).is_none() {
            if let Some((version, wasm)) = kabl_modules::code::host::blob_for(&m.kind) {
                if let Ok(r) = kabl_modules::code::host::register_blob_as(&wasm, &m.kind, version) {
                    scope = scope.with(&m.kind, r.key);
                }
            }
        }
    }
    scope
}

/// [`prepare_keyed`] for a document new to the view: the keyboard plays its default part.
fn prepare(
    patch: &kabl_core::PatchState,
    rate: f32,
    handle: &Handle,
    epoch: u64,
    gain: f32,
    scope: &kabl_modules::code::CodeScope,
) -> Result<PreparedSession, String> {
    prepare_keyed(patch, rate, handle, epoch, gain, scope, None)
}

/// Builds the session for `patch` with the keyboard on `keys` while that part may take it.
fn prepare_keyed(
    patch: &kabl_core::PatchState,
    rate: f32,
    handle: &Handle,
    epoch: u64,
    gain: f32,
    scope: &kabl_modules::code::CodeScope,
    keys: Option<kabl_core::ModuleId>,
) -> Result<PreparedSession, String> {
    sound_state::validate_patch_in(patch, scope)?;
    let (tx, rx) = rtrb::RingBuffer::new(kabl_ui::control::QUEUE);
    let feedback = Arc::new(Feedback::default());
    let mut delivery = Delivery::new(
        Some(tx),
        handle.clone(),
        feedback.clone(),
        rate,
        VOICES,
        Some(patch),
    );
    delivery.scope = Some(scope.clone());
    // The state keeps its Sound references; the engine plays their expansion, which the
    // delivery then holds as sent, so the first `deliver` does not compile it again.
    let mut engine = delivery.adopt(patch, keys, |playing| {
        PatchEngine::new_scoped(handle, playing, rate, VOICES, scope).map_err(|e| e.to_string())
    })?;
    engine.reset();
    let (cc_tx, cc_rx) = rtrb::RingBuffer::new(256);
    let (reports_tx, reports_rx) = rtrb::RingBuffer::new(256);
    // Room for two complete banks of changes.
    let (banks_tx, banks_rx) = rtrb::RingBuffer::new(2 * automation::SLOTS);
    Ok((
        Owned::new(
            handle,
            Session {
                engine,
                rx,
                feedback,
                epoch,
                gain,
                host_clock: false,
                slot_values: automation::per_slot(|_| 0.0),
                cc: cc_tx,
                held_ccs: notes::HeldCcs::new(),
                reports: reports_tx,
                bank: automation::per_slot(|_| None),
                bound: 0,
                banks: banks_rx,
            },
        ),
        delivery,
        cc_rx,
        reports_rx,
        banks_tx,
    ))
}

struct Shared {
    control: Mutex<Control>,
    params: Arc<InstrumentParams>,
    /// Published after the complete transaction (queue, document, parameter) is ready.
    committed: Arc<AtomicU64>,
    native_epoch: AtomicU64,
    recalled: [AtomicU32; PARAMS],
    stop: AtomicBool,
    host: AtomicU64,
    dirty: AtomicBool,
    audio_clock: AtomicU64,
    tail_samples: AtomicU64,
    host_frames: AtomicU32,
    midi_overflow: AtomicBool,
    /// Host note-ons that press buttons instead of playing (`take_midi`), kept in step with
    /// the patch and a pending learn by the control worker.
    note_buttons: kabl_ui::perform::NoteButtons,
    /// Set by the UI when the editor's notes must all end (window closed, sound loaded): the
    /// audio thread drops what is still queued from the strip and ends its notes
    /// (`notes::reset`), so nothing waits for a free ring or a reopened window.
    ui_notes_reset: AtomicBool,
    event_drops: AtomicU64,
    gestures: automation::AtomicMask,
    gesture_values: [AtomicU32; automation::SLOTS],
    flushed_values: [AtomicU32; automation::SLOTS],
    value_notify: automation::AtomicMask,
    flushed_modulation: [AtomicU32; automation::SLOTS],
    modulation_notify: automation::AtomicMask,
    cc_notify: automation::AtomicMask,
    cc_epochs: [AtomicU64; automation::SLOTS],
    cc_values: [AtomicU32; automation::SLOTS],
    start_reset: AtomicBool,
    /// The host's transport is playing (published by `process`, read by the editor): a Sounds
    /// preview is silent then.
    host_playing: AtomicBool,
    slot_names: automation::SlotNames,
}

impl Shared {
    /// Copies the lanes and the host's values into the view (`automation::lesson_lanes`). The
    /// editor does this every frame.
    fn copy_lanes(&self, c: &mut Control) {
        c.view.automation = automation::lesson_lanes(&c.lanes, |i| self.native_value(i + 1, false));
    }
    fn gesture(&self, slot: usize, value: f32) {
        self.gesture_values[slot].store(value.to_bits(), Ordering::Relaxed);
        self.gestures.set(slot, Ordering::Release);
    }
    fn native_ptr(&self, index: usize) -> nice_plug::prelude::ParamPtr {
        match index {
            0 => self.params.gain.as_ptr(),
            HOST_CLOCK => self.params.host_clock.as_ptr(),
            i => self.params.slots[i - 1].value.as_ptr(),
        }
    }
    // Main/editor observations use the complete recalled publication until the serialized
    // callback has updated every native cache. State load never writes those caches.
    fn native_value(&self, index: usize, modulated: bool) -> f32 {
        let epoch = self.committed.load(Ordering::SeqCst);
        if epoch != self.native_epoch.load(Ordering::Acquire) {
            return f32::from_bits(self.recalled[index].load(Ordering::Acquire));
        }
        unsafe {
            if modulated {
                self.native_ptr(index).modulated_normalized_value()
            } else {
                self.native_ptr(index).unmodulated_normalized_value()
            }
        }
    }
    // Called only under serialized CLAP callback ownership. One snapshot attempt, no retry.
    fn apply_recall(&self) {
        let epoch = self.committed.load(Ordering::SeqCst);
        if !epoch.is_multiple_of(2) || epoch == self.native_epoch.load(Ordering::Acquire) {
            return;
        }
        let values: [f32; PARAMS] =
            std::array::from_fn(|i| f32::from_bits(self.recalled[i].load(Ordering::Acquire)));
        if self.committed.load(Ordering::SeqCst) != epoch {
            return;
        }
        for (i, value) in values.into_iter().enumerate() {
            unsafe {
                self.native_ptr(i)._internal_modulate_value(0.0);
                self.native_ptr(i)._internal_set_normalized_value(value);
            }
        }
        self.native_epoch.store(epoch, Ordering::Release);
    }
    #[cfg(test)]
    fn snapshot(&self) -> SoundState {
        self.snapshot_of(&self.control.lock().unwrap())
    }

    /// The state of the document `c` holds.
    fn snapshot_of(&self, c: &Control) -> SoundState {
        SoundState {
            // 5: stereo ports (`in`, `out`); older builds do not know them.
            version: 5,
            patch: c.patch.clone(),
            output_gain: self.native_value(0, false),
            lanes: c.lanes.clone(),
            slot_values: automation::per_slot(|i| self.native_value(i + 1, false)),
            expose: Some(c.expose),
            host_clock: self.native_value(HOST_CLOCK, false) >= 0.5,
            code: None,
        }
    }

    /// [`Shared::snapshot`] for saving: also carries the code of the custom modules the patch
    /// uses and their current settings, asked of the running graph (bounded wait; an engine that
    /// is not running leaves the last known settings).
    fn snapshot_for_save(&self) -> (SoundState, kabl_modules::code::CodeScope) {
        // The patch and its scope come from one critical section: a browser open committing in
        // between would otherwise pair the old graph with the new song's code.
        let (mut state, scope) = {
            let c = self.control.lock().unwrap();
            (self.snapshot_of(&c), c.scope.clone())
        };
        let code = kabl_standalone::code_load::embedded_for(
            &state.patch,
            &scope,
            std::time::Duration::from_millis(100),
        );
        if !code.is_empty() {
            state.version = 6;
            state.code = Some(sound_state::encode_code(&code));
        }
        (state, scope)
    }

    /// Main-thread CLAP state load. All validation, compilation and queue checks precede
    /// mutation. Session publication is the single audible transaction boundary.
    fn load(&self, mut state: SoundState) -> Result<(), String> {
        // Nothing is registered for a state that is refused for a reason unrelated to its code.
        state.validate_envelope()?;
        let code = state.embedded()?;
        let mut c = self.control.lock().unwrap();
        if c.tx.slots() == 0 {
            return Err("State queue full; previous sound retained".into());
        }
        let epoch = c.epoch + 1;
        // This song's own code scope. Blobs are registered by content, so a failed load below
        // leaves the previous sound, and its scope, untouched.
        let trust = c
            .view
            .library
            .as_ref()
            .map(|l| l.prefs.code_trust.clone())
            .unwrap_or_default();
        let scope = open_code(code.as_ref(), &state.patch, &trust);
        // A lane on a param this state's own code does not have (a stand-in, or a blob that
        // changed) is dropped and its slot stays retired, as for a missing module: a project
        // always opens, and its code is registered by now.
        automation::retire_missing(&state.patch, &scope, &mut state.lanes);
        // Against this state's own code, not whatever the process has registered.
        state.validate_in(&scope)?;
        let (mut session, delivery, cc, reports, banks) = prepare(
            &state.patch,
            c.rate,
            &c.handle,
            epoch,
            state.output_gain,
            &scope,
        )?;
        for note in scope.take_notes() {
            c.view.last_message = Some(note);
        }
        // A state from before "Exposed to DAW" loads with the bindings it had, every lane
        // playing, and every other slot empty. Its unbound slots stay out of reach of new
        // targets: a host envelope on one must not start driving a target.
        let expose = state
            .expose
            .unwrap_or_else(|| automation::Expose::covering(&state.patch, &scope, &state.lanes));
        if state.expose.is_none() {
            for lane in state.lanes.iter_mut().take(automation::LEGACY_SLOTS) {
                lane.retired |= lane.target.is_none();
            }
        }
        let published_bank = automation::bank_in(&state.patch, &scope, &state.lanes, &expose);
        session.set_bank(published_bank.clone());
        session.host_clock = state.host_clock;
        session.slot_values = state.slot_values.clone();
        let editor = PatchEditor::seed_from(&state.patch);
        c.tx.push(session)
            .map_err(|_| "State queue full".to_string())?;
        self.committed.store(epoch * 2 - 1, Ordering::SeqCst);
        c.delivery = delivery;
        c.cc = cc;
        c.reports = reports;
        c.banks = banks;
        c.lanes = state.lanes;
        c.expose = expose;
        c.free_asked = false;
        c.fresh = automation::Mask::default();
        c.bank_dirty = false;
        c.published_bank = published_bank;
        c.clear_reports();
        c.patch = state.patch;
        c.scope = scope;
        c.editor = editor;
        c.rejected = None;
        // The host may read parameter info right after the load (the state bridge rescans).
        self.slot_names
            .sync_all_in(&c.patch, &c.scope, &c.lanes, &c.expose);
        // Keep library and view preferences; discard commands, keys and CC pickup.
        c.view.loaded = false;
        c.view.broken_notice = Default::default();
        c.view.load_stopped = false;
        c.view.launches.clear();
        c.view.transport.clear();
        c.view.takeover.clear();
        c.view.button_rearm = true;
        c.view.learn = None;
        c.view.doc = None;
        // Neither the selection nor the keyboard's part is saved: the default part plays.
        c.view.selected_module = None;
        c.view.keys_part = None;
        // The new session starts silent: the strip forgets what it held.
        notes::reset(&mut c.view, &self.ui_notes_reset);
        c.epoch = epoch;
        self.tail_samples
            .store(tail::samples(&c.patch, c.rate), Ordering::Relaxed);
        self.recalled[0].store(state.output_gain.to_bits(), Ordering::Relaxed);
        for (i, value) in state.slot_values.iter().enumerate() {
            self.recalled[i + 1].store(value.to_bits(), Ordering::Relaxed);
        }
        self.recalled[HOST_CLOCK]
            .store((state.host_clock as u8 as f32).to_bits(), Ordering::Relaxed);
        for (i, value) in state.slot_values.iter().enumerate() {
            self.gesture_values[i].store(value.to_bits(), Ordering::Relaxed);
            self.flushed_values[i].store(value.to_bits(), Ordering::Relaxed);
            self.flushed_modulation[i].store(0, Ordering::Relaxed);
        }
        self.value_notify.clear_all(Ordering::Release);
        self.gestures.clear_all(Ordering::Release);
        self.modulation_notify.clear_all(Ordering::Release);
        self.cc_notify.clear_all(Ordering::Release);
        self.committed.store(epoch * 2, Ordering::SeqCst);
        Ok(())
    }
}

pub struct RackApp {
    shared: Arc<Shared>,
    gui: Option<GuiContext>,
    active_gestures: [bool; automation::SLOTS],
}
impl NiceEguiApp for RackApp {
    fn build(
        &mut self,
        _ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        self.gui = Some(gui);
        Ok(())
    }
    fn editor_closed(&mut self) {
        // A note held on the strip ends with the window.
        if let Ok(mut c) = self.shared.control.lock() {
            notes::reset(&mut c.view, &self.shared.ui_notes_reset);
        }
        if let Some(gui) = &self.gui {
            for (i, active) in self.active_gestures.iter_mut().enumerate() {
                if *active {
                    gui.param_setter()
                        .end_set_parameter(&self.shared.params.slots[i].value);
                    *active = false;
                }
            }
        }
        self.gui = None;
    }
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut nice_plug_egui::Frame) {
        let old = {
            let _control = self.shared.control.lock().unwrap();
            self.shared.native_value(0, false)
        };
        let mut gain = old;
        ui.horizontal(|ui| {
            ui.label("kabl");
            ui.add(egui::Slider::new(&mut gain, 0.0..=1.0).text("Output gain"));
        });
        if gain != old {
            if let Some(gui) = &self.gui {
                let setter = gui.param_setter();
                setter.begin_set_parameter(&self.shared.params.gain);
                setter.set_parameter(&self.shared.params.gain, gain);
                setter.end_set_parameter(&self.shared.params.gain);
            }
        }
        let mut c = self.shared.control.lock().unwrap();
        if c.view.library.is_none() {
            c.view.library = Some(kabl_ui::browser::open_library());
        }
        let before: [Option<f32>; automation::SLOTS] = std::array::from_fn(|i| {
            c.lanes[i]
                .target
                .as_ref()
                .map(|t| automation::normalized_in(c.editor.state(), &c.scope, t))
        });
        c.view.host_clock = self.shared.native_value(HOST_CLOCK, false) >= 0.5;
        let candidates = automation::candidates_in(c.editor.state(), &c.scope);
        ui.horizontal(|ui| {
            let old = self.shared.native_value(HOST_CLOCK, false) >= 0.5;
            let mut host = old;
            ui.checkbox(&mut host, "Host clock (off = Free)");
            if host != old {
                if let Some(gui) = &self.gui {
                    let setter = gui.param_setter();
                    setter.begin_set_parameter(&self.shared.params.host_clock);
                    setter.set_parameter(&self.shared.params.host_clock, host);
                    setter.end_set_parameter(&self.shared.params.host_clock);
                }
            }
            ui.menu_button("Automation slots", |ui| {
                ui.set_min_width(420.0);
                let hidden =
                    automation::hidden_in(c.editor.state(), &c.scope, &c.lanes, &c.expose);
                // The slots that have or had a target, then the first never-used one.
                let first_free = c
                    .lanes
                    .iter()
                    .position(|l| *l == automation::Lane::default());
                egui::ScrollArea::vertical()
                    .max_height(470.0)
                    .show(ui, |ui| {
                        for i in 0..automation::SLOTS {
                            if c.lanes[i] == automation::Lane::default() && Some(i) != first_free {
                                continue;
                            }
                            let old_target = c.lanes[i].target.clone();
                            let label = old_target.as_ref().map_or_else(
                                || {
                                    if c.lanes[i].retired {
                                        "Unassigned (deleted)".into()
                                    } else {
                                        "Unassigned".into()
                                    }
                                },
                                |t| {
                                    let note = if hidden.has(i) { " (hidden)" } else { "" };
                                    let named =
                                        kabl_ui::daw_name::name(c.editor.state(), t.module, &t.param)
                                            .map_or(String::new(), |n| format!(" “{n}”"));
                                    format!("{} · {}{named}{note}", kabl_ui::names::rack_title(c.editor.state(), t.module), t.param)
                                },
                            );
                            ui.horizontal(|ui| {
                                ui.label(format!("Slot {}", i + 1));
                                egui::ComboBox::from_id_salt(("host_slot", i))
                                    .selected_text(label)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut c.lanes[i].target,
                                            None,
                                            "Unassigned",
                                        );
                                        for target in &candidates {
                                            if !c.expose.shows(automation::category_in(
                                                c.editor.state(),
                                                &c.scope,
                                                target,
                                            )) || c.lanes.iter().enumerate().any(|(j, l)| {
                                                j != i && l.target.as_ref() == Some(target)
                                            }) {
                                                continue;
                                            }
                                            let text = format!(
                                                "{} · {}",
                                                kabl_ui::names::rack_title(
                                                    c.editor.state(),
                                                    target.module
                                                ),
                                                target.param
                                            );
                                            ui.selectable_value(
                                                &mut c.lanes[i].target,
                                                Some(target.clone()),
                                                text,
                                            );
                                        }
                                    });
                            });
                            if c.lanes[i].target.is_some() {
                                let mut value = self.shared.native_value(i + 1, false);
                                let response = ui.add(
                                    egui::Slider::new(&mut value, 0.0..=1.0).text("Host value"),
                                );
                                if let Some(gui) = &self.gui {
                                    let setter = gui.param_setter();
                                    if response.drag_started() {
                                        self.active_gestures[i] = true;
                                        setter.begin_set_parameter(
                                            &self.shared.params.slots[i].value,
                                        );
                                    }
                                    if response.changed() {
                                        if !response.dragged() {
                                            setter.begin_set_parameter(
                                                &self.shared.params.slots[i].value,
                                            );
                                        }
                                        setter.set_parameter(
                                            &self.shared.params.slots[i].value,
                                            value,
                                        );
                                        self.shared.gesture(i, value);
                                        if !response.dragged() {
                                            setter.end_set_parameter(
                                                &self.shared.params.slots[i].value,
                                            );
                                        }
                                    }
                                    if response.drag_stopped() {
                                        self.active_gestures[i] = false;
                                        setter
                                            .end_set_parameter(&self.shared.params.slots[i].value);
                                    }
                                }
                            }
                            if c.lanes[i].target != old_target {
                                // Unassigned by hand: no new target takes the slot by itself.
                                c.lanes[i].retired = c.lanes[i].target.is_none();
                                if c.lanes[i].target.is_some() {
                                    c.fresh.set(i);
                                }
                                c.bank_dirty = true;
                                self.shared.dirty.store(true, Ordering::Release);
                                state_bridge::request_main(&self.shared);
                                if let Some(target) = &c.lanes[i].target {
                                    let value =
                                        automation::normalized_in(c.editor.state(), &c.scope, target);
                                    if let Some(gui) = &self.gui {
                                        let setter = gui.param_setter();
                                        setter.begin_set_parameter(
                                            &self.shared.params.slots[i].value,
                                        );
                                        setter.set_parameter(
                                            &self.shared.params.slots[i].value,
                                            value,
                                        );
                                        setter
                                            .end_set_parameter(&self.shared.params.slots[i].value);
                                        self.shared.gesture(i, value);
                                    }
                                }
                            }
                        }
                    });
            });
            let exposed = ui.menu_button("Exposed to DAW", |ui| {
                ui.set_min_width(340.0);
                for (category, label) in [
                    (automation::Category::Pinned, "Pinned controls and macros"),
                    (automation::Category::Face, "Module face controls"),
                    (automation::Category::Advanced, "Advanced controls"),
                    (automation::Category::Sequencer, "Sequencer and cue controls"),
                ] {
                    let mut on = c.expose.shows(category);
                    if ui.checkbox(&mut on, label).changed() {
                        c.set_exposed(category, on);
                        self.shared.dirty.store(true, Ordering::Release);
                        state_bridge::request_main(&self.shared);
                    }
                }
                ui.label("A category turned off hides its slots from the host. They keep their numbers and come back when it is turned on.");
                let freeable = automation::freeable(&c.patch, &c.scope, &c.lanes, &c.expose);
                if freeable > 0 {
                    ui.label(format!(
                        "Freeing hidden slots gives {freeable} controls of these categories a slot."
                    ));
                }
                ui.separator();
                if c.free_asked {
                    ui.label("Freeing hidden slots lets other controls take them. Automation the host recorded on those slots will then move different controls. This cannot be undone.");
                    ui.horizontal(|ui| {
                        if ui.button("Free hidden slots").clicked() {
                            c.confirm_free();
                            self.shared.dirty.store(true, Ordering::Release);
                            state_bridge::request_main(&self.shared);
                        }
                        if ui.button("Cancel").clicked() {
                            c.cancel_free();
                        }
                    });
                } else if ui.button("Free hidden slots…").clicked() {
                    c.ask_free();
                }
            });
            // The hint on an unexposed control asked for this setting last frame.
            if std::mem::take(&mut c.view.open_exposed) {
                egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&exposed.response));
                ui.ctx().request_repaint();
            }
        });
        self.shared.copy_lanes(&mut c);
        c.view.not_exposed = c.not_exposed();
        let Control {
            editor,
            view,
            ui_notes,
            ..
        } = &mut *c;
        kabl_ui::show(editor, view, ui);
        notes::send(ui_notes, view);
        // Keys kabl uses stay with kabl, the rest go only to the host. On Linux the window keeps
        // every key: X11 has no way to hand one on to the host.
        if cfg!(any(windows, target_os = "macos")) {
            let owner = kabl_ui::keys::Owner::of(view, ui.ctx());
            frame.set_key_owner(move |key, modifiers| owner.keeps(key, modifiers));
        }
        for (i, previous) in before.iter().enumerate() {
            let after = c.lanes[i]
                .target
                .as_ref()
                .map(|t| automation::normalized_in(c.editor.state(), &c.scope, t));
            if after != *previous {
                if let (Some(value), Some(gui)) = (after, &self.gui) {
                    let setter = gui.param_setter();
                    if !self.active_gestures[i] {
                        setter.begin_set_parameter(&self.shared.params.slots[i].value);
                        self.active_gestures[i] = true;
                    }
                    setter.set_parameter(&self.shared.params.slots[i].value, value);
                    self.shared.gesture(i, value);
                }
            }
            if self.active_gestures[i] && !ui.input(|input| input.pointer.any_down()) {
                if let Some(gui) = &self.gui {
                    gui.param_setter()
                        .end_set_parameter(&self.shared.params.slots[i].value);
                }
                self.active_gestures[i] = false;
            }
        }
        // Delivery/compile/retry and collection run on the control worker, also when closed.
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
    }
}

pub struct Instrument {
    shared: Arc<Shared>,
    loads: rtrb::Consumer<Owned<Session>>,
    midi: rtrb::Consumer<(u32, [u8; 3])>,
    /// The editor's key strip (`notes`), merged with the host's MIDI.
    ui_notes: rtrb::Consumer<kabl_engine::keyboard::KeyEvent>,
    events: rtrb::Consumer<(u32, schedule::Event)>,
    schedule: schedule::Schedule,
    /// The UI's and the host's latest slot values, read for the slots set in the masks
    /// `live_params` and `live_flush` return.
    gesture_values: automation::PerSlot<f32>,
    flushed_values: automation::PerSlot<f32>,
    raw_position: Option<(schedule::Position, usize)>,
    pending: Option<Owned<Session>>,
    session: Option<Owned<Session>>,
    timeline: Timeline,
    /// The host's audio input (the optional second input port), queued for `audio.in`.
    input_tx: rtrb::Producer<[f32; 2]>,
    input_rx: rtrb::Consumer<[f32; 2]>,
    rate: f32,
    worker: Option<JoinHandle<()>>,
    editor_state: Arc<EguiState>,
    repaint: RepaintNotifier,
    /// The Sounds preview's audio half, mixed on top of the rack (`mix_preview`). Made on
    /// `activate` with its UI half, which goes to the editor's browser.
    preview: Option<kabl_ui::sound_preview::Voice>,
}
impl Default for Instrument {
    fn default() -> Self {
        let patch = kabl_standalone::default_patch();
        let expose = automation::Expose::default();
        let scope = kabl_modules::code::CodeScope::new();
        let mut lanes = automation::per_slot(|_| automation::Lane::default());
        let filled = automation::fill(&patch, &scope, &mut lanes, &expose, |_| true);
        let mut fresh = automation::Mask::default();
        for &slot in &filled {
            fresh.set(slot);
        }
        let initial_values = automation::per_slot(|i| {
            lanes[i]
                .target
                .as_ref()
                .map_or(0.0, |t| automation::normalized_in(&patch, &scope, t))
        });
        // The host may read parameter info right after init: the slots it may automate must
        // show from the start, not once the control worker first runs.
        let slot_names = automation::SlotNames::new(&patch, &scope, &lanes, &expose);
        let collector = Collector::new();
        let handle = collector.handle();
        let (_, delivery, cc, reports, banks) =
            prepare(&patch, 48000.0, &handle, 0, 1.0, &scope).expect("factory patch");
        let (tx, loads) = rtrb::RingBuffer::new(2);
        let (midi_tx, midi) = rtrb::RingBuffer::new(1024);
        let (ui_notes_tx, ui_notes) = notes::ring();
        let shared = Arc::new(Shared {
            control: Mutex::new(Control {
                editor: PatchEditor::seed_from(&patch),
                view: {
                    let mut v = UiState::default();
                    v.use_user_prefs();
                    v
                },
                patch,
                rejected: None,
                delivery,
                collector: CollectorGuard(Some(collector)),
                handle,
                scope,
                rate: 48000.0,
                tx,
                epoch: 0,
                cc,
                reports,
                lanes,
                expose,
                free_asked: false,
                fresh,
                banks,
                bank_dirty: true,
                published_bank: automation::per_slot(|_| None),
                ui_notes: ui_notes_tx,
            }),
            params: Arc::new(InstrumentParams {
                gain: FloatParam::new(
                    "Output gain",
                    1.0,
                    FloatRange::Linear { min: 0.0, max: 1.0 },
                ),
                slots: (0..automation::SLOTS)
                    .map(|i| SlotParam {
                        value: FloatParam::new(
                            format!("Slot {}", i + 1),
                            initial_values[i],
                            FloatRange::Linear { min: 0.0, max: 1.0 },
                        ),
                    })
                    .collect(),
                host_clock: BoolParam::new("Host clock", false),
            }),
            committed: Arc::new(AtomicU64::new(0)),
            native_epoch: AtomicU64::new(0),
            recalled: std::array::from_fn(|i| {
                AtomicU32::new(match i {
                    0 => 1.0_f32.to_bits(),
                    HOST_CLOCK => 0,
                    i => initial_values[i - 1].to_bits(),
                })
            }),
            stop: AtomicBool::new(false),
            host: AtomicU64::new(0),
            dirty: AtomicBool::new(false),
            audio_clock: AtomicU64::new(0),
            host_frames: AtomicU32::new(0),
            midi_overflow: AtomicBool::new(false),
            note_buttons: Default::default(),
            ui_notes_reset: AtomicBool::new(false),
            event_drops: AtomicU64::new(0),
            gestures: Default::default(),
            gesture_values: std::array::from_fn(|i| AtomicU32::new(initial_values[i].to_bits())),
            flushed_values: std::array::from_fn(|i| AtomicU32::new(initial_values[i].to_bits())),
            value_notify: Default::default(),
            flushed_modulation: std::array::from_fn(|_| AtomicU32::new(0)),
            modulation_notify: Default::default(),
            cc_notify: Default::default(),
            cc_epochs: std::array::from_fn(|_| AtomicU64::new(0)),
            cc_values: std::array::from_fn(|i| AtomicU32::new(initial_values[i].to_bits())),
            start_reset: AtomicBool::new(false),
            host_playing: AtomicBool::new(false),
            slot_names,
            tail_samples: AtomicU64::new(tail::samples(&kabl_standalone::default_patch(), 48000.0)),
        });
        let (event_tx, events) = rtrb::RingBuffer::new(4096);
        state_bridge::capture(&shared, midi_tx, event_tx);
        let worker_shared = shared.clone();
        let worker = std::thread::Builder::new()
            .name("kabl-plugin-control".into())
            .spawn(move || {
                let start = std::time::Instant::now();
                let mut last_tap = None;
                while !worker_shared.stop.load(Ordering::Acquire) {
                    {
                        let mut c = worker_shared.control.lock().unwrap();
                        let dropped = worker_shared.event_drops.swap(0, Ordering::Relaxed);
                        if dropped > 0 {
                            c.view.last_message =
                                Some(format!("Host event limit: {dropped} events dropped"));
                        }
                        let before: [Option<f32>; automation::SLOTS] = std::array::from_fn(|i| {
                            c.lanes[i]
                                .target
                                .as_ref()
                                .map(|t| automation::normalized_in(c.editor.state(), &c.scope, t))
                        });
                        c.view.host_clock = worker_shared.native_value(HOST_CLOCK, false) >= 0.5;
                        c.view.host_playing = worker_shared.host_playing.load(Ordering::Relaxed);
                        c.apply_midi(
                            &worker_shared.note_buttons,
                            &mut last_tap,
                            start.elapsed().as_secs_f64(),
                        );
                        c.receive_reports(
                            start.elapsed().as_secs_f64(),
                            worker_shared.audio_clock.load(Ordering::Relaxed),
                        );
                        if c.pump() {
                            worker_shared
                                .tail_samples
                                .store(tail::samples(&c.patch, c.rate), Ordering::Relaxed);
                            worker_shared.dirty.store(true, Ordering::Release);
                            state_bridge::request_main(&worker_shared);
                        }
                        // After `pump`, so slots it gave a target tell the host their value.
                        for (i, previous) in before.iter().enumerate() {
                            let after = c.lanes[i]
                                .target
                                .as_ref()
                                .map(|t| automation::normalized_in(c.editor.state(), &c.scope, t));
                            if after != *previous {
                                if let Some(value) = after {
                                    worker_shared.gesture(i, value);
                                    worker_shared.cc_values[i]
                                        .store(value.to_bits(), Ordering::Release);
                                    worker_shared.cc_epochs[i]
                                        .store(c.epoch * 2, Ordering::Release);
                                    worker_shared.cc_notify.set(i, Ordering::Release);
                                }
                            }
                        }
                        if worker_shared
                            .slot_names
                            .sync_all_in(&c.patch, &c.scope, &c.lanes, &c.expose)
                        {
                            state_bridge::request_main(&worker_shared);
                        }
                        c.collector.collect();
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            })
            .expect("plugin control worker");
        let (input_tx, input_rx) = rtrb::RingBuffer::new(16384);
        Self {
            shared,
            loads,
            midi,
            ui_notes,
            events,
            schedule: schedule::Schedule::new(&initial_values),
            gesture_values: automation::per_slot(|_| 0.0),
            flushed_values: automation::per_slot(|_| 0.0),
            raw_position: None,
            pending: None,
            session: None,
            timeline: Timeline::new(),
            input_tx,
            input_rx,
            rate: 48000.0,
            worker: Some(worker),
            editor_state: EguiState::from_size(LogicalSize::new(1180.0, 680.0), 1.0),
            repaint: RepaintNotifier::new(),
            preview: None,
        }
    }
}

impl Instrument {
    /// Bounded loads. An unpublished session waits without changing graph or gain.
    fn accept_loads(&mut self) {
        for _ in 0..2 {
            if self.pending.is_none() {
                self.pending = self.loads.pop().ok();
            }
            let ready = self.pending.as_ref().is_some_and(|s| {
                self.shared.committed.load(Ordering::SeqCst) >= s.epoch * 2
                    && self
                        .shared
                        .committed
                        .load(Ordering::SeqCst)
                        .is_multiple_of(2)
            });
            if !ready {
                break;
            }
            self.session = self.pending.take();
            self.timeline.reset();
            self.raw_position = None;
            if let Some(session) = &self.session {
                self.schedule = schedule::Schedule::new(&session.slot_values);
            }
        }
    }
    fn live_params(&mut self) -> automation::Mask {
        let gestures = self.shared.gestures.take(Ordering::Acquire);
        let Some(session) = &mut self.session else {
            return automation::Mask::default();
        };
        let expected = session.epoch * 2;
        if self.shared.committed.load(Ordering::SeqCst) == expected
            && self.shared.native_epoch.load(Ordering::Acquire) == expected
        {
            let mode = self.shared.native_value(HOST_CLOCK, false) >= 0.5;
            for i in gestures.ones() {
                self.gesture_values[i] =
                    f32::from_bits(self.shared.gesture_values[i].load(Ordering::Acquire));
            }
            if self.shared.committed.load(Ordering::SeqCst) == expected
                && self.shared.native_epoch.load(Ordering::Acquire) == expected
            {
                session.host_clock = mode;
                return gestures;
            }
        }
        self.shared.gestures.or(gestures, Ordering::Release);
        automation::Mask::default()
    }
    fn live_flush(&mut self, modulation: bool) -> automation::Mask {
        let (notify, source) = if modulation {
            (
                &self.shared.modulation_notify,
                &self.shared.flushed_modulation,
            )
        } else {
            (&self.shared.value_notify, &self.shared.flushed_values)
        };
        let mask = notify.take(Ordering::Acquire);
        let expected = self.session.as_ref().map(|s| s.epoch * 2);
        let epoch = self.shared.committed.load(Ordering::SeqCst);
        for i in mask.ones() {
            self.flushed_values[i] = f32::from_bits(source[i].load(Ordering::Acquire));
        }
        if expected == Some(epoch) && self.shared.committed.load(Ordering::SeqCst) == epoch {
            return mask;
        }
        notify.or(mask, Ordering::Release);
        automation::Mask::default()
    }
    /// The Sounds preview, on top of the rendered rack (no allocation). While the host's
    /// transport plays it is silent and a clip still sounding ends: the host's music is the
    /// only thing on the track. A host that gives no transport counts as stopped.
    fn mix_preview(&mut self, left: &mut [f32], right: &mut [f32]) {
        let playing = self
            .raw_position
            .is_some_and(|(position, _)| position.playing);
        self.shared.host_playing.store(playing, Ordering::Relaxed);
        let Some(voice) = self.preview.as_mut() else {
            return;
        };
        voice.poll();
        if playing {
            voice.silence();
        } else {
            for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                let (a, b) = voice.frame();
                *l += a;
                *r += b;
            }
        }
        voice.report();
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some(s) = &mut self.session else {
            left.fill(0.0);
            right.fill(0.0);
            return;
        };
        let s: &mut Session = s;
        // A state transaction in flight must not apply its new parameter to the old graph.
        let epoch = self.shared.committed.load(Ordering::SeqCst);
        if epoch == s.epoch * 2 && self.shared.native_epoch.load(Ordering::Acquire) == epoch {
            let gain = self.shared.params.gain.value();
            if self.shared.committed.load(Ordering::SeqCst) == epoch {
                s.gain = gain;
            }
        }
        // At most two banks of changes are queued: bounded by the slots that changed.
        while let Ok(change) = s.banks.pop() {
            let slot = change.slot as usize;
            let was = usize::from(s.bank[slot].is_some());
            automation::apply_change(&mut s.engine, &mut s.bank, &change);
            s.bound = s.bound + usize::from(change.next.is_some()) - was;
            self.schedule.assign(slot, change.value);
        }
        // Lane removal restores old bases first; later document edits/graphs retain their
        // normal FIFO precedence. Mapped overlays are reapplied after document delivery.
        s.engine
            .drain(&mut s.rx, kabl_ui::control::QUEUE, &s.feedback);
        self.schedule.mode(s.host_clock);
        let schedule = &mut self.schedule;
        let bank = &s.bank;
        let rate = self.rate;
        let input = &mut self.input_rx;
        self.timeline
            .render(&mut s.engine, left, right, |engine, start| {
                let (mut il, mut ir) = (
                    [0.0; kabl_engine::graph::BLOCK],
                    [0.0; kabl_engine::graph::BLOCK],
                );
                kabl_standalone::input::take_block(input, &mut il, &mut ir);
                engine.set_audio_in(&il, &ir);
                schedule.block(engine, start, bank, rate);
            });
        self.shared
            .audio_clock
            .store(s.engine.rendered_samples(), Ordering::Relaxed);
        let reports = &mut s.reports;
        s.engine.clocks(|id, running, pos| {
            let _ = reports.push(RuntimeReport::Clock(id, running, pos));
        });
        s.engine.seqs(|id, step, bank, queued| {
            let _ = reports.push(RuntimeReport::Seq(id, step, bank, queued));
        });
        s.engine.delays(|id, lock, ms| {
            let _ = reports.push(RuntimeReport::Delay(id, lock, ms));
        });
        s.engine.lfos(|id, sync| {
            let _ = reports.push(RuntimeReport::Lfo(id, sync));
        });
        s.engine.param_morphs(|t, value, to, progress| {
            let _ = reports.push(RuntimeReport::Morph(t, value, to, progress));
        });
        if let Some(report) = s.engine.take_probe_report() {
            let _ = reports.push(RuntimeReport::Probe(report));
        }
        if let Some(report) = s.engine.take_face_report() {
            let _ = reports.push(RuntimeReport::Faces(report));
        }
        for (l, r) in left.iter_mut().zip(right) {
            *l *= s.gain;
            *r *= s.gain;
        }
    }
}
impl Plugin for Instrument {
    const NAME: &'static str = "kabl";
    const VENDOR: &'static str = "stcksmsh";
    const URL: &'static str = "https://github.com/stcksmsh/kabl";
    const EMAIL: &'static str = "kabl@example.invalid";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        aux_input_ports: &[new_nonzero_u32(2)],
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    type Editor = EguiEditor<RackApp>;
    type SysExMessage = ();
    type BackgroundTask = ();
    fn params(&self) -> Arc<dyn Params> {
        self.shared.params.clone()
    }
    fn editor(&mut self, _executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        create_egui_editor(
            self.editor_state.clone(),
            self.repaint.clone(),
            EguiNiceSettings::new(),
            RackApp {
                shared: self.shared.clone(),
                gui: None,
                active_gestures: [false; automation::SLOTS],
            },
        )
    }
    fn activate(
        &mut self,
        _layout: &AudioIOLayout,
        config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        if !config.sample_rate.is_finite() || !(1000.0..=768000.0).contains(&config.sample_rate) {
            return false;
        }
        // Code-module budgets follow the host's rate; calibration runs off this thread.
        kabl_modules::code::host::device_changed(
            config.sample_rate,
            kabl_engine::graph::BLOCK as u32,
        );
        let mut c = self.shared.control.lock().unwrap();
        let epoch = c.epoch;
        let gain = self.shared.native_value(0, false);
        let Ok((mut session, delivery, cc, reports, banks)) = prepare_keyed(
            &c.patch,
            config.sample_rate,
            &c.handle,
            epoch,
            gain,
            &c.scope,
            // The same document: the keyboard stays on the part it played.
            c.view.keys_part,
        ) else {
            return false;
        };
        let published_bank = automation::bank_in(&c.patch, &c.scope, &c.lanes, &c.expose);
        session.set_bank(published_bank.clone());
        session.host_clock = self.shared.native_value(HOST_CLOCK, false) >= 0.5;
        session.slot_values = automation::per_slot(|i| self.shared.native_value(i + 1, false));
        c.banks = banks;
        c.bank_dirty = false;
        c.fresh = automation::Mask::default();
        c.published_bank = published_bank;
        c.rate = config.sample_rate;
        self.shared
            .tail_samples
            .store(tail::samples(&c.patch, c.rate), Ordering::Relaxed);
        self.rate = config.sample_rate;
        c.view.sample_rate = c.rate;
        // The Sounds preview plays through this instance's own output.
        let (player, voice) = kabl_ui::sound_preview::channel(c.handle.clone());
        c.view.browser.clips.attach(Some(player));
        self.preview = Some(voice);
        c.delivery = delivery;
        // The same document: CCs the control thread has not applied yet still count.
        while let Ok(bytes) = c.cc.pop() {
            let _ = session.cc.push(bytes);
        }
        c.cc = cc;
        c.reports = reports;
        c.clear_reports();
        self.session = Some(session);
        self.pending = None;
        while let Ok(s) = self.loads.pop() {
            drop(s);
        }
        c.collector.collect();
        self.timeline.reset();
        self.schedule = schedule::Schedule::new(&std::array::from_fn(|i| {
            self.shared.native_value(i + 1, false)
        }));
        self.raw_position = None;
        true
    }
    fn reset(&mut self) {
        self.shared.apply_recall();
        // The framework calls reset on every start_processing, including restarts during
        // REAPER's render pre-roll. Transport, not a thread restart, defines a Host epoch.
        // Dedicated CLAP reset still always clears DSP and transient ownership.
        if self.shared.start_reset.load(Ordering::Relaxed)
            && self.session.as_ref().is_some_and(|s| s.host_clock)
            && self
                .raw_position
                .is_some_and(|(position, _)| position.playing)
        {
            return;
        }
        self.accept_loads();
        if let Some(s) = &mut self.session {
            let s: &mut Session = s;
            s.engine
                .drain(&mut s.rx, kabl_ui::control::QUEUE, &s.feedback);
            s.engine.reset();
        }
        self.timeline.reset();
        for _ in 0..1024 {
            if self.midi.pop().is_err() {
                break;
            }
        }
        self.schedule.clear_time();
        self.raw_position = None;
        for _ in 0..4096 {
            if self.events.pop().is_err() {
                break;
            }
        }
        self.shared.midi_overflow.store(false, Ordering::Relaxed);
        while self.input_rx.pop().is_ok() {}
    }
    fn process(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // Flush subnormals to zero for this call; the host thread's state is restored on return.
        let _ftz = kabl_engine::ftz::FtzGuard::new();
        self.accept_loads();
        // Raw CLAP MIDI bypasses the framework's unbounded VecDeque. The outer callback
        // gives full host-buffer offsets; Timeline retains them across automation subblocks.
        let frames = self.shared.host_frames.load(Ordering::Relaxed) as usize;
        let gestures = self.live_params();
        let host_clock = self.session.as_ref().is_some_and(|s| s.host_clock);
        let mut raw_values = automation::Mask::default();
        let mut raw_modulation = automation::Mask::default();
        for _ in 0..4096 {
            let Ok((offset, event)) = self.events.pop() else {
                break;
            };
            if offset == 0 {
                if let schedule::Event::Value {
                    slot, modulation, ..
                } = event
                {
                    if modulation {
                        raw_modulation.set(slot);
                    } else {
                        raw_values.set(slot);
                    }
                }
                if let schedule::Event::Position(position) = event {
                    if host_clock && position.playing {
                        let discontinuity =
                            self.raw_position.is_none_or(|(previous, previous_frames)| {
                                !previous.playing
                                    || ((position.seconds - previous.seconds) * self.rate as f64
                                        - previous_frames as f64)
                                        .abs()
                                        > 2.0
                            });
                        if discontinuity {
                            if let Some(session) = &mut self.session {
                                session.engine.reset();
                            }
                            self.timeline.reset();
                            self.schedule.clear_time();
                        }
                    }
                    self.raw_position = Some((position, frames));
                }
            }
            self.schedule
                .push(self.timeline.now() + offset as u64, event);
        }
        for (modulation, raw) in [(false, raw_values), (true, raw_modulation)] {
            for i in self.live_flush(modulation).and_not(raw).ones() {
                self.schedule.push(
                    self.timeline.now(),
                    schedule::Event::Value {
                        slot: i,
                        value: self.flushed_values[i],
                        modulation,
                    },
                );
            }
        }
        for i in gestures.ones() {
            self.schedule.push(
                self.timeline.now(),
                schedule::Event::Value {
                    slot: i,
                    value: self.gesture_values[i],
                    modulation: false,
                },
            );
        }
        self.take_midi(frames);
        // Only bounded parameter events reach the wrapper. No native-note dialect advertised.
        while context.next_event().is_some() {}
        let dropped_before = self.schedule.dropped;
        // The host's input (a sidechain pin) for `audio.in`: a host that connects nothing
        // delivers silence, and one without the port delivers no buffer at all.
        if let Some(input) = aux.inputs.first_mut() {
            let input = input.as_slice();
            if let Some(l) = input.first() {
                let r = input.get(1).unwrap_or(l);
                for (&a, &b) in l.iter().zip(r.iter()) {
                    let _ = self.input_tx.push([a, b]);
                }
            }
        }
        let channels = buffer.as_slice();
        if channels.len() >= 2 {
            let (left, right) = channels.split_at_mut(1);
            self.render(left[0], right[0]);
            self.mix_preview(left[0], right[0]);
        }
        self.shared
            .event_drops
            .fetch_add(self.schedule.dropped - dropped_before, Ordering::Relaxed);
        // Host lanes may open a silent route or extend a release/effect beyond document bases.
        // A mapped instrument stays active; legacy unassigned projects keep finite-tail logic.
        if self.session.as_ref().is_some_and(|s| s.bound > 0) {
            return ProcessStatus::KeepAlive;
        }
        match self.shared.tail_samples.load(Ordering::Relaxed) {
            samples if samples >= u32::MAX as u64 => ProcessStatus::KeepAlive,
            samples => ProcessStatus::Tail(samples as u32),
        }
    }
    fn deactivate(&mut self) {
        self.session = None;
        self.preview = None;
        self.shared
            .control
            .lock()
            .unwrap()
            .view
            .browser
            .clips
            .attach(None);
        self.pending = None;
        while let Ok(s) = self.loads.pop() {
            drop(s);
        }
        self.shared.control.lock().unwrap().collector.collect();
        self.timeline.reset();
    }
}
impl Drop for Instrument {
    fn drop(&mut self) {
        self.session = None;
        self.pending = None;
        while let Ok(s) = self.loads.pop() {
            drop(s);
        }
        self.shared.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let mut c = self
            .shared
            .control
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        c.delivery = Delivery::new(
            None,
            c.handle.clone(),
            Arc::new(Feedback::default()),
            c.rate,
            VOICES,
            None,
        );
        c.collector.collect();
    }
}
#[cfg(test)]
fn midi_event(event: NoteEvent<()>) -> Option<MidiEvent> {
    let bytes = match event {
        NoteEvent::NoteOn {
            channel,
            note,
            velocity,
            ..
        } if channel < 16 && note < 128 => [
            0x90 | channel,
            note,
            (velocity * 127.0).round().clamp(0.0, 127.0) as u8,
        ],
        NoteEvent::NoteOff { channel, note, .. } if channel < 16 && note < 128 => {
            [0x80 | channel, note, 0]
        }
        NoteEvent::MidiCC {
            channel, cc, value, ..
        } if channel < 16 && cc < 128 => [
            0xB0 | channel,
            cc,
            (value * 127.0).round().clamp(0.0, 127.0) as u8,
        ],
        NoteEvent::MidiPitchBend { channel, value, .. } if channel < 16 => {
            let bend = (value * 16383.0).round().clamp(0.0, 16383.0) as u16;
            [0xE0 | channel, (bend & 127) as u8, (bend >> 7) as u8]
        }
        _ => return None,
    };
    MidiEvent::parse(Source::Host, &bytes)
}
impl ClapPlugin for Instrument {
    fn strict_state_epoch(&self) -> Option<Arc<AtomicU64>> {
        Some(self.shared.committed.clone())
    }
    const CLAP_ID: &'static str = "dev.stcksmsh.kabl";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("kabl modular instrument");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::Instrument, ClapFeature::Stereo];
}

#[cfg(test)]
mod tests {
    use super::*;
    use assert_no_alloc::{assert_no_alloc, AllocDisabler};
    #[global_allocator]
    static ALLOC: AllocDisabler = AllocDisabler;

    pub(super) fn instrument() -> Instrument {
        let mut p = Instrument::default();
        p.shared.stop.store(true, Ordering::Release);
        p.worker.take().unwrap().join().unwrap();
        let mut c = p.shared.control.lock().unwrap();
        let (session, delivery, cc, reports, banks) =
            prepare(&c.patch, 48000.0, &c.handle, 0, 1.0, &c.scope).unwrap();
        c.banks = banks;
        c.delivery = delivery;
        c.cc = cc;
        c.reports = reports;
        c.clear_reports();
        p.session = Some(session);
        drop(c);
        p
    }
    /// A part on Afterglow and one on a preset with an unknown module kind, on a mixer.
    fn piece_with(preset: &str) -> kabl_core::PatchState {
        use kabl_core::{sound_ref::SoundRef, Op, PortRef};
        let mut p = kabl_core::PatchState::new();
        for (id, kind) in [(1, "sound"), (2, "sound"), (3, "mixer"), (4, "out")] {
            p.apply(&Op::AddModule {
                id,
                kind: kind.into(),
                pos: kabl_core::Vec2::default(),
            });
        }
        for (id, preset) in [(1, "factory:presets/afterglow"), (2, preset)] {
            p.apply(&Op::SetSound {
                id,
                value: Some(SoundRef {
                    preset: preset.into(),
                    hash: String::new(),
                    name: String::new(),
                }),
            });
        }
        for (id, to, port) in [(1, 3, "in1"), (2, 3, "in2"), (3, 4, "in")] {
            p.apply(&Op::Connect {
                id,
                from: PortRef::Module {
                    id,
                    port: "out".into(),
                },
                to: PortRef::Module {
                    id: to,
                    port: port.into(),
                },
            });
        }
        p
    }
    /// Loads the project, activates the plugin and holds a note; its output, left then right.
    fn activated(patch: kabl_core::PatchState) -> (Instrument, Vec<f32>) {
        struct Host;
        impl ActivateContext<Instrument> for Host {
            fn plugin_api(&self) -> PluginApi {
                PluginApi::Clap
            }
            fn execute(&self, _: ()) {}
            fn set_latency_samples(&self, _: u32) {}
            fn set_current_voice_capacity(&self, _: u32) {}
        }
        let mut p = instrument();
        let mut state = p.shared.snapshot();
        state.patch = patch;
        state.lanes = crate::automation::per_slot_serde::empty();
        let state = SoundState::decode(&serde_json::to_vec(&state).unwrap()).unwrap();
        p.shared.load(state).unwrap();
        let config = BufferConfig {
            sample_rate: 48000.0,
            min_buffer_size: None,
            max_buffer_size: 512,
            process_mode: ProcessMode::Realtime,
        };
        assert!(p.activate(&Instrument::AUDIO_IO_LAYOUTS[0], &config, &mut Host));
        let on = kabl_engine::keyboard::KeyEvent::On {
            note: 60,
            velocity: 100,
        };
        p.session.as_mut().unwrap().engine.key(on);
        let mut out = Vec::new();
        for _ in 0..300 {
            let (mut l, mut r) = (
                [0.0; kabl_engine::graph::BLOCK],
                [0.0; kabl_engine::graph::BLOCK],
            );
            p.shared.control.lock().unwrap().pump();
            p.render(&mut l, &mut r);
            out.extend(l);
            out.extend(r);
        }
        (p, out)
    }
    /// In a process of its own: the user library is read once, from `KABL_USER_DIR`.
    #[test]
    fn a_broken_preset_is_as_silent_as_a_missing_one() {
        const NAME: &str = "tests::a_broken_preset_is_as_silent_as_a_missing_one";
        if std::env::var_os("KABL_BROKEN_PRESET_CHILD").is_none() {
            let dir =
                std::env::temp_dir().join(format!("kabl-broken-preset-{}", std::process::id()));
            std::fs::create_dir_all(dir.join("sounds")).unwrap();
            let mut editor = PatchEditor::seed_from(&piece_with("user:none"));
            editor.add_module("no.such.kind", kabl_core::Vec2::default());
            for id in [1, 2] {
                editor.remove_module(id);
            }
            kabl_core::format::save_kabl(&dir.join("sounds/broken.kabl"), editor.log()).unwrap();
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME, "--nocapture"])
                .env("KABL_BROKEN_PRESET_CHILD", "1")
                .env("KABL_USER_DIR", &dir)
                .output()
                .unwrap();
            std::fs::remove_dir_all(&dir).unwrap();
            let text = String::from_utf8_lossy(&child.stdout);
            let errors = String::from_utf8_lossy(&child.stderr);
            assert!(child.status.success(), "{text}{errors}");
            assert!(text.contains("1 passed"), "{text}");
            return;
        }
        let (p, broken) = activated(piece_with("user:broken"));
        let c = p.shared.control.lock().unwrap();
        let error = &c.view.broken["user:broken"].error;
        assert!(error.contains("no.such.kind"), "{error}");
        assert_eq!(c.view.keys_part, Some(1));
        let (_, missing) = activated(piece_with("user:none"));
        assert!(broken.iter().any(|s| s.abs() > 0.01), "the good part plays");
        assert_eq!(broken, missing);
    }
    #[test]
    fn state_rejection_is_atomic_even_when_queue_is_full() {
        let mut p = instrument();
        for gain in [0.2, 0.4] {
            let mut state = p.shared.snapshot();
            state.output_gain = gain;
            state
                .patch
                .modules
                .get_mut(&3)
                .unwrap()
                .params
                .insert("cutoff_hz".into(), gain * 10000.0);
            p.shared.load(state).unwrap();
        }
        let original = serde_json::to_vec(&p.shared.snapshot()).unwrap();
        let mut state = p.shared.snapshot();
        state.output_gain = 0.9;
        assert!(p.shared.load(state).is_err());
        assert_eq!(serde_json::to_vec(&p.shared.snapshot()).unwrap(), original);
        p.accept_loads();
        let mut bad = p.shared.snapshot();
        bad.output_gain = 0.9;
        bad.patch.modules.get_mut(&2).unwrap().kind = "bad.module".into();
        assert!(p.shared.load(bad).is_err());
        assert_eq!(serde_json::to_vec(&p.shared.snapshot()).unwrap(), original);
        assert_eq!(p.session.as_ref().unwrap().gain, 0.4);
        let patch = p.shared.snapshot().patch;
        assert_eq!(p.shared.control.lock().unwrap().editor.state(), &patch);
    }
    #[test]
    fn edits_preserve_metadata_and_reject_invalid_documents_until_repaired() {
        let p = instrument();
        let mut c = p.shared.control.lock().unwrap();
        c.editor.set_label(2, "title", Some("Recall me".into()));
        assert!(c.pump());
        assert_eq!(c.patch.label(2, "title"), Some("Recall me"));
        let accepted = c.patch.clone();
        // Not `bad.module`: a test that loads a state with that kind registers a stand-in for
        // it, which a compile without the kind in its scope then accepts.
        let id = c
            .editor
            .add_module("bad.edit.module", kabl_core::Vec2::default());
        assert!(!c.pump());
        assert!(!c.pump());
        assert_eq!(c.patch, accepted);
        c.editor.set_param(2, "base_hz", 880.0);
        assert!(
            !c.pump(),
            "a knob edit must not accept the same failed topology"
        );
        assert_eq!(c.patch, accepted);
        c.editor.remove_module(id);
        c.editor.set_label(2, "title", Some("Repaired".into()));
        assert!(c.pump());
        assert_eq!(c.patch.label(2, "title"), Some("Repaired"));
        let accepted = c.patch.clone();
        for _ in 0..9 {
            c.editor.add_module("delay", kabl_core::Vec2::default());
        }
        assert!(!c.pump());
        assert!(!c.pump());
        assert_eq!(c.patch, accepted);
    }
    #[test]
    fn collector_storage_is_released_after_retired_values_and_handles() {
        let mut guard = CollectorGuard(Some(Collector::new()));
        let handle = guard.0.as_ref().unwrap().handle();
        let value = Owned::new(&handle, vec![1u8; 4096]);
        assert!(!guard.cleanup());
        drop(value);
        drop(handle);
        assert!(guard.cleanup());
        assert!(guard.0.is_none());
    }
    #[test]
    fn runtime_reports_update_closed_editor_and_are_cleared_on_load() {
        let mut p = instrument();
        let mut state = p.shared.snapshot();
        let mut editor = PatchEditor::seed_from(&state.patch);
        let clock = editor.add_module("clock", kabl_core::Vec2::default());
        state.patch = editor.state().clone();
        p.shared.load(state).unwrap();
        p.accept_loads();
        audio(&mut p, 256, false);
        {
            let mut c = p.shared.control.lock().unwrap();
            c.receive_reports(0.0, p.shared.audio_clock.load(Ordering::Relaxed));
            assert!(c.view.clock_running.contains_key(&clock));
            c.delivery
                .transport((clock, kabl_modules::builtins::Transport::Stop));
            c.delivery.flush();
        }
        audio(&mut p, 256, false);
        {
            let mut c = p.shared.control.lock().unwrap();
            c.receive_reports(0.01, p.shared.audio_clock.load(Ordering::Relaxed));
            assert!(!c.view.clock_running[&clock]);
        }
        let state = p.shared.snapshot();
        p.shared.load(state).unwrap();
        assert!(p
            .shared
            .control
            .lock()
            .unwrap()
            .view
            .clock_running
            .is_empty());
    }
    #[test]
    fn tail_covers_long_effects_and_keeps_ungated_racks_alive() {
        let patch = kabl_standalone::default_patch();
        assert!(tail::samples(&patch, 48000.0) < 8 * 48000);
        let mut editor = PatchEditor::seed_from(&patch);
        editor.add_module("reverb", kabl_core::Vec2::default());
        let mut long = editor.state().clone();
        long.modules
            .values_mut()
            .find(|m| m.kind == "reverb")
            .unwrap()
            .params
            .insert("decay_s".into(), 30.0);
        assert!(tail::samples(&long, 48000.0) > 120 * 48000);
        let mut latched = patch.clone();
        latched
            .modules
            .get_mut(&4)
            .unwrap()
            .params
            .insert("timing".into(), 1.0);
        latched
            .modules
            .get_mut(&4)
            .unwrap()
            .params
            .insert("release_ms".into(), 0.1);
        assert!(tail::samples(&latched, 48000.0) > 100 * 48000);
        let mut ungated = patch;
        ungated
            .modules
            .get_mut(&5)
            .unwrap()
            .params
            .insert("gain".into(), 1.0);
        assert_eq!(tail::samples(&ungated, 48000.0), u64::MAX);
        let mut modulation = kabl_standalone::default_patch();
        modulation.cables.retain(|_, c| c.to.module_id() != Some(6));
        modulation.cables.insert(
            100,
            kabl_core::CableState {
                from: kabl_core::PortRef::Module {
                    id: 5,
                    port: "out".into(),
                },
                to: kabl_core::PortRef::Param {
                    id: 2,
                    param: "base_hz".into(),
                },
                params: Default::default(),
                steps: vec![],
            },
        );
        modulation.cables.insert(
            101,
            kabl_core::CableState {
                from: kabl_core::PortRef::Module {
                    id: 2,
                    port: "out".into(),
                },
                to: kabl_core::PortRef::Module {
                    id: 6,
                    port: "in".into(),
                },
                params: Default::default(),
                steps: vec![],
            },
        );
        assert_eq!(tail::samples(&modulation, 48000.0), u64::MAX);
    }
    #[test]
    fn identity_overflow_is_rejected_before_state_mutation() {
        let p = instrument();
        let before = serde_json::to_vec(&p.shared.snapshot()).unwrap();
        let mut state = p.shared.snapshot();
        let module = state.patch.modules.remove(&2).unwrap();
        state.patch.modules.insert(u64::MAX, module);
        assert!(p.shared.load(state).is_err());
        assert_eq!(serde_json::to_vec(&p.shared.snapshot()).unwrap(), before);
    }
    #[test]
    fn state_decode_bounds_version_truncation_and_nonfinite() {
        let p = instrument();
        let bytes = serde_json::to_vec(&p.shared.snapshot()).unwrap();
        assert!(SoundState::decode(&bytes).is_ok());
        for data in [&b"invalid"[..], &bytes[..bytes.len() - 1], &[]] {
            assert!(SoundState::decode(data).is_err());
        }
        assert!(SoundState::decode(&vec![b' '; sound_state::MAX_STATE_BYTES + 1]).is_err());
        let mut state = p.shared.snapshot();
        state.version = 7;
        assert!(p.shared.load(state).is_err());
        let mut state = p.shared.snapshot();
        state
            .patch
            .modules
            .get_mut(&2)
            .unwrap()
            .params
            .insert("base_hz".into(), f32::INFINITY);
        assert!(p.shared.load(state).is_err());
    }
    /// A cable with a full pattern A, pattern B and morph (every slot, plus amount and bypass)
    /// is a valid project; one param more is not. A cap of 32 once rejected such a project on
    /// reload in a host.
    #[test]
    fn state_accepts_a_cable_with_every_functional_param() {
        let p = instrument();
        let cable = *p.shared.snapshot().patch.cables.keys().next().unwrap();
        let with = |n: usize| {
            let mut state = p.shared.snapshot();
            let params = &mut state.patch.cables.get_mut(&cable).unwrap().params;
            for slot in 0..kabl_cables::SLOTS {
                params.insert(kabl_cables::slot_name(slot), 0.5);
            }
            params.insert("amount".into(), 1.0);
            params.insert("bypass".into(), 0.0);
            let mut extra = 0;
            while params.len() < n {
                params.insert(format!("x{extra}"), 0.0);
                extra += 1;
            }
            state
        };
        let full = with(kabl_cables::MAX_CABLE_PARAMS);
        assert_eq!(
            full.patch.cables[&cable].params.len(),
            kabl_cables::MAX_CABLE_PARAMS
        );
        let bytes = serde_json::to_vec(&full).unwrap();
        assert!(SoundState::decode(&bytes).is_ok());
        assert!(p.shared.load(full).is_ok());
        let over = serde_json::to_vec(&with(kabl_cables::MAX_CABLE_PARAMS + 1)).unwrap();
        assert!(SoundState::decode(&over).is_err());
    }
    /// A project holding routes into cables' morphs and a host lane on the macro that drives
    /// them recalls exactly (the host automation of that lane is `scripts/host_routes.py`).
    #[test]
    fn state_carries_routes_into_cables_and_a_macro_lane() {
        let p = instrument();
        let mut state = p.shared.snapshot();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../patches/functional-cables/macro-morph");
        state.patch = kabl_core::load(&dir).unwrap().state().clone();
        let knob = *state
            .patch
            .modules
            .iter()
            .find(|(_, m)| m.kind == "macro")
            .unwrap()
            .0;
        state.lanes = automation::per_slot(|_| automation::Lane::default());
        state.lanes[0].target = Some(automation::Target {
            module: knob,
            kind: "macro".into(),
            param: "m1".into(),
        });
        let back = SoundState::decode(&serde_json::to_vec(&state).unwrap()).unwrap();
        assert_eq!(back.patch, state.patch);
        assert_eq!(back.lanes[0].target, state.lanes[0].target);
        assert!(back
            .patch
            .cables
            .values()
            .any(|c| matches!(c.to, kabl_core::PortRef::CableParam { .. })));
        assert!(p.shared.load(back).is_ok());
    }
    fn audio(p: &mut Instrument, frames: usize, note: bool) -> Vec<f32> {
        let mut left = vec![0.0; frames];
        let mut right = vec![0.0; frames];
        if note {
            p.timeline.push(
                17,
                frames,
                MidiEvent::parse(Source::Host, &[0x91, 60, 100]).unwrap(),
            );
        }
        assert_no_alloc(|| p.render(&mut left, &mut right));
        left
    }
    /// A stereo clip of `frames` frames at a constant 0.25, and the preview channel's UI half
    /// (the voice is installed in `p`).
    fn preview_for(
        p: &mut Instrument,
        frames: usize,
    ) -> (kabl_ui::sound_preview::Player, kabl_ui::sound_preview::Clip) {
        let handle = p.shared.control.lock().unwrap().handle.clone();
        let (player, voice) = kabl_ui::sound_preview::channel(handle);
        p.preview = Some(voice);
        let clip = kabl_ui::sound_preview::Clip {
            rate: 48000,
            samples: vec![0.25; frames * 2],
            wave: vec![1.0],
            gain_db: 0.0,
            bpm: None,
        };
        (player, clip)
    }
    #[test]
    fn the_sounds_preview_mixes_on_top_of_the_rack_without_allocating() {
        let mut p = instrument();
        let (mut player, clip) = preview_for(&mut p, 300);
        player.play(&clip).unwrap();
        // The rack is silent (no note): what comes out is the clip, then silence.
        let mut l = vec![0.0; 256];
        let mut r = vec![0.0; 256];
        p.render(&mut l, &mut r);
        assert_no_alloc(|| p.mix_preview(&mut l, &mut r));
        assert!(
            l.iter().chain(&r).all(|&s| s == 0.25),
            "the clip, first block"
        );
        let mut l = vec![0.0; 256];
        let mut r = vec![0.0; 256];
        p.render(&mut l, &mut r);
        assert_no_alloc(|| p.mix_preview(&mut l, &mut r));
        assert!(l[..44].iter().all(|&s| s == 0.25), "the rest of the clip");
        assert!(l[44..].iter().all(|&s| s == 0.0), "then silence");
        assert!(!p.shared.host_playing.load(Ordering::Relaxed));
    }
    #[test]
    fn the_sounds_preview_is_silent_and_ends_while_the_host_transport_plays() {
        let mut p = instrument();
        let (mut player, clip) = preview_for(&mut p, 4800);
        player.play(&clip).unwrap();
        p.raw_position = Some((
            schedule::Position {
                playing: true,
                ..Default::default()
            },
            256,
        ));
        let mut l = vec![0.0; 256];
        let mut r = vec![0.0; 256];
        p.render(&mut l, &mut r);
        assert_no_alloc(|| p.mix_preview(&mut l, &mut r));
        assert!(
            l.iter().chain(&r).all(|&s| s == 0.0),
            "the host's music only"
        );
        assert!(
            p.shared.host_playing.load(Ordering::Relaxed),
            "the editor is told"
        );
        // The transport stops: the clip that was cut does not come back.
        p.raw_position = Some((schedule::Position::default(), 256));
        let mut l = vec![0.0; 256];
        let mut r = vec![0.0; 256];
        p.render(&mut l, &mut r);
        assert_no_alloc(|| p.mix_preview(&mut l, &mut r));
        assert!(l.iter().all(|&s| s == 0.0), "ended, not paused");
        assert!(!p.shared.host_playing.load(Ordering::Relaxed));
        // A new request after the stop plays again.
        player.play(&clip).unwrap();
        let mut l = vec![0.0; 256];
        let mut r = vec![0.0; 256];
        p.render(&mut l, &mut r);
        assert_no_alloc(|| p.mix_preview(&mut l, &mut r));
        assert!(l.iter().all(|&s| s == 0.25));
    }
    #[test]
    fn reset_repeats_sound_clears_sustain_and_is_allocation_free() {
        let mut p = instrument();
        let first = audio(&mut p, 48000, true);
        p.timeline.push(
            0,
            256,
            MidiEvent::parse(Source::Host, &[0xB1, 64, 127]).unwrap(),
        );
        audio(&mut p, 256, false);
        assert_no_alloc(|| p.reset());
        assert_eq!(audio(&mut p, 48000, true), first);
        assert_no_alloc(|| p.reset());
        assert!(audio(&mut p, 48000, false).iter().all(|&s| s == 0.0));
    }
    #[test]
    fn state_load_replaces_old_commands_and_callback_ownership_without_allocations() {
        let mut p = instrument();
        p.shared.control.lock().unwrap().delivery.command(
            kabl_engine::patch_engine::Command::Preview {
                notes: [60, 64, 67, 0],
                count: 3,
                velocity: 100,
                blocks: 750,
            },
        );
        let state = p.shared.snapshot();
        p.shared.load(state).unwrap();
        assert_no_alloc(|| p.accept_loads());
        assert!(audio(&mut p, 48000, false).iter().all(|&s| s == 0.0));
        assert_no_alloc(|| p.reset());
    }
    #[test]
    fn host_midi_keeps_channel_source_bend_wheel_and_release() {
        for bytes in [
            [0x92, 60, 100],
            [0x82, 60, 0],
            [0xB2, 1, 127],
            [0xB2, 64, 127],
            [0xB2, 64, 0],
            [0xB2, 121, 0],
            [0xB2, 123, 0],
            [0xE2, 0, 64],
            [0xE2, 127, 127],
        ] {
            let expected = MidiEvent::parse(Source::Host, &bytes).unwrap();
            let event = match bytes[0] & 0xF0 {
                0x90 => NoteEvent::NoteOn {
                    timing: 63,
                    voice_id: None,
                    channel: 2,
                    note: bytes[1],
                    velocity: bytes[2] as f32 / 127.0,
                },
                0x80 => NoteEvent::NoteOff {
                    timing: 63,
                    voice_id: None,
                    channel: 2,
                    note: bytes[1],
                    velocity: 0.0,
                },
                0xB0 => NoteEvent::MidiCC {
                    timing: 63,
                    channel: 2,
                    cc: bytes[1],
                    value: bytes[2] as f32 / 127.0,
                },
                _ => NoteEvent::MidiPitchBend {
                    timing: 63,
                    channel: 2,
                    value: (bytes[1] as u16 + ((bytes[2] as u16) << 7)) as f32 / 16383.0,
                },
            };
            assert_eq!(midi_event(event), Some(expected));
        }
    }
}

#[cfg(test)]
mod code_tests;
#[cfg(test)]
mod daw_name_tests;
#[cfg(test)]
mod editor_tests;
#[cfg(test)]
mod expose_tests;
#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod lesson_tests;
#[cfg(test)]
mod sound_ref_tests;
