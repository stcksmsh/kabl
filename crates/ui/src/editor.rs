//! `PatchEditor`: the patch-editing logic behind the UI, deliberately kept free of any `egui`
//! type so it's testable without a display (this container has none — see the crate's module
//! doc). Every mutation goes through `kabl_core::PatchLog::append`, so undo/redo (brief section
//! 4.1/6) comes for free rather than being a UI-layer concern re-implemented on top.

use kabl_core::{CableId, ModuleId, Op, ParamTarget, PatchLog, PatchState, PortRef, Source, Vec2};
use kabl_modules::registry;

pub struct PatchEditor {
    log: PatchLog,
    next_module_id: ModuleId,
    next_cable_id: CableId,
    /// Bumped by every mutating call — the UI/audio host checks and clears this to know when a
    /// recompile+swap is due, rather than the editor reaching into `PatchEngine` itself (keeps
    /// this crate's core logic decoupled from the audio-engine wiring, same reasoning
    /// `VoiceAllocator` stayed decoupled from `CompiledPatch`).
    dirty: bool,
    /// Distinct for every editor this process builds (`instance()`).
    instance: u64,
}

/// A new editor's `instance`.
fn next_instance() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Default for PatchEditor {
    fn default() -> Self {
        Self::new()
    }
}

impl PatchEditor {
    pub fn new() -> Self {
        PatchEditor {
            log: PatchLog::new(),
            next_module_id: 1,
            next_cable_id: 1,
            dirty: false,
            instance: next_instance(),
        }
    }

    /// Seeds the editor from an existing patch (e.g. `kabl_standalone::default_patch()`) by
    /// replaying it as `AddModule`/`Connect` ops through the real log — so the starting patch is
    /// itself undoable back to empty, not a special-cased starting state the op log doesn't know
    /// about.
    pub fn seed_from(patch: &PatchState) -> Self {
        let mut editor = Self::new();
        for (&slot, t) in &patch.tables {
            editor.log.append(
                Op::SetTable {
                    slot,
                    value: Some(t.clone()),
                },
                0,
                Source::User,
            );
        }
        for (&id, m) in &patch.modules {
            editor.log.append(
                Op::AddModule {
                    id,
                    kind: m.kind.clone(),
                    pos: m.pos,
                },
                0,
                Source::User,
            );
            for (name, &value) in &m.params {
                editor.log.append(
                    Op::SetParam {
                        target: ParamTarget::Module {
                            id,
                            param: name.clone(),
                        },
                        value,
                    },
                    0,
                    Source::User,
                );
            }
            editor.next_module_id = editor.next_module_id.max(id + 1);
        }
        for (&id, c) in &patch.cables {
            editor.log.append(
                Op::Connect {
                    id,
                    from: c.from.clone(),
                    to: c.to.clone(),
                },
                0,
                Source::User,
            );
            for (name, &value) in &c.params {
                editor.log.append(
                    Op::SetParam {
                        target: ParamTarget::Cable {
                            id,
                            param: name.clone(),
                        },
                        value,
                    },
                    0,
                    Source::User,
                );
            }
            if !c.steps.is_empty() {
                editor.log.append(
                    Op::SetCablePattern {
                        id,
                        steps: c.steps.clone(),
                    },
                    0,
                    Source::User,
                );
            }
            editor.next_cable_id = editor.next_cable_id.max(id + 1);
        }
        for (&id, labels) in &patch.labels {
            for (key, text) in labels {
                editor.log.append(
                    Op::SetLabel {
                        id,
                        key: key.clone(),
                        text: Some(text.clone()),
                    },
                    0,
                    Source::User,
                );
            }
        }
        for (&id, r) in &patch.sounds {
            editor.log.append(
                Op::SetSound {
                    id,
                    value: Some(r.clone()),
                },
                0,
                Source::User,
            );
        }
        // Seed the complete ownership tree atomically: Undo must not orphan children.
        if !patch.composites.is_empty() {
            editor.log.append(
                Op::Group {
                    ops: patch
                        .composites
                        .iter()
                        .map(|(&id, c)| Op::SetComposite {
                            id,
                            value: Some(c.clone()),
                        })
                        .collect(),
                },
                0,
                Source::User,
            );
        }
        editor.dirty = false; // seeding isn't a user edit -- nothing needs a swap for it yet.
        editor
    }

    /// Wraps an already-built `PatchLog` (e.g. loaded from disk via `kabl_core::load`) directly,
    /// preserving its real history — unlike `seed_from`, which *replays* a bare `PatchState` as
    /// fresh ops (right for a hardcoded starting patch that never had real history to begin
    /// with, wrong for a file that already has genuine timestamps/sources worth keeping).
    pub fn from_log(log: PatchLog) -> Self {
        let next_module_id = log.state().modules.keys().max().copied().unwrap_or(0) + 1;
        let next_cable_id = log.state().cables.keys().max().copied().unwrap_or(0) + 1;
        PatchEditor {
            log,
            next_module_id,
            next_cable_id,
            dirty: false,
            instance: next_instance(),
        }
    }

    /// High-water marks include removed objects retained by Undo/Redo, not only live state.
    pub fn reserved_ids(&self) -> (ModuleId, CableId) {
        fn visit(op: &Op, module: &mut u64, cable: &mut u64) {
            match op {
                Op::AddModule { id, .. } | Op::RemoveModule { id } => {
                    *module = (*module).max(id.saturating_add(1))
                }
                Op::Connect { id, .. } | Op::Disconnect { id } => {
                    *cable = (*cable).max(id.saturating_add(1))
                }
                Op::Group { ops } => {
                    for op in ops {
                        visit(op, module, cable);
                    }
                }
                _ => {}
            }
        }
        let (mut module, mut cable) = (self.next_module_id, self.next_cable_id);
        for entry in self.log.all_entries() {
            visit(&entry.op, &mut module, &mut cable);
            visit(&entry.inverse, &mut module, &mut cable);
        }
        (module, cable)
    }

    /// Identifies this editor: opening another sound builds a new one, so view state tied to
    /// the old patch (an explanation) can tell it no longer applies. Undo keeps it.
    pub fn instance(&self) -> u64 {
        self.instance
    }

    /// The full op log — what `kabl_core::save` needs to persist real undo history, not just a
    /// snapshot of `state()`.
    pub fn log(&self) -> &PatchLog {
        &self.log
    }

    pub fn state(&self) -> &PatchState {
        self.log.state()
    }

    pub fn can_undo(&self) -> bool {
        self.log.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.log.can_redo()
    }

    /// True if the patch has changed in a way that affects audio since the last `take_dirty()`
    /// call. Layout-only edits (moves) never set it.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Explicitly flags the patch as needing a recompile+swap without going through one of the
    /// `Op`-appending mutators — for a caller that replaced `*self` wholesale (e.g. `*editor =
    /// PatchEditor::from_log(...)` after loading a file mid-session) and needs the audio host to
    /// notice, unlike the initial startup seed (`seed_from`/`from_log` both start clean on
    /// purpose, since their caller compiles the seeded patch directly rather than relying on
    /// `take_dirty()`).
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Clears and returns the dirty flag — the audio host calls this once per check, so a swap
    /// gets triggered exactly once per batch of edits rather than once per individual op.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// Every edit reaches the log here. One that removes a module or changes a composite is
    /// logged together with the prune of the face references it leaves dangling
    /// (`composite::prune`), as one undo step; `apply` itself never prunes, so each inverse
    /// restores exactly in any order.
    fn append(&mut self, op: Op) {
        fn touches(op: &Op) -> bool {
            match op {
                Op::RemoveModule { .. } | Op::SetComposite { .. } => true,
                Op::Group { ops } => ops.iter().any(touches),
                _ => false,
            }
        }
        let op = if touches(&op) {
            let mut after = self.log.state().clone();
            after.apply(&op);
            let pruned = kabl_core::composite::prune(&after);
            if pruned.is_empty() {
                op
            } else {
                Op::Group {
                    ops: std::iter::once(op).chain(pruned).collect(),
                }
            }
        } else {
            op
        };
        self.dirty |= affects_audio(&op);
        self.log.append(op, now_ms(), Source::User);
    }

    /// Embeds `table` in wavetable slot `slot` (1-8), or empties the slot. One undo step.
    pub fn set_table(&mut self, slot: u64, table: Option<kabl_core::Table>) {
        self.append(Op::SetTable { slot, value: table });
    }

    /// Imports .wav bytes into wavetable slot `slot` (1-8) as one undo step. Refuses, leaving
    /// the patch unchanged, a file that is not a usable wavetable or would push the saved
    /// patch past the size every host project and browser document is held to.
    pub fn import_table(&mut self, slot: u64, name: &str, wav: &[u8]) -> Result<(), String> {
        let wav = kabl_modules::wavetable::import_wav(wav).map_err(|e| e.to_string())?;
        self.put_table(slot, name, wav, true, None)
    }

    /// Embeds canonical table bytes in `slot`, refusing (patch unchanged) a table that would
    /// push the saved patch past the size limit. `first` starts an undo step; `false` rewrites
    /// the step the last call started, so a pen stroke is one step however often it commits.
    /// `bind` (with `first`) points that module's `user` param at the slot in the same step.
    pub fn put_table(
        &mut self,
        slot: u64,
        name: &str,
        wav: Vec<u8>,
        first: bool,
        bind: Option<ModuleId>,
    ) -> Result<(), String> {
        let table = kabl_core::Table {
            name: kabl_modules::wavetable::table_name(name),
            wav,
        };
        // A continuing write replaces a table of the same frame count a first write already
        // checked, so only the first pays for validating and sizing the whole patch.
        if first {
            let mut candidate = self.state().clone();
            candidate.tables.insert(slot, table.clone());
            kabl_core::composite::validate(&candidate)?;
            let size = serde_json::to_vec(&candidate)
                .map_err(|e| e.to_string())?
                .len();
            if size > 2 * 1024 * 1024 - 16 * 1024 {
                return Err("The sound would be too large to save with this table".into());
            }
        }
        let mut op = Op::SetTable {
            slot,
            value: Some(table),
        };
        if let (Some(id), true) = (bind, first) {
            op = Op::Group {
                ops: vec![
                    op,
                    Op::SetParam {
                        target: ParamTarget::Module {
                            id,
                            param: "user".into(),
                        },
                        value: slot as f32,
                    },
                ],
            };
        }
        self.dirty = true;
        if first {
            self.log.append_new(op, now_ms(), Source::User);
        } else {
            self.log.append_continuing(op, now_ms(), Source::User);
        }
        Ok(())
    }

    /// Adds a module of `kind` at `pos`. `kind` isn't validated against the registry here — an
    /// unknown kind produces a patch `compile()` will reject with `CompileError::UnknownKind`,
    /// exactly the same error path a corrupt saved file would hit; the editor doesn't need its
    /// own separate validation layer duplicating that.
    pub fn add_module(&mut self, kind: &str, pos: Vec2) -> ModuleId {
        self.next_module_id = self.reserved_ids().0;
        let id = self.next_module_id;
        self.next_module_id += 1;
        self.append(Op::AddModule {
            id,
            kind: kind.to_string(),
            pos,
        });
        id
    }

    /// Add in a scoped rack without temporarily creating an outside module. One Undo.
    pub fn add_module_in_scope(
        &mut self,
        kind: &str,
        pos: Vec2,
        scope: Option<kabl_core::CompositeId>,
    ) -> ModuleId {
        let Some(scope) = scope.filter(|id| self.state().composites.contains_key(id)) else {
            return self.add_module(kind, pos);
        };
        let id = self.reserved_ids().0;
        self.next_module_id = id + 1;
        let mut group = self.state().composites[&scope].clone();
        group.members.insert(id);
        self.append(Op::Group {
            ops: vec![
                Op::AddModule {
                    id,
                    kind: kind.into(),
                    pos,
                },
                Op::SetComposite {
                    id: scope,
                    value: Some(group),
                },
            ],
        });
        id
    }

    /// Removes a module with its cables, and the cue and launch settings that name it, as one
    /// undo step (undo restores those references with it).
    pub fn remove_module(&mut self, id: ModuleId) {
        if self.log.state().modules.contains_key(&id) {
            let mut ops = crate::cues::references_to(self.log.state(), id);
            if ops.is_empty() {
                self.append(Op::RemoveModule { id });
            } else {
                ops.push(Op::RemoveModule { id });
                self.append(Op::Group { ops });
            }
        }
    }

    pub fn move_module(&mut self, id: ModuleId, pos: Vec2) {
        if self.log.state().modules.contains_key(&id) {
            self.append(Op::MoveModule { id, pos });
        }
    }

    pub fn set_param(&mut self, id: ModuleId, param: &str, value: f32) {
        self.append(Op::SetParam {
            target: ParamTarget::Module {
                id,
                param: param.to_string(),
            },
            value,
        });
    }

    /// One frame of a drag gesture on `target`. `first` starts a new undo entry; later frames
    /// merge into it however slowly the hand moves, so the whole drag undoes as one step.
    pub fn set_param_gesture(&mut self, target: ParamTarget, value: f32, first: bool) {
        let op = Op::SetParam { target, value };
        self.dirty = true;
        if first {
            self.log.append_new(op, now_ms(), Source::User);
        } else {
            self.log.append_continuing(op, now_ms(), Source::User);
        }
    }

    /// Cancels the gesture whose first frame was the last edit: its value is reverted and no
    /// undo or redo entry remains.
    /// A hardware (MIDI CC) change: joins the running CC gesture group when `continuing`, so
    /// turns on several controls at once undo as one step.
    pub fn set_param_cc(&mut self, target: ParamTarget, value: f32, continuing: bool) {
        self.dirty = true;
        self.log.append_to_group(
            Op::SetParam { target, value },
            now_ms(),
            Source::Midi,
            continuing,
        );
    }

    /// A drag that edits several params at once (an envelope handle): all frames join one undo
    /// step. `continuing` is false only for the gesture's very first edit.
    pub fn set_param_group(&mut self, target: ParamTarget, value: f32, continuing: bool) {
        self.dirty = true;
        self.log.append_to_group(
            Op::SetParam { target, value },
            now_ms(),
            Source::User,
            continuing,
        );
    }

    pub fn cancel_gesture(&mut self) {
        if self.log.discard_last() {
            self.dirty = true;
        }
    }

    /// Adds a modulation route from output `from` to param `param` of module `to`. The route
    /// starts at the engine's default amount (+25 %), not bypassed. Knobs take any number of
    /// routes.
    pub fn connect_route(&mut self, from: PortRef, to: ModuleId, param: &str) -> CableId {
        self.connect(
            from,
            PortRef::Param {
                id: to,
                param: param.to_string(),
            },
        )
    }

    /// Adds a route from output `from` into parameter `param` (`prob`, `morph` or `glide_ms`) of
    /// cable `cable`, at the engine's default amount and not bypassed. It cannot close a loop:
    /// the new route has nothing routed into it. A missing cable, or a param a route cannot
    /// move, adds nothing.
    pub fn connect_cable_route(
        &mut self,
        from: PortRef,
        cable: CableId,
        param: &str,
    ) -> Option<CableId> {
        let target = self.log.state().cables.get(&cable)?;
        let depth =
            param == kabl_engine::compile::DEPTH && matches!(target.to, PortRef::Param { .. });
        if !depth && kabl_cables::mod_slot(param).is_none() {
            return None;
        }
        Some(self.connect(
            from,
            PortRef::CableParam {
                cable,
                param: param.to_string(),
            },
        ))
    }

    /// Sets a route's signed amount (fraction of knob travel, -1..1). `first` as in
    /// `set_param_gesture`; a single click-edit passes `true`.
    pub fn set_route_amount(&mut self, cable: CableId, amount: f32, first: bool) {
        self.set_param_gesture(
            ParamTarget::Cable {
                id: cable,
                param: "amount".into(),
            },
            amount.clamp(-1.0, 1.0),
            first,
        );
    }

    pub fn set_route_bypass(&mut self, cable: CableId, bypass: bool) {
        self.append(Op::SetParam {
            target: ParamTarget::Cable {
                id: cable,
                param: "bypass".into(),
            },
            value: if bypass { 1.0 } else { 0.0 },
        });
    }

    /// Connects `from` (an output port) to `to` (an input port). No port-type/direction
    /// validation here for the same reason `add_module`'s kind isn't validated — `compile()`
    /// already rejects a cable naming a nonexistent port (`CompileError::UnknownPort`), so the
    /// editor doesn't need a second copy of that check. The UI layer (`lib.rs`'s `show`) only
    /// ever offers ports of the right direction as click targets in the first place, so this
    /// path is normally never exercised with a bad port outside of a test.
    ///
    /// A jack input holds one cable: connecting into an occupied jack replaces the old cable,
    /// and the replacement undoes as one step. Param destinations (routes) accumulate.
    pub fn connect(&mut self, from: PortRef, to: PortRef) -> CableId {
        self.next_cable_id = self.reserved_ids().1;
        let id = self.next_cable_id;
        self.next_cable_id += 1;
        let mut ops: Vec<Op> = Vec::new();
        if matches!(to, PortRef::Module { .. }) {
            for (&old, c) in &self.log.state().cables {
                if c.to == to {
                    ops.push(Op::Disconnect { id: old });
                }
            }
        }
        let connect = Op::Connect { id, from, to };
        if ops.is_empty() {
            self.append(connect);
        } else {
            ops.push(connect);
            self.append(Op::Group { ops });
        }
        id
    }

    /// Sets which params of module `id` are on its face (`on_face`, aligned with the module's
    /// declared params) as one undoable step. A choice equal to the module default is stored as
    /// absent. Presentation only: never rebuilds audio. No-op when nothing changes.
    pub fn set_primary(&mut self, id: ModuleId, on_face: &[bool]) {
        let Some(m) = self.log.state().modules.get(&id) else {
            return;
        };
        let Some(info) = registry::info_for(&m.kind) else {
            return;
        };
        let mut ops = Vec::new();
        for (p, &on) in info.params.iter().zip(on_face) {
            // Sequencer banks B–D share bank A's face choice.
            let name = crate::rack::face_name(info, p.name);
            if name != p.name {
                continue;
            }
            let key = crate::rack::face_key(name);
            let default = !info.advanced.contains(&name);
            let target = ParamTarget::Module {
                id,
                param: key.clone(),
            };
            let stored = m.params.get(&key).map(|&v| v >= 0.5);
            if on == default && stored.is_some() {
                ops.push(Op::UnsetParam { target });
            } else if on != default && stored != Some(on) {
                ops.push(Op::SetParam {
                    target,
                    value: if on { 1.0 } else { 0.0 },
                });
            }
        }
        if !ops.is_empty() {
            self.append(Op::Group { ops });
        }
    }

    /// Pulls the plug of cable `old` out of its input (the common modular gesture) and, when
    /// `to` is given, plugs the same source into `to`: an input jack (replacing its cable) or a
    /// knob (a new route). One undo step. Dropping it back where it was changes nothing.
    /// Sets (`Some`) or removes (`None`) presentation params (`rack::is_presentation`) as one
    /// undo step. Never rebuilds audio.
    pub fn set_presentation(&mut self, changes: &[(ModuleId, String, Option<f32>)]) {
        let ops: Vec<Op> = changes
            .iter()
            .filter(|(id, _, _)| self.log.state().modules.contains_key(id))
            .map(|(id, param, v)| {
                debug_assert!(crate::rack::is_presentation(param));
                let target = ParamTarget::Module {
                    id: *id,
                    param: param.clone(),
                };
                match v {
                    Some(value) => Op::SetParam {
                        target,
                        value: *value,
                    },
                    None => Op::UnsetParam { target },
                }
            })
            .collect();
        if !ops.is_empty() {
            self.append(Op::Group { ops });
        }
    }

    /// Applies `ops` as one undo step (nothing when empty).
    pub fn edit(&mut self, ops: Vec<Op>) {
        if !ops.is_empty() {
            self.append(Op::Group { ops });
        }
    }

    /// Applies `ops` (a whole-patch restore, `compare::diff`) as one undo step. Ids the
    /// restore brings back are never handed out again.
    pub fn restore_to(&mut self, ops: Vec<Op>) {
        self.edit(ops);
        let s = self.log.state();
        self.next_module_id = self
            .next_module_id
            .max(s.modules.keys().max().map_or(0, |m| m + 1));
        self.next_cable_id = self
            .next_cable_id
            .max(s.cables.keys().max().map_or(0, |c| c + 1));
    }

    /// Sets or removes a module's text label (`Op::SetLabel`). One undo step, no audio rebuild.
    pub fn set_label(&mut self, id: ModuleId, key: &str, text: Option<String>) {
        if self.log.state().modules.contains_key(&id)
            && self.log.state().label(id, key) != text.as_deref()
        {
            self.append(Op::SetLabel {
                id,
                key: key.to_string(),
                text,
            });
        }
    }

    pub fn replug(&mut self, old: CableId, to: Option<PortRef>) -> Option<CableId> {
        let c = self.log.state().cables.get(&old)?;
        if to.as_ref() == Some(&c.to) {
            return Some(old);
        }
        let from = c.from.clone();
        let mut ops = vec![Op::Disconnect { id: old }];
        let new = to.map(|to| {
            if matches!(to, PortRef::Module { .. }) {
                for (&other, oc) in &self.log.state().cables {
                    if other != old && oc.to == to {
                        ops.push(Op::Disconnect { id: other });
                    }
                }
            }
            self.next_cable_id = self.reserved_ids().1;
            let id = self.next_cable_id;
            self.next_cable_id += 1;
            ops.push(Op::Connect { id, from, to });
            id
        });
        self.append(Op::Group { ops });
        new
    }

    pub fn disconnect(&mut self, id: CableId) {
        if self.log.state().cables.contains_key(&id) {
            self.append(Op::Disconnect { id });
        }
    }

    pub fn undo(&mut self) -> bool {
        let audio = self.log.undo_entry().is_some_and(|e| affects_audio(&e.op));
        let did = self.log.undo();
        self.dirty |= did && audio;
        did
    }

    pub fn redo(&mut self) -> bool {
        let audio = self.log.redo_entry().is_some_and(|e| affects_audio(&e.op));
        let did = self.log.redo();
        self.dirty |= did && audio;
        did
    }

    /// Every known module kind, for the "add module" palette.
    pub fn known_kinds() -> &'static [&'static str] {
        registry::KNOWN_KINDS
    }
}

/// Whether applying `op` can change what the compiler produces. Moving a module, choosing its
/// face controls or annotating the log is presentation/history only and must not rebuild audio.
pub fn affects_audio(op: &Op) -> bool {
    match op {
        Op::SetComposite { .. }
        | Op::MoveModule { .. }
        | Op::Annotate { .. }
        | Op::Snapshot { .. }
        | Op::SetLabel { .. } => false,
        Op::SetParam {
            target: ParamTarget::Module { param, .. },
            ..
        }
        | Op::UnsetParam {
            target: ParamTarget::Module { param, .. },
        } if crate::rack::is_presentation(param) => false,
        Op::Group { ops } => ops.iter().any(affects_audio),
        _ => true,
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
