//! Stable lanes name document identities, never panel positions or compiled indices.
use kabl_core::PatchState;
use kabl_engine::runtime::{param_class, ParamClass, RuntimeTarget};
use kabl_modules::code::CodeScope;
use kabl_modules::{registry, ParamInfo, Taper};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
/// Slot parameters the plugin declares. Slot `i` has the parameter ID of `slot_{i + 1}`, so
/// the IDs of the first sixteen are those of the 16-slot builds.
pub const SLOTS: usize = kabl_engine::patch_engine::AUTOMATION_SLOTS;
/// One value per slot, on the heap: `SLOTS` lanes are too large to move on a host's stack.
pub type PerSlot<T> = Box<[T; SLOTS]>;
pub fn per_slot<T>(f: impl FnMut(usize) -> T) -> PerSlot<T> {
    let all: Box<[T]> = (0..SLOTS).map(f).collect();
    all.try_into().ok().expect("SLOTS values")
}
/// A [`PerSlot`] in a saved state: its trailing default entries are left out, and a shorter
/// list (a 16-slot build's) loads padded with defaults.
pub mod per_slot_serde {
    use super::{PerSlot, SLOTS};
    use serde::{de::Error, Deserialize, Deserializer, Serialize, Serializer};
    pub fn serialize<S: Serializer, T: Serialize + Default + PartialEq>(
        v: &PerSlot<T>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        let empty = T::default();
        let len = v.iter().rposition(|x| *x != empty).map_or(0, |i| i + 1);
        s.collect_seq(&v[..len])
    }
    pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(
        d: D,
    ) -> Result<PerSlot<T>, D::Error> {
        let mut v = Vec::<T>::deserialize(d)?;
        if v.len() > SLOTS {
            return Err(D::Error::custom(
                "More automation slots than this build has",
            ));
        }
        v.resize_with(SLOTS, T::default);
        Ok(v.into_boxed_slice()
            .try_into()
            .ok()
            .expect("padded to SLOTS"))
    }
    pub fn empty<T: Default>() -> PerSlot<T> {
        super::per_slot(|_| T::default())
    }
}

/// The slots a state saved before "Exposed to DAW" has.
pub const LEGACY_SLOTS: usize = 16;
const WORDS: usize = SLOTS / 64;
/// A set of slots, one bit each.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Mask(pub [u64; WORDS]);
impl Mask {
    pub fn all() -> Self {
        Self([u64::MAX; WORDS])
    }
    pub fn set(&mut self, slot: usize) {
        self.0[slot / 64] |= 1 << (slot % 64);
    }
    pub fn clear(&mut self, slot: usize) {
        self.0[slot / 64] &= !(1 << (slot % 64));
    }
    pub fn has(&self, slot: usize) -> bool {
        self.0[slot / 64] & (1 << (slot % 64)) != 0
    }
    pub fn or(self, other: Self) -> Self {
        Self(std::array::from_fn(|w| self.0[w] | other.0[w]))
    }
    pub fn and_not(self, other: Self) -> Self {
        Self(std::array::from_fn(|w| self.0[w] & !other.0[w]))
    }
    /// The slots in the set, in order: costs the set bits, not `SLOTS`. No allocation.
    pub fn ones(self) -> impl Iterator<Item = usize> {
        (0..WORDS).flat_map(move |w| {
            let mut bits = self.0[w];
            std::iter::from_fn(move || {
                (bits != 0).then(|| {
                    let b = bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    w * 64 + b
                })
            })
        })
    }
}
/// A [`Mask`] shared between threads.
#[derive(Default)]
pub struct AtomicMask([AtomicU64; WORDS]);
impl AtomicMask {
    pub fn set(&self, slot: usize, order: Ordering) {
        self.0[slot / 64].fetch_or(1 << (slot % 64), order);
    }
    pub fn or(&self, mask: Mask, order: Ordering) {
        for (word, bits) in self.0.iter().zip(mask.0) {
            if bits != 0 {
                word.fetch_or(bits, order);
            }
        }
    }
    pub fn take(&self, order: Ordering) -> Mask {
        Mask(std::array::from_fn(|w| self.0[w].swap(0, order)))
    }
    #[cfg(test)]
    pub fn load(&self, order: Ordering) -> Mask {
        Mask(std::array::from_fn(|w| self.0[w].load(order)))
    }
    pub fn clear_all(&self, order: Ordering) {
        for word in &self.0 {
            word.store(0, order);
        }
    }
}

/// What a target is, for the "Exposed to DAW" setting, in the order slots are filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    /// Pinned controls and macros.
    Pinned,
    /// Controls on a module's face.
    Face,
    /// A module's advanced controls.
    Advanced,
    /// Sequencer and cue controls.
    Sequencer,
}
/// Modules whose controls are "sequencer and cue controls".
const SEQUENCER_KINDS: [&str; 3] = ["seq", "drum.grid", "cues"];
/// [`category_in`] with each kind's latest registered code, for tests.
#[cfg(test)]
pub fn category(patch: &PatchState, t: &Target) -> Category {
    category_in(patch, &CodeScope::default(), t)
}
/// The category of `t`, with custom modules as the song's `scope` names them.
pub fn category_in(patch: &PatchState, scope: &CodeScope, t: &Target) -> Category {
    if t.kind == "macro" || kabl_ui::perform::is_pinned(patch, t.module, &t.param) {
        Category::Pinned
    } else if SEQUENCER_KINDS.contains(&t.kind.as_str()) {
        Category::Sequencer
    } else if registry::info_for_in(scope, &t.kind)
        .is_some_and(|i| i.advanced.contains(&t.param.as_str()))
    {
        Category::Advanced
    } else {
        Category::Face
    }
}
/// The "Exposed to DAW" setting: which categories fill slots and are shown to the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expose {
    pub pinned: bool,
    pub face: bool,
    pub advanced: bool,
    pub sequencer: bool,
}
impl Default for Expose {
    fn default() -> Self {
        Self {
            pinned: true,
            face: true,
            advanced: false,
            sequencer: false,
        }
    }
}
impl Expose {
    pub fn shows(&self, category: Category) -> bool {
        match category {
            Category::Pinned => self.pinned,
            Category::Face => self.face,
            Category::Advanced => self.advanced,
            Category::Sequencer => self.sequencer,
        }
    }
    /// The default setting, with every category a bound lane has turned on: a state from
    /// before the setting keeps all its lanes playing.
    pub fn covering(patch: &PatchState, scope: &CodeScope, lanes: &Lanes) -> Self {
        let mut expose = Self::default();
        for t in lanes.iter().filter_map(|l| l.target.as_ref()) {
            match category_in(patch, scope, t) {
                Category::Pinned => expose.pinned = true,
                Category::Face => expose.face = true,
                Category::Advanced => expose.advanced = true,
                Category::Sequencer => expose.sequencer = true,
            }
        }
        expose
    }
    /// Whether the target on `lane`, if any, is exposed to the host.
    pub fn exposes(&self, patch: &PatchState, scope: &CodeScope, lane: &Lane) -> bool {
        lane.target
            .as_ref()
            .is_some_and(|t| self.shows(category_in(patch, scope, t)))
    }
}
/// [`hidden_in`] with each kind's latest registered code, for tests.
#[cfg(test)]
pub fn hidden(patch: &PatchState, lanes: &Lanes, expose: &Expose) -> Mask {
    hidden_in(patch, &CodeScope::default(), lanes, expose)
}
/// The slots the host should not list: no target, or a target of a category not exposed.
pub fn hidden_in(patch: &PatchState, scope: &CodeScope, lanes: &Lanes, expose: &Expose) -> Mask {
    let mut mask = Mask::default();
    for (i, lane) in lanes.iter().enumerate() {
        if !expose.exposes(patch, scope, lane) {
            mask.set(i);
        }
    }
    mask
}
/// Puts every exposed target that `keep` accepts and that has no slot yet on the first
/// never-used slot, in [`candidates`] order, and returns the slots it took. A slot that ever
/// had a target (retired or hidden) is never taken; a target left without one shows in
/// [`unexposed`].
pub fn fill(
    patch: &PatchState,
    scope: &CodeScope,
    lanes: &mut Lanes,
    expose: &Expose,
    keep: impl Fn(&Target) -> bool,
) -> Vec<usize> {
    let waiting = unexposed(patch, scope, lanes, expose);
    let free = lanes
        .iter()
        .enumerate()
        .filter(|(_, l)| l.target.is_none() && !l.retired)
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let mut slots = Vec::new();
    for (target, i) in waiting
        .into_iter()
        .filter(|t| assignable(t) && keep(t))
        .zip(free)
    {
        lanes[i].target = Some(target);
        slots.push(i);
    }
    slots
}
/// The targets of exposed categories that have no slot, in [`targets`] order, including
/// those no slot may take.
pub fn unexposed(
    patch: &PatchState,
    scope: &CodeScope,
    lanes: &Lanes,
    expose: &Expose,
) -> Vec<Target> {
    let bound: std::collections::HashSet<(u64, &str)> = lanes
        .iter()
        .filter_map(|l| l.target.as_ref().map(|t| (t.module, t.param.as_str())))
        .collect();
    targets(patch, scope)
        .into_iter()
        .filter(|t| {
            expose.shows(category_in(patch, scope, t))
                && !bound.contains(&(t.module, t.param.as_str()))
        })
        .collect()
}
/// How many of the targets waiting for a slot "Free hidden slots" would give one: those whose
/// name fits the state, at most one per slot it would leave never-used.
pub fn freeable(patch: &PatchState, scope: &CodeScope, lanes: &Lanes, expose: &Expose) -> usize {
    let waiting = unexposed(patch, scope, lanes, expose)
        .into_iter()
        .filter(assignable)
        .count();
    waiting.min(hidden_in(patch, scope, lanes, expose).ones().count())
}
/// Why a control the host could automate is not shown to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unexposed {
    /// Its category is turned off in "Exposed to DAW".
    Off(Category),
    /// Every slot is or was taken.
    Full,
    /// Never-used slots remain, but it has none (unassigned by hand, or its name is too long).
    NoSlot,
}
impl Unexposed {
    /// The short clause the editor's hint names the reason with.
    pub fn reason(self) -> &'static str {
        match self {
            Self::Off(Category::Pinned) => "pinned controls and macros are off",
            Self::Off(Category::Face) => "module face controls are off",
            Self::Off(Category::Advanced) => "advanced controls are off",
            Self::Off(Category::Sequencer) => "sequencer and cue controls are off",
            Self::Full => "all slots are used",
            Self::NoSlot => "it has no slot",
        }
    }
}
/// [`why_unexposed_in`] with each kind's latest registered code, for tests.
#[cfg(test)]
pub fn why_unexposed(
    patch: &PatchState,
    lanes: &Lanes,
    expose: &Expose,
    module: u64,
    param: &str,
) -> Option<Unexposed> {
    why_unexposed_in(patch, &CodeScope::default(), lanes, expose, module, param)
}
/// Why control `param` of module `module` is not shown to the host; `None` when it is, or when
/// it is no target at all (the host could never automate it).
pub fn why_unexposed_in(
    patch: &PatchState,
    scope: &CodeScope,
    lanes: &Lanes,
    expose: &Expose,
    module: u64,
    param: &str,
) -> Option<Unexposed> {
    let target = Target {
        module,
        kind: patch.modules.get(&module)?.kind.clone(),
        param: param.into(),
    };
    resolve_in(patch, scope, &target)?;
    let category = category_in(patch, scope, &target);
    if !expose.shows(category) {
        return Some(Unexposed::Off(category));
    }
    if lanes.iter().any(|l| l.target.as_ref() == Some(&target)) {
        return None;
    }
    if lanes.iter().any(|l| l.target.is_none() && !l.retired) {
        Some(Unexposed::NoSlot)
    } else {
        Some(Unexposed::Full)
    }
}
/// "Free hidden slots": every hidden slot becomes never-used, so new targets may take it.
/// Returns how many slots were freed.
pub fn free_hidden(
    patch: &PatchState,
    scope: &CodeScope,
    lanes: &mut Lanes,
    expose: &Expose,
) -> usize {
    let mut freed = 0;
    for i in hidden_in(patch, scope, lanes, expose).ones() {
        if lanes[i] != Lane::default() {
            lanes[i] = Lane::default();
            freed += 1;
        }
    }
    freed
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub module: u64,
    pub kind: String,
    pub param: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lane {
    pub target: Option<Target>,
    /// Deletion is durable. Only explicit assignment may reuse this lane.
    pub retired: bool,
}
#[derive(Clone, Copy)]
pub struct Resolved {
    pub target: RuntimeTarget,
    pub param: &'static ParamInfo,
    pub base: f32,
}
pub type Bank = PerSlot<Option<Resolved>>;
pub type Lanes = PerSlot<Lane>;
/// [`resolve_in`] with each kind's latest registered code, for tests.
#[cfg(test)]
pub fn resolve(patch: &PatchState, target: &Target) -> Option<Resolved> {
    resolve_in(patch, &CodeScope::default(), target)
}
/// `target` in `patch`, with custom modules as the song's `scope` names them: another song in
/// the process may have registered the same kind with other params.
pub fn resolve_in(patch: &PatchState, scope: &CodeScope, target: &Target) -> Option<Resolved> {
    let module = patch.modules.get(&target.module)?;
    if module.kind != target.kind {
        return None;
    }
    let info = registry::info_for_in(scope, &target.kind)?;
    let (index, param) = info
        .params
        .iter()
        .enumerate()
        .find(|(_, p)| p.name == target.param)?;
    if info.kind == "seq" && kabl_modules::builtins::seq::is_step_param(param.name) {
        return None;
    }
    if param_class(info.kind, param.name) != ParamClass::Runtime || param.taper == Taper::Stepped {
        return None;
    }
    Some(Resolved {
        target: RuntimeTarget::Param {
            id: target.module,
            kind: info.kind,
            index: index as u16,
        },
        param,
        base: kabl_ui::routing::base_value(patch, target.module, param),
    })
}
/// [`slot_name_in`] over `patch`'s rack names.
#[cfg(test)]
pub fn slot_name(patch: &PatchState, i: usize, target: Option<&Target>) -> String {
    slot_name_in(
        &kabl_ui::names::rack_names(patch),
        &CodeScope::default(),
        i,
        target,
    )
}
/// The host's name for slot `i` (0-based): `Slot 3`, or with a target `Slot 3: Ladder Filter
/// Cutoff`, the module named as `rack` (the patch's rack names) has it (`VCA (2)` when several
/// share the name) and the param as its face labels it.
fn slot_name_in(
    rack: &kabl_ui::names::Names,
    scope: &CodeScope,
    i: usize,
    target: Option<&Target>,
) -> String {
    let Some(t) = target else {
        return format!("Slot {}", i + 1);
    };
    let info = registry::info_for_in(scope, &t.kind);
    let module = rack
        .get(&t.module)
        .map_or_else(|| info.map_or("Module", |i| i.name), String::as_str);
    let param = info
        .and_then(|i| i.params.iter().find(|p| p.name == t.param))
        .map_or_else(|| t.param.clone(), kabl_ui::routing::param_label);
    format!("Slot {}: {module} {param}", i + 1)
}
/// [`host_name_in`] over `patch`'s rack names.
#[cfg(test)]
pub fn host_name(
    patch: &PatchState,
    i: usize,
    target: Option<&Target>,
    custom: Option<&str>,
) -> String {
    host_name_in(
        &kabl_ui::names::rack_names(patch),
        &CodeScope::default(),
        i,
        target,
        custom,
    )
}
/// The host's name for slot `i` (0-based) with `custom`, the control's own name ("Rename for
/// DAW…"): `Slot 3: Bass cut`, or the automatic [`slot_name_in`] when there is none.
fn host_name_in(
    rack: &kabl_ui::names::Names,
    scope: &CodeScope,
    i: usize,
    target: Option<&Target>,
    custom: Option<&str>,
) -> String {
    match custom.filter(|c| !c.is_empty() && target.is_some()) {
        Some(c) => format!("Slot {}: {c}", i + 1),
        None => slot_name_in(rack, scope, i, target),
    }
}
/// Slot `i`'s custom name as stored, before [`custom_names`] tells repeats apart.
fn raw_custom<'a>(patch: &'a PatchState, lanes: &Lanes, hidden: Mask, i: usize) -> Option<&'a str> {
    let t = lanes[i].target.as_ref().filter(|_| !hidden.has(i))?;
    kabl_ui::daw_name::name(patch, t.module, &t.param)
}
/// The custom names of the lanes' targets as the host shows them: a name an earlier shown
/// slot already has gets ` (2)`, ` (3)`… Hidden slots get none.
pub fn custom_names(patch: &PatchState, lanes: &Lanes, hidden: Mask) -> PerSlot<Option<String>> {
    let mut seen = std::collections::HashMap::<&str, usize>::new();
    per_slot(|i| {
        let name = raw_custom(patch, lanes, hidden, i)?;
        let n = seen.entry(name).or_default();
        *n += 1;
        Some(match *n {
            1 => name.to_string(),
            n => format!("{name} ({n})"),
        })
    })
}
/// The slot names the host sees: a bound slot is named after its target, an unbound one is
/// `Slot N` (docs/plugin/slot-names.md).
pub struct SlotNames {
    /// What the host was last told; `get_info` reads these.
    targets: Mutex<Published>,
    /// A name changed: the next main-thread callback asks the host to rescan param info.
    pub changed: AtomicBool,
}
struct Published {
    names: PerSlot<String>,
    hidden: Mask,
    /// What the names were made from: the lanes' targets, their stored custom names and each
    /// module's id, kind and place (rack names and their tie numbers follow these). A worker
    /// pass that finds them unchanged builds nothing.
    targets: PerSlot<Option<Target>>,
    custom: PerSlot<Option<String>>,
    rack: Vec<(u64, String, kabl_core::Vec2)>,
}
impl Published {
    fn current(&self, patch: &PatchState, lanes: &Lanes, hidden: Mask) -> bool {
        self.hidden == hidden
            && self
                .targets
                .iter()
                .zip(lanes.iter())
                .all(|(t, l)| *t == l.target)
            && (0..SLOTS).all(|i| self.custom[i].as_deref() == raw_custom(patch, lanes, hidden, i))
            && self.rack.len() == patch.modules.len()
            && self
                .rack
                .iter()
                .zip(&patch.modules)
                .all(|((id, kind, pos), (m_id, m))| id == m_id && *kind == m.kind && *pos == m.pos)
    }
}
impl Default for SlotNames {
    fn default() -> Self {
        Self {
            targets: Mutex::new(Published {
                names: per_slot(|i| format!("Slot {}", i + 1)),
                hidden: Mask::all(),
                targets: per_slot(|_| None),
                custom: per_slot(|_| None),
                rack: Vec::new(),
            }),
            changed: AtomicBool::new(false),
        }
    }
}
impl SlotNames {
    /// [`publish`](Self::publish) with the given custom names and hidden slots, for tests.
    #[cfg(test)]
    pub fn sync(
        &self,
        patch: &PatchState,
        lanes: &Lanes,
        custom: &PerSlot<Option<String>>,
        hidden: Mask,
    ) -> bool {
        let mut named = self.targets.lock().unwrap_or_else(|e| e.into_inner());
        let scope = CodeScope::default();
        self.publish(&mut named, patch, &scope, lanes, custom, hidden)
    }
    /// Publishes the lanes' names (module names as `patch`'s rack shows them) and hidden slots
    /// into the locked `named` when they changed. True when the host must be asked for a
    /// main-thread callback to rescan parameter info (a name and the hidden flag both change
    /// under `CLAP_PARAM_RESCAN_INFO`).
    fn publish(
        &self,
        named: &mut Published,
        patch: &PatchState,
        scope: &CodeScope,
        lanes: &Lanes,
        custom: &PerSlot<Option<String>>,
        hidden: Mask,
    ) -> bool {
        let rack = kabl_ui::names::rack_names(patch);
        let names = per_slot(|i| {
            let target = lanes[i].target.as_ref();
            host_name_in(&rack, scope, i, target, custom[i].as_deref())
        });
        named.targets = per_slot(|i| lanes[i].target.clone());
        named.custom = per_slot(|i| raw_custom(patch, lanes, hidden, i).map(str::to_string));
        named.rack = (patch.modules.iter())
            .map(|(&id, m)| (id, m.kind.clone(), m.pos))
            .collect();
        if named.hidden == hidden && named.names == names {
            return false;
        }
        named.names = names;
        named.hidden = hidden;
        self.changed.store(true, Ordering::Release);
        true
    }
    /// The names and hidden slots of a new instance's lanes. The host has read nothing yet, so
    /// it is not asked to rescan.
    pub fn new(patch: &PatchState, scope: &CodeScope, lanes: &Lanes, expose: &Expose) -> Self {
        let names = Self::default();
        names.sync_all_in(patch, scope, lanes, expose);
        names.changed.store(false, Ordering::Relaxed);
        names
    }
    /// [`sync_all_in`](Self::sync_all_in) with each kind's latest registered code, for tests.
    #[cfg(test)]
    pub fn sync_all(&self, patch: &PatchState, lanes: &Lanes, expose: &Expose) -> bool {
        self.sync_all_in(patch, &CodeScope::default(), lanes, expose)
    }
    /// Publishes the names with the custom names and hidden slots of `lanes` under `expose`,
    /// custom modules as the song's `scope` names them, checking and publishing under one lock.
    /// Builds nothing when the targets, custom names, hidden slots and modules are as last
    /// published: the control worker calls it every pass.
    pub fn sync_all_in(
        &self,
        patch: &PatchState,
        scope: &CodeScope,
        lanes: &Lanes,
        expose: &Expose,
    ) -> bool {
        let hidden = hidden_in(patch, scope, lanes, expose);
        let mut named = self.targets.lock().unwrap_or_else(|e| e.into_inner());
        if named.current(patch, lanes, hidden) {
            return false;
        }
        self.publish(
            &mut named,
            patch,
            scope,
            lanes,
            &custom_names(patch, lanes, hidden),
            hidden,
        )
    }
    pub fn name(&self, slot: usize) -> String {
        self.targets.lock().unwrap_or_else(|e| e.into_inner()).names[slot].clone()
    }
    pub fn hidden(&self, slot: usize) -> bool {
        self.targets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .hidden
            .has(slot)
    }
}
/// [`bank_in`] with each kind's latest registered code, for tests.
#[cfg(test)]
pub fn bank(patch: &PatchState, lanes: &Lanes, expose: &Expose) -> Bank {
    bank_in(patch, &CodeScope::default(), lanes, expose)
}
/// What the audio thread plays: exposed lanes only, custom modules as the song's `scope` names
/// them.
pub fn bank_in(patch: &PatchState, scope: &CodeScope, lanes: &Lanes, expose: &Expose) -> Bank {
    per_slot(|i| {
        let lane = &lanes[i];
        lane.target
            .as_ref()
            .filter(|_| expose.exposes(patch, scope, lane))
            .and_then(|t| resolve_in(patch, scope, t))
    })
}
/// [`candidates_in`] with each kind's latest registered code, for tests.
#[cfg(test)]
pub fn candidates(patch: &PatchState) -> Vec<Target> {
    candidates_in(patch, &CodeScope::default())
}
/// The targets a slot may take: [`targets`] whose param name fits the saved state.
pub fn candidates_in(patch: &PatchState, scope: &CodeScope) -> Vec<Target> {
    targets(patch, scope)
        .into_iter()
        .filter(assignable)
        .collect()
}
/// A target whose param name is over the state's cap would make the state unsavable.
fn assignable(target: &Target) -> bool {
    target.param.len() <= crate::sound_state::MAX_TARGET_PARAM
}
/// Every automatable target of the patch, in fill order.
fn targets(patch: &PatchState, scope: &CodeScope) -> Vec<Target> {
    let mut targets = Vec::new();
    for (&id, module) in &patch.modules {
        if let Some(info) = registry::info_for_in(scope, &module.kind) {
            for param in info.params {
                let target = Target {
                    module: id,
                    kind: module.kind.clone(),
                    param: param.name.into(),
                };
                if resolve_in(patch, scope, &target).is_some() {
                    targets.push(target);
                }
            }
        }
    }
    // By category (pins and macros, face, advanced, sequencer), pins before macros, face
    // controls before advanced ones; deterministic module/name ordering breaks ties.
    targets.sort_by_key(|t| {
        let advanced = registry::info_for_in(scope, &t.kind)
            .is_some_and(|i| i.advanced.contains(&t.param.as_str()));
        (
            category_in(patch, scope, t),
            !kabl_ui::perform::is_pinned(patch, t.module, &t.param),
            t.kind != "macro",
            advanced,
            t.module,
            t.param.clone(),
        )
    });
    targets
}
/// Each lane with a target and the host's value for it (`value(slot)`, normalized), for
/// `UiState::automation`, where lesson conditions read them.
pub fn lesson_lanes(
    lanes: &Lanes,
    value: impl Fn(usize) -> f32,
) -> Vec<kabl_ui::lessons::AutomationLane> {
    lanes
        .iter()
        .enumerate()
        .filter_map(|(i, lane)| {
            let t = lane.target.as_ref()?;
            Some(kabl_ui::lessons::AutomationLane {
                module: t.module,
                kind: t.kind.clone(),
                param: t.param.clone(),
                value: value(i),
            })
        })
        .collect()
}
pub fn retire_missing(patch: &PatchState, scope: &CodeScope, lanes: &mut Lanes) -> bool {
    let mut changed = false;
    for lane in lanes.iter_mut() {
        if lane
            .target
            .as_ref()
            .is_some_and(|t| resolve_in(patch, scope, t).is_none())
        {
            lane.target = None;
            lane.retired = true;
            changed = true;
        }
    }
    changed
}
/// [`normalized_in`] with each kind's latest registered code, for tests.
#[cfg(test)]
pub fn normalized(patch: &PatchState, target: &Target) -> f32 {
    normalized_in(patch, &CodeScope::default(), target)
}
pub fn normalized_in(patch: &PatchState, scope: &CodeScope, target: &Target) -> f32 {
    resolve_in(patch, scope, target).map_or(0.0, |r| {
        r.param
            .to_norm(kabl_ui::routing::base_value(patch, target.module, r.param))
    })
}

/// One slot of the bank changing target, as the control thread sends it to the audio thread.
#[derive(Clone, Copy)]
pub struct BankChange {
    pub slot: u16,
    pub next: Option<Resolved>,
    /// The former target with its document base, which it returns to.
    pub restored: Option<Resolved>,
    /// The host value (normalized) a newly assigned target starts from: its document base.
    pub value: Option<f32>,
}

/// The slots whose target differs between `published` and `next`, in slot order. A slot in
/// `fresh` took its target just now and starts from the target's document value; any other
/// slot keeps the host value it has (a hidden lane shown again).
pub fn bank_changes(
    patch: &PatchState,
    published: &Bank,
    next: &Bank,
    fresh: Mask,
) -> Vec<BankChange> {
    let target = |r: &Option<Resolved>| r.map(|r| r.target);
    (0..SLOTS)
        .filter(|&i| target(&published[i]) != target(&next[i]))
        .map(|i| BankChange {
            slot: i as u16,
            next: next[i],
            restored: release_base(patch, published[i]),
            value: next[i]
                .filter(|_| fresh.has(i))
                .map(|r| r.param.to_norm(r.base)),
        })
        .collect()
}

/// Audio thread: applies one change. Removing or moving a lane restores the former target's
/// document base, and the engine stops re-applying the lane. No allocation.
pub fn apply_change(
    engine: &mut kabl_engine::patch_engine::PatchEngine,
    current: &mut Bank,
    change: &BankChange,
) {
    let i = change.slot as usize;
    if let Some(previous) = current[i] {
        if change.next.is_none_or(|new| new.target != previous.target) {
            if let Some(restored) = change.restored.filter(|r| r.target == previous.target) {
                engine.automate(i, restored.target, restored.base);
            }
            engine.release_slot(i);
        }
    }
    current[i] = change.next;
}

/// Resolve a release value from the latest accepted document, including publication retries.
pub fn release_base(patch: &PatchState, previous: Option<Resolved>) -> Option<Resolved> {
    previous.and_then(|mut resolved| {
        let RuntimeTarget::Param { id, kind, .. } = resolved.target else {
            return None;
        };
        let module = patch.modules.get(&id)?;
        if module.kind != kind {
            return None;
        }
        resolved.base = kabl_ui::routing::base_value(patch, id, resolved.param);
        Some(resolved)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seq_step_params_are_never_lane_candidates() {
        use kabl_modules::builtins::seq::is_step_param;
        for name in ["p1", "g8", "v12", "r32", "k5", "b.p1", "c.v32", "d.k9"] {
            assert!(is_step_param(name), "{name}");
        }
        for name in [
            "length",
            "transpose",
            "gate_len",
            "gate_mode",
            "b.length",
            "b.gate_len",
        ] {
            assert!(!is_step_param(name), "{name}");
        }
        let info = registry::info_for("seq").unwrap();
        assert!(info.params.iter().any(|p| is_step_param(p.name)));
        let mut patch = PatchState::default();
        patch.modules.insert(
            1,
            kabl_core::ModuleState {
                kind: "seq".into(),
                pos: kabl_core::Vec2::default(),
                params: Default::default(),
            },
        );
        assert!(!candidates(&patch).is_empty());
        for t in candidates(&patch) {
            assert!(!is_step_param(&t.param), "{}", t.param);
        }
    }
}
