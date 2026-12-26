//! `kabl-ui`: the rack editor (brief section 12's `ui` crate). Split like `kabl-standalone` into a
//! display-independent core (`editor.rs`'s `PatchEditor`: patch editing over
//! `kabl_core::PatchLog`, testable headlessly), pure rack geometry (`rack.rs`), and the `egui`
//! rendering here and in `routing.rs`. `main.rs` wires live audio (cpal/midir) and the window.
//!
//! `show()` is testable without a display: `egui::Context` only needs `begin_pass`/`end_pass`
//! to drive a frame, so real egui input can be injected (`tests/interaction.rs`).
//!
//! Everything view-only lives in `UiState` and never touches the patch or the audio: theme,
//! zoom and pan, cable view, which modules are expanded, push vs float. The one presentation
//! choice that is saved with the patch is each module's face (primary controls), stored as
//! `face.*` params that the compiler never reads (`rack::FACE_PREFIX`).

pub mod about;
pub mod banks;
pub mod browser;
pub mod cable_life;
mod cable_look;
mod cable_settle;
pub mod code_examples;
pub mod code_notice;
pub mod compare;
pub mod composites;
pub mod control;
pub mod cues;
pub mod daw_name;
pub mod design_page;
pub mod desktop;
pub mod displays;
mod drawer;
mod drum_displays;
mod drum_grid;
pub mod editor;
pub mod explain;
pub mod filebrowser;
pub mod first_run;
mod fm6;
mod fx_displays;
pub mod help;
pub mod i18n;
pub mod inspect;
pub mod keys;
pub mod kit;
mod kit_card;
pub mod knob_maps;
mod label_dim;
pub mod lessons;
pub mod library;
pub mod module_install;
pub mod names;
pub mod panels;
mod part_card;
mod pattern;
#[cfg(test)]
mod pattern_tests;
pub mod perform;
mod perform_view;
pub mod planes;
pub mod rack;
mod rack_editor;
mod wheel;
use wheel::OwnedScroll;
pub mod record;
pub mod routing;
mod seq_editor;
pub mod snapshots;
pub mod sound_preview;
pub mod store;
pub mod style;
pub mod tables;
pub mod theme;
#[cfg(test)]
mod theme_tests;

pub use editor::PatchEditor;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::{Duration, Instant};

use egui::{pos2, vec2, Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, Vec2 as EguiVec2};
use kabl_core::sound_ref::{KIT_KIND, SLOT_KIND, SOUND_KIND};
use kabl_core::{CableId, ModuleId, PatchState, PortRef, Vec2};
use kabl_engine::patch_engine::Command;
use kabl_modules::builtins::{seq, DelayLock, LfoSync, Transport};
use kabl_modules::info::PortDirection;
use kabl_modules::module::Push;
use kabl_modules::registry;
use kit::Tip;
use rack::{Decor, Geo, Layout, Placed, JACK_R, PANEL_H};
use routing::Look;
use style::Style;
use theme::{theme, Theme};

/// Width of the routing drawer (right).
pub const DRAWER_W: f32 = 320.0;
/// Window width below which (the plugin's 1180 px) the drawer floats over the rack and the
/// rack fits itself to the window.
pub const COMPACT_W: f32 = 1280.0;
pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 2.0;
/// Largest zoom the automatic fit may pick: small patches fill the window, as in the mockup.
const FIT_MAX_ZOOM: f32 = 1.5;

/// How patch cables are drawn. Positions never change between modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CableView {
    /// Every cable.
    All,
    /// Cables touching the selected module at full strength, the rest faint.
    Focus,
    /// No cables; jacks and modulated knobs show badges instead.
    Hidden,
}

pub(crate) fn cable_color(st: &Style, id: CableId) -> Color32 {
    st.route_colors[(id as usize) % st.route_colors.len()]
}

/// The zoom and pan of the rack's view.
type Camera = (f32, EguiVec2);

/// The rack's view as Back returns to it: a view nobody had touched is untouched again.
#[derive(Clone, Copy, Debug)]
struct SavedCamera {
    at: Camera,
    framed: Option<Camera>,
}

/// World (rack units at 100 %) to screen.
#[derive(Clone, Copy)]
struct Xf {
    origin: Pos2,
    zoom: f32,
}

impl Xf {
    fn p(&self, w: Pos2) -> Pos2 {
        self.origin + w.to_vec2() * self.zoom
    }
    fn r(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.p(r.min), self.p(r.max))
    }
    fn inv(&self, s: Pos2) -> Pos2 {
        ((s - self.origin) / self.zoom).to_pos2()
    }
}

/// One macro a cue drives: where it is, where it is heading and how far along (0..=1; 1 =
/// arrived, held there).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MacroLive {
    pub value: f32,
    pub to: f32,
    pub progress: f32,
}

impl UiState {
    /// What the audio thread says about macro `k` of `id`, while its reports keep coming.
    pub fn live_macro(&self, id: ModuleId, k: u8) -> Option<MacroLive> {
        let (m, at) = self.macro_live.get(&(id, k))?;
        (at.elapsed() < std::time::Duration::from_millis(400)).then_some(*m)
    }

    /// Takes one morph report from the audio thread: `target` is at `value`, heading to `to`,
    /// `progress` of the way (1 = arrived, held). A macro's goes to `macro_live`, any other
    /// param's to `param_live`.
    pub fn accept_morph(
        &mut self,
        target: kabl_engine::runtime::RuntimeTarget,
        value: f32,
        to: f32,
        progress: f32,
        at: std::time::Instant,
    ) {
        let live = MacroLive {
            value,
            to,
            progress,
        };
        match target {
            kabl_engine::runtime::RuntimeTarget::Param {
                id,
                kind: "macro",
                index,
            } => {
                self.macro_live.insert((id, index as u8), (live, at));
            }
            t => {
                self.param_live.insert(t, (live, at));
            }
        }
    }

    /// Where a new morph of `target` starts when the engine, not the document, holds its value,
    /// while the audio thread's reports keep coming. A macro a cue moved or holds plays the
    /// cue's value while the document keeps the hand's; any other param's morph leaves the
    /// document at its target, so its report counts only until it arrives.
    pub fn morph_from(&self, target: &kabl_engine::runtime::RuntimeTarget) -> Option<f32> {
        if let kabl_engine::runtime::RuntimeTarget::Param {
            id,
            kind: "macro",
            index,
        } = *target
        {
            return self.live_macro(id, index as u8).map(|m| m.value);
        }
        let (m, at) = self.param_live.get(target)?;
        (at.elapsed() < std::time::Duration::from_millis(400) && m.progress < 1.0)
            .then_some(m.value)
    }

    /// Where param `p` of `id` is now: a macro a cue is driving reads as the cue moved it,
    /// anything else as stored.
    pub fn param_now(&self, state: &PatchState, id: ModuleId, p: &kabl_modules::ParamInfo) -> f32 {
        let live = state
            .modules
            .get(&id)
            .filter(|m| m.kind == "macro")
            .and_then(|_| p.name.strip_prefix('m')?.parse::<u8>().ok())
            .and_then(|k| self.live_macro(id, k.checked_sub(1)?));
        live.map_or_else(|| routing::base_value(state, id, p), |m| m.value)
    }

    /// Where macro `k` of `id` is now: the cue's morph if one is driving it, else the knob.
    pub fn macro_now(&self, state: &PatchState, id: ModuleId, k: u8) -> f32 {
        self.live_macro(id, k).map_or_else(
            || {
                let p = &kabl_modules::builtins::MACRO_INFO.params[k as usize];
                routing::base_value(state, id, p)
            },
            |m| m.value,
        )
    }
}

/// Interaction and view state that is not part of the patch.
pub struct UiState {
    pub composites: composites::View,
    /// Which side of the piece is in front; never saved.
    pub planes: planes::Planes,
    pub selected_kind: String,
    pub selected_module: Option<ModuleId>,
    /// The Sound reference the keyboard plays (`control::keys_part`); never saved.
    pub keys_part: Option<ModuleId>,
    pub(crate) selected_composite: Option<kabl_core::CompositeId>,
    pub(crate) scope: Option<kabl_core::CompositeId>,
    pub(crate) navigation: Vec<rack_editor::ReturnView>,
    face_order: Option<Vec<usize>>,
    /// The last rack layout, reused while nothing it reads changes.
    rack_memo: std::cell::RefCell<rack_editor::Memo>,
    navigation_editor: u64,
    pending_output: Option<PortRef>,
    moving: Option<Moving>,
    /// The hand on a Shape's line, as last sent to the audio thread, and the one this frame has
    /// drawn so far (`send_push`). Never in the document.
    push: Option<(ModuleId, Push)>,
    pushing: Option<(ModuleId, Push)>,
    /// Where that line was drawn at the press: the hand lets go when it is drawn elsewhere.
    pushed_line: Rect,
    /// When the last frame ended.
    frame_end: Instant,
    /// The sound library (`None` until `main.rs` opens it, or in tests that don't need it).
    pub library: Option<library::Library>,
    /// The open document; set from the editor on the first frame when `None`.
    pub doc: Option<browser::Doc>,
    pub browser: browser::Browser,
    /// The sound browser (left panel) is open.
    pub browser_open: bool,
    /// Every question answered: `main.rs` closes the window.
    pub quit_now: bool,
    /// The last Load came from the browser and is a piece: its clocks start stopped.
    pub load_stopped: bool,
    /// Output sample rate, for preview lengths (set by `main.rs`).
    pub sample_rate: f32,
    pub last_message: Option<String>,
    /// Messages as toasts (errors stay, warnings 8 s, success 3 s); fed from `last_message`.
    pub toasts: Vec<kit::g4::Toast>,
    /// The `last_message` text already turned into a toast.
    toast_seen: Option<String>,
    /// Scene (0 rack, 1 perform, 2 sounds) of the last frame and when it was entered: the view
    /// fades in from there.
    view_seen: Option<(u8, f64)>,
    /// Zoom and pan the camera is gliding toward (`zoom` and `pan` are what is drawn now).
    glide: Option<Camera>,
    /// The empty rack's Add module button asks the toolbar to open its menu.
    add_menu_req: bool,
    pub cable_view: CableView,
    /// The knob (module, param) whose routes the drawer lists and whose ring edits
    /// `selected_route`.
    pub inspected: Option<(ModuleId, String)>,
    /// The route the ring and the drawer's highlight refer to. Never re-pointed silently: it is
    /// cleared when that route disappears, and only set by an explicit pick or by inspecting a
    /// knob that has exactly one route.
    pub selected_route: Option<CableId>,
    /// The cable whose pattern and probability the drawer edits (`routing::cable_panel`).
    pub cable_fn: Option<CableId>,
    /// The About box.
    pub about: about::About,
    /// A Microsoft Store build (`store::STORE_BUILD`): set only by the standalone start-up. Shows
    /// the plugins note once and the "Install plugins..." menu item.
    pub store: bool,
    /// The plugins note was dismissed in this session (`store::note`).
    pub store_note_seen: bool,
    /// Output jack being dragged toward a knob or input.
    port_drag: Option<PortRef>,
    /// Jack cable whose plug is being pulled out of its input (moved or removed on release).
    unplug: Option<CableId>,
    /// Knob body / ring / lane-dot drag in progress.
    pub(crate) drag: Option<routing::DragGrab>,
    /// This frame drew a menu's Remove row, which takes Delete (`keys::Owner`).
    pub(crate) remove_row: bool,
    pub(crate) base_text: String,
    pub(crate) base_text_for: Option<(ModuleId, String)>,
    /// Screen rects of interactive targets drawn last frame (`knob:4.attack_ms`,
    /// `ring:4.attack_ms`, `out:9.out`, `in:5.cv`, `sel:4.timing.1`, `row:12`, `toggle:4`,
    /// `pin:4.timing`, `module:4`, ...), for headless interaction tests and scripted real-input
    /// runs.
    pub hits: BTreeMap<String, Rect>,
    frame_hits: BTreeMap<String, Rect>,
    /// Decoded skin art, keyed by (module kind, dark variant); the handle keeps the texture alive.
    image_cache: HashMap<(&'static str, bool), egui::TextureHandle>,
    /// Each sequencer's playing step (0-based), fed by `main.rs` from the audio thread.
    pub seq_steps: HashMap<ModuleId, usize>,
    /// Each sequencer's playing bank and queued bank (a pending launch or an arm), fed by
    /// `main.rs` from the audio thread.
    pub seq_banks: HashMap<ModuleId, (usize, Option<usize>)>,
    /// Edit bank the user picked per sequencer. View only: never saved, never undone. Without
    /// a pick, a sequencer edits the bank it plays.
    pub edit_bank: HashMap<ModuleId, usize>,
    /// Every sequencer's effective edit bank, rebuilt each frame for the layout.
    edit_view: HashMap<ModuleId, usize>,
    /// Step page (8 steps each) the user picked per sequencer. View only, like `edit_bank`.
    pub edit_page: HashMap<ModuleId, usize>,
    /// Drum kits whose rows show their velocity and accent jacks. View only, like `edit_bank`.
    pub kit_levels: BTreeSet<ModuleId>,
    /// Sequencers whose page the user picked: the others follow the playing step's page.
    pub page_pinned: HashSet<ModuleId>,
    /// Bank launches and cancels for `main.rs` to send to the audio thread (runtime only).
    pub launches: Vec<Command>,
    /// Snapshot recalls to morph, for `control::deliver` (runtime only).
    pub morphs: Vec<snapshots::MorphRequest>,
    /// The snapshot last recalled on each composite: the one its buttons and strip light.
    pub last_snapshot: HashMap<kabl_core::CompositeId, u64>,
    /// The `seq` of the last recall's morph parts.
    pub(crate) morph_seq: u32,
    /// Last state of each MIDI button (channel, CC): high = pressed.
    pub(crate) button_high: HashMap<(u8, u8), bool>,
    /// Egui time before which button presses only set state (after a (re)connect).
    pub(crate) button_guard: f64,
    /// Set by `main.rs` on MIDI (re)connect: forget button states and start the guard.
    pub button_rearm: bool,
    /// Cue (or macro, index 100 + k) name being typed: (module, cue number, text).
    cue_rename: Option<(ModuleId, usize, String)>,
    /// Bank name being typed: (sequencer, bank, text).
    bank_rename: Option<(ModuleId, usize, String)>,
    /// The inspected control whose bank was last shown.
    bank_revealed: Option<(ModuleId, String)>,
    /// Each clock's run state as the audio thread last reported it; absent means running.
    pub clock_running: HashMap<ModuleId, bool>,
    /// Each clock's position in 16ths since its last restart, as the audio thread reports it.
    pub clock_pos: HashMap<ModuleId, f64>,
    /// Macros a cue is moving or holding, as the audio thread reports them: `(macro module,
    /// output)` to what was last reported and when. The stored knob value is the hand's.
    pub macro_live: HashMap<(ModuleId, u8), (MacroLive, std::time::Instant)>,
    /// Other params a snapshot morph is moving or holding, reported the same way: where a new
    /// recall's morph of them starts.
    pub param_live: HashMap<kabl_engine::runtime::RuntimeTarget, (MacroLive, std::time::Instant)>,
    /// The cue last launched on each `cues` module: the one a macro-only cue (no sequencer to
    /// show it playing) counts as current, and the one "Store macros" writes to.
    pub last_cue: HashMap<ModuleId, usize>,
    /// The cue last launched in each group of each `cues` module, keyed (module, group):
    /// what the pads show playing or queued. Cleared on load.
    pub cue_active: HashMap<(ModuleId, usize), cues::Active>,
    /// The landed cue each group goes back to if its queued cue is cancelled, keyed like
    /// `cue_active`. Cleared on load.
    pub cue_back: HashMap<(ModuleId, usize), cues::Active>,
    /// What the engine's face taps last reported, for the live displays.
    pub live: displays::Live,
    pub wants: displays::Wants,
    /// Host owns clock transport in the plugin; standalone defaults to Free.
    pub host_clock: bool,
    /// The plugin host's transport is playing (set by the plugin; always false standalone): a
    /// Sounds preview stays silent then.
    pub host_playing: bool,
    /// The plugin's automation lanes with a target, copied in by the plugin editor every frame
    /// (always empty standalone): what lesson conditions see of host automation.
    pub automation: Vec<lessons::AutomationLane>,
    /// The inspected control when the plugin host does not see it, and the short reason, set
    /// by the plugin editor every frame (always `None` standalone, which has no host): the
    /// drawer's "Not exposed to DAW" hint.
    pub not_exposed: Option<((ModuleId, String), &'static str)>,
    /// The hint's link was clicked: the plugin editor opens its "Exposed to DAW" setting.
    pub open_exposed: bool,
    /// "Rename for DAW…" being typed: (module, param, text, focus the field this frame).
    daw_rename: Option<(ModuleId, String, String, bool)>,
    /// Transport commands for `main.rs` to send to the audio thread. Runtime only: never in the
    /// op log, so undo and reload can't replay them.
    pub transport: Vec<(ModuleId, Transport)>,
    /// Each LFO's sync state as the audio thread last reported it.
    pub lfo_status: HashMap<ModuleId, LfoSync>,
    /// Each delay's lock state and target time as the audio thread last reported it.
    pub delay_status: HashMap<ModuleId, (DelayLock, f32)>,
    /// The last rebuild request came from Load: `main.rs` sends that graph fresh (no state
    /// carry), then clears this.
    pub loaded: bool,
    /// The code scope of the song the last open or new produced. Whoever builds the graph takes
    /// it with the load (`control::deliver`, a plugin's own pump): it is the document's, so an
    /// open that is never accepted changes nothing.
    pub open_scope: Option<kabl_modules::code::CodeScope>,
    /// Dark mode of the chosen theme.
    pub dark: bool,
    /// Id of the chosen theme in `themes`.
    pub theme: String,
    /// Every theme the user can pick: the built-ins plus those in the themes folder.
    pub themes: std::sync::Arc<style::Themes>,
    /// Problems found while loading user themes, shown in the settings menu.
    pub theme_notes: Vec<String>,
    /// Where the choice is remembered; `None` (the default) never touches the disk.
    pub prefs_dir: Option<std::path::PathBuf>,
    prefs_saved: Option<style::Prefs>,
    /// Settings "Cable life" and "Intensity"; remembered with the theme.
    pub cable_life: cable_life::CableLife,
    pub cable_intensity: cable_life::Intensity,
    /// Settings "Face sliders": composite face sliders draw as vertical faders instead of the
    /// horizontal kit slider. A view choice only, never written into the patch.
    pub vertical_sliders: bool,
    /// Settings "Theme" and "Reduce motion", and what the desktop said at start.
    pub theme_mode: desktop::ThemeMode,
    pub reduce_motion: desktop::ReduceMotion,
    /// Setting "Language": the saved locale code, or `None` to follow the computer.
    pub language: Option<String>,
    pub desktop: desktop::Hints,
    /// The reduced-motion state the active style was built for.
    style_reduced: bool,
    /// Setting "Cable colours": `None` follows the skin's palette. Remembered with the theme.
    pub cable_palette: Option<style::CablePalette>,
    /// The cable palette setting the active style was built for.
    style_cables: Option<style::CablePalette>,
    /// The settle spring of each cable, and when the pointer last let go (egui time).
    settle: cable_settle::Settle,
    /// The stub cable the pointer was on last frame: while it is drawn in full, its whole path
    /// keeps the hover, not only the two stub ends.
    stub_hover: Option<CableId>,
    released_at: f64,
    /// Smoothed glow per cable, and whether any cable needs frames.
    pub life: cable_life::Life,
    /// Gate and clock flashes and their beads.
    pub pulses: cable_life::Pulses,
    /// The active style, rebuilt when `theme` or `dark` changes.
    pub style: std::sync::Arc<style::Style>,
    pub panels: panels::View,
    pub tables: tables::View,
    pub(crate) family_views: style::FamilyViews,
    /// The shared file browser window, while one is open (`filebrowser`).
    pub files: Option<filebrowser::Request>,
    /// What it picked, for the place that asked.
    pub picked: Option<filebrowser::Picked>,
    /// The folder last used per place, remembered in `settings.toml`.
    pub folders: std::collections::BTreeMap<String, std::path::PathBuf>,
    /// `folders` changed since it was last written to the settings file.
    folders_dirty: bool,
    pub zoom: f32,
    /// Screen offset of the rack origin from the canvas' top-left.
    pub pan: EguiVec2,
    pub drawer_open: bool,
    /// The user pinned the drawer: entering the full Perform view leaves it open.
    pub drawer_pinned: bool,
    /// Perform closed the drawer on entry; leaving the full view reopens it.
    drawer_auto_closed: bool,
    perform_full_seen: bool,
    /// Modules showing their advanced controls. View only: never saved, never undone.
    pub expanded: BTreeSet<ModuleId>,
    /// Composites showing their whole face past the compact one. View only, and never open
    /// together with a module's advanced controls.
    pub expanded_composites: BTreeSet<kabl_core::CompositeId>,
    /// The More controls dialog's tab: 0 Controls, 1 Face layout.
    pub more_tab: usize,
    /// Advanced controls float over the neighbours instead of pushing them (setting).
    pub float_expansion: bool,
    /// Show illustrated skins where a module has one (core modules stay A / A-dark otherwise).
    pub skins: bool,
    /// Viewer preview of a skin's `labels_on_art` flag; `None` = the skin's own setting.
    pub skin_labels_on_art: Option<bool>,
    /// Module in choose-primary mode and its pending face choice (committed by `Done`).
    pub choose: Option<(ModuleId, Vec<bool>)>,
    flash: Option<(ModuleId, &'static str, f64)>,
    /// Every macro output's value as last seen and when it last changed (egui time), for the
    /// editor `macro_seen_of`: what `explain::track_macros` reads a turned macro from.
    macro_seen: HashMap<(ModuleId, u8), (f32, f64)>,
    macro_seen_of: u64,
    /// Controls a macro being turned changes: their rings pulse in the rack.
    pub macro_pulse: Vec<(ModuleId, &'static str)>,
    /// Routes whose amount a macro being turned changes: their face knobs pulse.
    pub macro_pulse_routes: Vec<CableId>,
    /// Module to pan into view after the next layout (just expanded or revealed).
    reveal: Option<ModuleId>,
    canvas: Rect,
    fitted: bool,
    /// World ends of every drawn cable (output, input), from the last frame: what the fit
    /// needs to keep the sagging ropes inside the viewport.
    cable_ends: Vec<(Pos2, Pos2)>,
    /// Paint audit of the last rack frame: the clip rect the cables were painted with, the
    /// shape index where module content ended, where the cables started and where they ended.
    pub cable_audit: (Rect, usize, usize, usize),
    /// Paint audit of the last rack frame: each module's and composite card's hit key and the
    /// shape indices its face painted on the rack layer.
    pub face_audit: Vec<(String, std::ops::Range<usize>)>,
    /// Stub audit of the last rack frame: each stub cable's id, its click target, whether it
    /// was drawn in full, whether it is a route, and its two jack ends on screen.
    pub stub_audit: Vec<(CableId, Rect, bool, bool, [Pos2; 2])>,
    /// Screen rects of the stub label pills painted in the last rack frame.
    pub pill_audit: Vec<Rect>,
    /// Where the last fit put the camera. While it is still there, nobody has touched the view.
    framed: Option<Camera>,
    /// A fit of the whole patch that still has to account for the cables: (world, max zoom).
    pending_fit: Option<(Rect, f32)>,
    /// Compact window (below `COMPACT_W`), set each frame.
    compact: bool,
    /// Compact windows refit the rack on resize until the user zooms.
    pub auto_fit: bool,
    compact_seen: bool,
    last_inspected: Option<(ModuleId, String)>,
    /// Inspected knob and route count whose source lanes were last panned into view.
    lanes_shown: Option<(ModuleId, String, usize)>,
    /// Values, pills and badges: drawn after the cables so no cable hides them.
    pub(crate) deferred: Vec<egui::Shape>,
    /// Screen rects of this frame's face text; cables dim where they cross (label_dim).
    pub(crate) text_rects: Vec<Rect>,
    /// Screen rects of this frame's module faces and composite cards; a cable dims over the
    /// cards it crosses, not over the ones it plugs into (label_dim).
    pub(crate) body_rects: Vec<Rect>,
    /// Each cable's shapes on the rack layer this frame (a range per paint pass) and its two
    /// ends, so the dim pass can leave the cable's own cards out.
    pub(crate) cable_spans: Vec<(std::ops::Range<usize>, [Pos2; 2])>,
    /// Face displays animate until this UI time (a signal was seen within the quiet time).
    pub(crate) faces_live_until: f64,
    /// The performance panel (bottom) is open.
    pub perform_open: bool,
    /// Param waiting for the next MIDI CC to map to it.
    pub learn: Option<(ModuleId, String)>,
    pub takeover: perform::TakeoverMap,
    /// Macro knob profiles by input port (`style::Prefs::knob_profiles`), and "Set up macro
    /// knobs" while it waits for knobs (exclusive with `learn`).
    pub knob_profiles: std::collections::BTreeMap<String, perform::KnobProfile>,
    pub knob_setup: Option<perform::KnobSetup>,
    /// The last setup ended with every knob skipped, so nothing was saved (shown until the
    /// menu closes or a new setup starts).
    pub knob_nothing_saved: bool,
    /// The performance panel shows more rows (taller), at the rack's expense.
    pub perform_tall: bool,
    /// Perform's mapping view: a badge on every control a hardware control drives. View
    /// state only, never saved.
    pub show_mapping: bool,
    /// Pin being renamed: (module, pin key, text so far).
    pub renaming: Option<(ModuleId, String, String)>,
    /// A MIDI input notice for the panel ("disconnected", "reconnected").
    pub midi_note: Option<String>,
    /// The user asked to release every MIDI voice; `main.rs` sends the note-offs.
    pub all_notes_off: bool,
    /// Pin card to scroll into view on the next frame (just pinned or moved).
    pub pin_reveal: Option<(ModuleId, String)>,
    /// The mapping a CC gesture is on and when its last message came (seconds, egui time).
    pub(crate) cc_gesture: Option<((ModuleId, String), f64)>,
    /// MIDI input ports seen, the connected one, and a switch the user asked for.
    pub midi_inputs: Vec<String>,
    pub midi_input: Option<String>,
    /// `Some(None)` = disconnect.
    pub midi_select: Option<Option<String>>,
    /// The remembered output and MIDI input: `Some` only in the standalone app, which opens
    /// them (`first_run::devices::take_over`). Saved with the theme.
    pub devices: Option<first_run::devices::Devices>,
    /// Output devices seen `(index, name)`, the chosen one (`None`: the system default), and a
    /// switch the Sound-check strip asked for (`Some(None)`: the system default).
    pub audio_outputs: Vec<(usize, String)>,
    pub audio_output: Option<(usize, String)>,
    pub output_select: Option<Option<(usize, String)>>,
    /// Final output meter (fed by `main.rs` from the audio callback).
    pub meter: record::Meter,
    /// The host feeds `meter` and `sample_rate` (standalone): the status bar shows them.
    pub status_meter: bool,
    /// The host's audio status line (device, rate, buffer), shown in the status bar.
    pub status_audio: String,
    /// Status bar readouts, each shown only when set. The host feeds the DSP load in percent,
    /// the voices in use and available, and the callback size in frames; `show` derives the
    /// tempo and the song position (bar . beat . tick) from the patch's first clock.
    pub status_cpu: Option<f32>,
    pub status_voices: Option<(u32, u32)>,
    pub status_buffer: Option<u32>,
    pub status_bpm: Option<f32>,
    pub status_pos: Option<String>,
    /// Stereo output recorder; `None` without an audio device.
    pub recorder: Option<record::Recorder>,
    /// The open "what does this control change" explanation and inline help (view only).
    pub explain: explain::Explain,
    /// The selected signal and its measurements (D03, view only).
    pub inspect: inspect::Inspect,
    /// The comparison reference (D03, session only).
    pub compare: compare::Compare,
    /// The Learn tab and the running lesson (view only).
    pub lessons: lessons::Learn,
    /// Notes from the computer keyboard and the on-screen strip (`keys`).
    pub keys: keys::Keys,
}

struct Moving {
    item: rack_editor::Item,
    grab: EguiVec2,
    live: Vec2,
    origin: Pos2,
    width: f32,
    cancelled: bool,
}

impl Default for UiState {
    fn default() -> Self {
        UiState {
            composites: composites::View::default(),
            planes: planes::Planes::default(),
            selected_kind: PatchEditor::known_kinds()
                .first()
                .copied()
                .unwrap_or("osc.va")
                .to_string(),
            selected_module: None,
            keys_part: None,
            selected_composite: None,
            scope: None,
            navigation: Vec::new(),
            face_order: None,
            rack_memo: Default::default(),
            navigation_editor: 0,
            pending_output: None,
            moving: None,
            push: None,
            pushing: None,
            pushed_line: Rect::NOTHING,
            frame_end: Instant::now(),
            library: None,
            doc: None,
            browser: Default::default(),
            browser_open: false,
            quit_now: false,
            load_stopped: false,
            sample_rate: 48000.0,
            last_message: None,
            toasts: Vec::new(),
            toast_seen: None,
            view_seen: None,
            glide: None,
            add_menu_req: false,
            cable_view: CableView::All,
            inspected: None,
            selected_route: None,
            cable_fn: None,
            about: about::About::default(),
            store: false,
            store_note_seen: false,
            port_drag: None,
            unplug: None,
            drag: None,
            remove_row: false,
            base_text: String::new(),
            base_text_for: None,
            hits: Default::default(),
            frame_hits: Default::default(),
            image_cache: HashMap::new(),
            seq_steps: HashMap::new(),
            seq_banks: HashMap::new(),
            edit_bank: HashMap::new(),
            edit_view: HashMap::new(),
            edit_page: HashMap::new(),
            kit_levels: BTreeSet::new(),
            page_pinned: HashSet::new(),
            launches: Vec::new(),
            morphs: Vec::new(),
            last_snapshot: HashMap::new(),
            morph_seq: 0,
            bank_rename: None,
            cue_rename: None,
            button_high: HashMap::new(),
            button_guard: 0.0,
            button_rearm: true,
            bank_revealed: None,
            clock_running: HashMap::new(),
            clock_pos: HashMap::new(),
            macro_live: HashMap::new(),
            param_live: HashMap::new(),
            last_cue: HashMap::new(),
            cue_active: HashMap::new(),
            cue_back: HashMap::new(),
            live: displays::Live::default(),
            wants: displays::Wants::default(),
            host_clock: false,
            host_playing: false,
            automation: Vec::new(),
            not_exposed: None,
            open_exposed: false,
            daw_rename: None,
            transport: Vec::new(),
            delay_status: HashMap::new(),
            lfo_status: HashMap::new(),
            loaded: false,
            open_scope: None,
            dark: false,
            theme: style::LOOK_B_ID.into(),
            themes: std::sync::Arc::default(),
            theme_notes: Vec::new(),
            prefs_dir: None,
            prefs_saved: None,
            cable_life: Default::default(),
            cable_intensity: Default::default(),
            vertical_sliders: true,
            theme_mode: Default::default(),
            reduce_motion: Default::default(),
            language: None,
            desktop: Default::default(),
            style_reduced: false,
            cable_palette: None,
            style_cables: None,
            settle: Default::default(),
            stub_hover: None,
            released_at: f64::NEG_INFINITY,
            life: Default::default(),
            pulses: Default::default(),
            style: std::sync::Arc::new(style::look_b_default(false)),
            panels: panels::View::default(),
            tables: tables::View::default(),
            family_views: Default::default(),
            files: None,
            picked: None,
            folders: std::collections::BTreeMap::new(),
            folders_dirty: false,
            zoom: 1.0,
            pan: EguiVec2::ZERO,
            drawer_open: true,
            drawer_pinned: false,
            drawer_auto_closed: false,
            perform_full_seen: false,
            expanded: BTreeSet::new(),
            expanded_composites: BTreeSet::new(),
            more_tab: 0,
            float_expansion: false,
            skins: true,
            skin_labels_on_art: None,
            choose: None,
            flash: None,
            macro_seen: HashMap::new(),
            macro_seen_of: 0,
            macro_pulse: Vec::new(),
            macro_pulse_routes: Vec::new(),
            reveal: None,
            canvas: Rect::NOTHING,
            fitted: false,
            cable_ends: Vec::new(),
            cable_audit: (Rect::NOTHING, 0, 0, 0),
            face_audit: Vec::new(),
            stub_audit: Vec::new(),
            pill_audit: Vec::new(),
            framed: None,
            pending_fit: None,
            compact: false,
            auto_fit: true,
            compact_seen: false,
            last_inspected: None,
            lanes_shown: None,
            deferred: Vec::new(),
            text_rects: Vec::new(),
            body_rects: Vec::new(),
            cable_spans: Vec::new(),
            faces_live_until: 0.0,
            perform_open: false,
            learn: None,
            takeover: Default::default(),
            knob_profiles: Default::default(),
            knob_setup: None,
            knob_nothing_saved: false,
            pin_reveal: None,
            renaming: None,
            perform_tall: false,
            show_mapping: false,
            midi_note: None,
            all_notes_off: false,
            cc_gesture: None,
            midi_inputs: Vec::new(),
            midi_input: None,
            midi_select: None,
            devices: None,
            audio_outputs: Vec::new(),
            audio_output: None,
            output_select: None,
            recorder: None,
            meter: Default::default(),
            status_meter: false,
            status_audio: String::new(),
            status_cpu: None,
            status_buffer: None,
            status_voices: None,
            status_bpm: None,
            status_pos: None,
            explain: Default::default(),
            inspect: Default::default(),
            compare: Default::default(),
            lessons: Default::default(),
            keys: Default::default(),
        }
    }
}

impl UiState {
    /// The composite selected in the rack, if any.
    pub fn selected_composite(&self) -> Option<kabl_core::CompositeId> {
        self.selected_composite
    }

    pub fn record(&mut self, key: String, rect: Rect) {
        self.frame_hits.insert(key, rect);
    }

    /// Ends a frame: sends the hand it drew if that has moved. One that no face drew has let go,
    /// whatever the reason.
    fn send_push(&mut self) {
        self.frame_end = Instant::now();
        let now = self.pushing.take();
        if self.push == now {
            return;
        }
        if self.push.map(|(id, _)| id) != now.map(|(id, _)| id) {
            self.let_go();
        }
        if let Some((module, at)) = now {
            let at = Some(at);
            self.launches.push(Command::Push { module, at });
        }
        self.push = now;
    }

    /// Takes the hand off the line; only a new press puts it back.
    fn let_go(&mut self) {
        if let Some((module, _)) = self.push.take() {
            self.launches.push(Command::Push { module, at: None });
        }
    }

    /// Whether the window that drew the hand no longer draws: a plugin's can close with the
    /// button down, the app's can be minimised or covered, and no frame sees the button go up.
    /// While a hand holds the line frames come at least every `HAND_FRAME`.
    pub fn hand_abandoned(&self) -> bool {
        self.push.is_some() && self.frame_end.elapsed() > 10 * HAND_FRAME
    }

    /// A page chip click: pins the page, or, on the pinned page, lets it follow playback again.
    pub fn pick_page(&mut self, id: ModuleId, page: usize) {
        if self.page_pinned.contains(&id) && self.edit_page.get(&id) == Some(&page) {
            self.page_pinned.remove(&id);
        } else {
            self.page_pinned.insert(id);
            self.edit_page.insert(id, page);
        }
    }

    /// Sequencers that are not pinned show the page of their playing step.
    fn follow_pages(&mut self) {
        for (&id, &step) in &self.seq_steps {
            if !self.page_pinned.contains(&id) {
                let pages = seq::STEPS / seq::PAGE_STEPS;
                self.edit_page
                    .insert(id, (step / seq::PAGE_STEPS).min(pages - 1));
            }
        }
    }

    /// Drops selections that point at things undo, delete or load removed.
    fn validate(&mut self, editor: &PatchEditor) {
        self.follow_pages();
        let state = editor.state();
        if self.navigation_editor != editor.instance() {
            self.navigation_editor = editor.instance();
            self.let_go();
            self.navigation.clear();
            self.scope = None;
            self.selected_composite = None;
            self.moving = None;
            self.expanded.clear();
            self.expanded_composites.clear();
            self.kit_levels.clear();
            self.fitted = false;
        }
        while self
            .scope
            .is_some_and(|id| !state.composites.contains_key(&id))
        {
            if self.navigation.is_empty() {
                self.scope = None;
                self.fitted = false;
                break;
            }
            self.back();
        }
        if self
            .selected_composite
            .is_some_and(|id| !state.composites.contains_key(&id))
        {
            self.selected_composite = None;
        }
        if let Some((id, param)) = &self.inspected {
            let exists = state
                .modules
                .get(id)
                .and_then(|m| registry::info_for(&m.kind))
                .is_some_and(|i| i.params.iter().any(|p| p.name == param));
            if !exists {
                self.inspected = None;
            }
        }
        if let Some(cable) = self.selected_route {
            // A cable picked in the drawer's list stays selected; a depth route only while its
            // control is inspected.
            let belongs =
                state
                    .cables
                    .get(&cable)
                    .is_some_and(|c| match (&c.to, &self.inspected) {
                        (PortRef::Param { id, param }, Some((iid, ip))) => {
                            id == iid && routing::reaches(state, *id, param, ip)
                        }
                        (PortRef::Param { .. }, None) => false,
                        _ => true,
                    });
            if !belongs {
                self.selected_route = None;
            }
        }
        if self
            .selected_module
            .is_some_and(|id| !state.modules.contains_key(&id))
        {
            self.selected_module = None;
        }
        self.expanded.retain(|id| state.modules.contains_key(id));
        // One face or module open at a time: whichever path opened a module closes the composite.
        if !self.expanded.is_empty() {
            self.expanded_composites.clear();
        }
        self.expanded_composites.retain(|id| {
            state
                .composites
                .get(id)
                .and_then(|c| c.panel.as_ref())
                .is_some_and(|p| p.compact_width.is_some())
        });
        if self
            .learn
            .as_ref()
            .is_some_and(|(id, _)| !state.modules.contains_key(id))
        {
            self.learn = None;
        }
        if self
            .choose
            .as_ref()
            .is_some_and(|(id, _)| !state.modules.contains_key(id))
        {
            self.choose = None;
        }
    }

    fn xf(&self) -> Xf {
        Xf {
            origin: self.canvas.min + self.pan,
            zoom: self.zoom,
        }
    }

    /// The zoom the camera is heading for: the drawn one unless a glide is under way.
    fn zoom_target(&self) -> f32 {
        self.glide.map_or(self.zoom, |(z, _)| z)
    }

    /// Where the camera is, or is heading.
    fn camera(&self) -> Camera {
        self.glide.unwrap_or((self.zoom, self.pan))
    }

    /// The view is still the one the last fit gave.
    fn untouched(&self) -> bool {
        self.framed == Some(self.camera())
    }

    /// The rack's camera, also while a turn has put it elsewhere for Picture.
    fn save_camera(&self) -> SavedCamera {
        self.planes
            .racks_camera(self.camera())
            .unwrap_or(SavedCamera {
                at: self.camera(),
                framed: self.framed,
            })
    }

    fn restore_camera(&mut self, saved: SavedCamera) {
        (self.zoom, self.pan) = saved.at;
        self.framed = saved.framed;
        self.glide = None;
        self.planes.camera_restored();
    }

    /// Zooms about the screen point `at`, gliding there on the glide token. The point under
    /// `at` is read off where the camera is heading, so successive steps compose.
    fn zoom_about(&mut self, zoom: f32, at: Pos2) {
        let (z0, p0) = self.glide.unwrap_or((self.zoom, self.pan));
        let world = ((at - self.canvas.min - p0) / z0).to_pos2();
        self.auto_fit = false;
        let z = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        if z == z0 {
            // At the limit nothing moves, not even by a rounding error: the view stays untouched.
            return;
        }
        self.glide = Some((z, at - self.canvas.min - world.to_vec2() * z));
    }

    /// Moves the camera by `d` screen px at once (drag, scroll), along with any glide.
    fn pan_by(&mut self, d: EguiVec2) {
        self.pan += d;
        if let Some((_, p)) = &mut self.glide {
            *p += d;
        }
    }

    /// Advances the glide one frame; repaints until the camera has arrived.
    fn step_glide(&mut self, ctx: &egui::Context) {
        let Some((z, p)) = self.glide else { return };
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let ms = self.style.motion.glide;
        self.zoom = kit::glide_step(self.zoom, z, dt, ms);
        self.pan = vec2(
            kit::glide_step(self.pan.x, p.x, dt, ms),
            kit::glide_step(self.pan.y, p.y, dt, ms),
        );
        if (self.zoom - z).abs() < 5e-4 && (self.pan - p).abs().max_elem() < 0.05 {
            self.zoom = z;
            self.pan = p;
            self.glide = None;
        } else {
            ctx.request_repaint();
        }
    }

    /// A note was played while a Shape is in view: the faces are live before its sound is seen.
    pub fn note_played(&mut self, now: f64) {
        self.faces_live_until = now + cable_life::QUIET_SECS;
    }

    /// `frame_world`, gliding there.
    fn glide_to_world(&mut self, world: Rect, max_zoom: f32) {
        let (z, p) = (self.zoom, self.pan);
        self.frame_world(world, max_zoom);
        self.glide = Some((self.zoom, self.pan));
        self.framed = self.glide;
        (self.zoom, self.pan) = (z, p);
    }

    /// Zooms so `world` fits the canvas (at most `max_zoom`), anchored top-left under the toolbar.
    fn frame_world(&mut self, world: Rect, max_zoom: f32) {
        self.glide = None;
        if !world.min.x.is_finite()
            || !world.min.y.is_finite()
            || !world.max.x.is_finite()
            || !world.max.y.is_finite()
            || world.width() <= 0.0
            || world.height() <= 0.0
        {
            self.zoom = 1.0_f32.min(max_zoom).max(MIN_ZOOM);
            self.pan = vec2(12.0, 12.0);
            return;
        }
        let c = self.canvas.shrink(12.0);
        let z = (c.width() / world.width())
            .min(c.height() / world.height())
            .clamp(MIN_ZOOM, max_zoom);
        self.zoom = z;
        self.pan = c.min - self.canvas.min - world.min.to_vec2() * z;
    }

    /// `frame_world` for the whole patch: the module fit now, refined with the cable ropes
    /// once they are drawn (`refit_with_cables`).
    fn frame_patch(&mut self, world: Rect, max_zoom: f32) {
        self.frame_world(world, max_zoom);
        self.framed = Some((self.zoom, self.pan));
        self.pending_fit = Some((world, max_zoom));
    }

    /// Screen bounds of `world` and every cable rope at the current zoom and pan.
    fn rack_bounds(&self, world: Rect) -> Rect {
        let xf = self.xf();
        let sag = self.style.slots.cable.sag;
        let mut r = xf.r(world);
        for (a, b) in &self.cable_ends {
            for p in cable_look::points(xf.p(*a), xf.p(*b), xf.zoom, sag) {
                r.extend_with(p);
            }
        }
        r
    }

    /// Shrinks the fit until the modules and the sagging cables are inside the canvas (never
    /// below `MIN_ZOOM`), anchored top-left under the toolbar.
    fn refit_with_cables(&mut self, world: Rect, max_zoom: f32) {
        let c = self.canvas.shrink(12.0);
        for _ in 0..8 {
            let r = self.rack_bounds(world);
            if r.width() <= c.width() + 0.5 && r.height() <= c.height() + 0.5 {
                break;
            }
            let k = (c.width() / r.width()).min(c.height() / r.height()) * 0.99;
            self.zoom = (self.zoom * k).clamp(MIN_ZOOM, max_zoom);
        }
        let r = self.rack_bounds(world);
        self.pan += c.min - r.min;
        self.framed = Some((self.zoom, self.pan));
    }

    /// Screen bounds of every drawn cable rope (none when no cable is drawn).
    pub fn cable_bounds(&self) -> Option<Rect> {
        let xf = self.xf();
        let sag = self.style.slots.cable.sag;
        let mut r: Option<Rect> = None;
        for (a, b) in &self.cable_ends {
            for p in cable_look::points(xf.p(*a), xf.p(*b), xf.zoom, sag) {
                match r.as_mut() {
                    Some(r) => r.extend_with(p),
                    None => r = Some(Rect::from_min_max(p, p)),
                }
            }
        }
        r
    }

    /// The rack viewport of the last frame, screen px.
    pub fn rack_canvas(&self) -> Rect {
        self.canvas
    }

    /// Pans the least needed to bring the screen rect `target` inside the canvas (its
    /// top-left corner first when it cannot fit whole).
    fn keep_visible(&mut self, target: Rect) {
        let c = self.canvas.shrink(8.0);
        let mut d = EguiVec2::ZERO;
        if target.right() > c.right() {
            d.x = c.right() - target.right();
        }
        if target.left() + d.x < c.left() {
            d.x = c.left() - target.left();
        }
        if target.bottom() > c.bottom() {
            d.y = c.bottom() - target.bottom();
        }
        if target.top() + d.y < c.top() {
            d.y = c.top() - target.top();
        }
        let untouched = self.untouched();
        self.pan_by(d);
        if untouched {
            self.framed = Some(self.camera());
        }
    }

    fn view(&self) -> rack::View<'_> {
        rack::View {
            expanded: None,
            float: true,
            skins: self.skins,
            choose: None,
            moving: None,
            edit_banks: Some(&self.edit_view),
            edit_pages: Some(&self.edit_page),
            kit_levels: Some(&self.kit_levels),
        }
    }

    /// The bank a sequencer's face edits: the user's pick, else the playing bank, else the
    /// startup bank.
    pub fn edit_bank_of(&self, state: &PatchState, id: ModuleId) -> usize {
        self.edit_bank
            .get(&id)
            .or(self.seq_banks.get(&id).map(|b| &b.0))
            .copied()
            .unwrap_or_else(|| banks::startup(state, id))
    }

    /// Read the user themes folder and the remembered theme choice from the per-user config
    /// folder (`style::config_dir`), and remember later changes there. The choice is global
    /// to the user: the standalone and every plugin instance share it, because look is a
    /// personal preference and songs do not carry it.
    pub fn use_user_prefs(&mut self) {
        let dir = style::config_dir();
        let (themes, notes) = style::Themes::with_user_dir(&dir.join("themes"));
        for n in &notes {
            log::warn!("theme: {n}");
        }
        let mut p = style::Prefs::load(&dir);
        // `KABL_THEME=ID` or `ID:dark` / `ID:light` starts in that theme without changing the
        // remembered choice until the user picks one (capture scripts, bug reports).
        if let Ok(v) = std::env::var("KABL_THEME") {
            let (id, mode) = v.split_once(':').unwrap_or((&v, ""));
            if themes.get(id).is_some() {
                p.theme = id.into();
                p.dark = mode == "dark" || (mode != "light" && p.dark);
            } else {
                log::warn!("KABL_THEME={v}: no such theme");
            }
        }
        self.themes = std::sync::Arc::new(themes);
        self.theme_notes = notes;
        self.theme.clone_from(&p.theme);
        // Fresh installs follow the desktop; a file from before the setting keeps its choice.
        self.desktop = desktop::read();
        self.theme_mode = p.theme_mode.unwrap_or(if p.dark {
            desktop::ThemeMode::Dark
        } else {
            desktop::ThemeMode::Light
        });
        self.reduce_motion = p.reduce_motion;
        self.language.clone_from(&p.language);
        i18n::set_language(p.language.as_deref());
        // `KABL_THEME` has set `p.dark` above and wins for this run.
        self.dark = if std::env::var_os("KABL_THEME").is_some() {
            p.dark
        } else {
            self.theme_mode.dark(self.desktop)
        };
        self.cable_life = p.cable_life;
        self.cable_intensity = p.cable_intensity;
        self.cable_palette = p.cable_palette;
        // A remembered folder that is gone is dropped: its place starts in home again.
        self.folders = p.folders.clone();
        self.folders.retain(|_, d| d.is_dir());
        self.knob_profiles = p.knob_profiles.clone();
        self.prefs_saved = Some(p);
        self.prefs_dir = Some(dir);
        // A plugin loads the user's prefs and never takes over the devices: its first frame with
        // a library may show lesson 00 (`lessons::frame`).
        self.lessons.plugin_check = true;
    }

    /// Whether motion is reduced: the setting, else what the desktop asked for.
    pub fn reduced_motion(&self) -> bool {
        self.reduce_motion.reduced(self.desktop)
    }

    /// Picks the theme setting: light or dark now, and remembered.
    pub fn set_theme_mode(&mut self, mode: desktop::ThemeMode) {
        self.theme_mode = mode;
        self.dark = mode.dark(self.desktop);
        self.save_prefs();
    }

    fn save_prefs(&mut self) {
        let Some(dir) = &self.prefs_dir else { return };
        let mut p = style::Prefs {
            theme: self.theme.clone(),
            dark: self.dark,
            folders: self.folders.clone(),
            cable_life: self.cable_life,
            cable_intensity: self.cable_intensity,
            cable_palette: self.cable_palette,
            theme_mode: Some(self.theme_mode),
            reduce_motion: self.reduce_motion,
            language: self.language.clone(),
            devices: match &self.devices {
                Some(d) => d.clone(),
                None => self
                    .prefs_saved
                    .as_ref()
                    .map(|p| p.devices.clone())
                    .unwrap_or_default(),
            },
            knob_profiles: self.knob_profiles.clone(),
        };
        if self.prefs_saved.as_ref() != Some(&p) {
            // A plugin does not own the devices: it keeps what the standalone app wrote since.
            if self.devices.is_none() {
                p.devices = style::Prefs::load(dir).devices;
            }
            // Profiles this window did not change keep what another window wrote since.
            if self.prefs_saved.as_ref().map(|s| &s.knob_profiles) == Some(&p.knob_profiles) {
                p.knob_profiles = style::Prefs::load(dir).knob_profiles;
                self.knob_profiles.clone_from(&p.knob_profiles);
            }
            if let Err(e) = p.save(dir) {
                log::warn!("could not remember the theme in {}: {e}", dir.display());
            }
            self.prefs_saved = Some(p);
        }
    }

    /// The knob profile key of the connected MIDI input: its port name, or
    /// `perform::ANY_CONTROLLER` without one (the plugin).
    pub fn knob_key(&self) -> String {
        self.midi_input
            .clone()
            .unwrap_or_else(|| perform::ANY_CONTROLLER.into())
    }

    /// Starts "Set up macro knobs" for the connected input; a pending MIDI learn is cancelled.
    pub fn start_knob_setup(&mut self) {
        self.learn = None;
        self.knob_setup = Some(perform::KnobSetup::new(self.knob_key()));
        self.knob_nothing_saved = false;
    }

    /// Saves a knob setup once every knob has been asked for, replacing its key's profile.
    /// With every knob skipped the stored profile stays, as on Cancel: an empty one would hide
    /// the "any controller" profile.
    pub fn finish_knob_setup(&mut self) {
        if self.knob_setup.as_ref().is_some_and(|s| s.done()) {
            let s = self.knob_setup.take().expect("checked");
            let profile = s.profile();
            self.knob_nothing_saved = profile.is_empty();
            if !profile.is_empty() {
                self.set_knob_profile(&s.key, Some(profile));
            }
        }
    }

    /// Saves (`Some`) or forgets (`None`) the knob profile of `key`, on top of what is on disk
    /// so another window's profiles are kept.
    pub fn set_knob_profile(&mut self, key: &str, profile: Option<perform::KnobProfile>) {
        if let Some(dir) = &self.prefs_dir {
            self.knob_profiles = style::Prefs::load(dir).knob_profiles;
        }
        match profile {
            Some(p) => self.knob_profiles.insert(key.into(), p),
            None => self.knob_profiles.remove(key),
        };
        self.save_prefs();
    }

    /// Remembers `dir` as the last folder of `place`.
    pub fn folders_remember(&mut self, place: filebrowser::Place, dir: &std::path::Path) {
        if self.folders.get(place.key()).map(|d| d.as_path()) != Some(dir) {
            self.folders.insert(place.key().into(), dir.to_path_buf());
            self.folders_dirty = true;
        }
    }

    fn flash_on(&self, id: ModuleId, param: &str, now: f64) -> bool {
        matches!(self.flash, Some((fid, p, t)) if fid == id && p == param && now - t < 1.5)
    }

    /// Macro output `k` of `id` moved within the last `explain::REVEAL_HOLD` seconds.
    pub fn macro_turning(&self, id: ModuleId, k: u8, now: f64) -> bool {
        self.macro_seen
            .get(&(id, k))
            .is_some_and(|&(_, at)| now - at < explain::REVEAL_HOLD)
    }

    /// The flash ring's colour, breathing, while a turned macro changes this control.
    fn pulse_on(
        &self,
        id: ModuleId,
        param: &str,
        now: f64,
        sel: egui::Color32,
    ) -> Option<egui::Color32> {
        let on = self.macro_pulse.iter().any(|&(m, p)| m == id && p == param);
        pulse_ink(on, now, sel)
    }
}

/// The flash ring's breathing colour while `on`.
fn pulse_ink(on: bool, now: f64, sel: egui::Color32) -> Option<egui::Color32> {
    on.then(|| sel.gamma_multiply(0.65 + 0.35 * (now * std::f64::consts::TAU * 1.5).sin() as f32))
}

/// The longest pause between frames while a hand holds a Shape's line.
const HAND_FRAME: Duration = Duration::from_millis(100);

/// Draws the rack editor for one frame and applies user edits to `editor` directly. Call once
/// per frame from `eframe::App::ui`.
pub fn show(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui) {
    show_with(editor, ui_state, ui, |_, _| {});
}

/// `show`, with the host's own controls at the right end of the status bar (audio device,
/// diagnostics). The host's closure draws right to left.
pub fn show_with(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    status_right: impl FnOnce(&mut egui::Ui, &mut UiState),
) {
    wheel::begin(ui.ctx());
    ui_state.remove_row = false;
    theme::ensure_fonts(ui.ctx());
    let ready = theme::fonts_ready(ui.ctx());
    let reduced = ui_state.reduced_motion();
    if ui_state.style.dark != ui_state.dark
        || ui_state.style.id != ui_state.theme
        || ui_state.style.fonts_ready != ready
        || ui_state.style_reduced != reduced
        || ui_state.style_cables != ui_state.cable_palette
    {
        let th = ui_state.themes.resolve(&ui_state.theme);
        let base = th.style(ui_state.dark).clone();
        let cables = ui_state.cable_palette.unwrap_or(base.cable_palette);
        let mut style = Style {
            fonts_ready: ready,
            ..base.with_cables(cables)
        };
        if reduced {
            // No slides: drawer, view, toast and camera land at once. Glow and the step
            // highlight are not slides and stay.
            let m = &mut style.motion;
            (m.drawer, m.view, m.glide) = (style::REDUCED_MS, style::REDUCED_MS, style::REDUCED_MS);
        }
        ui_state.style_reduced = reduced;
        ui_state.style_cables = ui_state.cable_palette;
        ui_state.style = std::sync::Arc::new(style);
        ui_state.theme = ui_state.style.id.clone();
        ui_state.save_prefs();
    }
    if std::mem::take(&mut ui_state.folders_dirty) {
        ui_state.save_prefs();
    }
    let st = ui_state.style.clone();
    kit::apply(ui.ctx(), &st);
    // Before any widget reads the keyboard: a key that plays a note is no shortcut.
    keys::input(ui_state, ui.ctx());
    composites::panel(editor, ui_state, ui.ctx());
    about::show(ui.ctx(), ui_state);
    // Every scene (Rack, Sounds, Perform) takes a dropped `.kablmod`, not just the rack's dock.
    module_install::dropped(ui_state, ui.ctx());
    panels::editor(editor, ui_state, ui.ctx());
    filebrowser::window(ui_state, ui.ctx());
    // Edit face is the More controls dialog's second tab.
    if let Some(id) = ui_state
        .choose
        .as_ref()
        .map(|c| c.0)
        .filter(|_| ui_state.expanded.is_empty())
    {
        ui_state.expanded.insert(id);
        ui_state.more_tab = 1;
    }
    browser::frame_input(editor, ui_state, ui);
    ui_state.validate(editor);
    planes::input(editor, ui_state, ui.ctx());
    if ui.input(|i| i.events.contains(&egui::Event::WindowFocused(false))) {
        ui_state.let_go();
    }
    ui_state.explain.validate(editor);
    ui_state.compare.validate(editor);
    let now = ui.input(|i| i.time);
    lessons::frame(editor, ui_state, now);
    if let Some(c) = ui_state.inspect.frame(editor, ui_state.drawer_open, now) {
        ui_state.launches.push(c);
    }
    let audio = ui_state.inspect.audio;
    if let Some(c) = ui_state
        .wants
        .frame(audio, planes::line_zoom(ui_state), now)
    {
        ui_state.launches.push(c);
    }
    if ui_state.wants.signal(&ui_state.live, now) {
        ui_state.faces_live_until = now + cable_life::QUIET_SECS;
    }
    if ui_state.wants.active {
        // Frames while a tapped signal moves (and for the quiet time after); a silent rack,
        // an Output's meter at rest included, only takes the slow look for a sound beginning.
        let ms = if now < ui_state.faces_live_until || ui_state.life.live(now) {
            33
        } else {
            cable_life::WATCH_REPAINT_MS
        };
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(ms));
    } else if ui_state.wants.cables {
        // Only cables watch: frames while one is lit, else a slow look for a sound beginning.
        let ms = if ui_state.life.live(now) || ui_state.pulses.live() {
            cable_life::LIVE_REPAINT_MS
        } else {
            cable_life::WATCH_REPAINT_MS
        };
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(ms));
    }
    // Inspecting a control in another bank (a route, a pin, a CC mapping) shows that bank on
    // the face. It never launches it.
    if ui_state.inspected != ui_state.bank_revealed {
        ui_state.bank_revealed = ui_state.inspected.clone();
        if let Some((id, param)) = &ui_state.inspected {
            let is_seq = editor
                .state()
                .modules
                .get(id)
                .is_some_and(|m| m.kind == "seq");
            if let Some((b, _)) = seq::bank_of(param).filter(|_| is_seq) {
                ui_state.edit_bank.insert(*id, b);
            }
        }
    }
    ui_state.edit_view = editor
        .state()
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "seq")
        .map(|(&id, _)| (id, ui_state.edit_bank_of(editor.state(), id)))
        .collect();
    let th = theme(&ui_state.style);
    // Escape mid-drag cancels it: revert the gesture's edit and leave no undo entry. The drag
    // stays captured (and inert) until the button is released. Otherwise Escape leaves choose
    // mode without changing the face.
    let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
    // A knob whose module or route was deleted mid-drag lets go: its Escape would otherwise
    // cancel the deletion.
    if ui_state.drag.is_some_and(|g| !g.live(editor.state())) {
        ui_state.drag = None;
    }
    if let Some(g) = ui_state.drag.as_mut() {
        if !g.cancelled && esc {
            if g.committed {
                editor.cancel_gesture();
            }
            g.cancelled = true;
        }
    } else if esc && ui_state.choose.is_some() {
        ui_state.choose = None;
    } else if esc && ui_state.learn.is_some() {
        ui_state.learn = None;
    } else if esc && ui_state.knob_setup.is_some() {
        ui_state.knob_setup = None;
    } else if esc
        && ui_state.explain.is_open()
        && ui_state.browser.dialog.is_none()
        && !routing::wants_text_input(ui.ctx())
        && !egui::Popup::is_any_open(ui.ctx())
        // egui drops a text field's focus on Escape before this frame runs: that Escape
        // was the field's.
        && !ui_state.explain.typing
    {
        ui_state.explain.close();
    }
    // MIDI CCs are applied by the control layer (`control::midi`), not here: pickup only
    // follows edits made in this frame.
    perform::sync_takeover(editor, ui_state);
    explain::track_macros(editor, ui_state, ui.ctx());
    if !ui.input(|i| i.pointer.any_down()) {
        ui_state.drag = None;
    }
    if !routing::wants_text_input(ui.ctx())
        && ui_state.browser.dialog.is_none()
        && ui_state.moving.is_none()
        // The design page walks its own draft history with the same keys.
        && ui_state.panels.page.is_none()
    {
        let (undo, redo) = ui.input_mut(|i| {
            let redo = i.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::Z,
            )) || i.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::Y,
            ));
            let undo = i.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::Z,
            ));
            (undo, redo)
        });
        if undo {
            editor.undo();
        }
        if redo {
            editor.redo();
        }
    }
    egui::Panel::top("kabl-toolbar")
        .exact_size(st.metrics.toolbar_h)
        .frame(kit::bar_frame(&st))
        .show(ui, |ui| toolbar(editor, ui_state, ui, &st));
    if let Some((bpm, pos)) = transport_readout(editor.state(), ui_state) {
        // Under a host clock the module's own tempo is not the one playing.
        ui_state.status_bpm = (!ui_state.host_clock).then_some(bpm);
        ui_state.status_pos = Some(pos);
    }
    egui::Panel::bottom("kabl-status")
        .exact_size(st.metrics.status_h)
        // The row takes the bar's full height: a vertical margin would push it over the rack.
        .frame(kit::bar_frame(&st).inner_margin(egui::Margin::symmetric(st.sp(3) as i8, 0)))
        .show(ui, |ui| status_bar(ui_state, ui, &st, status_right));
    keys::panel(ui_state, ui, &st);
    egui::Panel::right("kabl-rail")
        .exact_size(st.metrics.rail_w)
        .resizable(false)
        .frame(kit::panel_frame(&st).inner_margin(egui::Margin::symmetric(0, st.sp(2) as i8)))
        .show(ui, |ui| rail(editor, ui_state, ui, &st));

    let compact = ui.max_rect().width() < COMPACT_W;
    ui_state.compact = compact;
    if compact && !std::mem::replace(&mut ui_state.compact_seen, true) {
        // The plugin window starts with the drawer shut: the rack gets the room.
        ui_state.drawer_open = false;
    }
    let perform_full = ui_state.perform_open && ui_state.perform_tall;
    // The drawer gives its 320 px to the Perform view unless pinned, and comes back with the rack.
    if perform_full != ui_state.perform_full_seen {
        ui_state.perform_full_seen = perform_full;
        if perform_full && ui_state.drawer_open && !ui_state.drawer_pinned {
            ui_state.drawer_open = false;
            ui_state.drawer_auto_closed = true;
        } else if !perform_full && std::mem::take(&mut ui_state.drawer_auto_closed) {
            ui_state.drawer_open = true;
        }
    }
    if ui_state.perform_open && !perform_full {
        egui::Panel::bottom("kabl-perform")
            .exact_size(perform::PANEL_H)
            .resizable(false)
            .frame(kit::panel_frame(&st))
            .show(ui, |ui| perform_view::panel(editor, ui_state, ui));
    }
    // The Sounds scene has its own detail column: the drawer waits behind it. Opening and
    // closing slides and fades on the drawer token; the contents keep their full width.
    let drawer_t = kit::open_close(
        ui.ctx(),
        Id::new("kabl-drawer-anim"),
        ui_state.drawer_open && !ui_state.browser_open,
        st.motion.drawer,
    );
    if drawer_t > 0.0 {
        let content_w = |frame: &egui::Frame| DRAWER_W - frame.total_margin().sum().x;
        if compact {
            // Below 1280 px the drawer floats over the rack instead of splitting the window.
            let avail = ui.available_rect_before_wrap();
            let frame = kit::panel_frame(&st).shadow(egui::Shadow {
                offset: [-6, 0],
                blur: 16,
                spread: 0,
                color: egui::Color32::from_black_alpha(70),
            });
            let rect = egui::Rect::from_min_max(
                egui::pos2(avail.right() - DRAWER_W, avail.top()),
                avail.max,
            );
            let shown = egui::Area::new(egui::Id::new("kabl-params-overlay"))
                .order(egui::Order::Foreground)
                .fade_in(false)
                .fixed_pos(rect.min + vec2(DRAWER_W * (1.0 - drawer_t), 0.0))
                .show(ui.ctx(), |ui| {
                    ui.set_opacity(drawer_t);
                    frame.show(ui, |ui| {
                        ui.set_min_size(rect.size() - frame.total_margin().sum());
                        ui.set_max_size(rect.size() - frame.total_margin().sum());
                        drawer(editor, ui_state, ui, &st, now);
                    });
                });
            ui_state.record("drawer".into(), shown.response.rect);
        } else {
            let frame = kit::panel_frame(&st);
            let w = content_w(&frame);
            let shown = egui::Panel::right("kabl-params")
                .exact_size(DRAWER_W * drawer_t)
                .resizable(false)
                .frame(frame)
                .show(ui, |ui| {
                    let r = ui.max_rect();
                    let full = egui::Rect::from_min_max(egui::pos2(r.right() - w, r.top()), r.max);
                    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(full));
                    inner.set_clip_rect(r.intersect(ui.clip_rect()));
                    inner.set_opacity(drawer_t);
                    drawer(editor, ui_state, &mut inner, &st, now);
                });
            ui_state.record("drawer".into(), shown.response.rect);
        }
    }

    let page = ui.available_rect_before_wrap();
    // The wavetable dock spans the rack's width, under the rack.
    let designing = ui_state.panels.page.is_some();
    if !ui_state.browser_open && !perform_full && !designing {
        tables::show(editor, ui_state, ui);
    }
    // Rack, Perform, Sounds and the design page fade in over the page on the view token.
    let scene = if ui_state.browser_open {
        2
    } else if designing {
        3
    } else {
        u8::from(perform_full)
    };
    let entered = match ui_state.view_seen {
        Some((s, at)) if s == scene => at,
        Some(_) => now,
        None => f64::NEG_INFINITY,
    };
    ui_state.view_seen = Some((scene, entered));
    let view_p = ((now - entered) / f64::from(Style::secs(st.motion.view))).clamp(0.0, 1.0) as f32;
    let view_a = kit::Bezier::VIEW.at(view_p);
    if view_p < 1.0 {
        ui.ctx().request_repaint();
    }
    if ui_state.browser_open {
        egui::CentralPanel::default()
            .frame(kit::panel_frame(&st))
            .show(ui, |ui| {
                if view_a < 1.0 {
                    ui.set_opacity(view_a);
                }
                browser::panel(editor, ui_state, ui);
            });
    } else if designing {
        // The design page takes the rack area, as Perform's full view does.
        egui::CentralPanel::default()
            .frame(kit::page_frame(&st))
            .show(ui, |ui| {
                if view_a < 1.0 {
                    ui.set_opacity(view_a);
                }
                design_page::show(editor, ui_state, ui);
            });
    } else if perform_full {
        // The Perform view's cards sit 16 from the window edges (mockup `performScreen`).
        egui::CentralPanel::default()
            .frame(kit::page_frame(&st).inner_margin(egui::Margin::same(16)))
            .show(ui, |ui| {
                if view_a < 1.0 {
                    ui.set_opacity(view_a);
                }
                perform_view::panel(editor, ui_state, ui);
            });
    } else {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(st.roles.rack))
            .show(ui, |ui| {
                if view_a < 1.0 {
                    ui.set_opacity(view_a);
                }
                planes::show(editor, ui_state, ui, &th);
            });
    }
    browser::dialogs(editor, ui_state, ui.ctx());
    lessons::card(editor, ui_state, ui.ctx(), &st, page, now);
    lessons::mark(ui_state, ui.ctx(), &st, now);
    // After the Start card, so the note shows over it.
    store::note(ui.ctx(), ui_state);
    show_toasts(ui_state, ui, &st, page);
    ui_state.explain.typing =
        routing::wants_text_input(ui.ctx()) || egui::Popup::is_any_open(ui.ctx());
    keys::watch(ui_state);
    ui_state.send_push();
    ui_state.hits = std::mem::take(&mut ui_state.frame_hits);
}

/// The routing drawer: its header (help, inspect, compare, learn, close) and the scrolling
/// sections below it.
fn drawer(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    st: &Style,
    now: f64,
) {
    drawer::tabs(ui_state, ui, st);
    // Learn and Compare are tabs of their own: each replaces the drawer's body.
    if ui_state.lessons.open {
        egui::ScrollArea::vertical()
            .id_salt("kabl-lessons")
            .show_owned(ui, |ui| {
                ui.set_max_width(DRAWER_W - 24.0);
                lessons::panel(editor, ui_state, ui, now);
            });
        return;
    }
    if ui_state.compare.open {
        egui::ScrollArea::vertical()
            .id_salt("kabl-compare")
            .show_owned(ui, |ui| {
                ui.set_max_width(DRAWER_W - 24.0);
                compare::panel(editor, ui_state, ui, st);
            });
        return;
    }
    if ui_state.explain.is_open() {
        // Its own scroll area, at most about half the drawer: the module and
        // routing sections below stay in reach while it is open.
        let h = ui.available_height() * 0.8;
        egui::ScrollArea::vertical()
            .id_salt("kabl-explain")
            .max_height(h)
            .show_owned(ui, |ui| {
                ui.set_max_width(DRAWER_W - 24.0);
                explain::panel(editor, ui_state, ui);
            });
    }
    egui::ScrollArea::vertical().show_owned(ui, |ui| {
        // Rows wrap instead of widening the drawer over the rack.
        ui.set_max_width(DRAWER_W - 24.0);
        if ui_state.inspect.open {
            inspect::panel(editor, ui_state, ui, now);
        }
        // The patch-wide lists lead when no control is being edited, and follow its editor
        // otherwise, so the control's routes stay in view.
        let lists = !ui_state.explain.is_open() && !ui_state.inspect.open;
        // The seq and cues editors count as editing: they lead the drawer, as in G4.
        let module_editor = ui_state
            .selected_module
            .and_then(|id| editor.state().modules.get(&id))
            .is_some_and(|m| matches!(m.kind.as_str(), "seq" | "cues"));
        let editing = ui_state.inspected.is_some() || ui_state.cable_fn.is_some() || module_editor;
        if lists && !editing {
            drawer::lists(editor, ui_state, ui, st);
            drawer::why_card(editor, ui_state, ui, st);
        }
        // The module's own editor lives under Inspect; the faces edit values in place. The
        // seq and cues editors (G4) also open under Routing when their module is selected.
        if ui_state.inspect.open || module_editor {
            show_param_panel(editor, ui_state, ui);
        }
        pattern::panel(editor, ui_state, ui);
        routing::drawer(editor, ui_state, ui);
        // An open cable editor or inspected control (G4) shows its own routes; the patch-wide
        // ones and the lists wait behind its More disclosure.
        let cable_open = ui_state
            .cable_fn
            .is_some_and(|c| !pattern::more_open(ui.ctx(), c))
            || !routing::more_open(ui.ctx(), ui_state);
        if !cable_open {
            routing::cable_routes(editor, ui_state, ui);
        }
        // The seq and cues editors take the whole drawer (G4): no lists under them.
        if lists && editing && !module_editor && !cable_open {
            drawer::lists(editor, ui_state, ui, st);
            drawer::why_card(editor, ui_state, ui, st);
        }
    });
}

/// The world rectangle to fit: the patch's modules, or two empty rows when there are none.
fn fit_world(bounds: Rect) -> Rect {
    if bounds.is_positive() {
        bounds.expand(4.0)
    } else {
        Rect::from_min_max(
            pos2(0.0, rack::row_y(0) - 8.0),
            pos2(1200.0, rack::row_y(1) + PANEL_H + 8.0),
        )
    }
}

/// The empty rack: the rails stay, a centred note on a plate offers the two ways to start.
fn empty_rack(ui_state: &mut UiState, ui: &mut egui::Ui, canvas: Rect) {
    let st = ui_state.style.clone();
    // The mockup centres the well 80 px above the middle of the canvas.
    let top = canvas.center().y - 80.0 - 28.0;
    let area = Rect::from_min_size(pos2(canvas.min.x, top), vec2(canvas.width(), 204.0));
    // Wider than the note's longest line, the tip.
    let plate = Rect::from_center_size(area.center(), vec2(400.0, area.height() + 40.0));
    ui.painter_at(canvas)
        .rect_filled(plate, st.radius(style::Rad::Lg), st.roles.rack);
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        let r = kit::g4::empty_state(
            ui,
            &st,
            kit::Ic::Plug,
            "Empty rack",
            "Add a module, or start from a sound.",
            &[
                kit::g4::EmptyAction {
                    label: "Add module",
                    primary: true,
                    icon: kit::Ic::Plus,
                },
                kit::g4::EmptyAction {
                    label: "Browse sounds",
                    primary: false,
                    icon: kit::Ic::Search,
                },
            ],
            Some("Tip: right-click the rack to add a module where you click."),
        );
        ui_state.record("empty-add".into(), r[0].rect);
        if r[0].clicked() {
            ui_state.add_menu_req = true;
        }
        ui_state.record("empty-browse".into(), r[1].rect);
        if r[1].clicked() {
            ui_state.browser_open = true;
        }
    });
}

/// Severity, title and mono detail of a status message: what failed is an error, a hazard a
/// warning, anything else a quiet success. "Could not load: why" splits at the first colon
/// outside a quoted name. What was done stays one line, whatever its names and paths say, unless
/// a failure follows it: "deleted "X"; favorites not saved: why" is an error.
fn toast_for(msg: &str) -> (kit::g4::Sev, String, Option<String>) {
    use kit::g4::Sev;
    const DONE: [&str; 10] = [
        "opened ",
        "saved ",
        "loaded ",
        "renamed to ",
        "deleted ",
        "Added ",
        "Inserted ",
        "Imported ",
        "Installed ",
        "Made ",
    ];
    // Quoted names blanked, byte for byte; an odd quote inside a name leaves the text as it is.
    let paired = msg.matches('"').count().is_multiple_of(2);
    let plain: Vec<String> = msg
        .split('"')
        .enumerate()
        .map(|(i, s)| {
            if paired && i % 2 == 1 {
                "_".repeat(s.len())
            } else {
                s.to_string()
            }
        })
        .collect();
    let plain = plain.join("\"");
    // Only what follows the first "; " can say that something done also went wrong.
    let done = DONE.iter().any(|d| msg.starts_with(d));
    let from = match done {
        true => plain.find("; ").unwrap_or(plain.len()),
        false => 0,
    };
    let split = plain[from..].find(": ").map(|i| from + i);
    let m = plain[from..].to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| m.contains(w));
    let sev = if has(&[
        "error",
        "failed",
        "could not",
        "couldn't",
        "cannot",
        "can't",
        "not found",
        "unsupported",
        "refused",
        "denied",
        "invalid",
        "unavailable",
        "lost",
    ]) {
        Sev::Bad
    } else if has(&[
        "warning", "no sound", "stopped", "busy", "muted", "skipped", "ignored",
    ]) {
        Sev::Warn
    } else {
        Sev::Good
    };
    if done && (sev != Sev::Bad || split.is_none()) {
        return (Sev::Good, msg.to_string(), None);
    }
    match split {
        Some(i) => (sev, msg[..i].to_string(), Some(msg[i + 2..].to_string())),
        None => (sev, msg.to_string(), None),
    }
}

/// Action links of a toast: a failed load can show its detail or open another sound.
fn toast_actions(sev: kit::g4::Sev, title: &str, has_detail: bool) -> Vec<String> {
    let mut a = vec![];
    if sev == kit::g4::Sev::Bad && has_detail {
        a.push("Show details".to_string());
        if title.to_lowercase().contains("load") {
            a.push("Open another…".to_string());
        }
    }
    a
}

/// Turns a new `last_message` into a toast and draws the stack at the rack's top right.
fn show_toasts(ui_state: &mut UiState, ui: &mut egui::Ui, st: &Style, area: Rect) {
    let now = ui.input(|i| i.time);
    if ui_state.last_message != ui_state.toast_seen {
        ui_state.toast_seen.clone_from(&ui_state.last_message);
        if let Some(msg) = &ui_state.last_message {
            let (sev, title, detail) = toast_for(msg);
            let actions = toast_actions(sev, &title, detail.is_some());
            ui_state.toasts.push(kit::g4::Toast {
                sev,
                title,
                detail,
                actions,
                expanded: false,
                born: now,
                leaving: None,
            });
        }
    }
    if ui_state.toasts.is_empty() {
        return;
    }
    if let Some((i, a)) = kit::g4::toasts(ui.ctx(), st, area, &mut ui_state.toasts, now) {
        let t = &mut ui_state.toasts[i];
        match t.actions.remove(a).as_str() {
            "Show details" => t.expanded = true,
            _ => {
                ui_state.toasts.remove(i);
                ui_state.browser_open = true;
            }
        }
    }
    if ui_state.toasts.iter().any(|t| t.sev.ttl().is_some()) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(500));
    }
}

fn vsep(ui: &mut egui::Ui, st: &Style) {
    let (r, _) = ui.allocate_exact_size(
        egui::vec2(1.0, st.metrics.control_h - 8.0),
        egui::Sense::hover(),
    );
    ui.painter().rect_filled(r, 0.0, st.roles.line2);
}

fn tool_icon(
    ui: &mut egui::Ui,
    st: &Style,
    ui_state: &mut UiState,
    key: &str,
    ic: kit::Ic,
    tip: &str,
    enabled: bool,
) -> bool {
    let r = kit::icon_button(ui, st, ic, false, enabled).tip(st, tip);
    ui_state.record(key.to_string(), r.rect);
    r.clicked()
}

/// Which scene the toolbar shows controls for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scene {
    Rack,
    Perform,
    Sounds,
}

/// The brand: the rebuilt kabl lockup in the text colour, 32 px high (G4 logo mockup,
/// "Redraw lockup, text colour"); orange is for the app icon only.
fn brand(ui: &mut egui::Ui, st: &Style) {
    kit::logo(ui, st, 32.0);
}

/// Where a module added at the end of the first row of the shown rack goes.
pub(crate) fn end_of_first_row(editor: &PatchEditor, ui_state: &UiState) -> Vec2 {
    let lay = composite_layout(editor.state(), ui_state);
    let x = rack_editor::items(&lay)
        .into_iter()
        .filter(|(_, r)| rack::row_of(r.top()) == 0)
        .map(|(_, r)| r.right())
        .fold(rack::RACK_X, f32::max);
    Vec2 { x, y: rack::ROW_Y0 }
}

/// Adds a module of `kind` at the end of the first row and selects it.
fn add_module_end(editor: &mut PatchEditor, ui_state: &mut UiState, kind: &str) {
    let pos = end_of_first_row(editor, ui_state);
    // A code module with a ready-made panel goes in as its labelled composite (top level only).
    if ui_state.scope.is_none() && code_examples::has_panel(kind) {
        match code_examples::add(editor, kind, pos) {
            Ok((leaf, _)) => {
                ui_state.selected_module = Some(leaf);
                ui_state.reveal = Some(leaf);
            }
            Err(e) => ui_state.last_message = Some(format!("couldn't add {kind}: {e}")),
        }
        return;
    }
    let id = editor.add_module_in_scope(kind, pos, ui_state.scope);
    ui_state.selected_module = Some(id);
    ui_state.reveal = Some(id);
}

/// "Add module" search field with its key hint, a plus where there is no room for the field; the
/// popup lists the module kinds that match.
fn add_search(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    st: &Style,
    wide: bool,
) {
    let w = if wide { 180.0 } else { st.metrics.control_h };
    let (rect, r) =
        ui.allocate_exact_size(egui::vec2(w, st.metrics.control_h), egui::Sense::click());
    let radius = st.shape_radius(st.slots.controls.field, rect.height());
    let hover = ui.ctx().animate_bool_with_time(
        r.id.with("hover"),
        r.hovered(),
        Style::secs(st.motion.hover),
    );
    let p = ui.painter();
    p.rect_filled(rect, radius, st.roles.surface);
    p.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(1.0, style::mix(st.roles.line, st.roles.text3, hover)),
        egui::StrokeKind::Inside,
    );
    let ic_c = egui::pos2(rect.left() + st.sp(2) + 6.0, rect.center().y);
    if !wide {
        kit::icon(
            p,
            kit::Ic::Plus,
            rect.center(),
            st.metrics.icon,
            st.roles.text2,
        );
    } else {
        kit::icon(p, kit::Ic::Search, ic_c, st.metrics.icon, st.roles.text3);
        let g = p.layout_no_wrap(
            "Add module".into(),
            st.font(style::Role::Body),
            st.roles.text3,
        );
        p.galley(
            egui::pos2(ic_c.x + 14.0, rect.center().y - g.size().y / 2.0),
            g,
            st.roles.text3,
        );
        // With computer keys on, A plays a note: no shortcut to show.
        if !ui_state.keys.computer {
            let key = egui::Rect::from_center_size(
                egui::pos2(rect.right() - st.sp(2) - 10.0, rect.center().y),
                egui::vec2(20.0, 16.0),
            );
            p.rect_filled(key, 4.0, st.roles.inset);
            let g = p.layout_no_wrap("A".into(), st.font(style::Role::Caption), st.roles.text2);
            p.galley(key.center() - g.size() / 2.0, g, st.roles.text2);
        }
    }
    let r = r.tip(
        st,
        if ui_state.keys.computer {
            "Add a module"
        } else {
            "Add a module (A)"
        },
    );
    ui_state.record("add-menu".into(), r.rect);
    let pop = egui::Popup::default_response_id(&r);
    if std::mem::take(&mut ui_state.add_menu_req)
        || (!ui_state.keys.computer
            && !routing::wants_text_input(ui.ctx())
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::A)))
    {
        egui::Popup::open_id(ui.ctx(), pop);
    }
    let fid = r.id.with("filter");
    egui::Popup::menu(&r)
        .id(pop)
        .frame(kit::popover_frame(st))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(228.0)
        .show(|ui| {
            let mut q: String = ui.data(|d| d.get_temp(fid)).unwrap_or_default();
            let te = ui.add(
                egui::TextEdit::singleline(&mut q)
                    .hint_text("Add module")
                    .desired_width(f32::INFINITY),
            );
            te.request_focus();
            let needle = q.to_lowercase();
            // The example code modules (D11) are listed after the built-ins once registered.
            let _ = kabl_modules::code::host::register_examples();
            let _ = module_install::ensure_loaded();
            let kinds: Vec<&str> = PatchEditor::known_kinds()
                .iter()
                .copied()
                .chain(kabl_modules::code::all_infos().into_iter().map(|i| i.kind))
                .filter(|k| k.to_lowercase().contains(&needle))
                .collect();
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    for (i, kind) in kinds.iter().enumerate() {
                        let mut it = kit::menu_item(ui, st, kind, false);
                        if let Some(tip) = module_install::info(kind) {
                            it = it.on_hover_text(tip);
                        }
                        ui_state.record(format!("add:{kind}"), it.rect);
                        if it.clicked() || (enter && i == 0) {
                            add_module_end(editor, ui_state, kind);
                            q.clear();
                            ui.close();
                        }
                    }
                });
            ui.data_mut(|d| d.insert_temp(fid, q));
        });
}

fn toolbar(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui, st: &Style) {
    let full = ui.max_rect();
    let scene = if ui_state.browser_open {
        Scene::Sounds
    } else if ui_state.perform_open {
        Scene::Perform
    } else {
        Scene::Rack
    };
    // The search button's label gives its room to the Sound | Picture switch.
    let wide = full.width() >= 1300.0 && !planes::has_switch(editor, ui_state);
    let lay = |l| egui::UiBuilder::new().layout(l);
    // Centre: the view switch, centred in the window.
    let sw = egui::Rect::from_center_size(full.center(), egui::vec2(270.0, st.metrics.control_h));
    ui.scope_builder(
        lay(egui::Layout::left_to_right(egui::Align::Min)).max_rect(sw),
        |ui| {
            kit::view_switch(ui, st, |ui| {
                let r = kit::seg_large(ui, st, "Rack", scene == Scene::Rack);
                ui_state.record("rack".into(), r.rect);
                if r.clicked() {
                    ui_state.perform_open = false;
                    ui_state.browser_open = false;
                }
                let r = kit::seg_large(ui, st, "Perform", scene == Scene::Perform);
                ui_state.record("perform".into(), r.rect);
                if r.clicked() {
                    // The switch opens Perform as a view; "Show rack" in its header docks it.
                    ui_state.perform_open = true;
                    ui_state.perform_tall = true;
                    ui_state.browser_open = false;
                }
                let r = kit::seg_large(ui, st, "Sounds", scene == Scene::Sounds);
                ui_state.record("browser".into(), r.rect);
                if r.clicked() {
                    ui_state.browser_open = !ui_state.browser_open;
                }
            });
        },
    );
    // Left: brand and the sound dropdown.
    let left = egui::Rect::from_min_max(full.min, egui::pos2(sw.left() - 8.0, full.max.y));
    ui.scope_builder(
        lay(egui::Layout::left_to_right(egui::Align::Center)).max_rect(left),
        |ui| {
            ui.spacing_mut().item_spacing.x = st.sp(3);
            brand(ui, st);
            browser::doc_field(editor, ui_state, ui, st);
        },
    );
    // Right, read left to right: search, undo/redo, cable tools, fit, zoom, Save.
    let mut right = egui::Rect::from_min_max(egui::pos2(sw.right() + 8.0, full.min.y), full.max);
    // Cables and new modules are the rack's: gone while Picture is in front. The cable tools also
    // give way to the Sound | Picture switch in a window under the app's smallest size.
    let picture = ui_state.planes.picture();
    let mut cables = !picture;
    if planes::has_switch(editor, ui_state) {
        right.min.x = planes::switch(ui_state, ui, st, right);
        cables &= right.width() >= 310.0;
    }
    // Rack's zoom buttons give way when the cluster, at its full width last measured, would run
    // into the view switch (a half-screen window); the wheel and Fit still zoom.
    let full_w_id = ui.id().with("toolbar-right-w");
    let full_w: f32 = ui.data(|d| d.get_temp(full_w_id)).unwrap_or(0.0);
    let compact = full_w > right.width();
    let used = ui.scope_builder(
        lay(egui::Layout::right_to_left(egui::Align::Center)).max_rect(right),
        |ui| {
            ui.spacing_mut().item_spacing.x = st.sp(1);
            browser::save_button(editor, ui_state, ui, st);
            ui.add_space(st.sp(1));
            match scene {
                Scene::Rack => {
                    let c = ui_state.canvas.center();
                    if !compact {
                        if tool_icon(ui, st, ui_state, "zoom:in", kit::Ic::Plus, "Zoom in", true) {
                            ui_state.zoom_about(ui_state.zoom_target() * 1.2, c);
                        }
                        let pct = format!("{:.0} %", ui_state.zoom * 100.0);
                        let r = ui
                            .add(kit::Button::new(st, pct).ghost().small())
                            .tip(st, "Zoom to 100%");
                        ui_state.record("zoom:100".into(), r.rect);
                        if r.clicked() {
                            ui_state.zoom_about(1.0, c);
                        }
                        if tool_icon(
                            ui,
                            st,
                            ui_state,
                            "zoom:out",
                            kit::Ic::Minus,
                            "Zoom out",
                            true,
                        ) {
                            ui_state.zoom_about(ui_state.zoom_target() / 1.2, c);
                        }
                    }
                    {
                        if tool_icon(
                            ui,
                            st,
                            ui_state,
                            "zoom:fit",
                            kit::Ic::Fit,
                            "Fit the whole patch",
                            true,
                        ) {
                            let lay = composite_layout(editor.state(), ui_state);
                            planes::fit(ui_state, &lay);
                        }
                        vsep(ui, st);
                    }
                    if cables {
                        cable_tools(ui, st, ui_state);
                        vsep(ui, st);
                    }
                    undo_redo(editor, ui, st);
                    if !picture {
                        add_search(editor, ui_state, ui, st, wide);
                    }
                }
                Scene::Perform => {
                    let r = kit::icon_menu(ui, st, kit::Ic::Midi, |ui| {
                        let none = ui_state.midi_input.is_none();
                        if kit::menu_item(ui, st, "No MIDI input", none).clicked() {
                            ui_state.midi_select = Some(None);
                        }
                        for port in ui_state.midi_inputs.clone() {
                            let on = ui_state.midi_input.as_deref() == Some(port.as_str());
                            if kit::menu_item(ui, st, &port, on).clicked() {
                                ui_state.midi_select = Some(Some(port));
                            }
                        }
                    })
                    .tip(st, "MIDI input");
                    ui_state.record("midi-menu".into(), r.rect);
                    let on = ui_state.show_mapping;
                    let mut b = kit::Button::new(st, "KeyLab · show mapping")
                        .small()
                        .selected(on);
                    if on {
                        b = b.icon(kit::Ic::Check);
                    }
                    let r = ui
                        .add(b)
                        .tip(st, "Label every control a hardware control drives");
                    ui_state.record("show-mapping".into(), r.rect);
                    if r.clicked() {
                        ui_state.show_mapping = !on;
                    }
                    perform_view::pad_modes(editor, ui_state, ui, st);
                }
                Scene::Sounds => {
                    let on = ui_state.browser.filter == browser::Filter::Favorites;
                    let ic = if on { kit::Ic::StarFill } else { kit::Ic::Star };
                    let r = kit::icon_button(ui, st, ic, on, true).tip(st, "Favourites");
                    r.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            on,
                            "Favourites",
                        )
                    });
                    ui_state.record("favorites".into(), r.rect);
                    if r.clicked() {
                        ui_state.browser.filter = if on {
                            browser::Filter::All
                        } else {
                            browser::Filter::Favorites
                        };
                    }
                }
            }
        },
    );
    let used = used.response.rect;
    if scene == Scene::Rack && !compact {
        ui.data_mut(|d| d.insert_temp(full_w_id, used.width()));
        if used.width() > right.width() {
            ui.ctx().request_discard("toolbar zoom buttons give way");
        }
    }
}

/// Cable view as a segmented control of three icons: All, Focus, Hidden.
fn cable_tools(ui: &mut egui::Ui, st: &Style, ui_state: &mut UiState) {
    kit::segmented(ui, st, |ui| {
        // Added left to right inside a right-to-left parent, so reverse the order.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (mode, label, ic) in [
                (CableView::Hidden, "Hidden", kit::Ic::CableOff),
                (CableView::Focus, "Focus", kit::Ic::Focus),
                (CableView::All, "All", kit::Ic::Cable),
            ] {
                let on = ui_state.cable_view == mode;
                let r = kit::icon_button(ui, st, ic, on, true).tip(st, &format!("Cables: {label}"));
                r.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::SelectableLabel,
                        true,
                        on,
                        format!("Cables: {label}"),
                    )
                });
                ui_state.record(format!("view:{label}"), r.rect);
                if r.clicked() {
                    ui_state.cable_view = mode;
                }
            }
        });
    });
}

/// Called in a right-to-left layout: redo goes first so undo ends up on its left.
fn undo_redo(editor: &mut PatchEditor, ui: &mut egui::Ui, st: &Style) {
    let r = kit::icon_button(ui, st, kit::Ic::Redo, false, editor.can_redo())
        .tip(st, "Redo (Ctrl+Shift+Z)");
    if r.clicked() {
        editor.redo();
    }
    let r =
        kit::icon_button(ui, st, kit::Ic::Undo, false, editor.can_undo()).tip(st, "Undo (Ctrl+Z)");
    if r.clicked() {
        editor.undo();
    }
}

/// The side rail: composites, add module, zoom, and the view and theme settings.
fn rail(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui, st: &Style) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = st.sp(1);
        let on = ui_state.composites.panel;
        let r = kit::icon_button(ui, st, kit::Ic::Link, on, true).tip(st, "Composites");
        r.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, "Composites")
        });
        ui_state.record("composites".into(), r.rect);
        if r.clicked() {
            ui_state.composites.panel = !on;
        }
        // One icon per drawer tab: a click opens the drawer on it, or closes the drawer when
        // that tab is the one showing.
        let now = drawer::current(ui_state);
        for tab in drawer::Tab::ALL {
            let on = ui_state.drawer_open && now == tab;
            let r = kit::icon_button(ui, st, tab.icon(), on, true).tip(st, tab.label());
            r.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, tab.label())
            });
            let key = if tab == drawer::Tab::Routing {
                "routing".to_string()
            } else {
                format!("rail:{}", tab.key())
            };
            ui_state.record(key, r.rect);
            if r.clicked() {
                if on {
                    ui_state.drawer_open = false;
                } else {
                    ui_state.drawer_open = true;
                    ui_state.drawer_auto_closed = false;
                    drawer::open(ui_state, tab);
                }
            }
        }
        kit::rule(ui, st);
        let focus_target = ui_state
            .inspected
            .as_ref()
            .map(|(id, _)| *id)
            .or(ui_state.selected_module);
        if tool_icon(
            ui,
            st,
            ui_state,
            "zoom:focus",
            kit::Ic::ZoomTo,
            "Zoom to the selected module",
            focus_target.is_some(),
        ) {
            let lay = composite_layout(editor.state(), ui_state);
            if let Some(world) = focus_target.and_then(|id| lay.get(id)).map(|m| m.full()) {
                // Readable: at least 100 % unless the module is wider than the canvas.
                let fit = (ui_state.canvas.width() - 48.0) / world.width();
                let (z, p) = (ui_state.zoom, ui_state.pan);
                ui_state.frame_world(
                    world.expand(24.0),
                    fit.clamp(MIN_ZOOM, 1.25).max(fit.min(1.0)),
                );
                let d = ui_state.canvas.center() - ui_state.xf().r(world).center();
                ui_state.pan += d;
                ui_state.glide = Some((ui_state.zoom, ui_state.pan));
                (ui_state.zoom, ui_state.pan) = (z, p);
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            let mut menu_open = false;
            let menu = kit::icon_menu(ui, st, kit::Ic::Gear, |ui| {
                menu_open = true;
                kit::paragraph(ui, st, style::Role::Caption, kit::Tone::Text2, "Theme");
                kit::segmented(ui, st, |ui| {
                    use desktop::ThemeMode as T;
                    for (v, label, key) in [
                        (T::System, "System", "theme:system"),
                        (T::Light, "Light", "theme:light"),
                        (T::Dark, "Dark", "theme:dark"),
                    ] {
                        let r = kit::seg(ui, st, label, ui_state.theme_mode == v);
                        ui_state.record(key.into(), r.rect);
                        if r.clicked() {
                            ui_state.set_theme_mode(v);
                        }
                    }
                });
                let themes = ui_state.themes.clone();
                for t in &themes.list {
                    let r = kit::menu_item(ui, st, &t.name, t.id == st.id);
                    ui_state.record(format!("theme-id:{}", t.id), r.rect);
                    if r.clicked() {
                        ui_state.theme.clone_from(&t.id);
                    }
                }
                let notes = ui_state
                    .theme_notes
                    .iter()
                    .take(4)
                    .cloned()
                    .collect::<Vec<_>>();
                for n in notes {
                    kit::paragraph(ui, st, style::Role::Caption, kit::Tone::Text2, &n);
                }
                kit::gap(ui, st, 1);
                kit::rule(ui, st);
                kit::gap(ui, st, 1);
                kit::paragraph(ui, st, style::Role::Caption, kit::Tone::Text2, "Cable life");
                let mut changed = false;
                kit::segmented(ui, st, |ui| {
                    use cable_life::CableLife as L;
                    for (v, label, key) in [
                        (L::GlowPulses, "Glow + pulses", "life:glow-pulses"),
                        (L::Glow, "Glow", "life:glow"),
                        (L::Off, "Off", "life:off"),
                    ] {
                        let r = kit::seg(ui, st, label, ui_state.cable_life == v);
                        ui_state.record(key.into(), r.rect);
                        if r.clicked() {
                            ui_state.cable_life = v;
                            changed = true;
                        }
                    }
                });
                kit::segmented(ui, st, |ui| {
                    use cable_life::Intensity as I;
                    for (v, label, key) in [
                        (I::Low, "Low", "intensity:low"),
                        (I::High, "High", "intensity:high"),
                    ] {
                        let r = kit::seg(ui, st, label, ui_state.cable_intensity == v);
                        ui_state.record(key.into(), r.rect);
                        if r.clicked() {
                            ui_state.cable_intensity = v;
                            changed = true;
                        }
                    }
                });
                kit::paragraph(
                    ui,
                    st,
                    style::Role::Caption,
                    kit::Tone::Text2,
                    "Cable colours",
                );
                let own = ui_state.themes.resolve(&ui_state.theme);
                let own = own.style(ui_state.dark).cable_palette;
                let skin = format!("Skin default ({})", own.name());
                let choices = std::iter::once((None, skin, "cables:skin".to_string())).chain(
                    style::CablePalette::ALL
                        .into_iter()
                        .map(|p| (Some(p), p.name().to_string(), format!("cables:{}", p.key()))),
                );
                for (v, label, key) in choices {
                    let r = kit::menu_item(ui, st, &label, ui_state.cable_palette == v);
                    ui_state.record(key, r.rect);
                    if r.clicked() {
                        // The style is rebuilt with it, and remembered, next frame.
                        ui_state.cable_palette = v;
                    }
                }
                kit::paragraph(
                    ui,
                    st,
                    style::Role::Caption,
                    kit::Tone::Text2,
                    "Reduce motion",
                );
                kit::segmented(ui, st, |ui| {
                    use desktop::ReduceMotion as M;
                    for (v, label, key) in [
                        (M::System, "System", "motion:system"),
                        (M::On, "On", "motion:on"),
                        (M::Off, "Off", "motion:off"),
                    ] {
                        let r = kit::seg(ui, st, label, ui_state.reduce_motion == v);
                        ui_state.record(key.into(), r.rect);
                        if r.clicked() {
                            ui_state.reduce_motion = v;
                            changed = true;
                        }
                    }
                });
                // Only worth a row once there is a choice: with English alone the menu stays as it was.
                let languages = i18n::languages();
                if languages.len() > 1 {
                    kit::paragraph(
                        ui,
                        st,
                        style::Role::Caption,
                        kit::Tone::Text2,
                        i18n::t("settings.language"),
                    );
                    for (code, name) in languages {
                        let r = kit::menu_item(ui, st, name, i18n::language() == code);
                        ui_state.record(format!("language:{code}"), r.rect);
                        if r.clicked() {
                            ui_state.language = Some(code.to_string());
                            i18n::set_language(Some(code));
                            changed = true;
                        }
                    }
                }
                kit::paragraph(
                    ui,
                    st,
                    style::Role::Caption,
                    kit::Tone::Text2,
                    "Face sliders",
                );
                kit::segmented(ui, st, |ui| {
                    for (v, label, key) in [
                        (false, "Horizontal", "face-sliders:horizontal"),
                        (true, "Vertical", "face-sliders:vertical"),
                    ] {
                        let r = kit::seg(ui, st, label, ui_state.vertical_sliders == v);
                        ui_state.record(key.into(), r.rect);
                        if r.clicked() {
                            ui_state.vertical_sliders = v;
                        }
                    }
                });
                if changed {
                    ui_state.save_prefs();
                }
                kit::gap(ui, st, 1);
                kit::rule(ui, st);
                kit::gap(ui, st, 1);
                perform_view::macro_knobs(ui_state, ui, st);
                kit::gap(ui, st, 1);
                kit::rule(ui, st);
                kit::gap(ui, st, 1);
                kit::paragraph(
                    ui,
                    st,
                    style::Role::Caption,
                    kit::Tone::Text2,
                    "More controls opens a focused view; rack layout stays fixed.",
                );
                kit::gap(ui, st, 1);
                let r = kit::toggle(ui, st, &mut ui_state.skins, "Illustrated skins");
                ui_state.record("menu:skins".into(), r.rect);
                ui.add_enabled_ui(ui_state.skins, |ui| {
                    let mut on_art = ui_state.skin_labels_on_art.unwrap_or(false);
                    let r = kit::toggle(ui, st, &mut on_art, "Preview labels_on_art")
                        .tip(st, "A skin maker's flag; off = theme plates (default)");
                    ui_state.record("menu:labels-on-art".into(), r.rect);
                    if r.changed() {
                        ui_state.skin_labels_on_art = on_art.then_some(true);
                    }
                });
                kit::gap(ui, st, 1);
                kit::rule(ui, st);
                if ui_state.store {
                    let r =
                        kit::menu_item(ui, st, store::MENU_LABEL, false).tip(st, store::MENU_TIP);
                    ui_state.record("menu:install-plugins".into(), r.rect);
                    if r.clicked() {
                        store::open_page(ui.ctx());
                        ui.close();
                    }
                }
                let r = kit::menu_item(ui, st, "About kabl...", false);
                ui_state.record("menu:about".into(), r.rect);
                if r.clicked() {
                    ui_state.about.open = true;
                    ui.close();
                }
            })
            .tip(st, "Theme and view settings");
            ui_state.record("view-menu".into(), menu.rect);
            // The setup prompt lives in this menu: closing it cancels the setup.
            if !menu_open {
                ui_state.knob_setup = None;
                ui_state.knob_nothing_saved = false;
            }
        });
    });
}

/// Tempo and song position of the patch's first clock (the one the engine follows), from the
/// clock's own `bpm` and the position the audio thread reports in pulses (four to a beat, four
/// beats to a bar). `None` without a clock or before it has reported.
fn transport_readout(state: &PatchState, ui_state: &UiState) -> Option<(f32, String)> {
    let (&id, m) = state.modules.iter().find(|(_, m)| m.kind == "clock")?;
    let pos = *ui_state.clock_pos.get(&id)?;
    let bpm = m.params.get("bpm").copied().unwrap_or(120.0);
    let pulse = pos.max(0.0) as u64;
    let (beat, tick) = (pulse / 4, pulse % 4);
    Some((
        bpm,
        format!("{} . {} . {}", beat / 4 + 1, beat % 4 + 1, tick + 1),
    ))
}

/// The status bar. Left: output meter, peak, MIDI input and the last message. Right: tempo and
/// position, then sample rate and CPU in the quietest text (a click opens Diagnostics: buffer
/// size and voices), the recording clock and the host's controls.
fn status_bar(
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    st: &Style,
    right: impl FnOnce(&mut egui::Ui, &mut UiState),
) {
    // The host's controls are taller than the bar's padding leaves, so the row spans the bar's
    // full height and stays inside the window.
    let row = Rect::from_center_size(
        ui.max_rect().center(),
        vec2(ui.max_rect().width(), st.metrics.status_h),
    );
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.scope_builder(egui::UiBuilder::new().max_rect(row).layout(layout), |ui| {
        ui.spacing_mut().item_spacing.x = st.sp(3);
        // The right side is laid out first and keeps its size; the left side gets what is left
        // and elides its text in it.
        // Tempo and position are the rightmost, as in the mockup; the host's controls follow.
        if let Some(pos) = ui_state.status_pos.clone() {
            let r = kit::label(ui, st, style::Role::Value, kit::Tone::Text2, pos);
            ui_state.record("status:position".into(), r.rect);
        }
        if let Some(bpm) = ui_state.status_bpm {
            let r = kit::label(
                ui,
                st,
                style::Role::Value,
                kit::Tone::Text2,
                format!("{bpm:.1} BPM"),
            );
            ui_state.record("status:tempo".into(), r.rect);
        }
        right(ui, ui_state);
        // Sample rate and CPU, quiet; a click opens Diagnostics (buffer size, voices).
        let khz = ui_state.sample_rate / 1000.0;
        let mut quiet = format!("{khz:.1} kHz");
        if let Some(cpu) = ui_state.status_cpu {
            quiet.push_str(&format!(" · CPU {cpu:.0} %"));
        }
        let quiet = kit::label(ui, st, style::Role::Caption, kit::Tone::Text3, quiet);
        let quiet = ui.interact(quiet.rect, Id::new("status-diagnostics"), Sense::click());
        ui_state.record("status:diagnostics".into(), quiet.rect);
        let quiet = quiet.on_hover_text("Diagnostics");
        egui::Popup::from_toggle_button_response(&quiet).show(|ui| {
            kit::label(ui, st, style::Role::H3, kit::Tone::Text, "Diagnostics");
            if let Some(frames) = ui_state.status_buffer {
                kit::label(
                    ui,
                    st,
                    style::Role::Value,
                    kit::Tone::Text2,
                    format!("Buffer {frames} frames"),
                );
            }
            if let Some((used, all)) = ui_state.status_voices {
                kit::label(
                    ui,
                    st,
                    style::Role::Value,
                    kit::Tone::Text2,
                    format!("Voices {used} / {all}"),
                );
            }
        });
        if let Some(rec) = ui_state.recorder.as_ref().filter(|r| r.recording()) {
            let t = rec.elapsed() as u64;
            kit::label(
                ui,
                st,
                style::Role::Label,
                kit::Tone::Bad,
                format!("• REC {:02}:{:02}", t / 60, t % 60),
            );
        }
        let errors = kit::g4::error_count(&ui_state.toasts);
        if errors > 0 {
            let word = if errors == 1 { "error" } else { "errors" };
            kit::label(
                ui,
                st,
                style::Role::Caption,
                kit::Tone::Bad,
                format!("• {errors} {word}"),
            );
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            // When the right side leaves too little room (a half-screen window with the host's
            // controls), the Out label and the peak readout give way; the meter still shows the
            // level. Measured from the widths last drawn in full, so translations are covered.
            let sp = ui.spacing().item_spacing.x;
            let full_id = Id::new("status-left-full-w");
            let keys_id = Id::new("status-keys-w");
            let full_w: f32 = ui.data(|d| d.get_temp(full_id)).unwrap_or(0.0);
            let keys_w: f32 = ui.data(|d| d.get_temp(keys_id)).unwrap_or(0.0);
            let avail = ui.available_width();
            let compact = full_w > avail;
            let start = ui.cursor().min.x;
            // An elided text needs at least its ellipsis, or it runs past its room.
            let ellipsis = ui
                .painter()
                .layout_no_wrap("…".into(), st.font(style::Role::Caption), st.roles.text2)
                .size()
                .x;
            if ui_state.status_meter {
                if !compact {
                    let out = kit::label(ui, st, style::Role::Label, kit::Tone::Text2, "Out");
                    if ui_state.recorder.is_none() {
                        out.on_hover_text("Recording needs an audio device.");
                    }
                }
                let meter = record::meter_ui(ui, st, &mut ui_state.meter);
                ui_state.record("status:meter".into(), meter.rect);
                if !compact {
                    let peak = ui_state
                        .meter
                        .max_db
                        .map_or("no signal".to_string(), |m| format!("{m:+.1} dB"));
                    let r = kit::label(ui, st, style::Role::Value, kit::Tone::Text2, peak);
                    ui_state.record("status:peak".into(), r.rect);
                }
            }
            let mut fixed = ui.cursor().min.x - start;
            let dot_w = st.sp(2);
            // A long port name keeps room for the Keys toggle and the audio message.
            let rem = ui.available_width() - dot_w - sp;
            let w = (rem / 3.0).min(rem - keys_w - sp).max(0.0);
            if let Some(port) = ui_state.midi_input.clone().filter(|_| w >= ellipsis) {
                let (dot, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(dot_w), egui::Sense::hover());
                ui.painter()
                    .circle_filled(dot.center(), st.sp(1), st.roles.good);
                fixed += dot_w + sp;
                let r = ui
                    .scope(|ui| {
                        ui.set_max_width(w);
                        kit::label_truncated(
                            ui,
                            st,
                            style::Role::Caption,
                            kit::Tone::Text2,
                            format!("MIDI · {port}"),
                        )
                    })
                    .inner
                    .on_hover_text(&port);
                ui_state.record("status:midi".into(), r.rect);
            }
            let keys = keys::toggle(ui_state, ui, st).rect.width();
            fixed += keys;
            if keys != keys_w {
                ui.data_mut(|d| d.insert_temp(keys_id, keys));
                ui.ctx().request_discard("status bar Keys width measured");
            }
            if !compact {
                ui.data_mut(|d| d.insert_temp(full_id, fixed));
                if fixed > avail {
                    ui.ctx().request_discard("status bar Out and peak give way");
                }
            }
            if !ui_state.status_audio.is_empty() && ui.available_width() >= ellipsis {
                let text = ui_state.status_audio.clone();
                let r = kit::label_truncated(ui, st, style::Role::Caption, kit::Tone::Text2, &text)
                    .on_hover_text(&text);
                ui_state.record("status:message".into(), r.rect);
            }
        });
    });
}

fn show_param_panel(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui) {
    let Some(id) = ui_state.selected_module else {
        ui.label("No module selected.");
        return;
    };
    let Some(kind) = editor.state().modules.get(&id).map(|m| m.kind.clone()) else {
        ui.label("No module selected.");
        return;
    };
    if kind == "cues" {
        // The G4 cues editor draws its own header and controls.
        seq_editor::cues_panel(editor, ui_state, ui, id);
        return;
    }
    let Some(info) = registry::info_for(&kind) else {
        ui.label("Unknown module kind.");
        return;
    };
    if kind == "seq" {
        // The G4 seq editor draws its own header and controls.
        let edit = ui_state.edit_bank_of(editor.state(), id);
        seq_editor::seq_panel(editor, ui_state, ui, id, edit);
        return;
    }
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(names::rack_title(editor.state(), id)).strong());
        // The kind left the face; it is here and in the title tooltip.
        ui.label(egui::RichText::new(kind.as_str()).small().weak());
        let r = ui
            .small_button("Explain")
            .on_hover_text("What this module does and what it is connected to");
        ui_state.record(format!("explain-module:{id}"), r.rect);
        if r.clicked() {
            explain::open(ui_state, explain::Subject::Module(id), None);
        }
    });
    if ui_state.explain.help {
        ui.add(egui::Label::new(egui::RichText::new(info.explain).small()).wrap());
    }
    let edit = ui_state.edit_bank_of(editor.state(), id);
    if kind == "macro" {
        for (k, p) in info.params.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("M{} name", k + 1));
                let key = format!("name.{}", p.name);
                let stored = editor.state().label(id, &key).unwrap_or("").to_string();
                let mut t = ui_state
                    .cue_rename
                    .as_ref()
                    .filter(|(i, n, _)| (*i, *n) == (id, 100 + k))
                    .map_or(stored.clone(), |(_, _, t)| t.clone());
                let r = ui.add(egui::TextEdit::singleline(&mut t).desired_width(120.0));
                ui_state.record(format!("macro-name:{id}.{}", p.name), r.rect);
                if r.changed() {
                    ui_state.cue_rename = Some((id, 100 + k, t.clone()));
                }
                if r.lost_focus() {
                    ui_state.cue_rename = None;
                    let t = t.trim();
                    editor.set_label(id, &key, (!t.is_empty()).then(|| t.to_string()));
                }
            });
        }
    }
    for param in info
        .params
        .iter()
        .filter(|p| rack::visible(info, p.name, edit))
    {
        perform::param_editor(
            editor,
            ui_state,
            ui,
            id,
            param,
            true,
            Some(format!("dparam:{id}.{}", param.name)),
        );
        if let Some(m) = perform::mapping(editor.state(), id, param.name) {
            ui.label(egui::RichText::new(perform::cc_text(m)).small().monospace());
        }
        if ui_state.explain.help {
            if let Some(h) = help::param_help(&kind, param.name) {
                ui.add(egui::Label::new(egui::RichText::new(h).small().weak()).wrap());
            }
        }
    }
    if ui.button("Remove module").clicked() {
        editor.remove_module(id);
    }
}

/// A macro knob's name (label `name.m1`), for its knob, jack, pins and route sources.
pub fn macro_name(state: &PatchState, id: ModuleId, param: &str) -> Option<String> {
    (state.modules.get(&id)?.kind == "macro")
        .then(|| state.label(id, &format!("name.{param}")))
        .flatten()
        .map(str::to_string)
}

/// The skin's art for this theme: its dark variant, else the light art (dimmed under A-dark).
fn skin_texture(
    ui: &egui::Ui,
    cache: &mut HashMap<(&'static str, bool), egui::TextureHandle>,
    kind: &'static str,
    skin: &kabl_modules::skin::ModuleSkin,
    dark: bool,
) -> Option<(egui::TextureId, Color32)> {
    let (bytes, variant, tint) = match (dark, skin.background_dark, skin.background_image) {
        (true, Some(d), _) => (d, true, Color32::WHITE),
        (true, None, Some(l)) => (l, false, Color32::from_gray(166)),
        (_, _, Some(l)) => (l, false, Color32::WHITE),
        _ => return None,
    };
    let handle = cache.entry((kind, variant)).or_insert_with(|| {
        let decoded = image::load_from_memory(bytes)
            .expect("skin art must be a valid, embedded PNG")
            .to_rgba8();
        let size = [decoded.width() as usize, decoded.height() as usize];
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw());
        ui.ctx().load_texture(
            format!("{kind}-{variant}"),
            color_image,
            egui::TextureOptions::LINEAR,
        )
    });
    Some((handle.id(), tint))
}

/// World rect of what the user is working on: the inspected control, else the selected module.
fn worked_on(editor: &PatchEditor, ui_state: &UiState, lay: &Layout) -> Option<Rect> {
    inspected_extent(editor, ui_state, lay)
        .map(|(r, _)| r)
        .or_else(|| Some(lay.get(ui_state.selected_module?)?.face))
}

/// World rect of the inspected control plus, for a knob, its source lanes; keyed by the control
/// and its route count.
fn inspected_extent(
    editor: &PatchEditor,
    ui_state: &UiState,
    lay: &Layout,
) -> Option<(Rect, (ModuleId, String, usize))> {
    let (id, p) = ui_state.inspected.as_ref()?;
    let geo = authored_control_geo(editor.state(), ui_state, lay, *id, p)
        .or_else(|| lay.get(*id)?.ctl(p).map(|c| c.geo))?;
    let n = routing::routes_into(editor.state(), *id, p).len();
    let r = match geo {
        Geo::Knob { c, r } if n > 0 => geo.bounds().union(Rect::from_center_size(
            c,
            EguiVec2::splat(2.0 * routing::lanes_outer(r, n)),
        )),
        _ => geo.bounds(),
    };
    Some((r, (*id, p.clone(), n)))
}

/// What the modules drew this frame, for cables and drop targets.
#[derive(Default)]
struct Drawn {
    /// Jack centres by (module, direction, port).
    ports: HashMap<(ModuleId, PortDirection, String), Pos2>,
    /// Route cable ends (knob plugs, or the `+N` button of a collapsed module).
    plugs: Vec<(CableId, Pos2)>,
    /// Output-jack drag released this frame: (source, pointer position).
    drop_at: Option<(PortRef, Pos2)>,
}

fn show_rack(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui, th: &Theme) {
    rack_editor::boundary(editor, ui_state, ui);
    let canvas = ui.available_rect_before_wrap();
    let now = ui.input(|i| i.time);
    ui_state.step_glide(ui.ctx());
    let lay = composite_layout(editor.state(), ui_state);
    rack_editor::update_drag(editor, ui_state, ui, &lay);
    let lay = composite_layout(editor.state(), ui_state);
    if !ui_state.fitted {
        // First frame: the whole patch, as large as the window allows.
        ui_state.canvas = canvas;
        ui_state.frame_patch(fit_world(lay.bounds), FIT_MAX_ZOOM);
        ui_state.fitted = true;
    } else if canvas != ui_state.canvas {
        // Drawer opened or window resized: keep what the user is working on reachable.
        ui_state.canvas = canvas;
        if ui_state.auto_fit {
            ui_state.frame_patch(fit_world(lay.bounds), FIT_MAX_ZOOM);
        }
        if let Some(t) = worked_on(editor, ui_state, &lay) {
            let t = ui_state.xf().r(t);
            ui_state.keep_visible(t);
        }
    }
    if let Some((leaf, param)) = ui_state.inspected.clone() {
        if (ui_state.inspected != ui_state.last_inspected || ui_state.reveal == Some(leaf))
            && lay.get(leaf).is_none()
            && authored_control_geo(editor.state(), ui_state, &lay, leaf, &param).is_none()
        {
            if let Some((&owner, _)) = editor
                .state()
                .composites
                .iter()
                .find(|(_, c)| c.members.contains(&leaf))
            {
                ui_state.enter_composite(editor.state(), owner);
                ui_state.inspected = Some((leaf, param));
            }
        }
    }
    let lay = composite_layout(editor.state(), ui_state);
    // Inspecting a control that is off the face (route selected, drawer) reveals it.
    if ui_state.inspected != ui_state.last_inspected {
        ui_state.last_inspected = ui_state.inspected.clone();
        if let Some((id, p)) = &ui_state.inspected {
            if authored_control_geo(editor.state(), ui_state, &lay, *id, p).is_none() {
                if let Some(h) = lay
                    .get(*id)
                    .and_then(|m| m.hidden.iter().find(|h| h.name == p))
                {
                    ui_state.expanded.clear();
                    ui_state.expanded.insert(*id);
                    ui_state.flash = Some((*id, h.name, now));
                    // Focused controls do not pan the outer rack.
                }
            }
        }
    }
    let lay = composite_layout(editor.state(), ui_state);
    if let Some(id) = ui_state
        .reveal
        .take()
        .filter(|_| ui_state.expanded.is_empty() && ui_state.panels.fallback.is_none())
    {
        if let Some(m) = lay.get(id) {
            let t = ui_state.xf().r(m.full());
            ui_state.keep_visible(t);
        }
    }

    // Newly inspected knob, or a route added to it: once the pointer is up, pan its source lanes
    // fully into view so no dot hides under the drawer or the canvas edge.
    if !ui.input(|i| i.pointer.any_down())
        && ui_state.expanded.is_empty()
        && ui_state.panels.fallback.is_none()
    {
        match inspected_extent(editor, ui_state, &lay) {
            Some((t, key)) if ui_state.lanes_shown.as_ref() != Some(&key) => {
                let t = ui_state.xf().r(t);
                ui_state.keep_visible(t);
                ui_state.lanes_shown = Some(key);
            }
            Some(_) => {}
            None => ui_state.lanes_shown = None,
        }
    }

    let bg = ui.interact(canvas, Id::new("kabl-canvas-bg"), Sense::click_and_drag());
    if bg.dragged()
        && ui_state.port_drag.is_none()
        && ui_state.moving.is_none()
        && ui_state.drag.is_none()
        && ui_state.expanded.is_empty()
        && ui_state.panels.fallback.is_none()
        && ui_state.choose.is_none()
        && ui_state.panels.page.is_none()
    {
        ui_state.pan_by(bg.drag_delta());
    }
    if bg.clicked()
        && ui_state.moving.is_none()
        && ui_state.expanded.is_empty()
        && ui_state.panels.fallback.is_none()
        && ui_state.choose.is_none()
        && ui_state.panels.page.is_none()
    {
        ui_state.selected_module = None;
        ui_state.selected_composite = None;
        // Clicking empty rack ends knob inspection (and its source lanes).
        ui_state.inspected = None;
        ui_state.selected_route = None;
    }
    let xf = ui_state.xf();
    let painter = ui.painter_at(canvas);
    // Empty rows continue below the patch to the bottom of the window, like a rack with free slots.
    let mut rows = lay.rows.max(1);
    while rows < 24 && xf.p(pos2(0.0, rack::row_y(rows - 1) + PANEL_H + 8.0)).y < canvas.bottom() {
        rows += 1;
    }
    draw_rails(&painter, th, xf, canvas, rows);
    if editor.state().modules.is_empty() {
        empty_rack(ui_state, ui, canvas);
    }

    let focused_at_frame_start = !ui_state.expanded.is_empty();
    let lifted_at_frame_start = ui_state.moving.is_some();
    let mut drawn = Drawn::default();
    ui_state.deferred.clear();
    ui_state.text_rects.clear();
    ui_state.body_rects.clear();
    ui_state.cable_spans.clear();
    ui_state.face_audit.clear();
    let open = ui_state.expanded_composites.clone();
    draw_composites(editor, ui_state, ui, xf, &mut drawn, &open, false);
    for m in &lay.mods {
        if ui_state
            .moving
            .as_ref()
            .is_some_and(|v| v.item == rack_editor::Item::Module(m.id) && !v.cancelled)
        {
            rack_editor::body(ui_state, ui, rack_editor::Item::Module(m.id), m.face, xf);
            painter.rect_filled(xf.r(m.face), 3., th.panel.linear_multiply(0.20));
            continue;
        }
        if ui_state.expanded.contains(&m.id) {
            let pt = theme::panel_theme(&ui_state.style, m.info.kind);
            kit::face::surface(
                &painter,
                &ui_state.style,
                xf.r(m.face),
                pt.panel,
                pt.panel_edge,
                xf.zoom,
            );
            text(
                &painter,
                xf.p(m.face.left_top() + vec2(12., 24.)),
                egui::Align2::LEFT_CENTER,
                m.info.name,
                12. * xf.zoom,
                th.ink,
                false,
            );
        } else {
            draw_module(editor, ui_state, ui, &painter, th, xf, m, now, &mut drawn);
        }
    }
    draw_composites(editor, ui_state, ui, xf, &mut drawn, &open, true);
    // Floating areas' visible screen rects, for drop targeting.
    let floats: Vec<(ModuleId, Rect)> = lay
        .mods
        .iter()
        .filter(|m| m.overlay)
        .filter_map(|m| Some((m.id, xf.r(m.adv?).intersect(canvas))))
        .collect();

    let modules_end = ui
        .ctx()
        .graphics(|g| g.get(painter.layer_id()).map_or(0, |l| l.next_idx().0));
    // Ropes paint above all module content (trays, plates, titles, knobs), cut by nothing but
    // the rack viewport; only the drawer, toolbar and status bar sit over them. Plugs go on top.
    let next_idx = |ui: &egui::Ui| {
        ui.ctx()
            .graphics(|g| g.get(painter.layer_id()).map_or(0, |l| l.next_idx().0))
    };
    let cables_start = next_idx(ui);
    let plugs = draw_cables(editor, ui_state, ui, &painter, th, xf, &lay, &drawn, None);
    if !ui_state.text_rects.is_empty() || !ui_state.body_rects.is_empty() {
        dim_cables(
            ui_state,
            ui,
            painter.layer_id(),
            cables_start..next_idx(ui),
            painter.clip_rect(),
        );
    }
    if let Some((world, max_zoom)) = ui_state.pending_fit.take() {
        // The cables are known now: fit them too; the next frame draws the result.
        ui_state.refit_with_cables(world, max_zoom);
        ui.ctx().request_repaint();
    }
    painter.extend(plugs);
    ui_state.cable_audit = (painter.clip_rect(), modules_end, cables_start, next_idx(ui));
    painter.extend(std::mem::take(&mut ui_state.deferred));
    // Hidden modulated controls: the lead docks on the `+N` button, which says so.
    for m in &lay.mods {
        let Some(t) = m.toggle else { continue };
        let routed = hidden_routes(editor, m);
        if routed.is_empty() {
            continue;
        }
        let r = xf.r(t);
        painter.rect_stroke(
            r.expand(3.0 * xf.zoom),
            CornerRadius::same(6),
            Stroke::new(2.5 * xf.zoom, th.cv),
            egui::StrokeKind::Outside,
        );
        if ui_state.cable_view == CableView::Hidden {
            routing::defer_badge(
                ui_state,
                &painter,
                pos2(r.center().x, r.bottom() + 12.0 * xf.zoom),
                &format!("{} hidden", routed.len()),
                th.cv,
                xf.zoom,
            );
            painter.extend(std::mem::take(&mut ui_state.deferred));
        }
    }

    if let Some(mv) = &ui_state.moving {
        let plan = rack_editor::drop_plan(&lay, mv.item, pos2(mv.live.x, mv.live.y), mv.width);
        if let Some((_, r)) = plan.iter().find(|(i, _)| *i == mv.item) {
            let screen = xf.r(*r);
            ui_state.record("rack:drop-preview".into(), screen);
            painter.rect_filled(screen, 3., th.sel.gamma_multiply(0.15));
            painter.rect_stroke(
                screen,
                3.,
                Stroke::new(2., th.sel),
                egui::StrokeKind::Inside,
            );
        }
        let next = Rect::from_min_size(
            pos2(rack::RACK_X, rack::row_y(lay.rows)),
            vec2(600., PANEL_H),
        );
        painter.rect_stroke(
            xf.r(next),
            3.,
            Stroke::new(1., th.rail_hi),
            egui::StrokeKind::Inside,
        );
        text(
            &painter,
            xf.p(next.left_top() + vec2(12., 22.)),
            egui::Align2::LEFT_TOP,
            "Drop into next row · drag near edge to scroll",
            12. * xf.zoom,
            th.ctext,
            false,
        );
    }

    if let Some(mv) = ui_state.moving.as_ref().filter(|_| lifted_at_frame_start) {
        let item = mv.item;
        let live = pos2(mv.live.x, mv.live.y);
        let cancelled = mv.cancelled;
        if !cancelled {
            egui::Area::new(Id::new("lifted-rack-item"))
                .order(egui::Order::Foreground)
                .fade_in(false)
                .fixed_pos(xf.p(live))
                .constrain(false)
                .sense(Sense::hover())
                .show(ui.ctx(), |overlay| {
                    overlay.disable();
                    overlay.set_opacity(0.88);
                    let rect = Rect::from_min_size(
                        xf.p(live),
                        vec2(mv_width(item, &lay), PANEL_H) * xf.zoom,
                    );
                    overlay.painter().rect_filled(
                        rect.translate(vec2(6., 8.)),
                        4.,
                        Color32::from_black_alpha(80),
                    );
                    match item {
                        rack_editor::Item::Module(id) => {
                            if let Some(m) = lay.get(id) {
                                let mut copy = m.clone();
                                copy.translate(live - copy.face.min);
                                draw_module(
                                    editor,
                                    ui_state,
                                    overlay,
                                    &overlay.painter().clone(),
                                    th,
                                    xf,
                                    &copy,
                                    now,
                                    &mut Drawn::default(),
                                );
                            }
                        }
                        rack_editor::Item::Composite(id) => {
                            let c = editor.state().composites[&id].clone();
                            let face = Rect::from_min_size(
                                live,
                                vec2(
                                    c.panel.as_ref().map_or(240., |p| p.shown_width(false)),
                                    PANEL_H,
                                ),
                            );
                            if c.panel.is_some() {
                                draw_authored_face(
                                    editor,
                                    ui_state,
                                    overlay,
                                    xf,
                                    &mut Drawn::default(),
                                    id,
                                    &c,
                                    face,
                                );
                            } else {
                                draw_default_face(
                                    editor,
                                    ui_state,
                                    overlay,
                                    &mut Drawn::default(),
                                    id,
                                    &c,
                                    &editor.state().clone(),
                                    xf.r(face),
                                );
                            }
                        }
                    }
                });
        }
    }
    if focused_at_frame_start {
        rack_editor::more(editor, ui_state, ui, &lay, &mut drawn);
    }

    explain::mark_target(
        ui_state,
        &painter,
        th,
        xf.zoom,
        &lay,
        |r| xf.r(r),
        |id, port| {
            drawn
                .ports
                .get(&(id, PortDirection::Input, port.to_string()))
                .copied()
        },
    );
    if let Some((from, at)) = drawn.drop_at.take() {
        drop_cable(editor, ui_state, from, at, &floats);
    }
    draw_port_drag(editor, ui_state, ui, th, &drawn, &floats);
    // Inspection starts mid-frame; the next frame pans its lanes into view.
    if inspected_extent(editor, ui_state, &lay).map(|(_, k)| k) != ui_state.lanes_shown {
        ui.ctx().request_repaint();
    }
    if ui_state.flash.is_some_and(|(_, _, t)| now - t < 1.6) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }
    // Children and menus consume first; only an uncovered rack receives the remainder.
    // Wheel pans, Ctrl+wheel / pinch zooms about the pointer.
    let pointer = ui.input(|i| i.pointer.hover_pos());
    if let Some(p) = pointer.filter(|p| {
        canvas.contains(*p)
            && ui.rect_contains_pointer(canvas)
            && !wheel::claimed(ui.ctx())
            && ui_state.expanded.is_empty()
            && ui_state.panels.fallback.is_none()
            && ui_state.panels.page.is_none()
            && ui_state.choose.is_none()
            && ui_state.moving.is_none()
    }) {
        let (scroll, zd) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
        if zd != 1.0 {
            ui_state.zoom_about(ui_state.zoom_target() * zd, p);
            ui.ctx().request_repaint();
        } else if scroll != EguiVec2::ZERO {
            ui_state.pan_by(scroll);
            ui.input_mut(|i| i.smooth_scroll_delta = EguiVec2::ZERO);
            ui.ctx().request_repaint();
        }
    }
}

fn mv_width(item: rack_editor::Item, lay: &Layout) -> f32 {
    match item {
        rack_editor::Item::Module(id) => lay.get(id).map_or(180., |m| m.face.width()),
        rack_editor::Item::Composite(id) => lay.faces.get(&id).map_or(240., |r| r.width()),
    }
}

fn draw_rails(p: &egui::Painter, th: &Theme, xf: Xf, canvas: Rect, rows: usize) {
    for row in 0..rows {
        let y = rack::row_y(row);
        for ry in [y - 8.0, y + PANEL_H] {
            let r = Rect::from_min_max(
                pos2(canvas.left(), xf.p(pos2(0.0, ry)).y),
                pos2(canvas.right(), xf.p(pos2(0.0, ry + 8.0)).y),
            );
            p.rect_filled(r, CornerRadius::ZERO, th.rail);
            p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, th.rail_hi));
            let step = rack::UNIT * xf.zoom;
            let mut x = canvas.left() + (xf.origin.x - canvas.left()).rem_euclid(step);
            while x < canvas.right() {
                p.circle_filled(pos2(x, r.center().y), 2.0 * xf.zoom, th.hole);
                x += step;
            }
        }
    }
}

/// Routes into params of `m` that currently have no visible control.
fn hidden_routes(editor: &PatchEditor, m: &Placed) -> Vec<(CableId, &'static str)> {
    m.hidden
        .iter()
        .flat_map(|p| {
            routing::routes_into(editor.state(), m.id, p.name)
                .into_iter()
                .map(|r| (r.cable, p.name))
        })
        .collect()
}

fn text(
    p: &egui::Painter,
    pos: Pos2,
    align: egui::Align2,
    s: &str,
    size: f32,
    col: Color32,
    mono: bool,
) -> Rect {
    let f = if mono {
        egui::FontId::monospace(size)
    } else {
        egui::FontId::proportional(size)
    };
    p.text(pos, align, s, f, col)
}

/// Paints one module face and notes where its text sits, so cables can dim over it.
#[allow(clippy::too_many_arguments)]
fn draw_module(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    th: &Theme,
    xf: Xf,
    m: &Placed,
    now: f64,
    drawn: &mut Drawn,
) {
    let layer = painter.layer_id();
    let start = shape_idx(ui, layer);
    draw_module_shapes(editor, ui_state, ui, painter, th, xf, m, now, drawn);
    // A lifted module (Foreground layer) paints above the cables, which never cross its text.
    let dim = m.skin.is_none() && ui.layer_id().order != egui::Order::Foreground;
    let body = dim.then(|| xf.r(m.face));
    note_face(ui_state, ui, layer, format!("module:{}", m.id), start, body);
}

/// How far outside the canvas a text or card rect can still change a stroke inside it: a
/// stroke dims by the rects within `FEATHER` of its centre line, and it paints less than its own
/// width to the side of that line. The widest is the classic glow, 2.6 times a cable of width 12
/// (the most a theme may set) at `MAX_ZOOM`.
const DIM_MARGIN: f32 = label_dim::FEATHER + 2.6 * 12.0 * MAX_ZOOM;

/// Dims the cable shapes painted in `range` on `layer` (label_dim): each cable over face text and
/// over the cards it crosses; over a card it plugs into, only over the text, so its ends stay
/// whole. Shapes that belong to no cable dim over text only. What lies outside `canvas` is not
/// painted, so shapes there stay as they are.
fn dim_cables(
    ui_state: &UiState,
    ui: &egui::Ui,
    layer: egui::LayerId,
    range: std::ops::Range<usize>,
    canvas: Rect,
) {
    let seen = canvas.expand(DIM_MARGIN);
    let visible = |rects: &[Rect]| -> Vec<Rect> {
        rects
            .iter()
            .copied()
            .filter(|r| r.intersects(seen))
            .collect()
    };
    let (all_texts, all_bodies) = (&ui_state.text_rects, &ui_state.body_rects);
    let (texts, bodies) = (visible(all_texts), visible(all_bodies));
    let rects_for = |texts: &[Rect], bodies: &[Rect], ends: Option<&[Pos2; 2]>| -> Vec<Rect> {
        let crossed = bodies
            .iter()
            .filter(|r| ends.is_some_and(|ends| !ends.iter().any(|e| r.contains(*e))));
        texts.iter().chain(crossed).copied().collect()
    };
    let dim = |shape: &mut egui::Shape, ends: Option<&[Pos2; 2]>, near: &[Rect]| {
        if !shape.visual_bounding_rect().intersects(seen) {
            return;
        }
        // A glow's colour runs between vertices a whole cable segment apart, so a rect beyond the
        // margin can still show inside the canvas: a mesh keeps every rect.
        if matches!(shape, egui::Shape::Mesh(_)) {
            let all = rects_for(all_texts, all_bodies, ends);
            label_dim::dim(std::slice::from_mut(shape), &all);
        } else {
            label_dim::dim(std::slice::from_mut(shape), near);
        }
    };
    let mut done = vec![false; range.len()];
    ui.ctx().graphics_mut(|g| {
        let list = g.entry(layer);
        for (span, ends) in &ui_state.cable_spans {
            let rects = rects_for(&texts, &bodies, Some(ends));
            for i in span.clone() {
                let Some(k) = i.checked_sub(range.start).filter(|k| *k < done.len()) else {
                    continue;
                };
                done[k] = true;
                list.mutate_shape(egui::layers::ShapeIdx(i), |cs| {
                    dim(&mut cs.shape, Some(ends), &rects);
                });
            }
        }
        for (k, i) in range.clone().enumerate() {
            if !done[k] {
                list.mutate_shape(egui::layers::ShapeIdx(i), |cs| {
                    dim(&mut cs.shape, None, &texts);
                });
            }
        }
    });
}

/// The rack layer's index of the next shape painted on `layer`.
fn shape_idx(ui: &egui::Ui, layer: egui::LayerId) -> usize {
    ui.ctx()
        .graphics(|g| g.get(layer).map_or(0, |l| l.next_idx().0))
}

/// Records the shapes a module or card face painted from `start` on (`face_audit`) and, with
/// `body` (the face's screen rect), where the face and its text sit so cables dim over them
/// (label_dim).
fn note_face(
    ui_state: &mut UiState,
    ui: &egui::Ui,
    layer: egui::LayerId,
    key: String,
    start: usize,
    body: Option<Rect>,
) {
    let end = shape_idx(ui, layer);
    ui_state.face_audit.push((key, start..end));
    let Some(body) = body else {
        return;
    };
    ui_state.body_rects.push(body);
    let rects = ui.ctx().graphics(|g| {
        let Some(list) = g.get(layer) else {
            return Vec::new();
        };
        list.all_entries()
            .skip(start)
            .filter_map(|cs| match &cs.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.rect.translate(t.pos.to_vec2())),
                _ => None,
            })
            .filter(|r| r.is_positive())
            .collect::<Vec<Rect>>()
    });
    ui_state.text_rects.extend(rects);
}

/// A hand on the line of Shape `id`, drawn in `line`: from the press until the button is up,
/// wherever the pointer goes meanwhile, or until the line is drawn elsewhere. A click still
/// selects the module.
fn hold_line(
    ui_state: &mut UiState,
    ui: &egui::Ui,
    canvas: Rect,
    id: ModuleId,
    line: Rect,
) -> egui::Response {
    let hit = ui.interact(line, Id::new(("shape-line", id)), Sense::click_and_drag());
    ui_state.record(format!("shape-line:{id}"), line);
    if hit.clicked() || hit.drag_started() {
        ui_state.selected_module = Some(id);
        ui_state.selected_composite = None;
    }
    let (pointer, pressed, down) = ui.input(|i| {
        let p = &i.pointer;
        let down = p.primary_down() && !p.primary_released();
        (p.interact_pos(), p.primary_pressed(), down)
    });
    let pressed = pressed && hit.is_pointer_button_down_on();
    if pressed {
        ui_state.pushed_line = line;
    }
    // Not egui's "down on": it forgets the press when the pointer leaves the window.
    let held = ui_state
        .push
        .filter(|&(module, _)| module == id && down)
        .map(|(_, at)| at);
    let moved = (line.min - ui_state.pushed_line.min).abs().max_elem() > 0.5
        || (line.max - ui_state.pushed_line.max).abs().max_elem() > 0.5;
    if (pressed || held.is_some()) && !moved && canvas.intersects(line) {
        // Outside the window there is no pointer: the hand stays where it was.
        let at = pointer.map(|p| displays::push_at(p, line)).or(held);
        ui_state.pushing = at.map(|at| (id, at));
        ui.ctx().request_repaint_after(HAND_FRAME);
    }
    hit
}

#[allow(clippy::too_many_arguments)]
fn draw_module_shapes(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    th: &Theme,
    xf: Xf,
    m: &Placed,
    now: f64,
    drawn: &mut Drawn,
) {
    let sectional = theme::panel_theme(&ui_state.style, m.info.kind);
    let th = if m.skin.is_none() { &sectional } else { th };
    let z = xf.zoom;
    let rect = xf.r(m.rect);
    let face = xf.r(m.face);
    ui_state.record(format!("module:{}", m.id), face);

    if ui.layer_id().order != egui::Order::Foreground {
        let body = rack_editor::body(ui_state, ui, rack_editor::Item::Module(m.id), m.face, xf);
        {
            let st = ui_state.style.clone();
            kit::context_menu(&body, &st, |ui| module_menu(editor, ui_state, ui, m));
        }
    }
    let skin = m.skin;
    let on_art = skin.is_some_and(|s| ui_state.skin_labels_on_art.unwrap_or(s.labels_on_art));
    let st = ui_state.family_views.get(&ui_state.style, m.info.kind);
    if let Some((tex, tint)) =
        skin.and_then(|s| skin_texture(ui, &mut ui_state.image_cache, m.info.kind, s, th.dark))
    {
        painter.rect_filled(rect, CornerRadius::same(3), th.panel);
        painter.image(
            tex,
            face,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            tint,
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.0, th.panel_edge),
            egui::StrokeKind::Inside,
        );
        kit::face::hardware(painter, &st, rect, z);
    } else {
        kit::face::surface(painter, &st, rect, th.panel, th.panel_edge, z);
        kit::face::family_stripe(painter, &st, rect, m.info.kind, z);
    }
    if m.adv.is_some() && !m.overlay {
        // Engraved divider between the face and the advanced area.
        let x = face.right();
        painter.line_segment(
            [
                pos2(x, rect.top() + 12.0 * z),
                pos2(x, rect.bottom() - 12.0 * z),
            ],
            Stroke::new(1.5, th.panel_edge.lerp_to_gamma(Color32::BLACK, 0.2)),
        );
    }
    let (ink, ink2) = match skin {
        Some(s) if on_art => {
            let c = s.art_ink[usize::from(th.dark)];
            let c = Color32::from_rgb(c[0], c[1], c[2]);
            (c, c)
        }
        _ => (th.ink, th.ink2),
    };
    if skin.is_some() && !on_art {
        let hdr = Rect::from_center_size(
            pos2(face.center().x, face.top() + 33.0 * z),
            vec2(170.0, 38.0) * z,
        );
        painter.rect_filled(hdr, CornerRadius::same(4), th.panel.gamma_multiply(0.96));
    }
    let choice = ui_state.choose.clone();
    let choosing = choice.as_ref().filter(|(id, _)| *id == m.id);
    if !m.info.params.is_empty() {
        let edit = Rect::from_center_size(
            pos2(face.center().x, face.bottom() - 11. * z),
            vec2(64., 16.) * z,
        );
        let r = ui.interact(edit, Id::new(("native-edit-face", m.id)), Sense::click());
        ui_state.record(format!("edit-face:{}", m.id), edit);
        // Printed on hover only; the context menu always has it.
        if let (true, Some(font)) = (
            r.hovered(),
            kit::face::face_font(&st, style::Role::Caption, z),
        ) {
            painter.text(
                edit.center(),
                egui::Align2::CENTER_CENTER,
                "Edit face",
                font,
                ink,
            );
        }
        if r.clicked() {
            ui_state.choose = Some((
                m.id,
                rack::primary_set(&editor.state().modules[&m.id], m.info),
            ));
            ui_state.face_order = None;
            ui_state.expanded.clear();
        }
    }
    let tag = match choosing {
        Some((_, set)) => {
            let n = set.iter().filter(|on| **on).count();
            format!("choose face · {n} on face")
        }
        None if skin.is_some() => "skin".to_string(),
        None if m.info.kind == "seq" => {
            let edit = ui_state.edit_bank_of(editor.state(), m.id);
            let playing = ui_state.seq_banks.get(&m.id).map(|b| b.0);
            if playing.is_some_and(|p| p != edit) {
                format!(
                    "editing {} (not playing)",
                    banks::title(editor.state(), m.id, edit)
                )
            } else {
                banks::title(editor.state(), m.id, edit)
            }
        }
        None if m.info.kind == "lfo" => {
            let sync = editor
                .state()
                .modules
                .get(&m.id)
                .and_then(|s| s.params.get("sync"))
                .map_or(0, |v| v.round() as usize);
            match (sync, ui_state.lfo_status.get(&m.id)) {
                (0, _) => String::new(),
                (s, st) => format!(
                    "{} · {}",
                    kabl_modules::builtins::SYNC_LABELS
                        .get(s)
                        .copied()
                        .unwrap_or("?")
                        .to_lowercase(),
                    match st {
                        Some(LfoSync::Synced) => "synced",
                        Some(LfoSync::Held) => "held",
                        Some(LfoSync::Free) | None => "free rate",
                        Some(LfoSync::Acquiring) => "acquiring",
                    }
                ),
            }
        }
        None => String::new(),
    };
    // What a left-aligned title must not touch: control labels, jacks with labels, displays.
    let mut avoid: Vec<Rect> = m
        .ctls
        .iter()
        .map(|c| {
            let b = c.geo.bounds();
            b.expand2(vec2(4.0, 0.0))
        })
        .chain(
            m.jacks
                .iter()
                .map(|j| Rect::from_center_size(j.c, vec2(48.0, 20.0)).translate(vec2(0.0, -14.0))),
        )
        .collect();
    if let Decor::Keys(r)
    | Decor::Display(r)
    | Decor::Transport(r)
    | Decor::Banks(r)
    | Decor::Operators(r)
    | Decor::Grid(r)
    | Decor::Part(r)
    | Decor::Kit(r)
    | Decor::Cues(r) = m.decor
    {
        avoid.push(r);
    }
    if m.info.kind == KIT_KIND {
        avoid.extend(kit_card::title_line(m));
    }
    let avoid: Vec<Rect> = avoid.into_iter().map(|r| xf.r(r)).collect();
    let ti = kit::face::family_ink(&st, m.info.kind, ink);
    // A part goes by its Sound's name, a slot by its hit's.
    let named = m.info.kind == SOUND_KIND
        || (m.info.kind == SLOT_KIND && editor.state().sounds.contains_key(&m.id));
    let name = if named {
        names::rack_title(editor.state(), m.id)
    } else {
        m.info.name.to_string()
    };
    let title_r = kit::face::title(painter, &st, face, z, &name, &tag, ti, ink2, &avoid);
    if title_r.is_positive() {
        let tip = ui.interact(
            title_r.expand(2.0),
            Id::new(("face-title-tip", m.id)),
            Sense::hover(),
        );
        // The module face as a named group for screen readers.
        tip.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Panel,
                true,
                format!("{} module", m.info.name),
            )
        });
        tip.on_hover_ui(|ui| {
            ui.label(format!(
                "{} · {}",
                names::rack_title(editor.state(), m.id),
                m.info.kind
            ));
        });
    }
    if ui_state.selected_module == Some(m.id) {
        painter.rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(st.slots.face.radius.saturating_add(1)),
            Stroke::new(2.5, th.sel),
            egui::StrokeKind::Outside,
        );
    }
    if skin.is_none() {
        draw_decor(painter, th, xf, m);
        if let Decor::Operators(r) = m.decor {
            fm6::draw(editor, ui_state, ui, painter, xf, m, r);
        }
        let scope = match m.decor {
            Decor::Display(r) => Some(r),
            _ => None,
        };
        if let Some(r) = scope {
            if painter.clip_rect().intersects(face) {
                ui_state.wants.display(m.id, m.info.kind);
                ui_state.wants.feeds(editor.state(), m.id, m.info.kind);
            }
            ui_state.live.master = ui_state.meter.level;
            displays::draw(
                editor.state(),
                &st,
                &ui_state.live,
                now,
                painter,
                xf,
                m.id,
                m.info,
                r,
                th.panel,
            );
            let line = displays::line_rect(xf, r)
                .filter(|_| m.info.kind == "shape")
                .filter(|_| ui.layer_id().order != egui::Order::Foreground);
            if let Some(line) = line {
                let hit = hold_line(ui_state, ui, painter.clip_rect(), m.id, line);
                kit::context_menu(&hit, &st, |ui| module_menu(editor, ui_state, ui, m));
            }
            if m.info.kind == "osc.wt" && z >= 0.45 {
                // A chip in the display's corner opens the table editor.
                let d = xf.r(r);
                let chip = Rect::from_min_size(
                    pos2(d.right() - 30. * z - 3., d.top() + 3.),
                    vec2(30., 13.) * z,
                );
                let hit = ui.interact(chip, Id::new(("wt-edit-table", m.id)), Sense::click());
                ui_state.record(format!("edit-table:{}", m.id), chip);
                ui_state.record(format!("wt-display:{}", m.id), d);
                let (back, ink) = (st.roles.disp_bg, st.roles.disp_text);
                painter.rect_filled(
                    chip,
                    3.,
                    style::alpha(back, if hit.hovered() { 255 } else { 190 }),
                );
                painter.rect_stroke(
                    chip,
                    3.,
                    Stroke::new(1., kit::face::trace_color(&st)),
                    egui::StrokeKind::Inside,
                );
                if let Some(font) = kit::face::face_font(&st, style::Role::Caption, z) {
                    painter.text(
                        chip.center(),
                        egui::Align2::CENTER_CENTER,
                        "Edit",
                        font,
                        ink,
                    );
                }
                if hit.clicked() {
                    tables::open(editor, ui_state, m.id);
                }
            }
        }
    }
    if let Decor::Keys(r) = m.decor {
        // The voice settings this MIDI In gives the chain it drives, including the ones off
        // the face, so it is plain whose settings they are.
        let (voice, midi) = midi_in_summary(editor.state(), m);
        for (line, dy) in [(voice, 9.0), (midi, 20.0)] {
            text(
                painter,
                xf.p(pos2(r.center().x, r.bottom() + dy)),
                egui::Align2::CENTER_CENTER,
                &line,
                10.5 * z,
                ink2,
                true,
            );
        }
    }
    if let Decor::Transport(r) = m.decor {
        draw_transport(ui_state, ui, painter, th, xf, "", m.id, r);
    }
    if let Decor::Cues(r) = m.decor {
        draw_cues(editor, ui_state, ui, painter, xf, "", m.id, r, now);
    }
    if let Decor::Grid(r) = m.decor {
        drum_grid::draw(editor, ui_state, ui, painter, th, xf, m.id, r);
    }
    part_card::draw(editor, ui_state, ui, painter, th, xf, m);
    kit_card::draw(editor, ui_state, ui, painter, th, xf, m);
    if let Decor::Banks(r) = m.decor {
        draw_banks(editor, ui_state, ui, painter, xf, "", m.id, r, now, drawn);
    }
    if let Decor::Display(r) = m.decor {
        let sync = editor
            .state()
            .modules
            .get(&m.id)
            .and_then(|s| s.params.get("sync"))
            .and_then(|v| routing::step_labels("delay", "sync")?.get(v.round() as usize))
            .copied();
        draw_sparse_labels(ui_state, painter, th, xf, m, r, ink2, sync);
    }
    if m.info.kind == "seq" {
        draw_seq_steps(editor, ui_state, painter, xf, m, ink, ink2);
    }
    if skin.is_some() {
        if let Some(p) = m.plate {
            painter.rect_filled(xf.r(p), CornerRadius::same(6), th.plate);
        }
    } else if let Some(t) = m.tray {
        kit::parts::tray(painter, &st, xf.r(t), m.plate.map(|p| xf.r(p)), z);
    } else if let Some(p) = m.plate {
        let r = xf.r(p);
        painter.line_segment(
            [r.left_top(), r.right_top()],
            Stroke::new(0.8, th.panel_edge),
        );
    }

    let look = Look {
        z,
        ink,
        ink2,
        slot: 76.0,
    };
    let plates = skin.is_some() && !on_art;
    for c in m.ctls.iter().filter(|c| c.primary || !m.overlay) {
        draw_control(
            editor, ui_state, ui, painter, th, xf, m, c, look, plates, now, drawn,
        );
    }
    for m in std::iter::once(m).chain(&m.slots) {
        draw_jacks(editor, ui_state, ui, painter, th, xf, m, on_art, drawn);
    }

    if let Some(t) = m.toggle {
        let r = xf.r(t);
        let expanded = m.adv.is_some();
        let label = if expanded {
            "Less".to_string()
        } else {
            format!("+{}", m.hidden.len())
        };
        ui_state.record(format!("toggle:{}", m.id), r);
        let resp = ui.interact(r, Id::new(("kabl-toggle", m.id)), Sense::click());
        // The overview tier of a compact-text style draws no face text, so no chip either.
        let chip = !kit::face::overview(&ui_state.style, z)
            && (!kit::face::compact_tier(&ui_state.style, z) || title_r.max.x + 1.5 <= r.min.x);
        if chip {
            // G4 mockup: outlined pill (face edge, accent on hover), mono 11 `text2`.
            let roles = &ui_state.style.roles;
            let edge = face_edge(&ui_state.style);
            painter.rect_stroke(
                r,
                CornerRadius::same((r.height() / 2.0) as u8),
                Stroke::new(1.0, if resp.hovered() { roles.accent } else { edge }),
                egui::StrokeKind::Inside,
            );
            text(
                painter,
                r.center(),
                egui::Align2::CENTER_CENTER,
                &label,
                11.0 * z,
                roles.text2,
                true,
            );
        }
        let routed = hidden_routes(editor, m);
        for (cable, _) in &routed {
            drawn.plugs.push((*cable, r.center()));
        }
        let resp = if routed.is_empty() {
            resp.on_hover_text(if expanded {
                "Hide advanced controls"
            } else {
                "More controls · focused view"
            })
        } else {
            let lines: Vec<String> = routed
                .iter()
                .map(|(cable, p)| {
                    let src = match editor.state().cables.get(cable).map(|c| &c.from) {
                        Some(PortRef::Module { id, port }) => {
                            routing::source_label(editor.state(), *id, port)
                        }
                        _ => "?".into(),
                    };
                    let label = m
                        .info
                        .params
                        .iter()
                        .find(|q| q.name == *p)
                        .map_or(p.to_string(), routing::target_label);
                    format!("Modulated, off the face: {src} > {label}")
                })
                .collect();
            resp.on_hover_text(lines.join("\n"))
        };
        if resp.clicked() {
            if expanded {
                ui_state.expanded.remove(&m.id);
            } else {
                ui_state.expanded.clear();
                ui_state.expanded.insert(m.id);
                if let Some((_, p)) = routed.first() {
                    ui_state.flash = Some((m.id, p, now));
                }
            }
        }
    }
    if let Some(d) = m.done {
        let r = xf.r(d);
        ui_state.record(format!("done:{}", m.id), r);
        let resp = ui.interact(r, Id::new(("kabl-done", m.id)), Sense::click());
        painter.rect_filled(r, CornerRadius::same(4), th.sel);
        text(
            painter,
            r.center(),
            egui::Align2::CENTER_CENTER,
            "Done",
            12.0 * z,
            th.sel_ink,
            false,
        );
        if resp.clicked() {
            if let Some((id, set)) = ui_state.choose.take() {
                editor.set_primary(id, &set);
            }
        }
    }
}

/// A G4 menu row: optional leading icon and the label in `tone`. Recorded as `menu:<key>`.
fn menu_row(
    ui: &mut egui::Ui,
    ui_state: &mut UiState,
    key: &str,
    ic: Option<kit::Ic>,
    label: &str,
    tone: kit::Tone,
) -> egui::Response {
    let st = ui_state.style.clone();
    let r = kit::menu_item_tone(ui, &st, label, false, tone, true);
    let ink = kit::tone(&st, tone);
    if let Some(ic) = ic {
        kit::icon(
            ui.painter(),
            ic,
            pos2(r.rect.left() + st.sp(3), r.rect.center().y),
            st.metrics.icon,
            ink,
        );
    }
    ui_state.record(format!("menu:{key}"), r.rect);
    r
}

/// A menu's Remove row (danger tone, "Del" hint): true on a click, or on Delete while the
/// menu is open.
fn remove_row(ui: &mut egui::Ui, ui_state: &mut UiState, key: &str, label: &str) -> bool {
    ui_state.remove_row = true;
    let st = ui_state.style.clone();
    let r = menu_row(
        ui,
        ui_state,
        key,
        Some(kit::Ic::Trash),
        label,
        kit::Tone::Bad,
    );
    ui.painter().text(
        pos2(r.rect.right() - st.sp(3), r.rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "Del",
        st.font(style::Role::Value),
        st.roles.text2,
    );
    // Not while a field has focus: there Delete edits text.
    r.clicked()
        || (ui.input(|i| i.key_pressed(egui::Key::Delete)) && ui.memory(|m| m.focused().is_none()))
}

/// The module's context menu (G4 `menu-module`): header, Explain, Inspect output ▸, More
/// controls…, Edit face…, Reset face, the Perform and MIDI submenus, Remove module.
fn module_menu(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui, m: &Placed) {
    let st = ui_state.style.clone();
    let st = &*st;
    kit::label(
        ui,
        st,
        style::Role::Label,
        kit::Tone::Text2,
        names::rack_title(editor.state(), m.id),
    );
    if m.info.kind == kabl_core::sound_ref::SOUND_KIND
        && part_card::part_menu(editor, ui_state, ui, m.id)
    {
        kit::menu_rule(ui, st);
    }
    if menu_row(
        ui,
        ui_state,
        "explain",
        Some(kit::Ic::Info),
        "Explain this module",
        kit::Tone::Text,
    )
    .clicked()
    {
        explain::open(ui_state, explain::Subject::Module(m.id), None);
        ui_state.selected_module = Some(m.id);
        ui.close();
    }
    let outputs: Vec<&str> = m
        .info
        .ports
        .iter()
        .filter(|p| p.direction == PortDirection::Output)
        .map(|p| p.name)
        .collect();
    if !outputs.is_empty() {
        let r = kit::submenu(ui, st, "Inspect output", |ui| {
            for port in &outputs {
                if menu_row(
                    ui,
                    ui_state,
                    &format!("inspect:{port}"),
                    Some(kit::Ic::Plug),
                    port,
                    kit::Tone::Text,
                )
                .clicked()
                {
                    ui_state.selected_module = Some(m.id);
                    ui_state.drawer_open = true;
                    let now = ui.input(|i| i.time);
                    ui_state.inspect.select(
                        inspect::Sel {
                            id: m.id,
                            port: port.to_string(),
                        },
                        now,
                    );
                    ui.close();
                }
            }
        });
        kit::icon(
            ui.painter(),
            kit::Ic::Target,
            pos2(r.rect.left() + st.sp(3), r.rect.center().y),
            st.metrics.icon,
            st.roles.text,
        );
        ui_state.record("menu:inspect".into(), r.rect);
    }
    kit::menu_rule(ui, st);
    if m.toggle.is_some()
        && menu_row(
            ui,
            ui_state,
            "expand",
            Some(kit::Ic::Panel),
            "More controls…",
            kit::Tone::Text,
        )
        .clicked()
    {
        ui_state.expanded.clear();
        ui_state.expanded.insert(m.id);
        ui_state.more_tab = 0;
        ui.close();
    }
    if !m.info.params.is_empty() {
        if menu_row(ui, ui_state, "choose", None, "Edit face…", kit::Tone::Text).clicked() {
            let set = editor
                .state()
                .modules
                .get(&m.id)
                .map(|s| rack::primary_set(s, m.info))
                .unwrap_or_default();
            ui_state.choose = Some((m.id, set));
            ui_state.expanded.clear();
            ui_state.expanded.insert(m.id);
            ui_state.more_tab = 1;
            ui.close();
        }
        if menu_row(
            ui,
            ui_state,
            "reset-face",
            None,
            "Reset face to default",
            kit::Tone::Text,
        )
        .clicked()
        {
            let changes: Vec<_> = editor.state().modules[&m.id]
                .params
                .keys()
                .filter(|k| k.starts_with(rack::FACE_PREFIX) && *k != planes::PICTURE_SIDE)
                .map(|k| (m.id, k.clone(), None))
                .collect();
            editor.set_presentation(&changes);
            ui.close();
        }
    }
    kit::menu_rule(ui, st);
    perform::module_menu(editor, ui_state, ui, m.id, m.info);
    kit::menu_rule(ui, st);
    if remove_row(ui, ui_state, "remove", "Remove module") {
        editor.remove_module(m.id);
        ui.close();
    }
}

/// Run/Stop and Restart. The label follows the audio thread's report, not the click. `prefix`
/// keeps hit keys and egui IDs apart where a composite face shows the same clock.
#[allow(clippy::too_many_arguments)]
fn draw_transport(
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    th: &Theme,
    xf: Xf,
    prefix: &str,
    id: ModuleId,
    r: Rect,
) {
    let running = ui_state.clock_running.get(&id).copied().unwrap_or(true);
    let half = (r.width() - 8.0) / 2.0;
    let buttons = [
        (
            "run",
            if ui_state.host_clock {
                "Host"
            } else if running {
                "Stop"
            } else {
                "Run"
            },
            0.0,
        ),
        (
            "restart",
            if ui_state.host_clock {
                "Synced"
            } else {
                "Restart"
            },
            half + 8.0,
        ),
    ];
    for (key, label, dx) in buttons {
        let b = xf.r(Rect::from_min_size(
            r.min + vec2(dx, 0.0),
            vec2(half, r.height()),
        ));
        ui_state.record(format!("{prefix}{key}:{id}"), b);
        let resp = ui.interact(
            b,
            Id::new(("kabl-transport", prefix, key, id)),
            if ui_state.host_clock {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        let lit = key == "run" && running;
        painter.rect_filled(
            b,
            CornerRadius::same(4),
            if th.dark { th.btn } else { th.plate },
        );
        if lit {
            painter.circle_filled(
                b.left_center() + vec2(10.0 * xf.zoom, 0.0),
                3.5 * xf.zoom,
                th.gate,
            );
        }
        painter.rect_stroke(
            b,
            CornerRadius::same(4),
            Stroke::new(
                1.0,
                if resp.hovered() {
                    th.sel
                } else {
                    th.panel_edge
                },
            ),
            egui::StrokeKind::Inside,
        );
        text(
            painter,
            b.center() + vec2(if lit { 5.0 * xf.zoom } else { 0.0 }, 0.0),
            egui::Align2::CENTER_CENTER,
            label,
            12.0 * xf.zoom,
            th.plate_ink,
            false,
        );
        let resp = resp.on_hover_text(if ui_state.host_clock {
            "Host clock: use REAPER transport or switch to Free"
        } else {
            match key {
                "run" if running => "Stop the clock: gates go low, envelopes release",
                "run" => "Start the clock on the next step",
                _ if running => "Restart every pattern on step 1 now (sends a pulse on reset)",
                _ => "Start on step 1 when the clock runs again",
            }
        });
        if resp.clicked() && !ui_state.host_clock {
            let t = match key {
                "run" if running => Transport::Stop,
                "run" => Transport::Run,
                _ => Transport::Restart,
            };
            ui_state.transport.push((id, t));
        }
    }
}

/// Sequencer header groups, measured from the G4 mockup (`g4-surfaces.html`, seq face): each
/// group is a mono 10 caption, 6 px, then an 84 x 18 pill track of four 21 px options; 14 px
/// between groups. Three groups: EDIT, PLAY and PAGE.
const BANK_CAP_W: f32 = 24.0;
const BANK_SEG_W: f32 = 84.0;
const BANK_GROUP_W: f32 = BANK_CAP_W + 6.0 + BANK_SEG_W;
const BANK_GROUP_GAP: f32 = 14.0;
/// Width of the sequencer header row (`rack::timing` places it).
pub(crate) const BANKS_W: f32 = 3.0 * BANK_GROUP_W + 2.0 * BANK_GROUP_GAP;

/// The sequencer's header row. EDIT picks the bank the face shows (view only); PLAY launches a
/// bank with the sequencer's own timing and clock (runtime); the playing bank is lit, a queued
/// one blinks, and Cancel drops the queued launch. Right-click an EDIT option for bank edits.
/// PAGE shows steps 1-8, 9-16, 17-24 or 25-32 (view only). `prefix` as for `draw_transport`.
#[allow(clippy::too_many_arguments)]
fn draw_banks(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    xf: Xf,
    prefix: &str,
    id: ModuleId,
    r: Rect,
    now: f64,
    drawn: &mut Drawn,
) {
    let z = xf.zoom;
    let roles = ui_state.style.roles.clone();
    let track = seg_track(&ui_state.style);
    let edit = ui_state.edit_bank_of(editor.state(), id);
    let (playing, queued) = ui_state
        .seq_banks
        .get(&id)
        .copied()
        .unwrap_or((banks::startup(editor.state(), id), None));
    let sw = BANK_SEG_W / seq::BANKS as f32;
    // One group: caption, track, and the option rects in screen space.
    let group = |gx: f32, cap: &str| -> Vec<Rect> {
        text(
            painter,
            xf.p(pos2(gx, r.center().y)),
            egui::Align2::LEFT_CENTER,
            cap,
            10.0 * z,
            roles.text2,
            true,
        );
        let tx = gx + BANK_CAP_W + 6.0;
        painter.rect_filled(
            xf.r(Rect::from_min_size(
                pos2(tx, r.top()),
                vec2(BANK_SEG_W, r.height()),
            )),
            CornerRadius::same((r.height() / 2.0 * z) as u8),
            track,
        );
        (0..seq::BANKS)
            .map(|b| {
                xf.r(Rect::from_min_size(
                    pos2(tx + b as f32 * sw, r.top()),
                    vec2(sw, r.height()),
                ))
            })
            .collect()
    };
    // The selected option: accent pill inset 2 px; the others are plain `text2` letters.
    let option = |t: Rect, s: &str, on: bool| {
        if on {
            let pill = t.shrink(2.0 * z);
            painter.rect_filled(
                pill,
                CornerRadius::same((pill.height() / 2.0) as u8),
                roles.accent,
            );
        }
        text(
            painter,
            t.center(),
            egui::Align2::CENTER_CENTER,
            s,
            11.0 * z,
            if on { roles.on_accent } else { roles.text2 },
            true,
        );
    };
    let edit_tabs = group(r.left(), "EDIT");
    let play_btns = group(r.left() + BANK_GROUP_W + BANK_GROUP_GAP, "PLAY");
    for b in 0..seq::BANKS {
        let name = banks::title(editor.state(), id, b);
        // EDIT option.
        let t = edit_tabs[b];
        ui_state.record(format!("{prefix}bank-edit:{id}.{b}"), t);
        let resp = ui.interact(
            t,
            Id::new(("kabl-bank-edit", prefix, id, b)),
            Sense::click(),
        );
        let on = b == edit;
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                on,
                format!("Edit bank {name}"),
            )
        });
        option(t, seq::BANK_NAMES[b], on);
        // Routes into this bank's controls while another bank is on the face plug in here.
        let routed: Vec<CableId> = if on {
            Vec::new()
        } else {
            editor
                .state()
                .cables
                .iter()
                .filter_map(|(&cid, c)| match &c.to {
                    PortRef::Param { id: to, param }
                        if *to == id && seq::bank_of(param).is_some_and(|(k, _)| k == b) =>
                    {
                        Some(cid)
                    }
                    _ => None,
                })
                .collect()
        };
        for &c in &routed {
            drawn.plugs.push((c, t.center_bottom()));
        }
        if !routed.is_empty() {
            painter.circle_filled(t.right_top(), 2.0 * z, roles.accent);
        }
        let resp = resp.on_hover_text(format!(
            "Edit bank {name}{}{} (does not launch it). Right-click: copy, clear, rename",
            if b == playing { ", playing" } else { "" },
            if routed.is_empty() {
                String::new()
            } else {
                format!(", {} modulation route(s)", routed.len())
            }
        ));
        if resp.clicked() {
            ui_state.edit_bank.insert(id, b);
        }
        {
            let st = ui_state.style.clone();
            kit::context_menu(&resp, &st, |ui| bank_menu(editor, ui_state, ui, id, b));
        }

        // PLAY option.
        let pbtn = play_btns[b];
        ui_state.record(format!("{prefix}bank-play:{id}.{b}"), pbtn);
        let resp = ui.interact(
            pbtn,
            Id::new(("kabl-bank-play", prefix, id, b)),
            Sense::click(),
        );
        let lit = b == playing;
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                lit,
                format!("Play bank {name}"),
            )
        });
        option(pbtn, seq::BANK_NAMES[b], lit);
        if queued == Some(b) {
            // Blinks twice a second until it lands.
            let a = if (now * 4.0) as i64 % 2 == 0 {
                1.0
            } else {
                0.35
            };
            let pill = pbtn.shrink(2.0 * z);
            painter.rect_stroke(
                pill,
                CornerRadius::same((pill.height() / 2.0) as u8),
                Stroke::new(1.5 * z, roles.accent.gamma_multiply(a)),
                egui::StrokeKind::Inside,
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(120));
        }
        let timing = banks::timing(editor.state(), id);
        let when = banks::TIMINGS
            .iter()
            .find(|t| t.0 == timing)
            .map_or("", |t| t.1);
        let resp = resp.on_hover_text(if lit {
            format!("Bank {name} is playing")
        } else if queued == Some(b) {
            format!("Bank {name} is queued ({when}). Click to cancel")
        } else {
            format!("Launch bank {name} ({when})")
        });
        // The queued bank cancels itself: the header has no room for a Cancel chip.
        if resp.clicked() && queued == Some(b) {
            ui_state.launches.push(Command::Cancel(Some(id)));
        } else if resp.clicked() {
            if let Err(e) = banks::launch(&mut ui_state.launches, editor.state(), id, b) {
                ui_state.last_message = Some(e);
            }
        }
    }
    // PAGE 1-4: which eight steps the face shows (view only).
    let page_btns = group(r.left() + 2.0 * (BANK_GROUP_W + BANK_GROUP_GAP), "PAGE");
    let page = ui_state.edit_page.get(&id).copied().unwrap_or(0);
    for (pg, &t) in page_btns.iter().enumerate() {
        ui_state.record(format!("{prefix}bank-page:{id}.{pg}"), t);
        let resp = ui.interact(
            t,
            Id::new(("kabl-seq-page", prefix, id, pg)),
            Sense::click(),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                pg == page,
                format!("Steps page {}", pg + 1),
            )
        });
        option(t, &(pg + 1).to_string(), pg == page);
        if resp
            .on_hover_text(format!(
                "Steps {}-{} (view only). Click again to follow playback",
                pg * seq::PAGE_STEPS + 1,
                (pg + 1) * seq::PAGE_STEPS
            ))
            .clicked()
        {
            ui_state.pick_page(id, pg);
        }
    }
}

/// Line colour of the G4 mockup's line faces (`edge`): text at 26 % (graphite) / 30 % (paper).
fn face_edge(st: &Style) -> Color32 {
    style::alpha(st.roles.text, if st.dark { 66 } else { 77 })
}

/// The G4 mockup's selector track (`segT`): graphite `inset`; paper #D6D2C8, which has no
/// token, so `line`, the nearest.
fn seg_track(st: &Style) -> Color32 {
    if st.dark {
        st.roles.inset
    } else {
        st.roles.line
    }
}

/// The sequencer body behind its controls (G4 mockup, seq body): the left column's divider,
/// then per step a dot (accent on the playing step), the step number, and the playing step's
/// column tint. Shown only while the face edits the playing bank.
fn draw_seq_steps(
    editor: &PatchEditor,
    ui_state: &UiState,
    painter: &egui::Painter,
    xf: Xf,
    m: &Placed,
    ink: Color32,
    ink2: Color32,
) {
    let st = &ui_state.style;
    let z = xf.zoom;
    let edge = face_edge(st);
    let f = m.face;
    let edit = ui_state.edit_bank_of(editor.state(), m.id);
    let playing_bank = ui_state.seq_banks.get(&m.id).map_or(edit, |b| b.0);
    let page = ui_state.edit_page.get(&m.id).copied().unwrap_or(0);
    let now = ui_state
        .seq_steps
        .get(&m.id)
        .copied()
        .filter(|_| playing_bank == edit)
        .and_then(|s| s.checked_sub(page * seq::PAGE_STEPS))
        .filter(|&s| s < seq::PAGE_STEPS);
    let at = |x: f32, y: f32| xf.p(f.min + vec2(x, y));
    painter.line_segment([at(136.0, 58.0), at(136.0, 272.0)], Stroke::new(1.0, edge));
    let cw = (f.width() - 12.0 - 148.0) / seq::PAGE_STEPS as f32;
    for k in 0..seq::PAGE_STEPS {
        let cx = 148.0 + cw * (k as f32 + 0.5);
        let on = now == Some(k);
        if on {
            painter.rect_filled(
                xf.r(Rect::from_min_size(
                    f.min + vec2(cx - cw / 2.0 + 3.0, 54.0),
                    vec2(cw - 6.0, 218.0),
                )),
                CornerRadius::same((6.0 * z) as u8),
                st.roles.accent.gamma_multiply(0.11),
            );
        }
        painter.circle_filled(
            at(cx, 64.0),
            3.0 * z,
            if on { st.roles.accent } else { edge },
        );
        text(
            painter,
            at(cx, 82.0),
            egui::Align2::CENTER_CENTER,
            &(page * seq::PAGE_STEPS + k + 1).to_string(),
            11.0 * z,
            if on { ink } else { ink2 },
            true,
        );
    }
}

/// A sequencer step's gate pill (click: on/off; on = gate signal colour, off = the selector
/// track) or velocity bar (click or drag; filled from the bottom in the gate colour), from the
/// G4 mockup. Routed cables plug in at its centre.
#[allow(clippy::too_many_arguments)]
fn seq_step_cell(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    xf: Xf,
    id: ModuleId,
    param: &'static kabl_modules::ParamInfo,
    rect: Rect,
    drawn: &mut Drawn,
) {
    let st = ui_state.style.clone();
    let z = xf.zoom;
    let r = xf.r(rect);
    let slot = seq::slot_name(param.name);
    let step = &slot[1..];
    let v = routing::base_value(editor.state(), id, param);
    let key = format!("{id}.{}", param.name);
    ui_state.record(format!("step:{key}"), r);
    if slot.starts_with('g') {
        let on = v >= 0.5;
        painter.rect_filled(
            r,
            CornerRadius::same((r.height() / 2.0) as u8),
            if on { st.roles.gate } else { seg_track(&st) },
        );
        let resp = ui.interact(
            r.expand(2.0 * z),
            Id::new(("kabl-seq-gate", id, param.name)),
            Sense::click(),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Checkbox,
                true,
                on,
                format!("Step {step} gate"),
            )
        });
        let resp = resp.on_hover_text(format!(
            "Step {step} gate: {}. Click to switch it {}",
            if on { "on" } else { "off (a rest)" },
            if on { "off" } else { "on" }
        ));
        if resp.clicked() {
            editor.set_param(id, param.name, if on { 0.0 } else { 1.0 });
        }
    } else {
        let n = param.to_norm(v).clamp(0.0, 1.0);
        let round = CornerRadius::same((r.width() / 2.0) as u8);
        painter.rect_filled(r, round, face_edge(&st));
        if n > 0.0 {
            painter.rect_filled(
                Rect::from_min_max(pos2(r.left(), r.bottom() - r.height() * n), r.max),
                round,
                st.roles.gate,
            );
        }
        let resp = ui.interact(
            r.expand2(vec2(10.0, 4.0) * z),
            Id::new(("kabl-seq-vel", id, param.name)),
            Sense::click_and_drag(),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::slider(true, f64::from(v), format!("Step {step} velocity"))
        });
        let resp = resp.on_hover_text(format!(
            "Step {step} velocity: {}. Click or drag to set",
            routing::fmt_value(param, v)
        ));
        if resp.clicked() || resp.dragged() {
            if let Some(p) = resp.interact_pointer_pos() {
                let n = ((r.bottom() - p.y) / r.height()).clamp(0.0, 1.0);
                editor.set_param_gesture(
                    kabl_core::ParamTarget::Module {
                        id,
                        param: param.name.to_string(),
                    },
                    param.min + n * (param.max - param.min),
                    resp.clicked() || resp.drag_started(),
                );
            }
        }
    }
    for rt in routing::routes_into(editor.state(), id, param.name) {
        drawn.plugs.push((rt.cable, r.center()));
    }
}

/// A launch button on the rack, as a G3 kit chip: neutral (inset, hairline), playing (accent
/// fill) or queued (blinking accent outline).
#[allow(clippy::too_many_arguments)]
fn pad(
    ui_state: &mut UiState,
    ui: &egui::Ui,
    painter: &egui::Painter,
    z: f32,
    key: String,
    r: Rect,
    label: &str,
    lit: bool,
    queued: bool,
    now: f64,
) -> egui::Response {
    ui_state.record(key.clone(), r);
    let resp = ui.interact(r, Id::new(("kabl-pad", key)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, lit, label));
    let roles = &ui_state.style.roles;
    let radius = CornerRadius::same((6.0 * z) as u8);
    painter.rect_filled(r, radius, if lit { roles.accent } else { roles.inset });
    if !lit {
        painter.rect_stroke(
            r,
            radius,
            Stroke::new(
                1.0,
                if resp.hovered() {
                    roles.accent
                } else {
                    roles.line2
                },
            ),
            egui::StrokeKind::Inside,
        );
    }
    if queued {
        let a = if (now * 4.0) as i64 % 2 == 0 {
            1.0
        } else {
            0.35
        };
        painter.rect_stroke(
            r,
            radius,
            Stroke::new(1.5 * z, roles.accent.gamma_multiply(a)),
            egui::StrokeKind::Inside,
        );
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(120));
    }
    text(
        painter,
        r.center(),
        egui::Align2::CENTER_CENTER,
        label,
        12.0 * z,
        if lit { roles.on_accent } else { roles.text },
        false,
    );
    resp
}

/// The cues module's face: eight cue buttons (active lit, queued blinking) and Cancel.
/// `prefix` as for `draw_transport`.
#[allow(clippy::too_many_arguments)]
fn draw_cues(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    xf: Xf,
    prefix: &str,
    id: ModuleId,
    r: Rect,
    now: f64,
) {
    let z = xf.zoom;
    let state = editor.state();
    let all = cues::cues(state, id);
    let bank_of = |s: ModuleId| {
        ui_state
            .seq_banks
            .get(&s)
            .copied()
            .unwrap_or((banks::startup(state, s), None))
    };
    let standing = cues::standing_all(state, id, &all, &bank_of, ui_state);
    let (gap, h) = (8.0, 50.0);
    let w = (r.width() - 3.0 * gap) / 4.0;
    let mut launch = None;
    for n in 1..=8 {
        let (col, row) = ((n - 1) % 4, (n - 1) / 4);
        let b = xf.r(Rect::from_min_size(
            r.min + vec2(col as f32 * (w + gap), row as f32 * (h + gap)),
            vec2(w, h),
        ));
        match all.iter().position(|c| c.n == n) {
            Some(i) => {
                let c = &all[i];
                let (active, queued) = standing[i];
                let resp = pad(
                    ui_state,
                    ui,
                    painter,
                    z,
                    format!("{prefix}cue:{id}.{n}"),
                    b,
                    &c.name,
                    active,
                    queued,
                    now,
                );
                let tip = format!(
                    "Launch {} ({}){}",
                    c.name,
                    banks::TIMINGS
                        .iter()
                        .find(|t| t.0 == c.timing)
                        .map_or("", |t| t.1)
                        .to_lowercase(),
                    perform::button_text(state, id, &format!("cue.{n}"))
                        .map_or(String::new(), |t| format!("\n{t}"))
                );
                if resp.on_hover_text(tip).clicked() {
                    launch = Some(n);
                }
            }
            None => {
                painter.rect_stroke(
                    b,
                    CornerRadius::same((6.0 * z) as u8),
                    Stroke::new(1.0, ui_state.style.roles.line),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }
    let y = r.top() + 2.0 * (h + gap) + 6.0;
    let queued = all.iter().zip(&standing).find(|(_, s)| s.1).map(|(c, _)| c);
    let active = all.iter().zip(&standing).find(|(_, s)| s.0).map(|(c, _)| c);
    let line = match (active, queued) {
        (_, Some(q)) => format!("queued: {}", q.name),
        (Some(a), None) => format!("playing: {}", a.name),
        (None, None) if all.is_empty() => "no cues: add them in the drawer".into(),
        (None, None) if all.iter().any(|c| c.targets.is_empty()) => "no cue launched yet".into(),
        (None, None) => "no cue matches what plays".into(),
    };
    text(
        painter,
        xf.p(pos2(r.left(), y + 14.0)),
        egui::Align2::LEFT_CENTER,
        &line,
        11.5 * z,
        ui_state.style.roles.text2,
        true,
    );
    if let Some(q) = queued {
        let c = xf.r(Rect::from_min_size(
            pos2(r.right() - 90.0, y),
            vec2(90.0, 28.0),
        ));
        let resp = pad(
            ui_state,
            ui,
            painter,
            z,
            format!("{prefix}cue-cancel:{id}"),
            c,
            "Cancel",
            false,
            false,
            now,
        );
        if resp.on_hover_text("Drop the queued cue").clicked() {
            cues::cancel(ui_state, id, &[q]);
        }
    }
    if let Some(n) = launch {
        match cues::launch(&mut ui_state.launches, editor.state(), id, n) {
            Ok(()) => cues::launched(ui_state, editor.state(), id, n),
            Err(e) => ui_state.last_message = Some(e),
        }
    }
}

/// Bank edits for sequencer `id`, bank `b`: copy to another bank, clear, rename, startup.
fn bank_menu(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    id: ModuleId,
    b: usize,
) {
    let st = ui_state.style.clone();
    let st = &*st;
    kit::label(
        ui,
        st,
        style::Role::H3,
        kit::Tone::Text,
        format!("Bank {}", banks::title(editor.state(), id, b)),
    );
    kit::menu_rule(ui, st);
    kit::submenu(ui, st, "Copy to", |ui| {
        for to in (0..seq::BANKS).filter(|&to| to != b) {
            let r = kit::menu_item(
                ui,
                st,
                &format!("Bank {}", banks::title(editor.state(), id, to)),
                false,
            );
            ui_state.record(format!("menu:bank-copy.{to}"), r.rect);
            if r.clicked() {
                banks::copy(editor, id, b, to);
                ui_state.edit_bank.insert(id, to);
                ui_state.last_message = Some(format!(
                    "copied bank {} to {}",
                    seq::BANK_NAMES[b],
                    seq::BANK_NAMES[to]
                ));
                ui.close();
            }
        }
    });
    let r = kit::menu_item(ui, st, "Clear", false);
    ui_state.record("menu:bank-clear".into(), r.rect);
    if r.clicked() {
        banks::clear(editor, id, b);
        ui.close();
    }
    let startup = banks::startup(editor.state(), id) == b;
    let r = kit::menu_item_tone(
        ui,
        st,
        "Set as startup bank",
        false,
        kit::Tone::Text,
        !startup,
    );
    ui_state.record("menu:bank-startup".into(), r.rect);
    if r.tip(
        st,
        "The bank a Load starts on; does not change what is playing",
    )
    .clicked()
    {
        editor.set_param(id, "bank", b as f32);
        ui.close();
    }
    kit::menu_rule(ui, st);
    kit::label(ui, st, style::Role::Label, kit::Tone::Text2, "Name");
    let stored = editor
        .state()
        .label(id, &banks::name_key(b))
        .unwrap_or("")
        .to_string();
    let mut t = match ui_state.bank_rename.take() {
        Some((i, k, t)) if (i, k) == (id, b) => t,
        _ => stored,
    };
    let r = kit::field(ui, st, &mut t, "", None, Some(160.0));
    ui_state.record("menu:bank-name".into(), r.rect);
    let commit = r.lost_focus() || ui.add(kit::Button::new(st, "Rename")).clicked();
    if commit {
        banks::rename(editor, id, b, &t);
    } else {
        ui_state.bank_rename = Some((id, b, t));
    }
}

/// A MIDI In's voice settings (`POLY`, `MONO · LOW`, `LEGATO · LAST · glide 120 ms`), then its
/// bend range and channel (`bend ±2 st · ALL ch`, `bend ±12 st · ch 2`).
fn midi_in_summary(state: &kabl_core::PatchState, m: &Placed) -> (String, String) {
    let get = |name: &str| {
        let p = m.info.params.iter().find(|p| p.name == name);
        state
            .modules
            .get(&m.id)
            .and_then(|s| s.params.get(name).copied())
            .or(p.map(|p| p.default))
            .unwrap_or(0.0)
    };
    let label = |name: &str| {
        let i = get(name).round().clamp(0.0, 2.0) as usize;
        routing::step_labels("midi.in", name).map_or("?", |l| l[i])
    };
    let mut s = label("mode").to_string();
    if get("mode") >= 0.5 {
        s += " · ";
        s += label("priority");
    }
    if get("glide") >= 0.5 {
        let ms = m.info.params.iter().find(|p| p.name == "glide_ms");
        s += " · glide ";
        s += &ms.map_or(String::new(), |p| routing::fmt_value(p, get("glide_ms")));
    }
    let fmt = |name: &str| {
        let p = m.info.params.iter().find(|p| p.name == name);
        p.map_or(String::new(), |p| routing::fmt_value(p, get(name)))
    };
    let channel = match fmt("channel") {
        c if c == "ALL" => "ALL ch".to_string(),
        c => c,
    };
    (s, format!("bend {} · {channel}", fmt("bend")))
}

fn draw_decor(p: &egui::Painter, th: &Theme, xf: Xf, m: &Placed) {
    match m.decor {
        Decor::Keys(r) => {
            let r = xf.r(r);
            let n = 7;
            let w = r.width() / n as f32;
            for i in 0..n {
                let k = Rect::from_min_size(
                    pos2(r.left() + w * i as f32, r.top()),
                    vec2(w - 1.0, r.height()),
                );
                p.rect_filled(
                    k,
                    CornerRadius::same(2),
                    Color32::from_rgb(0xf2, 0xee, 0xe6),
                );
                p.rect_stroke(
                    k,
                    CornerRadius::same(2),
                    Stroke::new(1.0, th.tick),
                    egui::StrokeKind::Inside,
                );
            }
            for i in [0, 1, 3, 4, 5] {
                let k = Rect::from_min_size(
                    pos2(r.left() + w * (i as f32 + 0.68), r.top()),
                    vec2(w * 0.62, r.height() * 0.6),
                );
                p.rect_filled(
                    k,
                    CornerRadius::same(1),
                    Color32::from_rgb(0x2a, 0x28, 0x26),
                );
            }
        }
        Decor::None
        | Decor::Operators(_)
        | Decor::Display(_)
        | Decor::Transport(_)
        | Decor::Banks(_)
        | Decor::Grid(_)
        | Decor::Part(_)
        | Decor::Kit(_)
        | Decor::Cues(_) => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_control(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    th: &Theme,
    xf: Xf,
    m: &Placed,
    c: &rack::Ctl,
    look: Look,
    plates: bool,
    now: f64,
    drawn: &mut Drawn,
) {
    let z = xf.zoom;
    let look = Look {
        slot: m.slot_width(c),
        ..look
    };
    if plates {
        // Theme plate behind each control group: contrast never depends on the art.
        let plate = match c.geo {
            Geo::Knob { c, r } => {
                Rect::from_min_max(c + vec2(-r - 14.0, -58.0), c + vec2(r + 14.0, 50.0))
            }
            Geo::Select { rect } => rect
                .expand2(vec2(6.0, 6.0))
                .union(Rect::from_center_size(c.geo.label_pos(), vec2(70.0, 18.0))),
        };
        painter.rect_filled(
            xf.r(plate),
            CornerRadius::same(5),
            th.panel.gamma_multiply(0.96),
        );
    }
    if let (true, Geo::Select { rect }) = (m.info.kind == "seq", c.geo) {
        let slot = seq::slot_name(c.param.name);
        if slot.len() == 2 && matches!(slot.as_bytes()[0], b'g' | b'v') {
            seq_step_cell(
                editor, ui_state, ui, painter, xf, m.id, c.param, rect, drawn,
            );
            return;
        }
    }
    match c.geo {
        Geo::Knob { c: cen, r } => {
            let plugs = routing::param_knob(
                editor,
                ui_state,
                ui,
                painter,
                m.id,
                c.param,
                xf.p(cen),
                r,
                look,
            );
            drawn.plugs.extend(plugs);
            daw_name::menu(editor, ui_state, ui, m.id, m.info.kind, c.param);
            if ui_state.flash_on(m.id, c.param.name, now) {
                painter.circle_stroke(xf.p(cen), (r + 20.0) * z, Stroke::new(3.0 * z, th.sel));
            }
            if let Some(col) = ui_state.pulse_on(m.id, c.param.name, now, th.sel) {
                painter.circle_stroke(xf.p(cen), (r + 20.0) * z, Stroke::new(3.0 * z, col));
            }
        }
        Geo::Select { rect } => {
            let plugs = routing::stepped_selector(
                editor,
                ui_state,
                ui,
                painter,
                m.id,
                m.info.kind,
                c.param,
                xf.r(rect),
                look,
                None,
            );
            drawn.plugs.extend(plugs);
            if ui_state.flash_on(m.id, c.param.name, now) {
                painter.rect_stroke(
                    xf.r(rect).expand(5.0 * z),
                    CornerRadius::same(6),
                    Stroke::new(3.0 * z, th.sel),
                    egui::StrokeKind::Outside,
                );
            }
            if let Some(col) = ui_state.pulse_on(m.id, c.param.name, now, th.sel) {
                painter.rect_stroke(
                    xf.r(rect).expand(5.0 * z),
                    CornerRadius::same(6),
                    Stroke::new(3.0 * z, col),
                    egui::StrokeKind::Outside,
                );
            }
        }
    }
    // Choose mode: a pin on every control; filled = on the face.
    let Some((_, set)) = ui_state.choose.as_ref().filter(|(id, _)| *id == m.id) else {
        return;
    };
    let Some(i) = m.info.params.iter().position(|p| p.name == c.param.name) else {
        return;
    };
    let on = set[i];
    let pr = xf.r(c.geo.pin_rect(&routing::face_label(m.info.kind, c.param)));
    ui_state.record(format!("pin:{}.{}", m.id, c.param.name), pr);
    let resp = ui.interact(
        pr,
        Id::new(("kabl-pin", m.id, c.param.name)),
        Sense::click(),
    );
    let resp = resp.on_hover_text(if on {
        "On the face: click to move to the advanced area"
    } else {
        "Advanced: click to put on the face"
    });
    painter.circle_filled(pr.center(), 7.5 * z, if on { th.sel } else { th.panel });
    painter.circle_stroke(pr.center(), 7.5 * z, Stroke::new(1.6, th.sel));
    painter.circle_filled(pr.center(), 2.5 * z, if on { th.sel_ink } else { th.sel });
    if resp.clicked() {
        if let Some((_, set)) = ui_state.choose.as_mut() {
            // Every bank of a sequencer shares the slot's choice.
            let slot = rack::face_name(m.info, c.param.name);
            for (k, p) in m.info.params.iter().enumerate() {
                if rack::face_name(m.info, p.name) == slot {
                    set[k] = !on;
                }
            }
        }
    }
}

/// Short text badge for a jack in Hidden view: where its cables go or come from.
fn jack_badge(
    editor: &PatchEditor,
    id: ModuleId,
    port: &str,
    dir: PortDirection,
    name_of: impl Fn(&str) -> Cow<'static, str>,
) -> Option<String> {
    let state = editor.state();
    let name = |mid: ModuleId| {
        state
            .modules
            .get(&mid)
            .map_or("?".into(), |m| name_of(&m.kind))
    };
    let here = PortRef::Module {
        id,
        port: port.to_string(),
    };
    match dir {
        PortDirection::Output => {
            let dests: Vec<ModuleId> = state
                .cables
                .iter()
                .filter(|(_, c)| c.from == here && !kit_card::is_membership(state, c))
                .filter_map(|(&id, _)| state.end_module(id))
                .collect();
            match dests.as_slice() {
                [] => None,
                [one] => Some(format!("> {}", name(*one))),
                [first, ..] if dests.iter().all(|d| d == first) => {
                    Some(format!("> {} x{}", name(*first), dests.len()))
                }
                _ => Some(format!("> {} routes", dests.len())),
            }
        }
        PortDirection::Input => state
            .cables
            .values()
            .find(|c| c.to == here)
            .map(|c| format!("< {}", name(c.from.module_id().unwrap_or_default()))),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_jacks(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    th: &Theme,
    xf: Xf,
    m: &Placed,
    on_art: bool,
    drawn: &mut Drawn,
) {
    let z = xf.zoom;
    let st = ui_state.style.clone();
    // Ports of this module that carry a cable, drawn with the signal's colour as a rim.
    let cabled: Vec<(PortDirection, &str)> = editor
        .state()
        .cables
        .values()
        .filter(|c| !kit_card::is_membership(editor.state(), c))
        .flat_map(|c| {
            let out = match &c.from {
                PortRef::Module { id, port } if *id == m.id => {
                    Some((PortDirection::Output, port.as_str()))
                }
                _ => None,
            };
            let inn = match &c.to {
                PortRef::Module { id, port } if *id == m.id => {
                    Some((PortDirection::Input, port.as_str()))
                }
                _ => None,
            };
            [out, inn]
        })
        .flatten()
        .collect();
    let cabled: Vec<(PortDirection, String)> = cabled
        .into_iter()
        .map(|(d, p)| (d, p.to_string()))
        .collect();
    // The heads of a kit's columns name the jacks of its rows.
    let row = kit_card::is_row(m);
    let owner = (m.info.kind == SLOT_KIND)
        .then(|| names::hit_name(editor.state(), m.id))
        .flatten()
        .unwrap_or_else(|| m.info.name.to_string());
    for j in &m.jacks {
        let c = xf.p(j.c);
        let port = j.port;
        drawn
            .ports
            .insert((m.id, port.direction, port.name.to_string()), c);
        let on_plate = m.skin.is_some() && m.plate.is_some_and(|p| p.contains(j.c));
        let ink = if on_plate {
            th.plate_ink
        } else if on_art {
            let k = m.skin.map_or([0; 3], |s| s.art_ink[usize::from(th.dark)]);
            Color32::from_rgb(k[0], k[1], k[2])
        } else {
            th.ink
        };
        if m.skin.is_some() && !on_art {
            painter.rect_filled(
                Rect::from_center_size(c + vec2(0.0, -10.0) * z, vec2(44.0, 52.0) * z),
                CornerRadius::same(5),
                th.panel.gamma_multiply(0.96),
            );
        }
        let named = macro_name(editor.state(), m.id, port.name);
        let label = named
            .clone()
            .unwrap_or_else(|| face_port_label(m.info.kind, port.name));
        if let Some(font) = kit::face::face_font(&st, style::Role::Label, z).filter(|_| !row) {
            if let (Some(name), false) = (&named, j.label_right) {
                let at = c - vec2(0.0, rack::jack_text_dy(z, font.size * 1.075));
                let g = jack_label(painter, name, font, ink, (m.jack_room(j) - 4.0) * z);
                let r = egui::Align2::CENTER_CENTER.anchor_size(at, g.size());
                painter.galley(r.min, g, ink);
            } else if j.label_right {
                painter.text(
                    c + vec2(20.0 * z, 0.0),
                    egui::Align2::LEFT_CENTER,
                    &label,
                    font,
                    ink,
                );
            } else {
                painter.text(
                    c - vec2(0.0, rack::jack_text_dy(z, font.size * 1.075)),
                    egui::Align2::CENTER_CENTER,
                    &label,
                    font,
                    ink,
                );
            }
        }
        let hit = Rect::from_center_size(c, EguiVec2::splat(((JACK_R + 3.0) * 2.0 * z).max(20.0)));
        let dir_key = match port.direction {
            PortDirection::Input => "in",
            PortDirection::Output => "out",
        };
        ui_state.record(format!("{dir_key}:{}.{}", m.id, port.name), hit);
        let sense = Sense::click_and_drag();
        let resp = ui.interact(
            hit,
            Id::new(("kabl-port", m.id, port.direction, port.name)),
            sense,
        );
        let this_ref = PortRef::Module {
            id: m.id,
            port: port.name.to_string(),
        };
        resp.widget_info(|| {
            let n = cabled
                .iter()
                .filter(|(d, p)| *d == port.direction && p == port.name)
                .count();
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                format!(
                    "{owner} {} {dir_key}, {n} cable{}",
                    label,
                    if n == 1 { "" } else { "s" }
                ),
            )
        });
        let hot = resp.hovered() || ui_state.pending_output.as_ref() == Some(&this_ref);
        let patched = cabled
            .iter()
            .any(|(d, p)| *d == port.direction && p == port.name);
        kit::face::jack_ch(
            painter,
            &st,
            c,
            JACK_R * z,
            z,
            th.signal(port.port_type),
            patched,
            hot,
            port.width == 2 || port.name == "stereo",
        );
        let badge = (ui_state.cable_view == CableView::Hidden)
            .then(|| {
                jack_badge(editor, m.id, port.name, port.direction, |k| {
                    routing::badge_name(ui.ctx(), k)
                })
            })
            .flatten();
        if badge.is_some() {
            painter.circle_stroke(
                c,
                (JACK_R - 2.0) * z,
                Stroke::new(3.0 * z, th.signal(port.port_type)),
            );
        }
        // A row's badge can be cut short.
        let hover = (row && badge.is_some())
            .then(|| {
                let full = routing::badge_full_name;
                jack_badge(editor, m.id, port.name, port.direction, full)
            })
            .flatten();
        let resp = match hover {
            Some(h) => resp.on_hover_text(h),
            None => resp,
        };
        if let Some(b) = badge {
            let (b, size) = if row {
                kit_card::badge(painter, &b, z)
            } else {
                (b, z)
            };
            routing::defer_badge(
                ui_state,
                painter,
                // Under a row's jack there is only the gap to the next row's.
                c + vec2(0.0, if row { 20.0 } else { 23.0 } * z),
                &b,
                th.signal(port.port_type),
                size,
            );
        }
        if resp.drag_started() {
            ui_state.pending_output = None;
            match port.direction {
                PortDirection::Output => ui_state.port_drag = Some(this_ref.clone()),
                // Pull the plug out of a patched input: move it elsewhere or drop it on bare
                // rack to remove it (VCV Rack, Voltage Modular).
                PortDirection::Input => {
                    if let Some((&id, c)) =
                        editor.state().cables.iter().find(|(_, c)| c.to == this_ref)
                    {
                        ui_state.port_drag = Some(c.from.clone());
                        ui_state.unplug = Some(id);
                    }
                }
            }
        }
        if resp.drag_stopped() {
            if let (Some(from), Some(at)) =
                (ui_state.port_drag.take(), ui.ctx().pointer_latest_pos())
            {
                drawn.drop_at = Some((from, at));
            }
        }
        if resp.clicked() {
            on_port_click(editor, ui_state, this_ref, port.direction);
        }
    }
}

/// `cutoff_cv` -> `Cutoff CV`, `lp` -> `LP`, `in2` -> `In 2`.
/// The label a face draws on a jack: the family's short name where it has one, else `port_label`.
pub fn face_port_label(kind: &str, name: &str) -> String {
    rack::short_name(kind, name).map_or_else(|| port_label(name), str::to_string)
}

fn port_label(name: &str) -> String {
    name.split('_')
        .map(|w| {
            let w = match w {
                "resonance" => "res",
                // Four jacks share the MIDI In face.
                "velocity" => "vel",
                w => w,
            };
            let (word, digits) = w.split_at(w.trim_end_matches(|c: char| c.is_ascii_digit()).len());
            let mut s = if word.len() <= 2 && word != "in" {
                word.to_uppercase()
            } else {
                let mut s = word.to_string();
                s[..1].make_ascii_uppercase();
                s
            };
            if !digits.is_empty() {
                s = format!("{s} {digits}");
            }
            s
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn on_port_click(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    this_ref: PortRef,
    direction: PortDirection,
) {
    match direction {
        PortDirection::Output => {
            if ui_state.pending_output.as_ref() == Some(&this_ref) {
                ui_state.pending_output = None; // clicking the same output again cancels it.
            } else {
                ui_state.pending_output = Some(this_ref);
            }
        }
        PortDirection::Input => {
            if let Some(from) = ui_state.pending_output.take() {
                editor.connect(from, this_ref);
            }
        }
    }
}

/// Target key under `at`: a knob/selector (`knob:`) or input jack (`in:`). Inside a floating
/// advanced area only that module's targets count.
fn target_at(ui_state: &UiState, at: Pos2, floats: &[(ModuleId, Rect)]) -> Option<String> {
    let only = floats
        .iter()
        .find(|(_, r)| r.contains(at))
        .map(|(id, _)| *id);
    let module_of = |k: &str| {
        k.split_once(':')
            .and_then(|(_, rest)| rest.split_once('.'))
            .and_then(|(mid, _)| mid.parse::<ModuleId>().ok())
    };
    ui_state
        .frame_hits
        .iter()
        .filter(|(k, r)| (k.starts_with("knob:") || k.starts_with("in:")) && r.contains(at))
        .find(|(k, _)| only.is_none_or(|id| module_of(k) == Some(id)))
        .map(|(k, _)| k.clone())
}

/// An output-jack drag released: onto a knob/selector makes a route, onto an input jack a cable.
fn drop_cable(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    from: PortRef,
    at: Pos2,
    floats: &[(ModuleId, Rect)],
) {
    let target = target_at(ui_state, at, floats);
    if let Some(old) = ui_state.unplug.take() {
        let to = target.as_deref().and_then(|key| {
            let (kind, rest) = key.split_once(':')?;
            let (mid, name) = rest.split_once('.')?;
            let id: ModuleId = mid.parse().ok()?;
            Some(match kind {
                "knob" => PortRef::Param {
                    id,
                    param: name.to_string(),
                },
                _ => PortRef::Module {
                    id,
                    port: name.to_string(),
                },
            })
        });
        let new = composites::replug(editor, &ui_state.composites.open, old, to.clone());
        if let (Some(cable), Some(PortRef::Param { id, param })) = (new, to) {
            let routes = routing::routes_into(editor.state(), id, &param);
            routing::inspect(ui_state, &routes, id, &param);
            ui_state.selected_route = Some(cable);
        }
        return;
    }
    let Some(key) = target else {
        return;
    };
    let (kind, rest) = key.split_once(':').unwrap();
    let (mid, name) = rest.split_once('.').unwrap();
    let mid: ModuleId = mid.parse().unwrap();
    let (id, n) = (mid, name.to_string());
    let to = if kind == "knob" {
        PortRef::Param { id, param: n }
    } else {
        PortRef::Module { id, port: n }
    };
    // A drop on a composite face jack patches every target of that public port.
    let cable = composites::connect(editor, &ui_state.composites.open, from, to);
    if kind == "knob" {
        let routes = routing::routes_into(editor.state(), mid, name);
        routing::inspect(ui_state, &routes, mid, name);
        ui_state.selected_route = Some(cable);
    }
}

fn draw_port_drag(
    editor: &PatchEditor,
    ui_state: &UiState,
    ui: &egui::Ui,
    th: &Theme,
    drawn: &Drawn,
    floats: &[(ModuleId, Rect)],
) {
    let Some(from) = &ui_state.port_drag else {
        return;
    };
    let (Some(&a), Some(b)) = (
        port_ref_pos(&drawn.ports, from, PortDirection::Output),
        ui.ctx().pointer_latest_pos(),
    ) else {
        return;
    };
    let top = ui
        .ctx()
        .layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            Id::new("kabl-port-drag"),
        ))
        .with_clip_rect(ui_state.canvas);
    cable_path(&top, &ui_state.style, a, b, th.sel, ui_state.zoom);
    let hot = target_at(ui_state, b, floats);
    for (key, r) in &ui_state.frame_hits {
        if key.starts_with("knob:") || key.starts_with("in:") {
            let is_hot = hot.as_deref() == Some(key.as_str());
            top.rect_stroke(
                r.expand(2.0),
                4.0,
                Stroke::new(
                    if is_hot { 2.0 } else { 1.0 },
                    th.sel.gamma_multiply(if is_hot { 1.0 } else { 0.4 }),
                ),
                egui::StrokeKind::Outside,
            );
        }
    }
    if let Some(key) = hot.filter(|k| k.starts_with("knob:")) {
        let (mid, name) = key["knob:".len()..].split_once('.').unwrap_or(("", ""));
        let label = mid
            .parse::<ModuleId>()
            .ok()
            .and_then(|mid| editor.state().modules.get(&mid))
            .and_then(|m| registry::info_for(&m.kind))
            .and_then(|i| i.params.iter().find(|p| p.name == name))
            .map_or(name.to_string(), routing::target_label);
        let tip = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            Id::new("kabl-drop-hint"),
        ));
        routing::pill(
            &tip,
            &ui_state.style,
            b - EguiVec2::new(0.0, 14.0),
            &format!(
                "Release to modulate {label} ({:+.0} %)",
                kabl_engine::compile::DEFAULT_ROUTE_AMOUNT * 100.0
            ),
        );
    }
}

fn port_ref_pos<'a>(
    ports: &'a HashMap<(ModuleId, PortDirection, String), Pos2>,
    port_ref: &PortRef,
    direction: PortDirection,
) -> Option<&'a Pos2> {
    let PortRef::Module { id, port } = port_ref else {
        return None;
    };
    ports.get(&(*id, direction, port.clone()))
}

/// A cable drawn straight into `p`, in the theme's lit width: the one in the hand while a plug
/// is dragged, which is always fully visible.
fn cable_path(
    p: &egui::Painter,
    st: &Style,
    a: Pos2,
    b: Pos2,
    col: Color32,
    zoom: f32,
) -> Vec<Pos2> {
    let pts = cable_look::points(a, b, zoom, st.slots.cable.sag);
    let mut caps = Vec::new();
    cable_look::paint(
        p,
        &mut caps,
        st,
        &pts,
        col,
        st.slots.cable.width * zoom,
        1.0,
        0.35,
        false,
        1.0,
        zoom,
        false,
    );
    p.extend(caps);
    pts
}

/// One cable to draw this frame.
struct Run<'a> {
    id: CableId,
    c: &'a kabl_core::CableState,
    /// A route lead into a knob rather than a jack-to-jack cable.
    route: bool,
    /// Which lead of this route this is. A composite face can show the same
    /// routed param twice, so one route cable can have several leads; each
    /// needs its own widget id and hit key.
    lead: usize,
    /// A clock or Macros cable: at rest it draws as a labelled stub at each jack.
    stub: bool,
    pts: std::sync::Arc<Vec<Pos2>>,
}

/// Jack cables and route leads. `only`: just the leads into that module's floating area.
///
/// Cables rest thin and slightly faint, in a colour kept legible on every face. A cable lights
/// (full width, full opacity, halo) when its module is hovered or selected, when one of its
/// jacks is hovered, when the pointer is on it, or when it is the selected route. Focus pins the
/// selected module's cables lit and dims the rest, whatever the pointer does. A stub cable (see
/// `is_stub`) draws in full only while lit; at rest it is a short stub out of each jack, labelled
/// with the card at the other end, and the stub takes hover, menus and selection. Returns the plugs
/// and marks, which the caller paints above the faces; the rope itself lies beneath them.
#[allow(clippy::too_many_arguments)]
fn draw_cables(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    th: &Theme,
    xf: Xf,
    lay: &Layout,
    drawn: &Drawn,
    only: Option<ModuleId>,
) -> Vec<egui::Shape> {
    let mut top = Vec::new();
    if only.is_none() {
        ui_state.cable_ends.clear();
        ui_state.stub_audit.clear();
        ui_state.pill_audit.clear();
    }
    if ui_state.cable_view == CableView::Hidden {
        return top;
    }
    let z = xf.zoom;
    let st = ui_state.style.clone();
    let slots = st.slots.cable.clone();
    let ctx = ui.ctx().clone();
    let pinned = ui_state.cable_view == CableView::Focus;
    let selected = ui_state.selected_module;
    // Hover lights cables only while no button is down, so a drag never flickers the rack.
    let pointer = ctx
        .input(|i| {
            (!i.pointer.any_down())
                .then(|| i.pointer.hover_pos())
                .flatten()
        })
        .filter(|p| ui_state.canvas.contains(*p));
    let hover_module = pointer.and_then(|p| kit_card::under(lay, xf.inv(p)));
    let hot_port = pointer.and_then(|p| {
        drawn
            .ports
            .iter()
            .find(|(_, &pos)| (pos - p).length() <= JACK_R * z * 1.4)
            .map(|(k, _)| k.clone())
    });
    let cables: Vec<(CableId, kabl_core::CableState)> = editor
        .state()
        .cables
        .iter()
        .map(|(&id, c)| (id, c.clone()))
        .collect();
    // Settle springs: model-space ends tell a move from a pan or zoom; reduced motion has none.
    let (down, now) = ctx.input(|i| (i.pointer.any_down(), i.time));
    if ctx.input(|i| i.pointer.any_released()) {
        ui_state.released_at = now;
    }
    // A cable that shows up just after the pointer let go was plugged; many at once is a load.
    let new = cables
        .iter()
        .filter(|(id, _)| ui_state.settle.unseen(*id))
        .count();
    let fresh = now - ui_state.released_at < 0.3 && new <= 2;
    let calm = ui_state.reduced_motion();
    ui_state.life.slow_release = calm;
    ui_state.pulses.slow_release = calm;
    // A stub cable does not swing: at rest only its ends show, and they must hold still under
    // the pointer so hover and click keep the stub they found.
    let offset = |ui_state: &mut UiState, id: CableId, stub: bool, a: Pos2, b: Pos2| -> f32 {
        if calm || stub {
            return 0.0;
        }
        if only.is_none() {
            let sag = cable_look::rest_sag(a, b, z, slots.sag);
            ui_state
                .settle
                .note(id, [xf.inv(a), xf.inv(b)], down, fresh, sag);
        }
        ui_state.settle.offset(id)
    };
    let mut runs: Vec<Run> = Vec::new();
    for (cable_id, c) in &cables {
        if only.is_some_and(|id| c.from.module_id() != Some(id) && c.to.module_id() != Some(id)) {
            continue;
        }
        if kit_card::is_membership(editor.state(), c) {
            continue; // a row of the kit's card
        }
        if ui_state.unplug == Some(*cable_id) {
            continue; // in the hand, drawn to the pointer
        }
        let Some(&a) = port_ref_pos(&drawn.ports, &c.from, PortDirection::Output) else {
            continue;
        };
        if let Some(&b) = port_ref_pos(&drawn.ports, &c.to, PortDirection::Input) {
            if only.is_none() {
                ui_state.cable_ends.push((xf.inv(a), xf.inv(b)));
            }
            let pts = cable_look::points_cached(
                &ctx,
                Id::new(("kabl-cable-pts", cable_id, false)),
                a,
                b,
                z,
                slots.sag,
                offset(ui_state, *cable_id, is_stub(editor, &c.from), a, b),
            );
            runs.push(Run {
                id: *cable_id,
                c,
                route: false,
                lead: 0,
                stub: is_stub(editor, &c.from),
                pts,
            });
        }
    }
    for (idx, (cable_id, pos)) in drawn.plugs.iter().enumerate() {
        let lead = drawn.plugs[..idx]
            .iter()
            .filter(|(d, _)| d == cable_id)
            .count();
        let Some((_, c)) = cables.iter().find(|(id, _)| id == cable_id) else {
            continue;
        };
        if only.is_some_and(|id| c.to.module_id() != Some(id)) {
            continue;
        }
        let Some(&a) = port_ref_pos(&drawn.ports, &c.from, PortDirection::Output) else {
            continue;
        };
        if only.is_none() {
            ui_state.cable_ends.push((xf.inv(a), xf.inv(*pos)));
        }
        let pts = cable_look::points_cached(
            &ctx,
            Id::new(("kabl-cable-pts", cable_id, true, lead)),
            a,
            *pos,
            z,
            slots.sag,
            offset(ui_state, *cable_id, is_stub(editor, &c.from), a, *pos),
        );
        runs.push(Run {
            id: *cable_id,
            c,
            route: true,
            lead,
            stub: is_stub(editor, &c.from),
            pts,
        });
    }
    // Stub cables keep only their two ends at rest: one jack width out of each jack, and the
    // spot on the input end that takes the pointer.
    let stub_len = JACK_R * 3.0 * z;
    let in_row = |to: &PortRef| match to {
        PortRef::Module { id, .. } => lay.get(*id).is_some_and(kit_card::is_row),
        _ => false,
    };
    type Stub = (Vec<Pos2>, Vec<Pos2>, Pos2);
    let stubs: Vec<Option<Stub>> = runs
        .iter()
        .map(|r| {
            r.stub.then(|| {
                let (a, mut b) = cable_look::stub_ends(&r.pts, stub_len);
                let mut spot = b[b.len() / 2];
                if in_row(&r.c.to) {
                    b = kit_card::stub(b[0], z);
                    // Its middle is still on the jack, which has clicks of its own.
                    spot = b[b.len() - 1];
                }
                (a, b, spot)
            })
        })
        .collect();
    let lit_modules = kit_card::Lit::new(lay, selected, hover_module.filter(|_| !pinned));
    // Whether a cable lights for a reason other than the pointer resting on it.
    let lit_of = |r: &Run| -> bool {
        let inspected = matches!((&r.c.to, &ui_state.inspected),
            (PortRef::Param { id, param }, Some((iid, ip))) if id == iid && param == ip);
        let jack = |dir: PortDirection, p: &PortRef| match (p, &hot_port) {
            (PortRef::Module { id, port }, Some((hid, hdir, hport))) => {
                id == hid && dir == *hdir && port == hport
            }
            _ => false,
        };
        lit_modules.touches(r.c)
            || ui_state.selected_route == Some(r.id)
            || inspected
            || (!pinned
                && (jack(PortDirection::Output, &r.c.from) || jack(PortDirection::Input, &r.c.to)))
    };
    let lit_base: Vec<bool> = runs.iter().map(&lit_of).collect();
    // The cable under the pointer, if several, the nearest. A resting stub is reached by its
    // hit spot first, then its ends; once drawn in full (lit, or held from last frame), by its whole path too.
    let reach = (slots.width * z * 0.5).max(6.0);
    let held = ui_state.stub_hover;
    let hover_cable = pointer.and_then(|p| {
        runs.iter()
            .zip(&stubs)
            .zip(&lit_base)
            .map(|((r, s), &on)| match s {
                // On a stub's own hit spot that stub wins, so hover and click agree.
                Some((_, _, spot))
                    if Rect::from_center_size(*spot, EguiVec2::splat(12.0)).contains(p) =>
                {
                    (r.id, -1.0)
                }
                Some((a, b, _)) => {
                    let ends = cable_look::distance_to(a, p).min(cable_look::distance_to(b, p));
                    let full = if on || held == Some(r.id) {
                        cable_look::distance_to(&r.pts, p)
                    } else {
                        f32::INFINITY
                    };
                    (r.id, ends.min(full))
                }
                None => (r.id, cable_look::distance_to(&r.pts, p)),
            })
            .filter(|&(_, d)| d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    });
    if only.is_none() {
        ui_state.stub_hover = hover_cable.filter(|id| runs.iter().any(|r| r.stub && r.id == *id));
        if calm {
            ui_state.settle.clear();
        } else if ui_state.settle.end_frame(ctx.input(|i| i.stable_dt)) {
            ctx.request_repaint();
        }
    }
    let lit: Vec<bool> = runs
        .iter()
        .zip(&lit_base)
        .map(|(r, &on)| on || (!pinned && hover_cable == Some(r.id)))
        .collect();
    let resting: Vec<bool> = (0..runs.len())
        .map(|i| stubs[i].is_some() && !lit[i])
        .collect();
    let dim_others = pinned && selected.is_some();
    // Living cables: ask the engine for the outputs worth watching, and take the glow from the
    // reports of the last frames. Untapped cables keep the static look.
    let mut live_lit = vec![0.0f32; runs.len()];
    if only.is_none() {
        let now = ctx.input(|i| i.time);
        let dt = ctx.input(|i| i.stable_dt);
        let canvas = ui_state.canvas;
        for (i, r) in runs.iter().enumerate() {
            let PortRef::Module { id, port } = &r.c.from else {
                continue;
            };
            let Some((index, ty, _)) = displays::output_of(editor.state(), *id, port) else {
                continue;
            };
            if !ui_state.cable_life.glows() {
                continue;
            }
            if !canvas.intersects(Rect::from_points(&r.pts)) {
                continue;
            }
            let into_out = matches!(&r.c.to, PortRef::Module { id, .. }
                if editor.state().modules.get(id).is_some_and(|m| m.kind == "out"));
            let rank = if lit[i] {
                displays::rank::HOT
            } else if into_out {
                displays::rank::OUTPUT
            } else {
                displays::rank::VISIBLE
            };
            let gate = cable_life::Class::of(ty).is_none();
            if gate && !ui_state.cable_life.pulses() {
                continue;
            }
            ui_state
                .wants
                .source_ranked(editor.state(), *id, port, rank);
            let tap = ui_state.live.tap(*id, index, now).copied();
            match cable_life::Class::of(ty) {
                Some(class) => {
                    let (lo, hi) = ty.nominal_range();
                    let target = tap
                        .as_ref()
                        .map(|t| cable_life::target(class, t, lo.abs().max(hi.abs())));
                    live_lit[i] = ui_state.life.update(r.id, class, target, dt, now);
                }
                // A gate or clock: a soft flash on each rising edge (Glow + pulses only).
                None if ui_state.cable_life.pulses() => {
                    live_lit[i] = ui_state.pulses.update(r.id, tap.as_ref(), dt);
                }
                None => {}
            }
        }
        ui_state.life.end_frame();
        ui_state.pulses.end_frame();
    }
    let intensity = ui_state.cable_intensity;
    let secs = 0.12;
    // Resting cables first, lit ones on top.
    let mut order: Vec<usize> = (0..runs.len()).collect();
    order.sort_by_key(|&i| lit[i]);
    let bases: Vec<Color32> = runs
        .iter()
        .map(|r| {
            if r.route {
                cable_color(&st, r.id)
            } else {
                port_color(th, editor, &r.c.from)
            }
        })
        .collect();
    // Per-cable look this frame: lit fraction, opacity, width, colour, casing.
    let look = |i: usize| {
        let r = &runs[i];
        let on = lit[i];
        let kind = if r.route { 0.75 } else { 1.0 };
        let t = ctx.animate_bool_with_time(Id::new(("kabl-cable-lit", r.id)), on, secs);
        let alpha_to = if on {
            1.0
        } else if dim_others {
            slots.dimmed
        } else {
            slots.rest_alpha
        };
        let alpha =
            ctx.animate_value_with_time(Id::new(("kabl-cable-alpha", r.id)), alpha_to, secs);
        let w = ((slots.rest_width + (slots.width - slots.rest_width) * t) * kind * z).max(2.0);
        let (col, rest_casing) = cable_look::resting(&ctx, &st, bases[i], slots.rest_alpha);
        let casing = (rest_casing * (alpha / slots.rest_alpha).min(1.0) * (1.0 + 0.8 * t)).min(1.0);
        (t, alpha, w, col, casing)
    };
    // Where each cable's shapes go on the rack layer, for the dim pass (label_dim).
    let layer = painter.layer_id();
    let mut spans: Vec<(std::ops::Range<usize>, [Pos2; 2])> = Vec::new();
    let mut span = |ui: &egui::Ui, start: usize, pts: &[Pos2]| {
        if let (Some(&a), Some(&b)) = (pts.first(), pts.last()) {
            spans.push((start..shape_idx(ui, layer), [a, b]));
        }
    };
    // Themed: all glows first, then all cores.
    if slots.style == style::CableStyle::Themed {
        for &i in &order {
            if resting[i] {
                continue;
            }
            let (t, alpha, _, col, _) = look(i);
            let start = shape_idx(ui, layer);
            cable_look::glow(painter, &st, &runs[i].pts, col, alpha, t, z);
            span(ui, start, &runs[i].pts);
        }
    }
    // The signal's own glow, under every core.
    let calm = |i: usize| {
        if dim_others && !lit[i] {
            slots.dimmed
        } else {
            1.0
        }
    };
    for &i in &order {
        if !resting[i] && live_lit[i] >= cable_life::QUIET {
            let (_, _, w, _, _) = look(i);
            let start = shape_idx(ui, layer);
            cable_life::paint_glow(
                painter,
                &runs[i].pts,
                w + cable_life::GLOW_EXTRA * z,
                bases[i],
                (live_lit[i] * intensity.glow_alpha() * calm(i)).min(1.0),
                cable_life::GLOW_PROFILE,
            );
            span(ui, start, &runs[i].pts);
        }
    }
    let themed = slots.style == style::CableStyle::Themed;
    // How many lit stubs leave each output, for the "×N" label at a shared jack.
    let mut fan: HashMap<(ModuleId, String), usize> = HashMap::new();
    for (i, r) in runs.iter().enumerate() {
        let lit_stub = stubs[i].is_some() && !resting[i];
        if let (true, PortRef::Module { id, port }) = (lit_stub, &r.c.from) {
            *fan.entry((*id, port.clone())).or_default() += 1;
        }
    }
    let mut fan_drawn: HashSet<(ModuleId, String)> = HashSet::new();
    let stub_font = egui::FontId::proportional((10.0 * z).clamp(9.0, 12.0));
    // Stub tags keep clear of card text, of the value boxes painted over them, and of each other.
    let mut taken: Vec<Rect> = ui_state.text_rects.clone();
    taken.extend(ui_state.deferred.iter().map(|s| s.visual_bounding_rect()));
    // Tags stay inside the visible rack.
    let bounds = painter.clip_rect().shrink(2.0);
    let pointer = ui.ctx().pointer_hover_pos();
    for i in order {
        let r = &runs[i];
        let (t, alpha, w, col, casing) = look(i);
        let stereo = !r.route && port_width(editor, &r.c.from) == 2;
        let bypass = r.route && r.c.params.get("bypass").is_some_and(|&b| b >= 0.5);
        let start = shape_idx(ui, layer);
        if let (true, Some((a, b, _))) = (resting[i], &stubs[i]) {
            // A resting stub is bare: its two ends in the cable's colour, no tags.
            for end in [a, b] {
                cable_look::paint(
                    painter, &mut top, &st, end, col, w, alpha, casing, bypass, t, z, stereo,
                );
            }
        } else {
            cable_look::paint(
                painter, &mut top, &st, &r.pts, col, w, alpha, casing, bypass, t, z, stereo,
            );
        }
        if let (false, Some((a, b, _))) = (resting[i], &stubs[i]) {
            // A lit stub draws in full and names the cards at its ends.
            // The input end names the source card; the output end names the destination,
            // or how many stubs leave that jack.
            let from =
                r.c.from
                    .module_id()
                    .map(|m| names::rack_title(editor.state(), m));
            if let Some(text) = from {
                let tag = stub_label(
                    painter,
                    &mut top,
                    &mut taken,
                    b,
                    &short_names(text),
                    stub_font.clone(),
                    th,
                    bounds,
                    pointer,
                );
                if only.is_none() {
                    ui_state.pill_audit.extend(tag);
                }
            }
            let out = match &r.c.from {
                PortRef::Module { id, port } => {
                    let key = (*id, port.clone());
                    let n = fan.get(&key).copied().unwrap_or(1);
                    if n > 1 {
                        fan_drawn.insert(key).then(|| format!("\u{d7}{n}"))
                    } else {
                        r.c.to
                            .module_id()
                            .map(|m| names::rack_title(editor.state(), m))
                    }
                }
                _ => None,
            };
            if let Some(text) = out {
                let tag = stub_label(
                    painter,
                    &mut top,
                    &mut taken,
                    a,
                    &short_names(text),
                    stub_font.clone(),
                    th,
                    bounds,
                    pointer,
                );
                if only.is_none() {
                    ui_state.pill_audit.extend(tag);
                }
            }
        }
        if !resting[i] && live_lit[i] >= cable_life::QUIET {
            // The light on the core.
            let hot = bases[i].lerp_to_gamma(Color32::WHITE, 0.6);
            painter.add(egui::Shape::line(
                r.pts.to_vec(),
                Stroke::new(
                    (w * 0.5).max(1.5),
                    hot.gamma_multiply((live_lit[i] * intensity.light_alpha() * calm(i)).min(1.0)),
                ),
            ));
        }
        span(ui, start, &r.pts);
        // A stub keeps its hit spot on its input end whether it rests or draws in full, so the
        // click target stays where the pointer found it.
        let mid = match &stubs[i] {
            Some((_, _, spot)) => *spot,
            None => r.pts[r.pts.len() / 2],
        };
        let len = kabl_cables::slot_value(&r.c.params, 0) as usize;
        if resting[i] {
            // A resting stub shows no beads or mark; they come back with the full cable.
        } else if themed && routing::is_functional(r.c) && len > 0 {
            let steps = kabl_cables::Settings::from_params(&r.c.params);
            let seed = kabl_cables::seed_of(r.id);
            let on: Vec<bool> = (0..len)
                .map(|k| steps.level_at(seed, k as u64) > 0.0)
                .collect();
            let step = pattern::playing_step(editor, ui_state, len);
            cable_look::beads(&mut top, &st, &r.pts, col, th.sel, &on, step, z);
        } else if routing::is_functional(r.c) {
            top.extend(routing::functional_mark(
                r.pts[r.pts.len() / 3],
                z,
                th.sel,
                th.panel.gamma_multiply(0.85),
            ));
        }
        let hit = Rect::from_center_size(mid, EguiVec2::splat(12.0));
        if only.is_none() && stubs[i].is_some() {
            let ends = [r.pts[0], r.pts[r.pts.len() - 1]];
            ui_state
                .stub_audit
                .push((r.id, hit, !resting[i], r.route, ends));
        }
        if r.route {
            let key = if r.lead == 0 {
                format!("route:{}", r.id)
            } else {
                format!("route:{}#{}", r.id, r.lead)
            };
            ui_state.record(key, hit);
            let resp = ui.interact(hit, Id::new(("kabl-route", r.id, r.lead)), Sense::click());
            if resp.clicked() {
                // Clicking a route selects it (never deletes: removal is explicit in the drawer).
                if let PortRef::Param { id, param } = &r.c.to {
                    ui_state.selected_module = Some(*id);
                    ui_state.inspected = Some((*id, param.clone()));
                    ui_state.selected_route = Some(r.id);
                }
            }
            continue;
        }
        ui_state.record(format!("cable:{}", r.id), hit);
        let resp = ui.interact(hit, Id::new(("kabl-cable", r.id)), Sense::click());
        if resp.hovered() {
            // Drawn in full, a kit row's cable does not pass its stub's hit spot.
            let ring = if stubs[i].is_some() && !resting[i] {
                let (_, b) = cable_look::stub_ends(&r.pts, stub_len);
                b[b.len() / 2]
            } else {
                mid
            };
            top.push(egui::Shape::circle_stroke(
                ring,
                7.0,
                Stroke::new(1.5, th.sel),
            ));
        }
        let resp = resp.on_hover_text("Drag its plug out of the input to move or remove it");
        let cable_id = r.id;
        let (from, to) = (r.c.from.clone(), r.c.to.clone());
        kit::context_menu(&resp, &st, |ui| {
            cable_menu(editor, ui_state, ui, cable_id, col, &from, &to)
        });
    }
    if only.is_none() {
        ui_state.cable_spans = spans;
    }
    top
}

/// The cable's context menu (G4 `menu-cable`): a header with the cable's swatch and route,
/// Pattern & probability…, Focus this cable, Explain this cable, Remove cable.
fn cable_menu(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    cable: CableId,
    col: Color32,
    from: &PortRef,
    to: &PortRef,
) {
    let st = ui_state.style.clone();
    let st = &*st;
    let end = |p: &PortRef| match p {
        PortRef::Module { id, port } => {
            let name = editor
                .state()
                .modules
                .get(id)
                .and_then(|m| registry::info_for(&m.kind))
                .map_or("?", |i| i.name);
            format!("{name} {port}")
        }
        _ => "?".into(),
    };
    ui.horizontal(|ui| {
        let (sw, _) = ui.allocate_exact_size(vec2(16.0, 4.0), Sense::hover());
        ui.painter().rect_filled(sw, 2.0, col);
        kit::label(
            ui,
            st,
            style::Role::Label,
            kit::Tone::Text,
            format!("{} → {}", end(from), end(to)),
        );
    });
    kit::menu_rule(ui, st);
    if menu_row(
        ui,
        ui_state,
        "cable-pattern",
        Some(kit::Ic::Wave),
        "Pattern & probability…",
        kit::Tone::Text,
    )
    .clicked()
    {
        ui_state.cable_fn = Some(cable);
        ui.close();
    }
    let dest = to.module_id();
    if menu_row(
        ui,
        ui_state,
        "cable-focus",
        Some(kit::Ic::Focus),
        "Focus this cable",
        kit::Tone::Text,
    )
    .clicked()
    {
        // Focus shows the selected module's cables: this one's destination.
        ui_state.cable_view = CableView::Focus;
        ui_state.selected_module = dest;
        ui.close();
    }
    if let Some(d) = dest {
        if menu_row(
            ui,
            ui_state,
            "cable-explain",
            Some(kit::Ic::Info),
            "Explain this cable",
            kit::Tone::Text,
        )
        .clicked()
        {
            // Explain has no cable subject: what the cable feeds, the control a route moves
            // or the module whose input it patches.
            let subject = match to {
                PortRef::Param { id, param } => explain::Subject::Control {
                    id: *id,
                    key: param.clone(),
                },
                _ => explain::Subject::Module(d),
            };
            explain::open(ui_state, subject, None);
            ui_state.selected_module = Some(d);
            ui.close();
        }
    }
    kit::menu_rule(ui, st);
    if remove_row(ui, ui_state, "remove-cable", "Remove cable") {
        composites::disconnect(editor, &ui_state.composites.open, cable);
        ui.close();
    }
}

/// Channels of an output jack: 2 for a stereo jack.
fn port_width(editor: &PatchEditor, from: &PortRef) -> u8 {
    let PortRef::Module { id, port } = from else {
        return 1;
    };
    editor
        .state()
        .modules
        .get(id)
        .and_then(|m| registry::info_for(&m.kind))
        .and_then(|i| {
            i.ports
                .iter()
                .find(|p| p.name == port && p.direction == PortDirection::Output)
        })
        .map_or(1, |p| p.width)
}

/// A stub tag's texts, longest first: the full name, then its first word, then the first
/// word cut to four letters.
fn short_names(full: String) -> Vec<String> {
    let mut out = vec![full.clone()];
    let word = full.split_whitespace().next().unwrap_or("").to_string();
    if !word.is_empty() && word != full {
        out.push(word.clone());
    }
    let cut: String = word.chars().take(4).collect();
    if !cut.is_empty() && !out.contains(&cut) {
        out.push(cut);
    }
    out
}

/// Where a stub's label may go: past the tip first, then on rings around the tip, turning
/// away from the stub's direction a step at a time. `size` is the label's size.
fn label_spots(jack: Pos2, tip: Pos2, size: EguiVec2) -> Vec<Pos2> {
    let dir = (tip - jack).normalized();
    let reach = dir.x.abs() * size.x * 0.5 + dir.y.abs() * size.y * 0.5 + 2.0;
    let mut spots = vec![tip + dir * reach];
    let base = dir.y.atan2(dir.x);
    for ring in 0..4 {
        let r = reach + ring as f32 * (size.y + 2.0);
        for k in 1..=16u32 {
            // 0, +a, -a, +2a, -2a ... around the circle.
            let step = k.div_ceil(2) as f32 * std::f32::consts::TAU / 16.0;
            let ang = base + if k % 2 == 1 { step } else { -step };
            let d = EguiVec2::new(ang.cos(), ang.sin());
            let r = r.max(d.x.abs() * size.x * 0.5 + d.y.abs() * size.y * 0.5 + 2.0);
            spots.push(tip + d * r);
        }
    }
    spots
}

/// A small name tag by a resting stub's tip, placed where it covers no card text and no
/// other tag (`taken`). Tries each text in turn, longest first; when none fits, a small
/// textless badge that shows the first text while the pointer is on it. Returns the rect
/// it took, if any.
#[allow(clippy::too_many_arguments)]
fn stub_label(
    painter: &egui::Painter,
    top: &mut Vec<egui::Shape>,
    taken: &mut Vec<Rect>,
    end: &[Pos2],
    texts: &[String],
    font: egui::FontId,
    th: &Theme,
    bounds: Rect,
    pointer: Option<Pos2>,
) -> Option<Rect> {
    let (Some(&jack), Some(&tip)) = (end.first(), end.last()) else {
        return None;
    };
    let free = |taken: &[Rect], rect: Rect| {
        bounds.contains_rect(rect) && !taken.iter().any(|t| t.expand(1.0).intersects(rect))
    };
    let pill = |top: &mut Vec<egui::Shape>, rect: Rect, g: std::sync::Arc<egui::Galley>| {
        let pad = (rect.size() - g.size()) * 0.5;
        top.push(egui::Shape::rect_filled(
            rect,
            rect.height() * 0.5,
            th.panel,
        ));
        top.push(egui::Shape::rect_stroke(
            rect,
            rect.height() * 0.5,
            Stroke::new(1.0, th.panel_edge),
            egui::StrokeKind::Inside,
        ));
        top.push(egui::Shape::galley(rect.min + pad, g, th.ink));
    };
    let pad = EguiVec2::new(4.0, 1.0);
    for text in texts {
        let g = painter.layout_no_wrap(text.clone(), font.clone(), th.ink);
        let size = g.size() + pad * 2.0;
        let spot = label_spots(jack, tip, size)
            .into_iter()
            .map(|c| Rect::from_center_size(c, size))
            .find(|&r| free(taken, r));
        if let Some(rect) = spot {
            pill(top, rect, g);
            taken.push(rect);
            return Some(rect);
        }
    }
    // No room for any text: a badge, with the name on hover.
    let size = EguiVec2::splat(9.0);
    let rect = label_spots(jack, tip, size)
        .into_iter()
        .map(|c| Rect::from_center_size(c, size))
        .find(|&r| free(taken, r))?;
    top.push(egui::Shape::circle_filled(rect.center(), 4.5, th.panel));
    top.push(egui::Shape::circle_stroke(
        rect.center(),
        4.5,
        Stroke::new(1.0, th.panel_edge),
    ));
    taken.push(rect);
    let hovered = pointer.is_some_and(|p| rect.expand(3.0).contains(p));
    if let (true, Some(text)) = (hovered, texts.first()) {
        let g = painter.layout_no_wrap(text.clone(), font, th.ink);
        let size = g.size() + pad * 2.0;
        let spots = [
            rect.right_top() + EguiVec2::new(3.0, -size.y),
            rect.left_top() - EguiVec2::new(size.x + 3.0, size.y),
            rect.right_bottom() + EguiVec2::new(3.0, 0.0),
            rect.left_bottom() - EguiVec2::new(size.x + 3.0, 0.0),
        ];
        if let Some(at) = spots
            .into_iter()
            .map(|p| Rect::from_min_size(p, size))
            .find(|&r| free(taken, r))
        {
            pill(top, at, g);
            taken.push(at);
        }
    }
    Some(rect)
}

/// Whether a cable from this output draws as a stub at rest: any output of
/// a Macros card, or a gate output of a clock card (`clock` or `clock.*`).
/// These run to most of the rack, so drawing them in full buries the rest.
pub fn is_stub(editor: &PatchEditor, from: &PortRef) -> bool {
    let PortRef::Module { id, port } = from else {
        return false;
    };
    let Some(m) = editor.state().modules.get(id) else {
        return false;
    };
    let Some(p) = registry::info_for(&m.kind).and_then(|i| {
        i.ports
            .iter()
            .find(|p| p.name == port && p.direction == PortDirection::Output)
    }) else {
        return false;
    };
    let clock = m.kind == "clock" || m.kind.starts_with("clock.");
    m.kind == "macro" || (clock && p.port_type == kabl_modules::info::PortType::Gate)
}

pub(crate) fn port_color(th: &Theme, editor: &PatchEditor, from: &PortRef) -> Color32 {
    let PortRef::Module { id, port } = from else {
        return th.cv;
    };
    editor
        .state()
        .modules
        .get(id)
        .and_then(|m| registry::info_for(&m.kind))
        .and_then(|i| {
            i.ports
                .iter()
                .find(|p| p.name == port && p.direction == PortDirection::Output)
        })
        .map_or(th.cv, |p| th.signal(p.port_type))
}

fn composite_layout(p: &PatchState, view: &UiState) -> rack::Layout {
    rack_editor::layout(p, view)
}
/// Shared world geometry for drawing, focus/reveal and zoomed hit tests.
fn authored_control_geo(
    p: &PatchState,
    _v: &UiState,
    lay: &Layout,
    leaf: ModuleId,
    param: &str,
) -> Option<Geo> {
    let target = PortRef::Param {
        id: leaf,
        param: param.into(),
    };
    for (id, face) in lay.faces.clone() {
        let c = &p.composites[&id];
        let Some(panel) = &c.panel else { continue };
        for (&key, e) in &c.controls {
            if e.target != target {
                continue;
            };
            let Some(place) = panel.placements.get(&key) else {
                continue;
            };
            return Some(panel_control_geo(face, place));
        }
    }
    None
}
fn panel_control_geo(face: Rect, p: &kabl_core::panel::Placement) -> Geo {
    let r = Rect::from_min_size(face.min + vec2(p.x, p.y), vec2(p.width, p.height));
    match p.kind {
        kabl_core::panel::Kind::Knob => Geo::Knob {
            c: pos2(r.center().x, r.top() + 56.0),
            r: ((p.width - 32.0) / 2.0).clamp(17.0, 32.0),
        },
        _ => Geo::Select {
            rect: Rect::from_min_max(r.min + vec2(2.0, 27.0), r.max - vec2(2.0, 5.0)),
        },
    }
}

fn draw_composites(
    editor: &mut PatchEditor,
    view: &mut UiState,
    ui: &mut egui::Ui,
    xf: Xf,
    drawn: &mut Drawn,
    open: &BTreeSet<kabl_core::CompositeId>,
    top: bool,
) {
    let snapshot = editor.state().clone();
    let lay = composite_layout(&snapshot, view);
    for (id, mut face) in lay.faces {
        // Faces `open` at frame start draw after the modules, over their right-hand
        // neighbours; a chip clicked this frame takes effect next frame.
        if open.contains(&id) != top {
            continue;
        }
        let c = &snapshot.composites[&id];
        if let Some(p) = c.panel.as_ref().filter(|_| top) {
            face.set_width(p.shown_width(true));
        }
        let rect = xf.r(face);
        rack_editor::body(view, ui, rack_editor::Item::Composite(id), face, xf);
        view.record(format!("composite:{id}:body"), rect);
        if view
            .moving
            .as_ref()
            .is_some_and(|mv| mv.item == rack_editor::Item::Composite(id) && !mv.cancelled)
        {
            ui.painter()
                .rect_filled(rect, 3., theme(&view.style).panel.linear_multiply(0.20));
            continue;
        }
        if view.selected_composite == Some(id) {
            ui.painter().rect_stroke(
                rect.expand(2.),
                3.,
                Stroke::new(2., theme(&view.style).sel),
                egui::StrokeKind::Outside,
            );
        }
        let layer = ui.layer_id();
        let start = shape_idx(ui, layer);
        if c.panel.is_some() {
            draw_authored_face(editor, view, ui, xf, drawn, id, c, face);
        } else {
            draw_default_face(editor, view, ui, drawn, id, c, &snapshot, rect);
        }
        // Card titles and face labels read through the cables, as on module faces.
        let body = (layer.order != egui::Order::Foreground).then_some(rect);
        note_face(view, ui, layer, format!("composite:{id}:body"), start, body);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_default_face(
    editor: &mut PatchEditor,
    view: &mut UiState,
    ui: &mut egui::Ui,
    drawn: &mut Drawn,
    id: kabl_core::CompositeId,
    c: &kabl_core::Composite,
    snapshot: &PatchState,
    rect: Rect,
) {
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("composite-face", id)),
        |ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width((rect.width() - 16.0).max(120.0));
                ui.set_max_height(rect.height() - 16.0);
                ui.spacing_mut().slider_width = (rect.width() - 92.0).max(20.0);
                ui.set_clip_rect(ui.clip_rect().intersect(rect.expand(4.0)));
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(names::composite_title(snapshot, id)).strong(),
                    )
                    .selectable(false),
                );
                let r = ui.small_button("Edit face");
                view.record(format!("composite:{id}:design"), r.rect);
                if r.clicked() {
                    panels::open(view, id, c);
                }
                let r = ui.button("Inspect internals");
                view.record(format!("composite:{id}:open"), r.rect);
                if r.clicked() {
                    view.enter_composite(editor.state(), id);
                }
                // What the header and frame leave of the card; the scroll area's own minimum
                // height would otherwise push the list past it.
                egui::ScrollArea::vertical()
                    .min_scrolled_height(0.0)
                    .max_height((rect.bottom() - 8.0 - ui.cursor().top()).max(0.0))
                    .show_owned(ui, |ui| {
                        for (&key, e) in &c.ports {
                            let dir = composites::direction(snapshot, &e.target)
                                .unwrap_or(PortDirection::Input);
                            let label = port_text(dir, &names::exposure_label(snapshot, e), " ");
                            let r = ui.button(label);
                            if !ui.clip_rect().intersects(r.rect) {
                                continue;
                            }
                            // Only the part inside the list is a hit target and a cable dock.
                            let vis = r.rect.intersect(ui.clip_rect());
                            view.record(format!("composite:{id}:port:{key}"), vis);
                            match &e.target {
                                PortRef::Module { id, port } => {
                                    drawn.ports.insert((*id, dir, port.clone()), vis.center());
                                    view.record(
                                        format!(
                                            "{}:{id}.{port}",
                                            if dir == PortDirection::Output {
                                                "out"
                                            } else {
                                                "in"
                                            }
                                        ),
                                        vis,
                                    );
                                }
                                PortRef::CableParam { .. } => {}
                                PortRef::Param { id, param } => {
                                    view.record(format!("knob:{id}.{param}"), vis);
                                    for (&cid, cable) in &snapshot.cables {
                                        if cable.to == e.target {
                                            drawn.plugs.push((cid, vis.center()));
                                        }
                                    }
                                }
                            }
                            for t in &e.also {
                                register_face_port(drawn, t, dir, vis.center(), snapshot);
                            }
                            if r.clicked() {
                                if dir == PortDirection::Output {
                                    view.pending_output = Some(e.target.clone());
                                    view.last_message =
                                        Some("Choose an input to connect this output.".into());
                                } else if let Some(from) = view.pending_output.take() {
                                    let open = &view.composites.open;
                                    composites::connect(editor, open, from, e.target.clone());
                                }
                            }
                            let st = view.style.clone();
                            kit::context_menu(&r, &st, |ui| {
                                if kit::menu_item(ui, &st, "Inspect bound module", false).clicked()
                                {
                                    let leaf = e.target.module_id().unwrap_or_default();
                                    let owner = editor
                                        .state()
                                        .composites
                                        .iter()
                                        .find(|(_, c)| c.members.contains(&leaf))
                                        .map_or(id, |(&id, _)| id);
                                    view.enter_composite(editor.state(), owner);
                                    view.selected_module = Some(leaf);
                                    view.reveal = Some(leaf);
                                    view.drawer_open = true;
                                    ui.close();
                                }
                            });
                        }
                        for (&key, e) in &c.controls {
                            if let PortRef::CableParam { cable, .. } = &e.target {
                                ui.label(&e.label);
                                panels::route_amount_editor(
                                    editor,
                                    view,
                                    ui,
                                    *cable,
                                    format!("composite:{id}:control:{key}"),
                                );
                            }
                            if let PortRef::Param { id: leaf, param } = &e.target {
                                if let Some(info) = registry::info_for(&snapshot.modules[leaf].kind)
                                {
                                    if let Some(param) =
                                        info.params.iter().find(|p| p.name == param)
                                    {
                                        ui.label(names::exposure_label(snapshot, e));
                                        perform::control_editor(
                                            editor,
                                            view,
                                            ui,
                                            e,
                                            Some(format!("composite:{id}:control:{key}")),
                                        );
                                        if ui.small_button("Reveal target / routes").clicked() {
                                            view.enter_composite(editor.state(), id);
                                            view.inspected = Some((*leaf, param.name.into()));
                                            view.reveal = Some(*leaf);
                                            view.drawer_open = true;
                                        }
                                    }
                                }
                            }
                            // A control scrolled out of view is not a hit target.
                            let ckey = format!("composite:{id}:control:{key}");
                            if let Some(r) = view.frame_hits.get_mut(&ckey) {
                                let vis = r.intersect(ui.clip_rect());
                                if vis.is_positive() {
                                    *r = vis;
                                } else {
                                    view.frame_hits.remove(&ckey);
                                }
                            }
                        }
                    });
            });
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_authored_face(
    editor: &mut PatchEditor,
    view: &mut UiState,
    ui: &mut egui::Ui,
    xf: Xf,
    drawn: &mut Drawn,
    id: kabl_core::CompositeId,
    c: &kabl_core::Composite,
    face: Rect,
) {
    use kabl_core::panel::{Kind, Source};
    let panel = c.panel.as_ref().unwrap();
    let mut th = theme::panel_theme(&view.style, "filter.svf");
    // The caller passes the compact slot or the whole face; the design page always the whole.
    let folded = face.width() < panel.width;
    let rect = xf.r(face);
    let z = xf.zoom;
    let painter = ui.painter_at(rect.intersect(ui.clip_rect()));
    kit::face::surface(&painter, &view.style, rect, th.panel, th.panel_edge, z);
    let art = if view.dark { &panel.dark } else { &panel.light };
    let mut missing = art.is_none();
    if let Some(art) = art {
        let key = (id, view.dark);
        let changed = view
            .panels
            .textures
            .get(&key)
            .is_none_or(|(old, _, _)| old != art);
        if changed {
            view.panels.textures.remove(&key);
            match panels::decode_art(art) {
                Ok(image) => {
                    let size = [image.width() as usize, image.height() as usize];
                    let tex = ui.ctx().load_texture(
                        format!("panel-{id}-{}", view.dark),
                        egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
                        egui::TextureOptions::LINEAR,
                    );
                    let pixel = image.get_pixel(0, 0).0;
                    let tone = Color32::from_rgb(pixel[0], pixel[1], pixel[2]);
                    view.panels.textures.insert(key, (art.clone(), tex, tone));
                }
                Err(_) => missing = true,
            }
        }
        if let Some((_, tex, tone)) = view.panels.textures.get(&key) {
            th.panel = *tone;
            let linear = |v: u8| {
                let x = v as f32 / 255.0;
                if x <= 0.04045 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            };
            let luminance =
                0.2126 * linear(tone.r()) + 0.7152 * linear(tone.g()) + 0.0722 * linear(tone.b());
            th.ink = if luminance > 0.179 {
                Color32::BLACK
            } else {
                Color32::WHITE
            };
            th.ink2 = th.ink;
            // Folded, the artwork is cut at the compact edge, not squeezed into it.
            painter.image(
                tex.id(),
                xf.r(Rect::from_min_size(face.min, vec2(panel.width, PANEL_H))),
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }
    // A quiet printed header also provides guaranteed contrast over arbitrary art.
    let header = xf.r(Rect::from_min_size(face.min, vec2(face.width(), 60.0)));
    painter.rect_filled(header, 0.0, th.panel);
    // Public controls and repair, one word at the title row's right end, clear of the jacks'
    // cables. "Repair" means the artwork is missing; hover says the rest.
    let (word, hint) = if missing {
        ("Repair", "No artwork · Public controls / repair")
    } else {
        ("Help", "More controls / help")
    };
    let word = painter.layout_no_wrap(word.into(), egui::FontId::proportional(11.0 * z), th.ink);
    let fallback = Rect::from_min_size(
        pos2(
            header.right() - (word.size().x + 22.0 * z),
            header.top() + 6.0 * z,
        ),
        vec2(word.size().x + 12.0 * z, 22.0 * z),
    );
    // The whole title when the card has room for it; cut with an ellipsis otherwise, the full
    // name on hover.
    let mut job = egui::text::LayoutJob::simple_singleline(
        c.name.to_uppercase(),
        egui::FontId::proportional(15.0 * z),
        th.ink,
    );
    job.wrap =
        egui::text::TextWrapping::truncate_at_width(fallback.left() - header.left() - 20.0 * z);
    let galley = painter.layout_job(job);
    let at = egui::Align2::LEFT_CENTER
        .anchor_size(header.left_top() + vec2(12.0, 17.0) * z, galley.size());
    if galley.elided {
        ui.interact(at, Id::new(("face-title", id)), Sense::hover())
            .on_hover_text(&c.name);
    }
    painter.galley(at.min, galley, th.ink);
    let open = Rect::from_min_size(
        header.left_top() + vec2(10.0, 31.0) * z,
        vec2(112.0, 23.0) * z,
    );
    let r = ui.interact(open, Id::new(("face-internals", id)), Sense::click());
    view.record(format!("composite:{id}:open"), open);
    text(
        &painter,
        open.center(),
        egui::Align2::CENTER_CENTER,
        "Inspect internals",
        11.0 * z,
        th.ink2,
        false,
    );
    if r.clicked() {
        view.enter_composite(editor.state(), id);
    }
    let edit = Rect::from_min_size(
        pos2(header.right() - 66.0 * z, header.top() + 31.0 * z),
        vec2(56.0, 23.0) * z,
    );
    let r = ui.interact(edit, Id::new(("face-design", id)), Sense::click());
    view.record(format!("composite:{id}:design"), edit);
    if r.hovered() {
        text(
            &painter,
            edit.center(),
            egui::Align2::CENTER_CENTER,
            "Edit face",
            11.0 * z,
            th.ink2,
            false,
        );
    }
    if r.clicked() {
        panels::open(view, id, c);
    }
    let r = ui
        .interact(fallback, Id::new(("face-fallback", id)), Sense::click())
        .on_hover_text(hint);
    view.record(format!("composite:{id}:fallback"), fallback);
    painter.galley(fallback.center() - word.size() / 2.0, word, th.ink);
    if r.clicked() {
        view.panels.fallback = Some(id);
    }
    // The rack shows the expand chip in its reserved rect when anything is past the fold.
    let more = panel
        .placements
        .values()
        .filter(|p| panel.folded(p))
        .count();
    let chip = panel.compact_width.filter(|_| more > 0);
    if let Some(w) = chip {
        let at = face.min + vec2(w - kabl_core::panel::CHIP_X, kabl_core::panel::CHIP_Y);
        let size = kabl_core::panel::CHIP;
        let r = xf.r(Rect::from_min_size(at, vec2(size.0, size.1)));
        let resp = ui.interact(r, Id::new(("face-more", id)), Sense::click());
        view.record(format!("composite:{id}:more"), r);
        // The module chip's look: outlined pill, accent on hover.
        let roles = &view.style.roles;
        painter.rect_stroke(
            r,
            CornerRadius::same((r.height() / 2.0) as u8),
            Stroke::new(
                1.0,
                if resp.hovered() {
                    roles.accent
                } else {
                    face_edge(&view.style)
                },
            ),
            egui::StrokeKind::Inside,
        );
        let label = if folded {
            format!("+{more}")
        } else {
            "Less".into()
        };
        text(
            &painter,
            r.center(),
            egui::Align2::CENTER_CENTER,
            &label,
            11.0 * z,
            roles.text2,
            true,
        );
        let resp = resp.on_hover_text(if folded {
            "Show the whole face"
        } else {
            "Show the compact face"
        });
        if resp.clicked() {
            if folded {
                view.expand_composite(id);
            } else {
                view.expanded_composites.remove(&id);
            }
        }
    }
    // Cables to unplaced ports still dock where the fallback strip was: bottom centre, left of
    // the chip.
    let dock = xf.p(pos2(
        face.left() + 8.0 + chip.map_or(face.width() - 16.0, |w| w - 78.0) / 2.0,
        face.bottom() - 17.0,
    ));
    for (&key, e) in &c.ports {
        if !panel.placements.contains_key(&key) {
            let dir =
                composites::direction(editor.state(), &e.target).unwrap_or(PortDirection::Input);
            for t in e.targets() {
                register_face_port(drawn, t, dir, dock, editor.state());
            }
        }
    }
    let rack = names::rack_names(editor.state());
    for (&key, p) in panel
        .placements
        .iter()
        .filter(|(_, p)| !folded || !panel.folded(p))
    {
        let footprint = Rect::from_min_size(face.min + vec2(p.x, p.y), vec2(p.width, p.height));
        let screen = xf.r(footprint);
        if p.kind == Kind::Display {
            let now = ui.input(|i| i.time);
            panels::face_display(
                editor, view, &painter, xf, id, key, p, footprint, th.panel, now,
            );
            continue;
        }
        if p.kind == Kind::Button {
            // A pad in the cue-pad look, lit as the cue, bank or snapshot its chain ends on.
            let (on, queued) = panels::lit(view, editor.state(), id, p);
            let name = panels::face_button_name(editor.state(), id, p);
            let now = ui.input(|i| i.time);
            let hit = format!("composite:{id}:button:{key}");
            if pad(view, ui, &painter, z, hit, screen, &name, on, queued, now).clicked() {
                panels::press(editor, view, id, key);
            }
            continue;
        }
        if p.kind == Kind::Snapshots {
            // One pad per snapshot in list order, the last recalled lit.
            let snaps: Vec<(u64, String)> =
                c.snapshots.iter().map(|s| (s.id, s.name.clone())).collect();
            let gap = 6.0 * z;
            let w = (screen.width() - gap * (snaps.len().max(1) - 1) as f32)
                / snaps.len().max(1) as f32;
            let now = ui.input(|i| i.time);
            for (i, (snap, name)) in snaps.into_iter().enumerate() {
                let r = Rect::from_min_size(
                    screen.min + vec2((w + gap) * i as f32, 0.0),
                    vec2(w, screen.height()),
                );
                let on = view.last_snapshot.get(&id) == Some(&snap);
                let hit = format!("composite:{id}:snapshot:{key}.{snap}");
                if pad(view, ui, &painter, z, hit, r, &name, on, false, now).clicked() {
                    snapshots::recall(editor, view, id, snap);
                }
            }
            continue;
        }
        if let Some((module, _)) = panels::block(p.kind) {
            // The module's own block, keyed apart from its face. Core prunes a block whose
            // module is removed; a frame in between draws nothing.
            let Some(Source::Module { id: leaf, .. }) = p.source else {
                continue;
            };
            if editor.state().modules.get(&leaf).map(|m| m.kind.as_str()) != Some(module) {
                continue;
            }
            let prefix = format!("composite:{id}:");
            let now = ui.input(|i| i.time);
            match p.kind {
                Kind::CuePads => draw_cues(
                    editor, view, ui, &painter, xf, &prefix, leaf, footprint, now,
                ),
                Kind::Banks => draw_banks(
                    editor, view, ui, &painter, xf, &prefix, leaf, footprint, now, drawn,
                ),
                _ => draw_transport(view, ui, &painter, &th, xf, &prefix, leaf, footprint),
            }
            continue;
        }
        let local = ui.new_child(egui::UiBuilder::new().max_rect(screen).id_salt((
            "face-control",
            id,
            key,
        )));
        let mut local = local;
        local.set_clip_rect(ui.clip_rect().intersect(rect));
        if p.kind == Kind::Jack {
            let Some(e) = c.ports.get(&key) else { continue };
            let dir =
                composites::direction(editor.state(), &e.target).unwrap_or(PortDirection::Input);
            let center = pos2(screen.center().x, screen.bottom() - 19.0 * z);
            let resp = local.interact(
                Rect::from_center_size(center, vec2(30.0, 30.0) * z),
                Id::new(("face-port", id, key)),
                Sense::click_and_drag(),
            );
            view.record(format!("composite:{id}:port:{key}"), resp.rect);
            painter.circle_filled(center, 13.0 * z, th.skirt);
            painter.circle_stroke(center, 11.0 * z, Stroke::new(1.0 * z, th.nut_edge));
            painter.circle_filled(center, 7.0 * z, th.hole_c);
            if resp.hovered() || resp.has_focus() {
                painter.circle_stroke(center, 15.0 * z, Stroke::new(1.5, th.sel));
            }
            for t in e.targets() {
                register_face_port(drawn, t, dir, center, editor.state());
            }
            match &e.target {
                PortRef::Module { id: leaf, port } => view.record(
                    format!(
                        "{}:{leaf}.{port}",
                        if dir == PortDirection::Output {
                            "out"
                        } else {
                            "in"
                        }
                    ),
                    resp.rect,
                ),
                PortRef::Param { id: leaf, param } => {
                    view.record(format!("knob:{leaf}.{param}"), resp.rect)
                }
                PortRef::CableParam { .. } => {}
            }
            if resp.clicked() {
                if dir == PortDirection::Output {
                    view.pending_output = Some(e.target.clone());
                } else if let Some(from) = view.pending_output.take() {
                    composites::connect(editor, &view.composites.open, from, e.target.clone());
                }
            }
            if resp.drag_started() && dir == PortDirection::Output {
                view.port_drag = Some(e.target.clone());
            }
            if resp.drag_stopped() {
                if let Some(from) = view.port_drag.take() {
                    drawn.drop_at = resp.interact_pointer_pos().map(|at| (from, at));
                }
            }
            face_label(
                &painter,
                Rect::from_min_size(screen.min, vec2(screen.width(), 22.0 * z)),
                &port_text(
                    dir,
                    &names::exposure_label_in(editor.state(), &rack, e),
                    " ",
                ),
                z,
                &th,
            );
            resp.on_hover_ui(|ui| {
                ui.label(format!(
                    "{} · {}",
                    names::exposure_label_in(editor.state(), &rack, e),
                    names::target_text(editor.state(), &rack, &e.target)
                ));
            });
        } else {
            let Some(e) = c.controls.get(&key) else {
                continue;
            };
            let look = Look {
                z,
                ink: th.ink,
                ink2: th.ink2,
                slot: 76.0,
            };
            if let PortRef::CableParam { cable, .. } = &e.target {
                // `panels::check` allows a route's amount only as a knob.
                let Geo::Knob { c: cen, r } = panel_control_geo(face, p) else {
                    continue;
                };
                let value = Rect::from_min_size(
                    screen.min + vec2(0.0, 83.0) * z,
                    vec2(screen.width(), 24.0 * z),
                );
                painter.rect_filled(value, 2.0, th.panel);
                panels::face_route_knob(
                    editor,
                    view,
                    &mut local,
                    &painter,
                    *cable,
                    xf.p(cen),
                    r,
                    look,
                );
                let now = ui.input(|i| i.time);
                if let Some(col) = pulse_ink(view.macro_pulse_routes.contains(cable), now, th.sel) {
                    painter.circle_stroke(xf.p(cen), (r + 20.0) * z, Stroke::new(3.0 * z, col));
                }
                view.record(format!("composite:{id}:control:{key}"), screen);
                face_label(
                    &painter,
                    Rect::from_min_size(screen.min, vec2(screen.width(), 22.0 * z)),
                    &names::exposure_label_in(editor.state(), &rack, e),
                    z,
                    &th,
                );
                continue;
            }
            if e.mapping.is_some() {
                // `panels::check` draws a mapped control only as a knob or a slider.
                let (rect, knob) = match panel_control_geo(face, p) {
                    Geo::Knob { c: cen, r } => (screen, Some((xf.p(cen), r))),
                    Geo::Select { rect } => {
                        let rect = xf.r(rect);
                        painter.rect_filled(rect, 2.0, th.panel);
                        (rect, None)
                    }
                };
                if knob.is_some() {
                    painter.rect_filled(
                        Rect::from_min_size(
                            screen.min + vec2(0.0, 83.0) * z,
                            vec2(screen.width(), 24.0 * z),
                        ),
                        2.0,
                        th.panel,
                    );
                }
                panels::face_mapped(
                    editor,
                    view,
                    &mut local,
                    &painter,
                    (id, key, e),
                    (rect, knob),
                    look,
                );
                view.record(format!("composite:{id}:control:{key}"), screen);
                face_label(
                    &painter,
                    Rect::from_min_size(screen.min, vec2(screen.width(), 22.0 * z)),
                    &names::exposure_label_in(editor.state(), &rack, e),
                    z,
                    &th,
                );
                continue;
            }
            let PortRef::Param { id: leaf, param } = &e.target else {
                continue;
            };
            let Some(info) = registry::info_for(&editor.state().modules[leaf].kind) else {
                continue;
            };
            let Some(param) = info.params.iter().find(|p| p.name == param) else {
                continue;
            };
            let vertical = view.vertical_sliders;
            // Contrast plates guarantee labels and values remain usable over any supplied image.
            if p.kind == Kind::Slider {
                if let Geo::Select { rect } = panel_control_geo(face, p) {
                    painter.rect_filled(xf.r(rect), 2.0, th.panel);
                }
            }
            if p.kind == Kind::Knob {
                let value = Rect::from_min_size(
                    screen.min + vec2(0.0, 83.0) * z,
                    vec2(screen.width(), 24.0 * z),
                );
                painter.rect_filled(value, 2.0, th.panel);
            }
            let plugs = match panel_control_geo(face, p) {
                Geo::Knob { c: cen, r } => routing::param_knob_named(
                    editor,
                    view,
                    &mut local,
                    &painter,
                    *leaf,
                    param,
                    xf.p(cen),
                    r,
                    look,
                    false,
                ),
                Geo::Select { rect } if p.kind == Kind::Slider => routing::face_slider(
                    editor,
                    view,
                    &mut local,
                    &painter,
                    *leaf,
                    param,
                    xf.r(rect),
                    look,
                    vertical,
                ),
                Geo::Select { rect } if p.kind == Kind::Toggle => panels::face_toggle(
                    editor,
                    view,
                    &mut local,
                    &painter,
                    *leaf,
                    param,
                    xf.r(rect),
                    look,
                ),
                Geo::Select { rect } => {
                    let icons = (p.kind == Kind::Icons)
                        .then(|| panels::icon_textures(view, ui.ctx(), id, key, &p.icons));
                    routing::stepped_selector(
                        editor,
                        view,
                        &mut local,
                        &painter,
                        *leaf,
                        info.kind,
                        param,
                        xf.r(rect),
                        look,
                        icons.as_deref(),
                    )
                }
            };
            drawn.plugs.extend(plugs);
            let now = ui.input(|i| i.time);
            if let Some(col) = view.pulse_on(*leaf, param.name, now, th.sel) {
                let ring = Stroke::new(3.0 * z, col);
                match panel_control_geo(face, p) {
                    Geo::Knob { c: cen, r } => {
                        painter.circle_stroke(xf.p(cen), (r + 20.0) * z, ring);
                    }
                    Geo::Select { rect } => {
                        painter.rect_stroke(
                            xf.r(rect).expand(5.0 * z),
                            CornerRadius::same(6),
                            ring,
                            egui::StrokeKind::Outside,
                        );
                    }
                }
            }
            view.record(format!("composite:{id}:control:{key}"), screen);
            // The design page's canvas draws this face under its own handles: no menu there.
            if view.panels.page.is_none() {
                perform::face_menu(
                    editor, view, &local, screen, id, key, *leaf, param.name, &e.label,
                );
            }
            face_label(
                &painter,
                Rect::from_min_size(screen.min, vec2(screen.width(), 22.0 * z)),
                &control_face_text(
                    &names::exposure_label_in(editor.state(), &rack, e),
                    info.kind,
                    param,
                ),
                z,
                &th,
            );
        }
    }
}

/// A port's text wherever it is listed or painted: the direction cue once, then `sep`, then the
/// label. A label that already opens or ends with the direction word ("In", "Input", "out R",
/// "Dry In") stands alone; a blank label leaves the bare cue.
pub(crate) fn port_text(dir: PortDirection, label: &str, sep: &str) -> String {
    let (cue, words) = if dir == PortDirection::Output {
        ("OUT", ["out", "output"])
    } else {
        ("IN", ["in", "input"])
    };
    let label = label.trim();
    let first = label.split_whitespace().next().unwrap_or("");
    let last = label.split_whitespace().next_back().unwrap_or("");
    if label.is_empty() {
        cue.to_string()
    } else if words
        .iter()
        .any(|w| first.eq_ignore_ascii_case(w) || last.eq_ignore_ascii_case(w))
    {
        label.to_string()
    } else {
        format!("{cue}{sep}{label}")
    }
}

/// The one name a face control carries: the author's label, else the param's own face label.
fn control_face_text(label: &str, kind: &str, param: &kabl_modules::ParamInfo) -> String {
    if label.trim().is_empty() {
        routing::face_label(kind, param)
    } else {
        label.to_string()
    }
}
/// A macro's name over its jack, on one line and ellipsized to `max_w`: names can be any
/// length, and neighbouring jacks' names must not run into each other. Also any other line of
/// text that must stay on one line.
pub(crate) fn jack_label(
    p: &egui::Painter,
    name: &str,
    font: egui::FontId,
    ink: Color32,
    max_w: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(name.into(), font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w);
    p.layout_job(job)
}

fn face_label(p: &egui::Painter, r: Rect, label: &str, z: f32, th: &Theme) {
    p.rect_filled(r, 2.0, th.panel);
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.into(),
        egui::FontId::proportional(12.0 * z),
        th.ink,
    );
    job.wrap.max_width = r.width() - 4.0 * z;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    p.galley(
        pos2(
            r.center().x - galley.size().x / 2.0,
            r.center().y - galley.size().y / 2.0,
        ),
        galley,
        th.ink,
    );
}
fn register_face_port(
    drawn: &mut Drawn,
    target: &PortRef,
    dir: PortDirection,
    at: Pos2,
    state: &PatchState,
) {
    match target {
        PortRef::Module { id, port } => {
            drawn.ports.insert((*id, dir, port.clone()), at);
        }
        PortRef::Param { .. } => {
            for (&cid, c) in &state.cables {
                if &c.to == target {
                    drawn.plugs.push((cid, at));
                }
            }
        }
        // A cable's own parameter has no face port: its routes live in the pattern editor.
        PortRef::CableParam { .. } => {}
    }
}

/// The text the sparse faces draw outside the display painter: the delay's time line in its
/// well and the output's peak readout under the Level knob.
#[allow(clippy::too_many_arguments)]
fn draw_sparse_labels(
    ui_state: &UiState,
    painter: &egui::Painter,
    th: &Theme,
    xf: Xf,
    m: &Placed,
    well: Rect,
    ink2: Color32,
    sync: Option<&'static str>,
) {
    let z = xf.zoom;
    match m.info.kind {
        "delay" => {
            let status = ui_state.delay_status.get(&m.id).copied();
            let (lock, ms) = status.unwrap_or((DelayLock::Unlocked, f32::NAN));
            let time = if ms.is_finite() {
                routing::fmt_value(&m.info.params[0], ms)
            } else {
                "...".into()
            };
            let word = match lock {
                DelayLock::Locked => sync.unwrap_or("sync"),
                DelayLock::Free => "free",
                DelayLock::Unlocked => "no clock",
                DelayLock::Held => "held",
            };
            // Without a status (audio not running) nothing was measured, the lock included.
            let line = status.map_or("...".into(), |_| format!("{word} · {time}"));
            text(
                painter,
                xf.p(pos2(well.right() - 8.0, well.top() + 12.0)),
                egui::Align2::RIGHT_CENTER,
                &line,
                10.0 * z,
                if lock == DelayLock::Locked {
                    th.gate
                } else {
                    ink2
                },
                true,
            );
        }
        "out" => {
            let c = pos2(112.0, 0.0);
            let peak = ui_state
                .meter
                .max_db
                .map_or("- dB".to_string(), |d| format!("{d:+.1} dB"));
            text(
                painter,
                xf.p(pos2(c.x, 190.0) + m.face.min.to_vec2()),
                egui::Align2::CENTER_CENTER,
                "PEAK",
                9.5 * z,
                ink2,
                true,
            );
            text(
                painter,
                xf.p(pos2(c.x, 208.0) + m.face.min.to_vec2()),
                egui::Align2::CENTER_CENTER,
                &peak,
                11.5 * z,
                th.ink,
                true,
            );
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::port_label;

    #[test]
    fn page_chips_follow_playback_until_one_is_picked() {
        let mut ui = super::UiState::default();
        ui.seq_steps.insert(7, 3);
        ui.follow_pages();
        assert_eq!(ui.edit_page[&7], 0);
        // The playhead crosses into steps 17-24 (index 16): page 3 follows.
        ui.seq_steps.insert(7, 16);
        ui.follow_pages();
        assert_eq!(ui.edit_page[&7], 2);
        ui.seq_steps.insert(7, 31);
        ui.follow_pages();
        assert_eq!(ui.edit_page[&7], 3);
        // A picked page stays while playback moves on; picking it again releases it.
        ui.pick_page(7, 1);
        ui.seq_steps.insert(7, 0);
        ui.follow_pages();
        assert_eq!(ui.edit_page[&7], 1);
        ui.pick_page(7, 1);
        ui.follow_pages();
        assert_eq!(ui.edit_page[&7], 0);
    }

    #[test]
    fn messages_become_toasts_of_the_right_severity() {
        use crate::kit::g4::Sev;
        let (sev, title, detail) = super::toast_for("Could not load patch: unknown module kind");
        assert_eq!((sev, title.as_str()), (Sev::Bad, "Could not load patch"));
        assert_eq!(detail.as_deref(), Some("unknown module kind"));
        assert_eq!(super::toast_for("Audio device busy").0, Sev::Warn);
        assert_eq!(super::toast_for("opened \"Evolving Pad\"").0, Sev::Good);
        // What was done is one quiet line, whatever is in the sound's name or the path.
        for done in [
            "opened \"Recipe: Filter Movement\"",
            "opened \"Lost Tape\" (stopped: press Start)",
            "opened \"The \"Failed: Error\" One\"",
            "saved \"Lost: an Error\" in Your Sounds",
            "saved to /sounds/Failed: Take 2",
            "loaded /sounds/Failed: Take 2",
            "renamed to \"Muted: Cannot\"",
            "Added Lost: Kick as a part; the keyboard plays the selected part.",
            "Added Loud; Lost as a part; the keyboard plays the selected part.",
            "opened \"Not Saved: Can't\"",
            "deleted \"Not Saved: Can't\"",
            "deleted \"Soft; Not Saved: Can't\" and 2 more",
            "deleted \"Soft Bass\"; the open patch is still in the rack, not saved anywhere",
        ] {
            let whole = (Sev::Good, done.to_string(), None);
            assert_eq!(super::toast_for(done), whole);
        }
        // A failure keeps its title and its whole reason, and a quoted name is never cut.
        for (msg, title, detail) in [
            ("couldn't add Kick: reason", "couldn't add Kick", "reason"),
            (
                "couldn't open: can't read the patch: bad line 3",
                "couldn't open",
                "can't read the patch: bad line 3",
            ),
            (
                "Output \"USB: 2\" not found: playing on the system default",
                "Output \"USB: 2\" not found",
                "playing on the system default",
            ),
            (
                "Output \"5\" Speaker\" not found: playing on the system default",
                "Output \"5\" Speaker\" not found",
                "playing on the system default",
            ),
            // Done, but with a failure to report after it.
            (
                "deleted \"Soft Bass\"; favorites/recents not saved: can't write /k/library.json: denied",
                "deleted \"Soft Bass\"; favorites/recents not saved",
                "can't write /k/library.json: denied",
            ),
            (
                "deleted \"Soft Bass\" and 2 more; favorites/recents not saved: can't write /k: denied",
                "deleted \"Soft Bass\" and 2 more; favorites/recents not saved",
                "can't write /k: denied",
            ),
            (
                "deleted \"Lost: 5\" Tom\"; the open patch is still in the rack, not saved anywhere; \
                 favorites/recents not saved: can't create /k: denied",
                "deleted \"Lost: 5\" Tom\"; the open patch is still in the rack, not saved anywhere; \
                 favorites/recents not saved",
                "can't create /k: denied",
            ),
        ] {
            let split = (Sev::Bad, title.to_string(), Some(detail.to_string()));
            assert_eq!(super::toast_for(msg), split);
        }
    }

    #[test]
    fn transport_readout_counts_bars_beats_and_ticks() {
        let mut editor = crate::PatchEditor::new();
        let mut view = super::UiState::default();
        assert!(super::transport_readout(editor.state(), &view).is_none());
        let id = editor.add_module("clock", kabl_core::Vec2 { x: 0.0, y: 0.0 });
        assert!(
            super::transport_readout(editor.state(), &view).is_none(),
            "no report yet"
        );
        editor.set_param(id, "bpm", 100.0);
        // Pulse 0 is 1 . 1 . 1; 4 pulses to a beat, 16 to a bar: pulse 37 is bar 3, beat 2, tick 2.
        view.clock_pos.insert(id, 0.0);
        assert_eq!(
            super::transport_readout(editor.state(), &view),
            Some((100.0, "1 . 1 . 1".into()))
        );
        view.clock_pos.insert(id, 37.9);
        assert_eq!(
            super::transport_readout(editor.state(), &view).unwrap().1,
            "3 . 2 . 2"
        );
    }

    #[test]
    fn macro_jack_names_never_overlap() {
        let mut e = crate::PatchEditor::new();
        let id = e.add_module("macro", kabl_core::Vec2 { x: 0.0, y: 0.0 });
        let face: Vec<_> = (3..=8)
            .map(|k| (id, crate::rack::face_key(&format!("m{k}")), Some(0.0)))
            .collect();
        e.set_presentation(&face);
        e.set_label(id, "name.m1", Some("Brightness".into()));
        e.set_label(id, "name.m2", Some("Space".into()));
        let l = crate::rack::layout(e.state(), &crate::rack::View::default());
        let m = l.get(id).unwrap();
        let st = crate::style::line_solid_default(true);
        let font = crate::kit::face::face_font(&st, crate::style::Role::Label, 1.0).unwrap();
        let ctx = egui::Context::default();
        let mut rects = Vec::new();
        // A frame only to load the fonts; its output (shapes, platform output) is not needed.
        let _ = ctx.run_ui(Default::default(), |ui| {
            for j in &m.jacks {
                let name = super::macro_name(e.state(), id, j.port.name).unwrap();
                let g = super::jack_label(
                    ui.painter(),
                    &name,
                    font.clone(),
                    egui::Color32::WHITE,
                    m.jack_room(j) - 4.0,
                );
                rects.push(egui::Align2::CENTER_CENTER.anchor_size(j.c, g.size()));
            }
        });
        assert_eq!(rects.len(), 2);
        assert!(
            rects[0].max.x < rects[1].min.x,
            "{:?} runs into {:?}",
            rects[0],
            rects[1]
        );
    }

    #[test]
    fn empty_rack_fit_keeps_import_coordinates_finite() {
        let mut view = super::UiState {
            canvas: egui::Rect::from_min_size(egui::pos2(0., 60.), egui::vec2(1280., 700.)),
            ..Default::default()
        };
        view.frame_world(egui::Rect::NOTHING, 1.5);
        assert!(view.pan.is_finite());
        assert!(view.zoom.is_finite());
        assert!(view.xf().p(egui::pos2(12., 10.)).is_finite());
    }

    #[test]
    fn authored_geometry_round_trips_zoom_and_desktop_scale() {
        let face = egui::Rect::from_min_size(egui::pos2(230., 380.), egui::vec2(420., 340.));
        let placement = kabl_core::panel::Placement {
            kind: kabl_core::panel::Kind::Knob,
            x: 112.,
            y: 72.,
            width: 84.,
            height: 110.,
            source: None,
            label: None,
            icons: Vec::new(),
        };
        let super::Geo::Knob { c, r } = super::panel_control_geo(face, &placement) else {
            panic!("knob")
        };
        assert_eq!(c, egui::pos2(384., 508.));
        assert_eq!(r, 26.);
        for zoom in [0.25, 0.82, 1., 1.25, 2.] {
            for scale in [1., 1.25, 1.5, 2.] {
                let xf = super::Xf {
                    origin: egui::pos2(31., 63.),
                    zoom,
                };
                let physical = xf.p(c) * scale;
                let hit = physical / scale;
                assert!(xf.inv(hit).distance(c) < 0.001);
                assert!(xf.r(super::Geo::Knob { c, r }.bounds()).contains(hit));
            }
        }
    }

    #[test]
    fn port_labels_read_like_panel_text() {
        assert_eq!(port_label("cutoff_cv"), "Cutoff CV");
        assert_eq!(port_label("resonance_cv"), "Res CV");
        assert_eq!(port_label("lp"), "LP");
        assert_eq!(port_label("in3"), "In 3");
        assert_eq!(port_label("velocity"), "Vel");
        assert_eq!(port_label("in"), "In");
        assert_eq!(port_label("a"), "A");
    }
}
