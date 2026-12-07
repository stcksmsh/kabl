//! The performance panel and MIDI CC control. Both are views of real parameters: a pin
//! (`pin.<param>` = its sort order) and a CC mapping (`cc.<param>` = channel × 128 + CC number)
//! are presentation params stored on the module they point at, so they save with the patch,
//! undo like any edit, never rebuild audio (`rack::is_presentation`), and vanish with their
//! module. A clock's `pin.transport` pins its Run/Stop and Restart buttons.
//!
//! A CC drives the stored base value through `PatchEditor::set_param_gesture`, like a mouse
//! drag: routes still add on top, and a continuous turn is one undo step. Soft takeover: a
//! mapping only moves its parameter once the hardware reaches the parameter's position (within
//! 1.5 steps of 127, or by crossing it). Any other change to the value (mouse, undo, load)
//! drops the pickup again, so the next turn never jumps.
//!
//! A knob profile (the user's preferences, per controller, not the patch) maps CCs to macros
//! 1-8: the patch's first `macro` module follows it the same way, wherever the patch has not
//! mapped the CC or the macro itself.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use kabl_core::composite::{Curve, Mapping};
use kabl_core::{Exposure, ModuleId, ParamTarget, PatchState};
use kabl_modules::builtins::{Transport, MACROS, MACRO_INFO};
use kabl_modules::{registry, ParamInfo, Taper};

use crate::{knob_maps, routing, PatchEditor, UiState};

pub const PIN_PREFIX: &str = "pin.";
pub const CC_PREFIX: &str = "cc.";
/// MIDI button mapping of a runtime action: `btn.<action>` = channel × 128 + CC, or for a note
/// `NOTE_BUTTON` + channel × 128 + note, on the module the action belongs to (`bank.<0..3>` on a
/// sequencer, `cue.<1..32>` and `cancel` on a cues module, `run` and `restart` on a clock).
pub const BTN_PREFIX: &str = "btn.";
/// Where note codes of `btn.<action>` start: past every CC code, so builds that only know CC
/// buttons read a note button as no mapping.
const NOTE_BUTTON: u32 = 16 * 128;
/// After a (re)connect, messages this long only set button states, never fire: a controller
/// that reports its button positions on connect cannot trigger anything.
const BUTTON_GUARD_S: f64 = 0.5;
/// Pin key for a clock's transport buttons.
pub const TRANSPORT: &str = "transport";
/// Pin key for a sequencer's bank launch buttons.
pub const BANKS: &str = "banks";
/// Pin key for a cues module's cue buttons.
pub const CUE_PADS: &str = "cues";
/// Height of the docked performance panel.
pub const PANEL_H: f32 = 340.0;
/// How close (in 0..1 travel) the hardware must come to pick a parameter up.
const PICKUP: f32 = 1.5 / 127.0;
/// A CC message this long after the previous one on the same mapping starts a new undo step.
const GESTURE_GAP_S: f64 = 1.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Pin {
    pub id: ModuleId,
    /// A param name, or `TRANSPORT`.
    pub key: String,
    pub order: f32,
}

/// Every valid pin in panel order. Pins naming a param the module doesn't have are skipped.
pub fn pins(state: &PatchState) -> Vec<Pin> {
    let mut out = Vec::new();
    for (&id, m) in &state.modules {
        let Some(info) = registry::info_for(&m.kind) else {
            continue;
        };
        for (name, &order) in m.params.range(PIN_PREFIX.to_string()..) {
            let Some(key) = name.strip_prefix(PIN_PREFIX) else {
                break;
            };
            let valid = match key {
                TRANSPORT => m.kind == "clock",
                BANKS => m.kind == "seq",
                CUE_PADS => m.kind == "cues",
                _ => info.params.iter().any(|p| p.name == key),
            };
            if valid {
                out.push(Pin {
                    id,
                    key: key.to_string(),
                    order,
                });
            }
        }
    }
    out.sort_by(|a, b| {
        (a.order, a.id, &a.key)
            .partial_cmp(&(b.order, b.id, &b.key))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

pub fn is_pinned(state: &PatchState, id: ModuleId, key: &str) -> bool {
    state
        .modules
        .get(&id)
        .is_some_and(|m| m.params.contains_key(&format!("{PIN_PREFIX}{key}")))
}

/// Pins at the end of the panel, or unpins.
pub fn toggle_pin(editor: &mut PatchEditor, id: ModuleId, key: &str) {
    let k = format!("{PIN_PREFIX}{key}");
    if is_pinned(editor.state(), id, key) {
        editor.set_presentation(&[(id, k, None)]);
    } else {
        let next = pins(editor.state())
            .last()
            .map_or(0.0, |p| p.order.floor() + 1.0);
        editor.set_presentation(&[(id, k, Some(next))]);
    }
}

/// Moves the pin at `index` one place left (`-1`) or right (`+1`): one undo step that
/// renumbers every pin.
pub fn move_pin(editor: &mut PatchEditor, index: usize, dir: isize) {
    let mut all = pins(editor.state());
    let Some(j) = index.checked_add_signed(dir).filter(|&j| j < all.len()) else {
        return;
    };
    all.swap(index, j);
    let changes: Vec<_> = all
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id, format!("{PIN_PREFIX}{}", p.key), Some(i as f32)))
        .collect();
    editor.set_presentation(&changes);
}

pub fn learnable(p: &ParamInfo) -> bool {
    p.taper != Taper::Stepped
}

/// `(channel 0..15, controller 0..127)` mapped to this param.
pub fn mapping(state: &PatchState, id: ModuleId, param: &str) -> Option<(u8, u8)> {
    let v = *state
        .modules
        .get(&id)?
        .params
        .get(&format!("{CC_PREFIX}{param}"))?;
    let code = v as u32;
    (v >= 0.0 && code < 16 * 128).then_some(((code / 128) as u8, (code % 128) as u8))
}

pub fn cc_text((ch, cc): (u8, u8)) -> String {
    format!("CC {cc} · ch {}", ch + 1)
}

/// Every param mapped to this CC.
fn mapped(state: &PatchState, ch: u8, cc: u8) -> Vec<(ModuleId, &'static ParamInfo)> {
    let mut out = Vec::new();
    for (&id, m) in &state.modules {
        let Some(info) = registry::info_for(&m.kind) else {
            continue;
        };
        for p in info.params {
            if mapping(state, id, p.name) == Some((ch, cc)) {
                out.push((id, p));
            }
        }
    }
    out
}

/// Knob profile key for an input with no port name (the plugin) or no input at all.
pub const ANY_CONTROLLER: &str = "any controller";

/// A controller's macro knobs: macro param (`m1`..`m8`) = channel × 128 + CC, the encoding of
/// a `cc.<param>` mapping.
pub type KnobProfile = BTreeMap<String, u32>;

/// The knobs that drive the macros: a saved profile, or a controller's built-in map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Knobs<'a> {
    Profile(&'a KnobProfile),
    BuiltIn(&'static knob_maps::Controller),
}

/// The knobs for an input: the port's own profile, else the built-in map of the port's
/// controller, else the "any controller" profile.
pub fn knobs<'a>(
    profiles: &'a BTreeMap<String, KnobProfile>,
    port: Option<&str>,
) -> Option<Knobs<'a>> {
    port.and_then(|p| profiles.get(p))
        .map(Knobs::Profile)
        .or_else(|| port.and_then(knob_maps::find).map(Knobs::BuiltIn))
        .or_else(|| profiles.get(ANY_CONTROLLER).map(Knobs::Profile))
}

/// Lowest id wins when a patch has several, as in the sound browser and cues.
fn first_macro(state: &PatchState) -> Option<ModuleId> {
    state
        .modules
        .iter()
        .find(|(_, m)| m.kind == "macro")
        .map(|(&id, _)| id)
}

/// The macro params the knobs drive, with their channel (`None`: any) and CC: none that the
/// patch maps.
fn profile_macros(
    state: &PatchState,
    ui_state: &UiState,
) -> Vec<(ModuleId, &'static ParamInfo, Option<u32>, u32)> {
    let (Some(knobs), Some(id)) = (
        knobs(&ui_state.knob_profiles, ui_state.midi_input.as_deref()),
        first_macro(state),
    ) else {
        return Vec::new();
    };
    MACRO_INFO
        .params
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let (ch, cc) = match knobs {
                Knobs::Profile(profile) => {
                    let code = *profile.get(p.name)?;
                    (Some(code / 128), code % 128)
                }
                // Makers rarely document the channel.
                Knobs::BuiltIn(c) => (None, *c.ccs.get(i)? as u32),
            };
            Some((id, p, ch, cc))
        })
        .filter(|&(_, p, _, _)| mapping(state, id, p.name).is_none())
        .collect()
}

/// The macro param the knob profile drives from this CC, unless the patch maps the CC itself.
fn profile_target(
    state: &PatchState,
    ui_state: &UiState,
    ch: u8,
    cc: u8,
) -> Option<(ModuleId, &'static ParamInfo)> {
    if !mapped(state, ch, cc).is_empty() || !mapped_buttons(state, Button::Cc(ch, cc)).is_empty() {
        return None;
    }
    profile_macros(state, ui_state)
        .into_iter()
        .find(|&(_, _, c, n)| c.is_none_or(|c| c == ch as u32) && n == cc as u32)
        .map(|(id, p, _, _)| (id, p))
}

/// "Set up macro knobs" in progress: the knobs turned so far, for one profile key.
#[derive(Debug, Clone, PartialEq)]
pub struct KnobSetup {
    /// The profile it replaces when finished: the port name, or `ANY_CONTROLLER`.
    pub key: String,
    /// The knob asked for next, from 0; `MACROS` once every one has been asked.
    pub slot: usize,
    pub knobs: [Option<(u8, u8)>; MACROS],
    /// The CC that took the last slot and when it last sent: one turn sends many messages, so
    /// it takes the next slot only after a pause.
    last: Option<((u8, u8), f64)>,
}

impl KnobSetup {
    pub fn new(key: String) -> Self {
        KnobSetup {
            key,
            slot: 0,
            knobs: [None; MACROS],
            last: None,
        }
    }

    /// A CC turned while the setup waits: it takes the current slot, and leaves any earlier
    /// one it had.
    pub fn take(&mut self, ch: u8, cc: u8, now: f64) {
        if let Some((k, at)) = &mut self.last {
            if *k == (ch, cc) && now - *at < GESTURE_GAP_S {
                *at = now;
                return;
            }
        }
        if self.done() {
            return;
        }
        for k in &mut self.knobs {
            if *k == Some((ch, cc)) {
                *k = None;
            }
        }
        self.knobs[self.slot] = Some((ch, cc));
        self.slot += 1;
        self.last = Some(((ch, cc), now));
    }

    /// Leaves the current slot empty.
    pub fn skip(&mut self) {
        self.slot = (self.slot + 1).min(MACROS);
        // The knob that took the last slot may be the one meant for the next.
        self.last = None;
    }

    pub fn done(&self) -> bool {
        self.slot >= MACROS
    }

    pub fn profile(&self) -> KnobProfile {
        self.knobs
            .iter()
            .zip(MACRO_INFO.params)
            .filter_map(|(k, p)| {
                let (ch, cc) = (*k)?;
                Some((p.name.to_string(), ch as u32 * 128 + cc as u32))
            })
            .collect()
    }
}

/// A profile's knobs in macro order: (macro number from 1, channel, CC). Codes out of range
/// (a hand-edited file) are left out.
pub fn profile_knobs(profile: &KnobProfile) -> Vec<(usize, (u8, u8))> {
    MACRO_INFO
        .params
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let code = *profile.get(p.name)?;
            (code < 16 * 128).then_some((i + 1, ((code / 128) as u8, (code % 128) as u8)))
        })
        .collect()
}

/// Soft-takeover state of one mapping (runtime only).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Takeover {
    pub picked: bool,
    /// Last hardware position, 0..1.
    pub hw: Option<f32>,
    /// The value this mapping last wrote; a different stored value means something else
    /// changed it.
    pub sent: Option<f32>,
}

impl Takeover {
    /// Feeds one hardware position against the parameter's position (both 0..1 of travel).
    /// Returns the position to set once picked up.
    pub fn feed(&mut self, hw: f32, param: f32) -> Option<f32> {
        if !self.picked {
            let near = (hw - param).abs() <= PICKUP;
            let crossed = self.hw.is_some_and(|h| (h - param) * (hw - param) <= 0.0);
            self.picked = near || crossed;
        }
        self.hw = Some(hw);
        self.picked.then_some(hw)
    }
}

/// Drops the pickup of every mapping whose value was changed by something else, and forgets
/// mappings that no longer exist.
pub fn sync_takeover(editor: &PatchEditor, ui_state: &mut UiState) {
    let state = editor.state();
    let profiled = profile_macros(state, ui_state);
    ui_state.takeover.retain(|(id, param), t| {
        let Some(p) = state
            .modules
            .get(id)
            .and_then(|m| registry::info_for(&m.kind))
            .and_then(|i| i.params.iter().find(|p| p.name == param))
        else {
            return false;
        };
        let by_profile = profiled
            .iter()
            .any(|&(pid, pp, ..)| pid == *id && pp.name == param);
        if mapping(state, *id, param).is_none() && !by_profile {
            return false;
        }
        if t.picked && t.sent != Some(routing::base_value(state, *id, p)) {
            t.picked = false;
        }
        true
    });
}

/// After a (re)connect (`UiState::button_rearm`): forget button states and start the guard
/// from `now`. The control thread calls it every few milliseconds, so the guard starts at the
/// connect, not at the first message.
pub fn rearm(ui_state: &mut UiState, now: f64) {
    if std::mem::take(&mut ui_state.button_rearm) {
        ui_state.button_high.clear();
        ui_state.button_guard = now + BUTTON_GUARD_S;
    }
}

/// Applies incoming CC messages `(channel, controller, value)`: a pending learn takes the
/// first one, a knob setup takes them all; otherwise each drives the params mapped to it, or
/// the macro the knob profile gives it. Runs on the control thread
/// (`control::midi`), not in an editor frame; `now` is seconds on one steady clock.
pub fn apply_cc(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    events: &[(u8, u8, u8)],
    now: f64,
) {
    rearm(ui_state, now);
    for &(ch, cc, value) in events {
        let hw = value.min(127) as f32 / 127.0;
        let high = value >= 64;
        let was_high = ui_state.button_high.insert((ch, cc), high).unwrap_or(false);
        if let Some((id, param)) = ui_state.learn.take() {
            match param.strip_prefix(BTN_PREFIX) {
                Some(action) => learn_button(editor, ui_state, id, action, Button::Cc(ch, cc)),
                None => learn(editor, ui_state, id, &param, ch, cc, hw),
            }
            continue;
        }
        if let Some(setup) = &mut ui_state.knob_setup {
            setup.take(ch, cc, now);
            continue;
        }
        // Buttons: one action per press (low → high); release and repeats do nothing.
        if high && !was_high && now >= ui_state.button_guard {
            for (id, action) in mapped_buttons(editor.state(), Button::Cc(ch, cc)) {
                fire(editor, ui_state, id, &action);
            }
        }
        sync_takeover(editor, ui_state);
        let mut targets = mapped(editor.state(), ch, cc);
        targets.extend(profile_target(editor.state(), ui_state, ch, cc));
        for (id, p) in targets {
            let key = (id, p.name.to_string());
            let base = ui_state.param_now(editor.state(), id, p);
            let t = ui_state.takeover.entry(key.clone()).or_default();
            let was = t.picked;
            let at = p.to_norm(base);
            let Some(n) = t.feed(hw, at) else {
                continue;
            };
            // Picked up right at the value: nothing to write (no nudge, no undo step).
            if !was && (n - at).abs() <= PICKUP {
                t.sent = Some(base);
                continue;
            }
            let value = p.from_norm(n);
            t.sent = Some(value);
            if value == base {
                continue;
            }
            // One gesture while CCs keep coming (on any mappings) with gaps under a second.
            let continuing = ui_state
                .cc_gesture
                .as_ref()
                .is_some_and(|(_, at)| now - at < GESTURE_GAP_S);
            let target = ParamTarget::Module {
                id,
                param: p.name.into(),
            };
            editor.set_param_cc(target, value, continuing);
            ui_state.cc_gesture = Some((key, now));
        }
    }
}

fn learn(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    id: ModuleId,
    param: &str,
    ch: u8,
    cc: u8,
    hw: f32,
) {
    let state = editor.state();
    let Some(p) = state
        .modules
        .get(&id)
        .and_then(|m| registry::info_for(&m.kind))
        .and_then(|i| i.params.iter().find(|p| p.name == param))
    else {
        return;
    };
    // One CC drives one param: the new mapping replaces any other use of it.
    let mut changes: Vec<_> = mapped(state, ch, cc)
        .into_iter()
        .filter(|&(oid, op)| (oid, op.name) != (id, param))
        .map(|(oid, op)| (oid, format!("{CC_PREFIX}{}", op.name), None))
        .collect();
    changes.extend(
        mapped_buttons(state, Button::Cc(ch, cc))
            .into_iter()
            .map(|(oid, a)| (oid, format!("{BTN_PREFIX}{a}"), None)),
    );
    changes.push((
        id,
        format!("{CC_PREFIX}{param}"),
        Some((ch as u32 * 128 + cc as u32) as f32),
    ));
    let norm = p.to_norm(routing::base_value(state, id, p));
    let mut t = Takeover::default();
    t.feed(hw, norm);
    t.sent = Some(routing::base_value(state, id, p));
    editor.set_presentation(&changes);
    ui_state.takeover.insert((id, param.to_string()), t);
    ui_state.last_message = Some(format!(
        "{} → {} {}",
        cc_text((ch, cc)),
        crate::names::rack_title(editor.state(), id),
        routing::target_label(p)
    ));
}

/// The runtime actions module `id` offers to MIDI buttons: (action key, label).
pub fn button_actions(state: &PatchState, id: ModuleId) -> Vec<(String, String)> {
    let Some(m) = state.modules.get(&id) else {
        return Vec::new();
    };
    match m.kind.as_str() {
        "seq" => (0..kabl_modules::builtins::seq::BANKS)
            .map(|b| {
                (
                    format!("bank.{b}"),
                    format!("Launch bank {}", crate::banks::title(state, id, b)),
                )
            })
            .collect(),
        "cues" => crate::cues::cues(state, id)
            .into_iter()
            .map(|c| (format!("cue.{}", c.n), format!("Launch {}", c.name)))
            .chain([("cancel".to_string(), "Cancel queued launches".to_string())])
            .collect(),
        "clock" => vec![
            ("run".into(), "Run / Stop".into()),
            ("restart".into(), "Restart".into()),
        ],
        _ => Vec::new(),
    }
}

/// A MIDI button: a CC, pressed at value 64 and up, or a note, pressed by its note-on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// `(channel 0..15, controller)`.
    Cc(u8, u8),
    /// `(channel 0..15, note)`.
    Note(u8, u8),
}

impl Button {
    fn code(self) -> f32 {
        match self {
            Button::Cc(ch, cc) => (ch as u32 * 128 + cc as u32) as f32,
            Button::Note(ch, n) => (NOTE_BUTTON + ch as u32 * 128 + n as u32) as f32,
        }
    }

    fn from_code(v: f32) -> Option<Self> {
        let code = v as u32;
        let (ch, n) = (((code / 128) % 16) as u8, (code % 128) as u8);
        match code {
            _ if v < 0.0 => None,
            0..NOTE_BUTTON => Some(Button::Cc(ch, n)),
            c if c < 2 * NOTE_BUTTON => Some(Button::Note(ch, n)),
            _ => None,
        }
    }

    /// `CC 40 · ch 1` or `Note C2 (36) · ch 10`.
    pub fn text(self) -> String {
        match self {
            Button::Cc(ch, cc) => cc_text((ch, cc)),
            Button::Note(ch, n) => {
                format!(
                    "Note {} ({n}) · ch {}",
                    crate::browser::note_name(n),
                    ch + 1
                )
            }
        }
    }
}

/// The button mapped to `action` on module `id`.
pub fn button_mapping(state: &PatchState, id: ModuleId, action: &str) -> Option<Button> {
    let v = *state
        .modules
        .get(&id)?
        .params
        .get(&format!("{BTN_PREFIX}{action}"))?;
    Button::from_code(v)
}

/// Every (module, action) on this button.
fn mapped_buttons(state: &PatchState, button: Button) -> Vec<(ModuleId, String)> {
    let code = button.code();
    let mut out = Vec::new();
    for (&id, m) in &state.modules {
        for (k, &v) in m.params.range(BTN_PREFIX.to_string()..) {
            let Some(action) = k.strip_prefix(BTN_PREFIX) else {
                break;
            };
            if v == code {
                out.push((id, action.to_string()));
            }
        }
    }
    out
}

fn learn_button(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    id: ModuleId,
    action: &str,
    button: Button,
) {
    let state = editor.state();
    let Some((_, label)) = button_actions(state, id)
        .into_iter()
        .find(|(a, _)| a == action)
    else {
        return;
    };
    // One CC or note, one use: continuous mappings and other buttons on it are cleared.
    let mut changes: Vec<_> = match button {
        Button::Cc(ch, cc) => mapped(state, ch, cc)
            .into_iter()
            .map(|(oid, op)| (oid, format!("{CC_PREFIX}{}", op.name), None))
            .collect(),
        Button::Note(..) => Vec::new(),
    };
    changes.extend(
        mapped_buttons(state, button)
            .into_iter()
            .filter(|(oid, a)| (*oid, a.as_str()) != (id, action))
            .map(|(oid, a)| (oid, format!("{BTN_PREFIX}{a}"), None)),
    );
    changes.push((id, format!("{BTN_PREFIX}{action}"), Some(button.code())));
    editor.set_presentation(&changes);
    ui_state.last_message = Some(format!(
        "{} button → {} · {label}",
        button.text(),
        crate::names::rack_title(editor.state(), id)
    ));
}

/// Runs a button's action: a launch, a cancel or a transport command (runtime only).
pub(crate) fn fire(editor: &PatchEditor, ui_state: &mut UiState, id: ModuleId, action: &str) {
    if ui_state.host_clock && matches!(action, "run" | "restart") {
        ui_state.last_message = Some("Host clock: use REAPER transport or switch to Free".into());
        return;
    }
    let state = editor.state();
    let result = match action.split_once('.') {
        Some(("bank", b)) => b
            .parse()
            .map_err(|_| "bad action".to_string())
            .and_then(|b| crate::banks::launch(&mut ui_state.launches, state, id, b)),
        Some(("cue", n)) => n
            .parse()
            .map_err(|_| "bad action".to_string())
            .and_then(|n| {
                crate::cues::launch(&mut ui_state.launches, state, id, n)?;
                crate::cues::launched(ui_state, state, id, n);
                Ok(())
            }),
        _ => {
            match action {
                "cancel" => crate::cues::cancel_all(ui_state),
                // Decided on the audio thread from the clock's state: a report the UI has not
                // drawn yet cannot make the button do the wrong thing.
                "run" => ui_state.transport.push((id, Transport::Toggle)),
                "restart" => ui_state.transport.push((id, Transport::Restart)),
                _ => {}
            }
            Ok(())
        }
    };
    if let Err(e) = result {
        ui_state.last_message = Some(e);
    }
}

/// A second tap of the same pad within this many seconds jumps: egui's double-click window
/// (`max_double_click_delay`), so a pad does what the mouse does on a scene pad.
pub const DOUBLE_TAP_S: f64 = 0.3;

/// Lowest id wins when a patch has several, as with macros.
pub(crate) fn first_cues(state: &PatchState) -> Option<ModuleId> {
    state
        .modules
        .iter()
        .find(|(_, m)| m.kind == "cues")
        .map(|(&id, _)| id)
}

/// The controller's pads on `port` while the patch has cues and the controller's pads are
/// known, with which banks launch cues (`cues::pads_launch`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CuePads {
    pub pads: &'static knob_maps::Pads,
    /// Bank A, bank B: launches cues, else plays notes.
    pub launch: [bool; 2],
}

impl CuePads {
    /// The pad (1..16) a note-on of a bank that launches cues presses; that note does not play
    /// the patch. Anything else, note-offs included, plays.
    pub fn cue(&self, data: &[u8]) -> Option<usize> {
        self.pads.cue(data).filter(|&p| self.launch[(p - 1) / 8])
    }
}

pub fn cue_pads(state: &PatchState, port: Option<&str>) -> Option<CuePads> {
    let id = first_cues(state)?;
    Some(CuePads {
        pads: port.and_then(knob_maps::pads)?,
        launch: [0, 1].map(|b| crate::cues::pads_launch(state, id, b)),
    })
}

/// The last plain cue launch from a pad or note: (cues module, cue, time).
pub type LastTap = Option<(ModuleId, usize, f64)>;

/// The cue pad `pad` (`knob_maps::Pads::cue`: bank A 1..8, bank B 9..16) launches on cues
/// module `id`. With no part groups, bank A pad n is cue n and bank B launches nothing. With
/// part groups, bank A pad n is the n-th section and bank B plays the groups' lanes (each in
/// cue order, groups in order whatever their numbers): with one or two groups the top row is
/// group 1's cues 1-4 and the bottom row group 2's, with three or four each column is a group,
/// its cue 1 on top and 2 below. `None` where no cue is at that place, or the pad's bank
/// plays notes.
pub fn pad_cue(state: &PatchState, id: ModuleId, pad: usize) -> Option<usize> {
    if !(1..=16).contains(&pad) || !crate::cues::pads_launch(state, id, (pad - 1) / 8) {
        return None;
    }
    let groups = crate::cues::groups(state, id);
    if groups.is_empty() {
        return (1..=8).contains(&pad).then_some(pad);
    }
    let (g, place) = match pad {
        1..=8 => (0, pad - 1),
        9..=16 => {
            let (row, col) = ((pad - 9) / 4, (pad - 9) % 4);
            let (group, place) = if groups.len() <= 2 {
                (row, col)
            } else {
                (col, row)
            };
            (groups.get(group)?.g, place)
        }
        _ => return None,
    };
    crate::cues::cues(state, id)
        .into_iter()
        .filter(|c| crate::cues::group_of(state, id, c.n) == g)
        .nth(place)
        .map(|c| c.n)
}

/// Pad `pad` launches its cue (`pad_cue`) on the patch's first `cues` module as a click does;
/// the same cue again within `DOUBLE_TAP_S` (`last`) jumps as a double-click does. A pad with
/// no cue does nothing. `now` in seconds on one steady clock.
pub fn tap_cue(
    editor: &PatchEditor,
    ui_state: &mut UiState,
    last: &mut LastTap,
    pad: usize,
    now: f64,
) {
    let state = editor.state();
    if let Some(id) = first_cues(state) {
        if let Some(n) = pad_cue(state, id, pad) {
            tap(editor, ui_state, last, id, n, now);
        }
    }
}

fn tap(
    editor: &PatchEditor,
    ui_state: &mut UiState,
    last: &mut LastTap,
    id: ModuleId,
    n: usize,
    now: f64,
) {
    let state = editor.state();
    if !crate::cues::cues(state, id).iter().any(|c| c.n == n) {
        return;
    }
    let double = last
        .take()
        .is_some_and(|(m, pad, at)| (m, pad) == (id, n) && now - at < DOUBLE_TAP_S);
    let launch = if double {
        crate::cues::jump
    } else {
        *last = Some((id, n, now));
        crate::cues::launch
    };
    match launch(&mut ui_state.launches, state, id, n) {
        Ok(()) => crate::cues::launched(ui_state, state, id, n),
        Err(e) => ui_state.last_message = Some(e),
    }
}

/// A note-on taken for a button (`NoteButtons::take`): a pending button learn takes it, else it
/// presses the buttons learned to it, a cue's as a pad does (`tap_cue`). Runs on the control
/// thread; `now` as for `tap_cue`.
pub fn note_on(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    last: &mut LastTap,
    (ch, note): (u8, u8),
    now: f64,
) {
    let button = Button::Note(ch, note);
    if let Some((id, param)) = ui_state.learn.take_if(|(_, p)| p.starts_with(BTN_PREFIX)) {
        learn_button(editor, ui_state, id, &param[BTN_PREFIX.len()..], button);
        return;
    }
    for (id, action) in mapped_buttons(editor.state(), button) {
        match action.strip_prefix("cue.").and_then(|n| n.parse().ok()) {
            Some(n) => tap(editor, ui_state, last, id, n, now),
            None => fire(editor, ui_state, id, &action),
        }
    }
}

/// The note-ons that are buttons, not notes: those learned to one, and every note-on while a
/// button learns. Atomics, so the MIDI callback and the audio thread read them without a lock
/// or an allocation.
#[derive(Default)]
pub struct NoteButtons {
    /// One bit per channel × 128 + note.
    notes: [AtomicU64; 32],
    learning: AtomicBool,
}

impl NoteButtons {
    /// Follows the patch's note buttons and a pending button learn.
    pub fn sync(&self, state: &PatchState, ui_state: &UiState) {
        let mut bits = [0u64; 32];
        for m in state.modules.values() {
            for (k, &v) in m.params.range(BTN_PREFIX.to_string()..) {
                if !k.starts_with(BTN_PREFIX) {
                    break;
                }
                if let Some(Button::Note(ch, n)) = Button::from_code(v) {
                    let i = ch as usize * 128 + n as usize;
                    bits[i / 64] |= 1 << (i % 64);
                }
            }
        }
        for (a, b) in self.notes.iter().zip(bits) {
            a.store(b, Ordering::Relaxed);
        }
        let learning = (ui_state.learn.as_ref()).is_some_and(|(_, p)| p.starts_with(BTN_PREFIX));
        self.learning.store(learning, Ordering::Relaxed);
    }

    /// `(channel, note)` of a note-on that goes to `note_on` instead of the patch. Note-offs
    /// still play: they end nothing, or a note started before the note became a button.
    pub fn take(&self, data: &[u8]) -> Option<(u8, u8)> {
        let [status, note, velocity] = *data else {
            return None;
        };
        if status & 0xF0 != 0x90 || velocity == 0 || note > 127 {
            return None;
        }
        let i = (status & 15) as usize * 128 + note as usize;
        let learned = self.notes[i / 64].load(Ordering::Relaxed) & (1 << (i % 64)) != 0;
        (learned || self.learning.load(Ordering::Relaxed)).then_some((status & 15, note))
    }
}

/// A button mapping's hover text: `CC 40 · ch 1 → Launch bank B`.
pub fn button_text(state: &PatchState, id: ModuleId, action: &str) -> Option<String> {
    let m = button_mapping(state, id, action)?;
    Some(format!("MIDI button {}", m.text()))
}

/// The mapping view's label of a learned CC or note: `CC 74`, `Note 36`.
fn binding_text(b: Button) -> String {
    match b {
        Button::Cc(_, cc) => format!("CC {cc}"),
        Button::Note(_, n) => format!("Note {n}"),
    }
}

/// What drives param `param` of module `id`, for the mapping view: its learned CC, else the
/// macro knob that drives it (`E1`.. of a built-in map, the CC of a knob profile). A knob
/// whose CC the patch uses elsewhere drives nothing, so it is not shown.
pub fn param_binding(
    state: &PatchState,
    ui_state: &UiState,
    id: ModuleId,
    param: &str,
) -> Option<String> {
    if let Some((ch, cc)) = mapping(state, id, param) {
        return Some(binding_text(Button::Cc(ch, cc)));
    }
    let knobs = knobs(&ui_state.knob_profiles, ui_state.midi_input.as_deref())?;
    let (_, p, ch, cc) = profile_macros(state, ui_state)
        .into_iter()
        .find(|&(pid, p, ..)| pid == id && p.name == param)?;
    let drives = |ch: u32| {
        profile_target(state, ui_state, ch as u8, cc as u8)
            .is_some_and(|(pid, pp)| pid == id && pp.name == p.name)
    };
    if !ch.map_or_else(|| (0..16).all(drives), drives) {
        return None;
    }
    Some(match knobs {
        Knobs::BuiltIn(_) => {
            let i = MACRO_INFO.params.iter().position(|m| m.name == p.name)?;
            format!("E{}", i + 1)
        }
        Knobs::Profile(_) => format!("CC {cc}"),
    })
}

/// The learned button of `action` on module `id`, for the mapping view.
pub fn button_binding(state: &PatchState, id: ModuleId, action: &str) -> Option<String> {
    button_mapping(state, id, action).map(binding_text)
}

/// What launches cue `n` of cues module `id`, for the mapping view: its learned button, else
/// the controller pad (`A1`..`A8`, `B1`..`B8`) whose note no button has taken.
pub fn cue_binding(
    state: &PatchState,
    ui_state: &UiState,
    id: ModuleId,
    n: usize,
) -> Option<String> {
    if let Some(b) = button_binding(state, id, &format!("cue.{n}")) {
        return Some(b);
    }
    let pads = cue_pads(state, ui_state.midi_input.as_deref())?.pads;
    if first_cues(state) != Some(id) {
        return None;
    }
    (1..=16)
        .find(|&pad| {
            pad_cue(state, id, pad) == Some(n)
                && mapped_buttons(state, Button::Note(pads.channel, pads.notes[pad - 1])).is_empty()
        })
        .map(|pad| format!("{}{}", if pad <= 8 { 'A' } else { 'B' }, (pad - 1) % 8 + 1))
}

pub fn unlearn(editor: &mut PatchEditor, id: ModuleId, param: &str) {
    editor.set_presentation(&[(id, format!("{CC_PREFIX}{param}"), None)]);
}

/// A param's value control: option buttons for a stepped param, else a slider with the knob's
/// text. Edits go through the same gesture path as a knob drag.
pub(crate) fn param_editor(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    id: ModuleId,
    param: &'static ParamInfo,
    label: bool,
    hit: Option<String>,
) {
    let Some(kind) = editor.state().modules.get(&id).map(|m| m.kind.clone()) else {
        return;
    };
    let current = routing::base_value(editor.state(), id, param);
    if param.taper == Taper::Stepped {
        let r = ui.horizontal_wrapped(|ui| {
            if label {
                ui.label(routing::param_label(param));
            }
            let labels = routing::step_labels(&kind, param.name);
            let n = (param.max - param.min).round() as usize + 1;
            for k in 0..n {
                let opt = param.min + k as f32;
                let text = labels
                    .and_then(|l| l.get(k).copied())
                    .map_or(format!("{opt}"), str::to_string);
                let r = ui.selectable_label(current.round() == opt, text);
                if let Some(h) = &hit {
                    ui_state.record(format!("{h}.{k}"), r.rect);
                }
                if r.clicked() && current.round() != opt {
                    editor.set_param(id, param.name, opt);
                }
            }
        });
        if let Some(h) = hit {
            ui_state.record(h, r.response.rect);
        }
        return;
    }
    let mut value = current;
    // No `step_by`: egui snaps the shown value and reports it as a change every frame, which
    // would rewrite a stored 12.8 as 13 and undo could never get back past it.
    let mut slider = egui::Slider::new(&mut value, param.min..=param.max)
        .logarithmic(param.taper == Taper::Exponential)
        .custom_formatter(|v, _| routing::fmt_value(param, v as f32))
        .custom_parser(|t| routing::parse_value(param, t).map(f64::from));
    if label {
        slider = slider.text(routing::param_label(param));
    }
    let resp = ui.add(slider);
    if let Some(h) = hit {
        ui_state.record(h, resp.rect);
    }
    // Only a real user change: the log slider's round trip can differ from `current` (at the
    // range ends), and writing that back every frame flooded undo.
    if resp.changed() && value != current {
        let target = ParamTarget::Module {
            id,
            param: param.name.into(),
        };
        let continuing = resp.dragged() && !resp.drag_started();
        editor.set_param_gesture(target, value, !continuing);
    }
}

/// The editor of composite control `e` (a rack card or the fallback sheet): through its
/// mapping when it has one, else `param_editor` on its param. A route amount has its own.
pub(crate) fn control_editor(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    e: &Exposure,
    hit: Option<String>,
) {
    let Some(m) = &e.mapping else {
        if let Some((ParamTarget::Module { id, .. }, _, p)) =
            crate::snapshots::control(editor.state(), &e.target)
        {
            param_editor(editor, ui_state, ui, id, p, false, hit);
        }
        return;
    };
    let Some((shown, _)) = mapped_shown(editor.state(), e) else {
        return;
    };
    let mut value = shown;
    let (lo, hi) = (
        m.display.lo.min(m.display.hi),
        m.display.lo.max(m.display.hi),
    );
    // `Edits`: a stored value outside the range shows as it is until the user moves it.
    let resp = ui.add(
        egui::Slider::new(&mut value, lo..=hi)
            .logarithmic(m.display.curve == Curve::Exponential && lo > 0.0)
            .clamping(egui::SliderClamping::Edits)
            .custom_formatter(|v, _| fmt_mapped(m, v as f32))
            .custom_parser(|t| {
                t.trim()
                    .trim_end_matches(m.unit.as_str())
                    .trim()
                    .parse()
                    .ok()
            }),
    );
    if let Some(h) = hit {
        ui_state.record(h, resp.rect);
    }
    if resp.changed() && value != shown {
        move_mapped(editor, e, value, !resp.dragged() || resp.drag_started());
    }
}

/// Mapped control `e`'s display value, from its first target's stored value and unclamped,
/// and that value's position on the mapping (for drawing; 0 where the curve cannot reach it).
pub(crate) fn mapped_shown(state: &PatchState, e: &Exposure) -> Option<(f32, f32)> {
    let m = e.mapping.as_ref()?;
    let (_, v, _) = crate::snapshots::control(state, &e.target)?;
    let t = m.scales.first()?.position(v);
    Some(if t.is_finite() {
        (m.display.at(t), t)
    } else {
        (m.display.lo, 0.0)
    })
}

/// The position (0..1) a reset returns mapped control `e` to: its mapping's stored default,
/// else the first target's own default mapped back through its scale. Clamped, since a
/// hand-edited file may store one outside the range.
pub(crate) fn mapped_default(state: &PatchState, e: &Exposure) -> Option<f32> {
    let m = e.mapping.as_ref()?;
    let t = match m.default {
        Some(t) => t,
        None => {
            let (_, _, p) = crate::snapshots::control(state, &e.target)?;
            m.scales.first()?.position(p.default)
        }
    };
    t.is_finite().then(|| t.clamp(0.0, 1.0))
}

/// A mapped value with its unit, to a precision that fits the display range.
pub(crate) fn fmt_mapped(m: &Mapping, v: f32) -> String {
    let span = (m.display.hi - m.display.lo).abs();
    let digits = if span >= 100.0 {
        0
    } else if span >= 10.0 {
        1
    } else {
        2
    };
    if m.unit.is_empty() {
        format!("{v:.digits$}")
    } else {
        format!("{v:.digits$} {}", m.unit)
    }
}

/// What moving mapped control `e` to display value `shown` writes, as (target, value now,
/// new value): each target its own scaled value, kept in its param's range and on a whole
/// option when stepped. A value the curve cannot reach is left out.
pub(crate) fn mapped_writes(
    state: &PatchState,
    e: &Exposure,
    shown: f32,
) -> Vec<(ParamTarget, f32, f32)> {
    e.moved_to(shown)
        .unwrap_or_default()
        .into_iter()
        .zip(e.targets())
        .filter_map(|((target, v), t)| {
            let (_, now, p) = crate::snapshots::control(state, t)?;
            let v = if p.taper == Taper::Stepped {
                v.round()
            } else {
                v
            }
            .clamp(p.min, p.max);
            v.is_finite().then_some((target, now, v))
        })
        .collect()
}

/// Moves mapped control `e` to display value `shown`: every target in one undo step, which
/// `first` starts and later frames of the same gesture join. False when it wrote nothing.
pub fn move_mapped(editor: &mut PatchEditor, e: &Exposure, shown: f32, first: bool) -> bool {
    let writes = mapped_writes(editor.state(), e, shown);
    let wrote = !writes.is_empty();
    for (k, (target, _, v)) in writes.into_iter().enumerate() {
        editor.set_param_group(target, v, !first || k > 0);
    }
    wrote
}

/// The label a pin shows: the user's, else the control's own name.
pub fn pin_label(state: &PatchState, pin: &Pin) -> String {
    if let Some(l) = state.label(pin.id, &format!("{PIN_PREFIX}{}", pin.key)) {
        // A pin made from a composite control keeps its automatic label (`cutoff · #4`): it
        // reads by the module's rack name, which follows the rack.
        let auto = Exposure {
            label: l.to_string(),
            target: kabl_core::PortRef::Param {
                id: pin.id,
                param: pin.key.clone(),
            },
            also: Vec::new(),
            mapping: None,
        };
        return crate::names::exposure_label(state, &auto);
    }
    pin_label_raw(state, pin)
}

/// [`pin_label`] as it is saved: an automatic label stays `cutoff · #4`, so whatever stores it
/// still recognises it as automatic when the rack changes.
pub(crate) fn pin_label_raw(state: &PatchState, pin: &Pin) -> String {
    if let Some(l) = state.label(pin.id, &format!("{PIN_PREFIX}{}", pin.key)) {
        return l.to_string();
    }
    match pin.key.as_str() {
        TRANSPORT => return "Transport".into(),
        BANKS => return "Banks".into(),
        CUE_PADS => return "Cues".into(),
        _ => {}
    }
    if let Some(name) = crate::macro_name(state, pin.id, &pin.key) {
        return name;
    }
    pin_param(state, pin).map_or(pin.key.clone(), routing::target_label)
}

pub(crate) fn pin_param(state: &PatchState, pin: &Pin) -> Option<&'static ParamInfo> {
    state
        .modules
        .get(&pin.id)
        .and_then(|m| registry::info_for(&m.kind))
        .and_then(|i| i.params.iter().find(|p| p.name == pin.key))
}

/// What a pin really is: `Mixer #26 · Level 1 · from Sequencer #3`.
pub fn pin_source(state: &PatchState, pin: &Pin) -> String {
    let control = match pin.key.as_str() {
        TRANSPORT => "Run/Stop, Restart".to_string(),
        BANKS => "Launch A–D".to_string(),
        CUE_PADS => "Launch cues".to_string(),
        _ => pin_param(state, pin).map_or(pin.key.clone(), routing::target_label),
    };
    let mut s = format!("{} · {control}", crate::names::rack_title(state, pin.id));
    if let Some(src) = mixer_source(state, pin.id, &pin.key) {
        s.push_str(&format!(" · from {src}"));
    }
    // The composites the module sits in, outermost first.
    let mut path = Vec::new();
    let mut at = state
        .composites
        .iter()
        .find(|(_, c)| c.members.contains(&pin.id))
        .map(|(&c, _)| c);
    while let Some(c) = at.and_then(|c| state.composites.get(&c)) {
        path.push(c.name.as_str());
        at = c.parent;
    }
    if !path.is_empty() {
        path.reverse();
        s = format!("{} · {s}", path.join(" / "));
    }
    s
}

/// Right-click on composite `id`'s face control `key`, drawn over `rect`, which sets `param` of
/// leaf `leaf`: "Pin to Perform" pins that param as the module menu does, named by the
/// exposure's `label`. A pinned param shows checked and unpins, so it is never pinned twice.
#[allow(clippy::too_many_arguments)]
pub(crate) fn face_menu(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &egui::Ui,
    rect: egui::Rect,
    id: kabl_core::CompositeId,
    key: u64,
    leaf: ModuleId,
    param: &'static str,
    label: &str,
) {
    // Hover only: the control drawn over the same rect keeps every click and drag.
    let resp = ui.interact(
        rect,
        egui::Id::new(("face-menu", id, key)),
        egui::Sense::hover(),
    );
    let open = resp.contains_pointer() && ui.input(|i| i.pointer.secondary_clicked());
    if open {
        ui_state.daw_rename = None;
    }
    let renamable = (editor.state().modules.get(&leaf))
        .and_then(|m| registry::info_for(&m.kind))
        .and_then(|i| Some((i.kind, i.params.iter().find(|p| p.name == param)?)))
        .is_some_and(|(kind, p)| crate::daw_name::renamable(kind, p));
    let st = ui_state.style.clone();
    let shown = egui::Popup::menu(&resp)
        .open_memory(open.then_some(egui::SetOpenCommand::Bool(true)))
        .at_pointer_fixed()
        .frame(crate::kit::popover_frame(&st))
        // The rename field takes clicks, so the menu closes itself after the other items.
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(220.0)
        .show(|ui| {
            let mut on = is_pinned(editor.state(), leaf, param);
            let r = crate::kit::toggle(ui, &st, &mut on, "Pin to Perform");
            ui_state.record("menu:face-pin".into(), r.rect);
            if renamable {
                crate::kit::menu_rule(ui, &st);
                crate::daw_name::items(editor, ui_state, ui, leaf, param);
            }
            if !r.clicked() {
                return;
            }
            ui.close();
            if is_pinned(editor.state(), leaf, param) {
                toggle_pin(editor, leaf, param);
                return;
            }
            let k = format!("{PIN_PREFIX}{param}");
            let order = pins(editor.state())
                .last()
                .map_or(0.0, |p| p.order.floor() + 1.0);
            let mut ops = vec![kabl_core::Op::SetParam {
                target: ParamTarget::Module {
                    id: leaf,
                    param: k.clone(),
                },
                value: order,
            }];
            let label = label.trim();
            if !label.is_empty() {
                ops.push(kabl_core::Op::SetLabel {
                    id: leaf,
                    key: k,
                    text: Some(label.to_string()),
                });
            }
            editor.edit(ops);
            ui_state.perform_open = true;
            ui_state.pin_reveal = Some((leaf, param.to_string()));
        });
    let typing = (ui_state.daw_rename.as_ref()).is_some_and(|r| r.0 == leaf && r.1 == param);
    if shown.is_none() && typing {
        ui_state.daw_rename = None;
    }
}

/// Renames a pin (empty = back to the control's own name). One undo step, no audio rebuild.
pub fn rename_pin(editor: &mut PatchEditor, id: ModuleId, key: &str, text: &str) {
    let text = text.trim();
    editor.set_label(
        id,
        &format!("{PIN_PREFIX}{key}"),
        (!text.is_empty()).then(|| text.to_string()),
    );
}

/// For a mixer channel level: the sequencer, MIDI input or oscillator its input comes from,
/// traced upstream through the audio cables (nearest sequencer or MIDI input first).
pub(crate) fn mixer_source(state: &PatchState, id: ModuleId, param: &str) -> Option<String> {
    let ch = param.strip_prefix("level")?;
    if state.modules.get(&id)?.kind != "mixer" {
        return None;
    }
    let into = |id: ModuleId, port: Option<&str>| -> Vec<ModuleId> {
        state
            .cables
            .values()
            .filter_map(|c| match (&c.to, &c.from) {
                (
                    kabl_core::PortRef::Module { id: to, port: p },
                    kabl_core::PortRef::Module { id: from, .. },
                ) if *to == id && port.is_none_or(|q| q == p) => Some(*from),
                _ => None,
            })
            .collect()
    };
    let mut queue: std::collections::VecDeque<ModuleId> = into(id, Some(&format!("in{ch}"))).into();
    let first = *queue.front()?;
    let mut seen = std::collections::BTreeSet::new();
    let mut osc = None;
    while let Some(m) = queue.pop_front() {
        if !seen.insert(m) {
            continue;
        }
        match state.modules.get(&m).map(|s| s.kind.as_str()) {
            Some("seq" | "midi.in") => return Some(routing::source_label(state, m, "out")),
            Some("osc.va") if osc.is_none() => osc = Some(m),
            _ => {}
        }
        queue.extend(into(m, None));
    }
    Some(routing::source_label(state, osc.unwrap_or(first), "out"))
}

/// Right-click menu entries for a module: pin toggles and MIDI learn.
pub fn module_menu(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    id: ModuleId,
    info: &'static kabl_modules::ModuleInfo,
) {
    let edit = ui_state.edit_bank_of(editor.state(), id);
    let shown = |p: &&ParamInfo| crate::rack::visible(info, p.name, edit);
    let st = ui_state.style.clone();
    let st = &*st;
    let r = crate::kit::submenu(ui, st, "Pin to Perform", |ui| {
        let special = match info.kind {
            "clock" => Some((TRANSPORT, "Transport (Run/Stop, Restart)")),
            "seq" => Some((BANKS, "Bank launch buttons")),
            "cues" => Some((CUE_PADS, "Cue buttons")),
            _ => None,
        };
        if let Some((key, text)) = special {
            let mut on = is_pinned(editor.state(), id, key);
            let r = crate::kit::toggle(ui, st, &mut on, text);
            ui_state.record(format!("menu:pin:{key}"), r.rect);
            if r.clicked() {
                toggle_pin(editor, id, key);
                ui_state.perform_open = true;
                ui_state.pin_reveal = Some((id, key.to_string()));
            }
        }
        for p in info.params.iter().filter(shown) {
            let mut on = is_pinned(editor.state(), id, p.name);
            let r = crate::kit::toggle(ui, st, &mut on, &routing::param_label(p));
            ui_state.record(format!("menu:pin:{}", p.name), r.rect);
            if r.clicked() {
                toggle_pin(editor, id, p.name);
                ui_state.perform_open = true;
                ui_state.pin_reveal = Some((id, p.name.to_string()));
            }
        }
    });
    ui_state.record("menu:pin".into(), r.rect);
    let actions = button_actions(editor.state(), id);
    if !actions.is_empty() {
        let r = crate::kit::submenu(ui, st, "MIDI button", |ui| {
            for (action, label) in actions {
                let map = button_mapping(editor.state(), id, &action);
                let text = match map {
                    Some(m) => format!("{label}  ({})", m.text()),
                    None => label,
                };
                let r = crate::kit::menu_item(ui, st, &text, false);
                ui_state.record(format!("menu:button:{action}"), r.rect);
                if r.clicked() {
                    ui_state.learn = Some((id, format!("{BTN_PREFIX}{action}")));
                    ui_state.knob_setup = None;
                    ui_state.perform_open = true;
                    ui.close();
                }
                if map.is_some() {
                    let r = crate::kit::menu_item_tone(
                        ui,
                        st,
                        "Clear mapping",
                        false,
                        crate::kit::Tone::Text2,
                        true,
                    );
                    ui_state.record(format!("menu:button-clear:{action}"), r.rect);
                    if r.clicked() {
                        editor.set_presentation(&[(id, format!("{BTN_PREFIX}{action}"), None)]);
                        ui.close();
                    }
                }
            }
        });
        ui_state.record("menu:button".into(), r.rect);
    }
    if info.params.iter().any(learnable) {
        let r = crate::kit::submenu(ui, st, "MIDI learn", |ui| {
            for p in info.params.iter().filter(shown).filter(|p| learnable(p)) {
                let text = match mapping(editor.state(), id, p.name) {
                    Some(m) => format!("{}  ({})", routing::target_label(p), cc_text(m)),
                    None => routing::target_label(p),
                };
                let r = crate::kit::menu_item(ui, st, &text, false);
                ui_state.record(format!("menu:learn:{}", p.name), r.rect);
                if r.clicked() {
                    ui_state.learn = Some((id, p.name.to_string()));
                    ui_state.knob_setup = None;
                    ui_state.perform_open = true;
                    ui_state.pin_reveal = Some((id, p.name.to_string()));
                    ui.close();
                }
            }
        });
        ui_state.record("menu:learn".into(), r.rect);
    }
}

/// Runtime MIDI pickup state, keyed by (module, param).
pub type TakeoverMap = HashMap<(ModuleId, String), Takeover>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_clock_blocks_rack_and_midi_transport_only() {
        let editor = PatchEditor::new();
        let mut view = UiState {
            host_clock: true,
            ..UiState::default()
        };
        fire(&editor, &mut view, 1, "run");
        fire(&editor, &mut view, 1, "restart");
        assert!(view.transport.is_empty());
        fire(&editor, &mut view, 1, "cancel");
        assert_eq!(view.launches.len(), 1);
        view.host_clock = false;
        fire(&editor, &mut view, 1, "run");
        assert_eq!(view.transport.len(), 1);
    }

    #[test]
    fn takeover_waits_for_the_hardware_to_reach_the_value() {
        let mut t = Takeover::default();
        // Hardware far below the parameter: nothing moves until it crosses 0.5.
        assert_eq!(t.feed(0.1, 0.5), None);
        assert_eq!(t.feed(0.3, 0.5), None);
        assert_eq!(t.feed(0.6, 0.5), Some(0.6));
        assert_eq!(t.feed(0.2, 0.6), Some(0.2));
        // Near enough counts at once, from either side.
        let mut t = Takeover::default();
        assert_eq!(t.feed(0.505, 0.5), Some(0.505));
        let mut t = Takeover::default();
        assert_eq!(t.feed(0.9, 0.5), None);
        assert_eq!(t.feed(0.45, 0.5), Some(0.45));
    }
}
