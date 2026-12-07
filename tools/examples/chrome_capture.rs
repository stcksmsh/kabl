//! Scene captures for the G5 chrome PRs: the real app (`kabl_ui::show`) with the factory sound
//! Acid Line, in the default Signal solid (dark) and Drafting solid (light) looks, at the three
//! window sizes of PLAN §8, for the Rack, Perform and Sounds scenes.
//!
//! `xvfb-run -a -s "-screen 0 1440x900x24" cargo run --release -p kabl-tools --example chrome_capture -- OUT_DIR [scene,scene|all] [theme]`
//!
//! Files: `OUT/<scene>__<dark|light>__<W>x<H>.png`. `theme` is a theme id (default
//! `kabl.line_solid`; `kabl.satin` for a before/after). Silent: no audio device is opened.
//! `KABL_CAPTURE_PATCH=DIR` (or a `.kabl` file) captures that patch, named in the header as its
//! metadata names it; with it, the `patch-face` scene opens composite `KABL_CAPTURE_FACE=ID`.
//! `KABL_CAPTURE_CABLES=signal|neutral|contrast|modulation` sets the "Cable colours" setting.
//! `KABL_CAPTURE_SIZE=WxH` captures one window size (at most 1440x900) instead of the three.
//! `KABL_CAPTURE_CUES=N` adds cues until each cues module has N.
//! `KABL_CAPTURE_GROUPS=1` adds two part groups with picks; on Perform one group cue plays and
//! one waits for the bar. `KABL_CAPTURE_HOVER_CUE=N` holds the pointer over cue N's pad (in
//! `cues-editor`, over its card).
//! In `cues-editor` it gives the scene's cues Drums and Stab groups with a section open;
//! `=conflict` adds a conflict and a refused pick, `=include` a new group's first-cue prompt.
//! `KABL_CAPTURE_MAPPING=1` turns on Perform's mapping view with a KeyLab Essential mk3 as input;
//! `=encoders` also drops the macros' learned CCs, so its encoders drive them.
use eframe::egui;
use egui::{Pos2, Rect};
use image::RgbaImage;
use kabl_ui::library::Library;
use kabl_ui::{show, PatchEditor, UiState};
use std::path::PathBuf;

const SIZES: [(u32, u32); 3] = [(1440, 900), (1280, 800), (1180, 680)];
const SCENES: [&str; 118] = [
    "rack",
    "patch-face",
    "composites",
    "composites-search",
    "dlg-rename-composite",
    "dlg-delete-composite",
    "perform",
    "sounds",
    "sounds-preview",
    "first-run",
    "first-run-knob",
    "first-run-macro",
    "first-run-sounds",
    "first-run-stopped",
    "first-run-no-output",
    "first-run-plugin",
    "drawer",
    "wavetable-editor",
    "seq-pattern-editor",
    "empty",
    "error",
    "cues-editor",
    "cues-face",
    "cable-pattern-editor",
    "compare",
    "explain",
    "inspect",
    "names-why-no-sound",
    "names-encapsulate",
    "learn",
    "learn-step",
    "learn-done",
    "learn-perform",
    "learn-daw-plugin",
    "learn-daw-standalone",
    "learn-voice",
    "learn-movement",
    "learn-reusable",
    "cable-routes-drawer",
    "cable-routes-rest",
    "cable-routes-opening",
    "file-open",
    "file-save",
    "file-empty",
    "file-recent",
    "menu-module",
    "menu-cable",
    "more-controls",
    "more-controls-face",
    "dlg-unsaved",
    "dlg-save-as",
    "dlg-save-error",
    "dlg-rename",
    "dlg-restore",
    "about",
    "design-page",
    "design-page-red-drop",
    "design-page-drag",
    "design-page-drag-red",
    "design-page-slider",
    "face-slider-h",
    "face-slider-v",
    "face-slider-mapped-h",
    "face-slider-mapped-v",
    "settings",
    "design-page-toggle",
    "face-toggle-off",
    "face-toggle-on",
    "face-toggle-mod",
    "design-page-icons",
    "design-page-icons-done",
    "face-icons-glyphs",
    "face-icons-glyphs-min",
    "face-icons-png",
    "face-icons-png-min",
    "face-display",
    "face-display-min",
    "design-page-displays",
    "face-buttons",
    "design-page-buttons",
    "face-snapshots",
    "design-page-snapshots",
    "face-blocks",
    "perform-face-pin",
    "drum-kit-rack",
    "drum-kit-face",
    "drum-kit-design",
    "sequenced-part-rack",
    "sequenced-part-face",
    "sequenced-part-design",
    "sequenced-part-sub-rack",
    "sequenced-part-sub-face",
    "sequenced-part-sub-design",
    "glue-bus-rack",
    "glue-bus-face",
    "glue-bus-design",
    "analog-voice-rack",
    "analog-voice-face",
    "analog-voice-design",
    "analog-voice-design-env",
    "tone-stage-rack",
    "tone-stage-face",
    "tone-stage-design",
    "amp-env-rack",
    "amp-env-face",
    "amp-env-design",
    "dual-osc-rack",
    "dual-osc-face",
    "dual-osc-design",
    "stereo-sum-rack",
    "stereo-sum-face",
    "stereo-sum-design",
    "face-compact",
    "face-compact-open",
    "design-page-fold",
    "settings-knobs-setup",
    "settings-knobs-saved",
    "settings-knobs-builtin",
];

/// The scenes on the performance patch's "Top" face with whole blocks; "face-compact" folds it
/// at 480 points, and "face-compact-open" opens the fold.
const BLOCKS: [&str; 5] = [
    "face-snapshots",
    "face-blocks",
    "perform-face-pin",
    "face-compact",
    "face-compact-open",
];

struct Job {
    scene: &'static str,
    dark: bool,
    size: (u32, u32),
}

/// What the UI holds once cue `n` of module `cues` was launched and reached its boundary: the
/// module's last cue and the active cue of each group the launch set.
fn launched_and_landed(
    ui: &mut UiState,
    state: &kabl_core::PatchState,
    cues: kabl_core::ModuleId,
    n: usize,
) {
    kabl_ui::cues::launched(ui, state, cues, n);
    for (_, a) in ui.cue_active.iter_mut().filter(|(k, _)| k.0 == cues) {
        a.at = None;
    }
}

struct App {
    jobs: Vec<Job>,
    i: usize,
    f: u32,
    dir: PathBuf,
    theme: String,
    editor: PatchEditor,
    ui: UiState,
    _user: tempfile::TempDir,
    /// The display scenes' engine, rendered offline a frame's worth at a time (no device).
    engine: Option<(kabl_engine::patch_engine::PatchEngine, basedrop::Collector)>,
    /// A control to inspect a few frames before the screenshot (the lanes mid-opening).
    inspect_later: Option<(kabl_core::ModuleId, String)>,
    /// `KABL_ANIM=1`: the lanes animation as frames on a fixed 60 fps clock (see `anim_step`).
    anim: bool,
    /// Frames since start, never reset: the fixed clock.
    tick: u64,
    /// Animation frames saved for this job.
    saved: u32,
    /// Input events for the next frame (a right-click that opens a context menu).
    inject: Vec<egui::Event>,
}

/// Lanes animation timeline, in 60 fps frames after the scene settles: rest 0.5 s, inspect,
/// open (180 ms) and hold 0.7 s, deselect, close and hold 0.5 s.
const ANIM_START: u32 = 12;
const ANIM_OPEN_AT: u32 = 30;
const ANIM_CLOSE_AT: u32 = 30 + 11 + 42;
const ANIM_FRAMES: u32 = ANIM_CLOSE_AT + 11 + 30;

#[path = "support/mockup.rs"]
mod mockup;
use mockup::mockup_patch;
#[path = "composite_gen/scene.rs"]
mod scene;
use scene::factory_patch;

fn patches() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../patches")
}

/// The `KABL_CAPTURE_PATCH` patch's browser metadata (`sound.toml`, or a `.kabl` file's metadata
/// frame), so the header names the patch captured.
fn capture_meta(path: &std::path::Path) -> kabl_ui::library::Meta {
    let text = if path.extension().is_some_and(|e| e == "kabl") {
        kabl_core::format::load_kabl_meta(path)
            .expect("capture patch")
            .1
    } else {
        // Example patches have no sound.toml: they are named after their folder below.
        let file = path.join(kabl_ui::library::META_FILE);
        file.exists()
            .then(|| std::fs::read_to_string(file).expect("capture patch metadata"))
    };
    let mut meta: kabl_ui::library::Meta = match text {
        Some(t) => toml::from_str(&t).expect("capture patch metadata"),
        None => Default::default(),
    };
    if meta.name.trim().is_empty() {
        meta.name = path.file_stem().unwrap().to_string_lossy().into_owned();
    }
    meta
}

/// A 110 Hz saw into the factory Tone Stage into the output, left to right along one row, so
/// the cables run into In at the face's left and out of Out at its right.
fn tone_stage_patch() -> PatchEditor {
    use kabl_core::{PortRef, Vec2};
    use kabl_ui::composites;
    let mut e = PatchEditor::new();
    let osc = e.add_module("osc.va", Vec2 { x: 24.0, y: 20.0 });
    e.set_param(osc, "waveform", 2.0);
    e.set_param(osc, "base_hz", 110.0);
    let out = e.add_module("out", Vec2 { x: 650.0, y: 20.0 });
    let bank = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../composites");
    let entry = composites::factory_entries(&bank)
        .into_iter()
        .find(|f| f.definition.id == "kabl.tone-stage" && f.definition.version == 1)
        .expect("kabl.tone-stage v1 is in the bank");
    let pkg = composites::read_factory(&entry).expect("read the definition");
    let id = composites::insert(&mut e, &pkg).expect("insert the composite");
    let mut c = e.state().composites[&id].clone();
    c.pos = Vec2 { x: 210.0, y: 20.0 };
    composites::set(&mut e, id, c).expect("move the composite");
    let port = |e: &PatchEditor, label: &str| {
        e.state().composites[&id]
            .ports
            .values()
            .find(|x| x.label == label)
            .expect("a port of Tone Stage")
            .target
            .clone()
    };
    let jack = |id, port: &str| PortRef::Module {
        id,
        port: port.into(),
    };
    let (i, o) = (port(&e, "In"), port(&e, "Out"));
    e.connect(jack(osc, "out"), i);
    e.connect(o, jack(out, "in"));
    e
}

/// A 110 Hz saw and a clock at 120 BPM into the factory Amp Env (the saw on In, the clock's gate
/// on Gate) into the output, so the cables run into In and Gate at the face's left and out of Out
/// at its right.
fn amp_env_patch() -> PatchEditor {
    use kabl_core::{PortRef, Vec2};
    use kabl_ui::composites;
    let mut e = PatchEditor::new();
    let osc = e.add_module("osc.va", Vec2 { x: 24.0, y: 20.0 });
    e.set_param(osc, "waveform", 2.0);
    e.set_param(osc, "base_hz", 110.0);
    let clock = e.add_module("clock", Vec2 { x: 24.0, y: 420.0 });
    e.set_param(clock, "bpm", 120.0);
    let out = e.add_module("out", Vec2 { x: 650.0, y: 20.0 });
    let bank = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../composites");
    let entry = composites::factory_entries(&bank)
        .into_iter()
        .find(|f| f.definition.id == "kabl.amp-env" && f.definition.version == 1)
        .expect("kabl.amp-env v1 is in the bank");
    let pkg = composites::read_factory(&entry).expect("read the definition");
    let id = composites::insert(&mut e, &pkg).expect("insert the composite");
    let mut c = e.state().composites[&id].clone();
    c.pos = Vec2 { x: 210.0, y: 20.0 };
    composites::set(&mut e, id, c).expect("move the composite");
    let port = |e: &PatchEditor, label: &str| {
        e.state().composites[&id]
            .ports
            .values()
            .find(|x| x.label == label)
            .expect("a port of Amp Env")
            .target
            .clone()
    };
    let jack = |id, port: &str| PortRef::Module {
        id,
        port: port.into(),
    };
    let (i, g, o) = (port(&e, "In"), port(&e, "Gate"), port(&e, "Out"));
    e.connect(jack(osc, "out"), i);
    e.connect(jack(clock, "gate"), g);
    e.connect(o, jack(out, "in"));
    e
}

/// A MIDI input's pitch into the factory Dual Osc's Pitch (both oscillators) and its Out into
/// the output, so the cables run into Pitch at the face's left and out of Out at its right.
fn dual_osc_patch() -> PatchEditor {
    use kabl_core::{PortRef, Vec2};
    use kabl_ui::composites;
    let mut e = PatchEditor::new();
    let keys = e.add_module("midi.in", Vec2 { x: 24.0, y: 20.0 });
    let out = e.add_module("out", Vec2 { x: 650.0, y: 20.0 });
    let bank = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../composites");
    let entry = composites::factory_entries(&bank)
        .into_iter()
        .find(|f| f.definition.id == "kabl.dual-osc" && f.definition.version == 1)
        .expect("kabl.dual-osc v1 is in the bank");
    let pkg = composites::read_factory(&entry).expect("read the definition");
    let id = composites::insert(&mut e, &pkg).expect("insert the composite");
    let mut c = e.state().composites[&id].clone();
    c.pos = Vec2 { x: 210.0, y: 20.0 };
    composites::set(&mut e, id, c).expect("move the composite");
    let port = |e: &PatchEditor, label: &str| {
        e.state().composites[&id]
            .ports
            .values()
            .find(|x| x.label == label)
            .expect("a port of Dual Osc")
            .target
            .clone()
    };
    let jack = |id, port: &str| PortRef::Module {
        id,
        port: port.into(),
    };
    let (p, o) = (port(&e, "Pitch"), port(&e, "Out"));
    composites::connect(&mut e, &Default::default(), jack(keys, "pitch"), p);
    e.connect(o, jack(out, "in"));
    e
}

/// A saw into a reverb into the factory Stereo Sum's In (the return) and the same saw on its Dry
/// In, its Out into the output: the card right after a reverb with a dry part, as in the
/// factory patches.
fn stereo_sum_patch() -> PatchEditor {
    use kabl_core::{PortRef, Vec2};
    use kabl_ui::composites;
    let mut e = PatchEditor::new();
    let saw = e.add_module("osc.va", Vec2 { x: 24.0, y: 20.0 });
    e.set_param(saw, "waveform", 2.0);
    e.set_param(saw, "base_hz", 110.0);
    let verb = e.add_module("reverb", Vec2 { x: 24.0, y: 420.0 });
    let out = e.add_module("out", Vec2 { x: 760.0, y: 20.0 });
    let bank = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../composites");
    let entry = composites::factory_entries(&bank)
        .into_iter()
        .find(|f| f.definition.id == "kabl.stereo-sum" && f.definition.version == 1)
        .expect("kabl.stereo-sum v1 is in the bank");
    let pkg = composites::read_factory(&entry).expect("read the definition");
    let id = composites::insert(&mut e, &pkg).expect("insert the composite");
    let mut c = e.state().composites[&id].clone();
    c.pos = Vec2 { x: 330.0, y: 20.0 };
    composites::set(&mut e, id, c).expect("move the composite");
    let port = |e: &PatchEditor, label: &str| {
        e.state().composites[&id]
            .ports
            .values()
            .find(|x| x.label == label)
            .expect("a port of Stereo Sum")
            .target
            .clone()
    };
    let jack = |id, port: &str| PortRef::Module {
        id,
        port: port.into(),
    };
    let (i, d, o) = (port(&e, "In"), port(&e, "Dry In"), port(&e, "Out"));
    e.connect(jack(saw, "out"), jack(verb, "in"));
    e.connect(jack(verb, "out"), i);
    composites::connect(&mut e, &Default::default(), jack(saw, "out"), d);
    e.connect(o, jack(out, "in"));
    e
}

/// The Perform mockup as a patch: a clock, four macros (Bite, Wash, Drive, Space on CC 20 to 23,
/// each moving two controls), three sequencers (Bass, Drums, Lead) and eight scenes, so the
/// capture compares like for like. `KABL_CAPTURE_FEW=1` captures the small cue-macros sound
/// instead.
fn perform_mockup_patch() -> PatchEditor {
    use kabl_core::PortRef;
    use kabl_ui::perform::{rename_pin, toggle_pin, BANKS, CUE_PADS, TRANSPORT};
    let mut e = PatchEditor::seed_from(&Default::default());
    let at = |x: f32, y: f32| kabl_core::Vec2 { x, y };
    let clock = e.add_module("clock", at(24.0, 20.0));
    e.set_param(clock, "bpm", 124.0);
    let seqs = [
        e.add_module("seq", at(244.0, 20.0)),
        e.add_module("seq", at(484.0, 20.0)),
        e.add_module("seq", at(724.0, 20.0)),
    ];
    let osc = e.add_module("osc.va", at(24.0, 320.0));
    let svf = e.add_module("filter.svf", at(244.0, 320.0));
    let adsr = e.add_module("env.adsr", at(464.0, 320.0));
    let mix = e.add_module("mixer", at(684.0, 320.0));
    let delay = e.add_module("delay", at(904.0, 320.0));
    let verb = e.add_module("reverb", at(1124.0, 320.0));
    let mac = e.add_module("macro", at(964.0, 20.0));
    let cues = e.add_module("cues", at(1184.0, 20.0));
    let m = |id, port: &str| PortRef::Module {
        id,
        port: port.to_string(),
    };
    // Bite is modulated: an LFO into the macro, so its dial shows a live dot.
    let lfo = e.add_module("lfo", at(1184.0, 320.0));
    e.connect_route(m(lfo, "out"), mac, "m1");
    let macros = [
        ("Bite", 0.62, [(svf, "cutoff_hz"), (adsr, "decay_ms")]),
        ("Wash", 0.35, [(verb, "decay_s"), (delay, "mix")]),
        ("Drive", 0.48, [(osc, "unison"), (mix, "level1")]),
        ("Space", 0.70, [(delay, "feedback"), (verb, "mix")]),
    ];
    for (k, (name, v, dst)) in macros.iter().enumerate() {
        let out = format!("m{}", k + 1);
        e.set_label(mac, &format!("name.{out}"), Some((*name).into()));
        e.set_param(mac, &out, *v);
        e.set_param(mac, &format!("cc.{out}"), (20 + k) as f32);
        for &(to, param) in dst {
            e.connect_route(m(mac, &out), to, param);
        }
        toggle_pin(&mut e, mac, &out);
    }
    // Step levels (percent) of the first eight steps of each lane in the mockup; the second
    // eight repeat them at 85 % (the mockup's 16 steps).
    let lanes: [(&str, [f32; 8]); 3] = [
        ("Bass", [90.0, 50.0, 0.0, 70.0, 100.0, 30.0, 0.0, 80.0]),
        ("Drums", [100.0, 0.0, 60.0, 0.0, 100.0, 0.0, 60.0, 30.0]),
        ("Lead", [0.0, 70.0, 0.0, 70.0, 0.0, 90.0, 0.0, 50.0]),
    ];
    for (&s, (name, levels)) in seqs.iter().zip(lanes) {
        // Every bank plays the lane (the playing bank is the one the lane shows).
        for prefix in ["", "b.", "c.", "d."] {
            e.set_param(s, &format!("{prefix}length"), 16.0);
            for k in 0..16 {
                let v = levels[k % 8] * if k < 8 { 1.0 } else { 0.85 };
                e.set_param(s, &format!("{prefix}v{}", k + 1), v);
                e.set_param(
                    s,
                    &format!("{prefix}g{}", k + 1),
                    if v > 0.0 { 1.0 } else { 0.0 },
                );
            }
        }
        toggle_pin(&mut e, s, BANKS);
        rename_pin(&mut e, s, BANKS, name);
    }
    toggle_pin(&mut e, clock, TRANSPORT);
    // Scene -> banks of (Bass, Drums, Lead). Scene 3 plays, scene 4 is queued.
    let scenes = [
        ("Intro", [0, 0, 0]),
        ("Build", [0, 0, 1]),
        ("Drop", [1, 0, 2]),
        ("Break", [2, 1, 0]),
        ("Verse", [0, 1, 1]),
        ("Lift", [1, 1, 2]),
        ("Outro", [2, 2, 0]),
        ("Fill", [3, 3, 3]),
    ];
    for (i, (name, banks)) in scenes.iter().enumerate() {
        let n = i + 1;
        e.set_label(cues, &format!("cue{n}"), Some((*name).into()));
        e.set_param(cues, &format!("cue{n}.on"), 1.0);
        e.set_param(cues, &format!("cue{n}.clock"), clock as f32);
        for (&s, &b) in seqs.iter().zip(banks) {
            e.set_param(cues, &format!("cue{n}.seq.{s}"), b as f32);
        }
    }
    toggle_pin(&mut e, cues, CUE_PADS);
    e
}

impl App {
    fn prepare(&mut self) {
        // The design page drag scenes end with the button held: let it go.
        if self.i > 0 && self.jobs[self.i - 1].scene.starts_with("design-page-drag") {
            self.inject.push(egui::Event::PointerButton {
                pos: Pos2::ZERO,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let j = &self.jobs[self.i];
        // KABL_CAPTURE_PATCH=DIR (or a .kabl file) captures another patch than the mockup's.
        self.editor = match std::env::var("KABL_CAPTURE_PATCH") {
            Ok(d) if d.ends_with(".kabl") => PatchEditor::from_log(
                kabl_core::format::load_kabl(std::path::Path::new(&d)).expect("capture patch"),
            ),
            Ok(d) => PatchEditor::from_log(
                kabl_core::load(std::path::Path::new(&d)).expect("capture patch"),
            ),
            // KABL_CAPTURE_START=1 captures the first-run start patch in every scene.
            Err(_) if std::env::var("KABL_CAPTURE_START").is_ok() => {
                kabl_ui::first_run::start_patch()
            }
            // Perform needs pins, cues and macros: the cue-macros sound, with its sequencers'
            // banks pinned too.
            Err(_) if j.scene == "perform" && std::env::var("KABL_CAPTURE_FEW").is_err() => {
                perform_mockup_patch()
            }
            Err(_) if j.scene == "perform" => {
                let dir = patches().join("cue-macros");
                let mut e = PatchEditor::from_log(kabl_core::load(&dir).expect("cue-macros"));
                let seqs: Vec<_> = e
                    .state()
                    .modules
                    .iter()
                    .filter(|(_, m)| m.kind == "seq")
                    .map(|(&id, _)| id)
                    .collect();
                for id in seqs {
                    if !kabl_ui::perform::is_pinned(e.state(), id, kabl_ui::perform::BANKS) {
                        kabl_ui::perform::toggle_pin(&mut e, id, kabl_ui::perform::BANKS);
                    }
                    // The sound leaves every step at its default (100 % level and chance):
                    // vary them so the lane shows what it can.
                    for (k, (v, r)) in [
                        (100.0, 100.0),
                        (55.0, 70.0),
                        (0.0, 100.0),
                        (80.0, 100.0),
                        (100.0, 60.0),
                        (35.0, 100.0),
                        (90.0, 80.0),
                        (60.0, 100.0),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        e.set_param(id, &format!("v{}", k + 1), v);
                        e.set_param(id, &format!("r{}", k + 1), r);
                    }
                    // Scenes 1 to 4 launch banks A to D of this sequencer.
                    let cues: Vec<_> = e
                        .state()
                        .modules
                        .iter()
                        .filter(|(_, m)| m.kind == "cues")
                        .map(|(&c, _)| c)
                        .collect();
                    for c in cues {
                        for k in 1..=4u32 {
                            e.set_param(c, &format!("cue{k}.seq.{id}"), (k - 1) as f32);
                        }
                    }
                }
                e
            }
            Err(_) if j.scene.starts_with("drum-kit") => factory_patch("drum-kit"),
            Err(_) if j.scene.starts_with("glue-bus") => factory_patch("glue-bus"),
            Err(_) if j.scene.starts_with("analog-voice") => factory_patch("analog-voice"),
            Err(_) if j.scene.starts_with("tone-stage") => tone_stage_patch(),
            Err(_) if j.scene.starts_with("amp-env") => amp_env_patch(),
            Err(_) if j.scene.starts_with("dual-osc") => dual_osc_patch(),
            Err(_) if j.scene.starts_with("stereo-sum") => stereo_sum_patch(),
            Err(_) if j.scene.starts_with("sequenced-part-sub") => {
                factory_patch("sequenced-part-sub")
            }
            Err(_) if j.scene.starts_with("sequenced-part") => factory_patch("sequenced-part"),
            // The button scenes need a clock and sequencers: the performance patch.
            Err(_) if j.scene.contains("-buttons") || BLOCKS.contains(&j.scene) => {
                PatchEditor::from_log(
                    kabl_core::load(&patches().join("performance")).expect("performance"),
                )
            }
            Err(_) => mockup_patch(j.scene == "wavetable-editor"),
        };
        // KABL_CAPTURE_CUES=N: add cues to each cues module until it has N.
        if let Some(want) = std::env::var("KABL_CAPTURE_CUES")
            .ok()
            .and_then(|n| n.parse::<usize>().ok())
        {
            let ids: Vec<_> = self
                .editor
                .state()
                .modules
                .iter()
                .filter(|(_, m)| m.kind == "cues")
                .map(|(&id, _)| id)
                .collect();
            for id in ids {
                while kabl_ui::cues::cues(self.editor.state(), id).len() < want {
                    if kabl_ui::cues::add(&mut self.editor, id, &|_| 0).is_none() {
                        break;
                    }
                }
            }
        }
        // KABL_CAPTURE_MAPPING=encoders: the macros lose their learned CCs, so the KeyLab's
        // encoders drive them and the mapping view shows E1-E8.
        if std::env::var("KABL_CAPTURE_MAPPING").is_ok_and(|m| m == "encoders") {
            let macros: Vec<_> = (self.editor.state().modules.iter())
                .filter(|(_, m)| m.kind == "macro")
                .map(|(&id, _)| id)
                .collect();
            for id in macros {
                for k in 1..=8 {
                    kabl_ui::perform::unlearn(&mut self.editor, id, &format!("m{k}"));
                }
            }
        }
        // KABL_CAPTURE_GROUPS=1: each cues module gets the mockup's part groups, Drums and Stab,
        // of four macro-only cues each, and its first five sections pick one cue of each.
        if std::env::var("KABL_CAPTURE_GROUPS").is_ok() {
            use kabl_ui::cues;
            let state = self.editor.state();
            let kind = |k: &str| -> Vec<kabl_core::ModuleId> {
                let mut ids: Vec<_> = state
                    .modules
                    .iter()
                    .filter(|(_, m)| m.kind == k)
                    .map(|(&id, _)| id)
                    .collect();
                ids.sort();
                ids
            };
            let (ids, seqs, macs) = (kind("cues"), kind("seq"), kind("macro"));
            for id in ids {
                let mac = macs[0];
                let sections: Vec<usize> = cues::cues(self.editor.state(), id)
                    .iter()
                    .map(|c| c.n)
                    .collect();
                let mut groups = Vec::new();
                for (name, names) in [
                    ("Drums", ["Four", "Hats off", "Broken", "Full"]),
                    ("Stab", ["Low", "Rise", "Squeal", "Ring"]),
                ] {
                    let g = cues::add_group(&mut self.editor, id).expect("a free group");
                    cues::rename_group(&mut self.editor, id, g, name);
                    let mut mine = Vec::new();
                    for (k, cue) in names.iter().enumerate() {
                        let n = cues::add(&mut self.editor, id, &|_| 0).expect("a free cue");
                        for &s in &seqs {
                            cues::set_target(&mut self.editor, id, n, s, None);
                        }
                        let v = 0.25 * (k + 1) as f32;
                        cues::set_macro(&mut self.editor, id, n, mac, k as u8, Some(v));
                        cues::rename(&mut self.editor, id, n, cue);
                        cues::set_group(&mut self.editor, id, n, g);
                        mine.push(n);
                    }
                    groups.push((g, mine));
                }
                // (Drums, Stab) places each section picks, as in the mockup.
                let picks = [(1, 1), (4, 2), (3, 3), (2, 1), (3, 4)];
                for (&s, (d, t)) in sections.iter().zip(picks) {
                    for ((g, mine), k) in groups.iter().zip([d, t]) {
                        cues::set_pick(&mut self.editor, id, s, *g, Some(mine[k - 1]));
                    }
                }
            }
        }
        let mut ui = UiState::default();
        ui.theme = self.theme.clone();
        ui.dark = j.dark;
        ui.cable_palette = std::env::var("KABL_CAPTURE_CABLES").ok().and_then(|k| {
            kabl_ui::style::CablePalette::ALL
                .into_iter()
                .find(|p| p.key() == k)
        });
        ui.status_meter = true;
        // The mockup's status bar readouts, as a host would feed them.
        ui.status_cpu = Some(6.0);
        ui.status_buffer = Some(128);
        ui.status_voices = Some((4, 8));
        // The mockup: -9.4 dB peak on both channels, KeyStep on the MIDI input.
        ui.meter.level = [0.34, 0.34];
        ui.meter.max_db = Some(-9.4);
        ui.midi_input = Some("KeyStep".into());
        ui.library = Some(Library::open(
            Some(kabl_ui::library::built_factory_dir()),
            self._user.path().to_path_buf(),
        ));
        // The file browser's Sounds place needs the user's sounds folder.
        std::fs::create_dir_all(self._user.path().join("sounds")).unwrap();
        if j.scene == "sounds-preview" {
            // A player whose audio end nobody listens to: the clip renders for real, the
            // playing state is driven by hand in `update`.
            let collector: &'static basedrop::Collector =
                Box::leak(Box::new(basedrop::Collector::new()));
            let (player, voice) = kabl_ui::sound_preview::channel(collector.handle());
            std::mem::forget(voice);
            ui.browser.clips.attach(Some(player));
            ui.sample_rate = 48000.0;
        }
        if j.scene == "sounds" || j.scene == "sounds-preview" {
            ui.browser.selected = Some("factory:presets/acid-line".into());
            // The mockup narrows the Factory shelf to Bass; Acid Line is a Groove sound here.
            ui.browser.filter = kabl_ui::browser::Filter::Factory;
            ui.browser.category = Some("Groove".into());
        }
        let meta = std::env::var("KABL_CAPTURE_PATCH")
            .map(|d| capture_meta(std::path::Path::new(&d)))
            .unwrap_or_else(|_| kabl_ui::library::Meta {
                name: "Acid Line".into(),
                category: "Bass".into(),
                ..Default::default()
            });
        let mut doc = kabl_ui::browser::Doc::new(
            &meta.name,
            kabl_ui::browser::DocOrigin::Library("factory:acid-line".into()),
            self.editor.state(),
        );
        doc.meta.category = meta.category;
        ui.doc = Some(doc);
        ui.browser_open = j.scene == "sounds" || j.scene == "sounds-preview";
        if j.scene.contains("composite") {
            // Two of the user's own composites: copies of factory Space and Glue Bus under user
            // ids and names, as publish would write them.
            let bank = kabl_ui::composites::find_factory_bank().expect("factory composites");
            for (name, id, title) in [
                ("space", "kabl-1-1-1", "Wide Room"),
                ("glue-bus", "kabl-1-1-2", "Drum Glue"),
            ] {
                let entry = kabl_ui::composites::factory_entries(&bank)
                    .into_iter()
                    .find(|e| e.definition.id == format!("kabl.{name}"))
                    .unwrap();
                let mut pkg = kabl_ui::composites::read_factory(&entry).unwrap();
                let root = pkg.patch.composites.get_mut(&pkg.root).unwrap();
                root.definition.id = id.into();
                root.name = title.into();
                let dir = self._user.path().join("composites").join(id);
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("v1.json"), serde_json::to_vec(&pkg).unwrap()).unwrap();
            }
            kabl_ui::browser::show_composites(&mut ui);
            ui.browser.composite = Some("kabl-1-1-1".into());
            if j.scene == "composites-search" {
                ui.browser.query = "delay".into();
                ui.browser.composite = Some("kabl.space".into());
            }
            let dialog = match j.scene {
                "dlg-rename-composite" => Some(kabl_ui::browser::Dialog::RenameComposite {
                    id: "kabl-1-1-1".into(),
                    name: "Wide Room".into(),
                    error: None,
                }),
                "dlg-delete-composite" => Some(kabl_ui::browser::Dialog::DeleteComposite {
                    id: "kabl-1-1-1".into(),
                    name: "Wide Room".into(),
                    error: None,
                }),
                _ => None,
            };
            ui.browser.dialog = dialog;
        }
        // Lesson 00 on the Start card, one scene per step, over the start patch as a fresh
        // profile opens it; Stop pressed; and no audio output.
        if let Some(step) = match j.scene {
            "first-run" | "first-run-stopped" | "first-run-no-output" => Some(0),
            "first-run-knob" => Some(1),
            "first-run-macro" => Some(2),
            "first-run-sounds" => Some(3),
            _ => None,
        } {
            self.editor = kabl_ui::first_run::open(&mut ui);
            if ui.lessons.active.is_none() {
                // The user folder already says the first run happened: start it as Learn does.
                let i = kabl_ui::lessons::all().iter().position(|l| l.card).unwrap();
                kabl_ui::lessons::start(&mut self.editor, &mut ui, i);
            }
            ui.lessons.active.as_mut().expect("lesson 00").step = step;
            // The standalone app's Sound-check strip (step 1), with devices a machine might list.
            ui.devices = Some(Default::default());
            ui.audio_outputs = vec![
                (0, "Built-in Audio Analog Stereo".into()),
                (1, "USB Audio Interface".into()),
            ];
            ui.midi_inputs = vec!["Keystep 37 24:0".into()];
            ui.midi_input = Some("Keystep 37 24:0".into());
            // A fresh profile shows the Rack; this capture profile has had its first run.
            ui.browser_open = false;
            ui.inspect.audio = j.scene != "first-run-no-output";
            if j.scene == "first-run-no-output" {
                ui.lessons.quiet_since = Some(f64::NEG_INFINITY);
            }
            if j.scene == "first-run-stopped" {
                for (&id, m) in &self.editor.state().modules {
                    if m.kind == "clock" {
                        ui.clock_running.insert(id, false);
                    }
                }
            }
        }
        if j.scene == "first-run-plugin" {
            // A plugin's first editor on a fresh profile: lesson 00 over its own factory patch,
            // no document, the host owning the devices (no Sound-check strip).
            self.editor = PatchEditor::seed_from(&kabl_standalone::default_patch());
            ui.doc = None;
            ui.midi_input = None;
            let lib = ui.library.as_mut().unwrap();
            lib.prefs.first_run_done = false;
            assert_eq!(lib.save_prefs(), None);
            assert!(kabl_ui::first_run::plugin(&self.editor, &mut ui));
            ui.inspect.audio = true;
        }
        ui.drawer_open = matches!(
            j.scene,
            "rack"
                | "seq-pattern-editor"
                | "cues-editor"
                | "cable-pattern-editor"
                | "cable-routes-drawer"
                | "cable-routes-rest"
                | "cable-routes-opening"
        );
        if j.scene == "empty" {
            self.editor = PatchEditor::new();
        }
        // Lesson 3's patch with the VCA → Output cable pulled, as "Break the chain" asks, in
        // Why no sound?.
        if j.scene == "names-why-no-sound" {
            self.editor = kabl_ui::lessons::patches::filter_movement();
            let s = self.editor.state();
            let out = s
                .modules
                .iter()
                .find(|(_, m)| m.kind == "out")
                .map(|(&id, _)| id);
            let cable = s
                .cables
                .iter()
                .find(|(_, c)| c.to.module_id() == out)
                .map(|(&id, _)| id)
                .unwrap();
            self.editor.disconnect(cable);
            ui.selected_module = None;
            ui.drawer_open = true;
            ui.inspect.open = true;
        }
        // Two oscillators of one kind, the higher id on the left: the Encapsulate list numbers
        // them in rack order. The window opens once the first frames are past.
        if j.scene == "names-encapsulate" {
            self.editor = PatchEditor::new();
            self.editor
                .add_module("osc.va", kabl_core::Vec2 { x: 600.0, y: 0.0 });
            self.editor
                .add_module("osc.va", kabl_core::Vec2 { x: 0.0, y: 0.0 });
            self.editor
                .add_module("vca", kabl_core::Vec2 { x: 0.0, y: 400.0 });
        }
        // The mockup's playhead sits on step 5 (index 4) of every sequencer.
        let seqs: Vec<_> = self
            .editor
            .state()
            .modules
            .iter()
            .filter(|(_, m)| m.kind == "seq")
            .map(|(&id, _)| id)
            .collect();
        for s in seqs {
            // The mockup's playhead sits on step 5 (index 4); the Perform mockup's on step 1.
            ui.seq_steps
                .insert(s, if j.scene == "perform" { 0 } else { 4 });
        }
        if j.scene.starts_with("file-") {
            use kabl_ui::filebrowser::{self as fb, Mode, Purpose};
            let patches = std::env::temp_dir().join(PATCHES);
            ui.folders.insert("patches".into(), patches.clone());
            let (purpose, title, mode, name) = match j.scene {
                "file-save" => (Purpose::PatchSave, "Save patch", Mode::Save, "my-patch"),
                _ => (Purpose::PatchLoad, "Open patch", Mode::Open, ""),
            };
            if j.scene == "file-empty" {
                ui.folders
                    .insert("patches".into(), patches.with_file_name("empty-set"));
            }
            fb::open(&mut ui, purpose, title, mode, fb::PATCHES, name, "");
            if j.scene == "file-recent" {
                let paths = [patches.join("acid-line"), patches.join("warm-pad")];
                fb::show_recent_for_capture(&mut ui, &paths);
            }
            if j.scene != "file-empty" {
                fb::preselect(&mut ui, "acid-line");
            }
        }
        if j.scene == "error" {
            use kabl_ui::kit::g4::{Sev, Toast};
            // Oldest first: the stack shows the newest on top.
            for (sev, title, detail) in [
                (
                    Sev::Bad,
                    "Could not load patch",
                    Some("unknown module kind \"osc.xyz\""),
                ),
                (
                    Sev::Warn,
                    "Audio device busy",
                    Some("Playing silent until it is free."),
                ),
                (Sev::Good, "Saved \"Warm pad\"", None),
            ]
            .into_iter()
            .rev()
            {
                ui.toasts.push(Toast {
                    sev,
                    title: title.into(),
                    detail: detail.map(Into::into),
                    actions: if sev == Sev::Bad {
                        vec!["Show details".into(), "Open another…".into()]
                    } else {
                        vec![]
                    },
                    expanded: true,
                    // Never expires: the warning and success toasts must still be there.
                    born: 1.0e9,
                    leaving: None,
                });
            }
        }
        // Settings "Macro knobs" for a connected controller: a saved profile, or the setup
        // prompt at knob 3 (set once the menu is open, `frame`), or the owner's controller with
        // no profile, so its built-in map shows.
        if j.scene.starts_with("settings-knobs") {
            ui.midi_input = Some("Arturia MiniLab mkII 24:0".into());
        }
        if j.scene == "settings-knobs-builtin" {
            ui.midi_input = Some("KL Essential 61 mk3 MIDI".into());
        }
        if j.scene == "settings-knobs-saved" {
            ui.knob_profiles.insert(
                "Arturia MiniLab mkII 24:0".into(),
                [("m1", 74), ("m2", 71), ("m3", 76), ("m4", 77), ("m6", 18)]
                    .into_iter()
                    .map(|(k, c)| (k.to_string(), c))
                    .collect(),
            );
        }
        if matches!(
            j.scene,
            "explain"
                | "inspect"
                | "learn"
                | "learn-step"
                | "learn-done"
                | "learn-perform"
                | "learn-daw-plugin"
                | "learn-daw-standalone"
                | "learn-voice"
                | "learn-movement"
                | "learn-reusable"
        ) {
            ui.drawer_open = true;
        }
        // These captures run as the plugin (no devices) unless the scene is the standalone app.
        if matches!(j.scene, "learn-perform" | "learn-daw-standalone") {
            ui.devices = Some(Default::default());
        }
        if j.scene == "explain" {
            let state = self.editor.state();
            if let Some((&id, _)) = state.modules.iter().find(|(_, m)| m.kind == "filter.svf") {
                kabl_ui::explain::open(
                    &mut ui,
                    kabl_ui::explain::Subject::Control {
                        id,
                        key: "cutoff_hz".into(),
                    },
                    None,
                );
            }
        }
        if j.scene == "inspect" {
            ui.selected_module = None;
            ui.inspect.open = true;
        }
        if j.scene.starts_with("learn") {
            ui.lessons.open = true;
        }
        // The design page: a "Voice" composite made from the filter, once, with one control and
        // two jacks exposed; the face-slider scenes give it a face of the cutoff as a slider and
        // the two jacks. Only "settings" and the toggle scenes come after these scenes in SCENES.
        if j.scene.starts_with("design-page") || j.scene.starts_with("face-slider") {
            use kabl_core::PortRef;
            let svf = self
                .editor
                .state()
                .modules
                .iter()
                .find(|(_, m)| m.kind == "filter.svf")
                .map(|(&id, _)| id)
                .unwrap();
            if self.editor.state().composites.is_empty() {
                let id = kabl_ui::composites::encapsulate(
                    &mut self.editor,
                    [svf].into(),
                    Default::default(),
                    "Voice",
                )
                .unwrap();
                let port = |port: &str| PortRef::Module {
                    id: svf,
                    port: port.into(),
                };
                let cutoff = PortRef::Param {
                    id: svf,
                    param: "cutoff_hz".into(),
                };
                kabl_ui::composites::add_exposure(&mut self.editor, id, cutoff, true).unwrap();
                kabl_ui::composites::add_exposure(&mut self.editor, id, port("in"), false).unwrap();
                kabl_ui::composites::add_exposure(&mut self.editor, id, port("lp"), false).unwrap();
            }
        }
        if j.scene.starts_with("face-slider") {
            use kabl_core::panel::{Kind, Panel, Placement};
            ui.vertical_sliders = j.scene.ends_with("-v");
            let (&id, c) = self.editor.state().composites.iter().next().unwrap();
            let mut c = c.clone();
            let keys: Vec<u64> = c.controls.keys().chain(c.ports.keys()).copied().collect();
            let mut panel = Panel::default();
            for (key, kind, x, w, h) in [
                (keys[0], Kind::Slider, 12.0, 120.0, 168.0),
                (keys[1], Kind::Jack, 150.0, 60.0, 60.0),
                (keys[2], Kind::Jack, 222.0, 60.0, 60.0),
            ] {
                panel.placements.insert(
                    key,
                    Placement {
                        kind,
                        x,
                        y: 66.0,
                        width: w,
                        height: h,
                        source: None,
                        label: None,
                        icons: Vec::new(),
                    },
                );
            }
            c.panel = Some(Box::new(panel));
            // The mapped scenes show the cutoff as 0-100 % across its whole range.
            if j.scene.starts_with("face-slider-mapped") {
                use kabl_core::composite::{Curve, Mapping, Scale};
                c.controls.get_mut(&keys[0]).unwrap().mapping = Some(Mapping {
                    default: None,
                    display: Scale {
                        lo: 0.0,
                        hi: 100.0,
                        curve: Curve::Linear,
                    },
                    unit: "%".into(),
                    scales: vec![Scale {
                        lo: 20.0,
                        hi: 20000.0,
                        curve: Curve::Exponential,
                    }],
                });
            }
            kabl_ui::composites::set(&mut self.editor, id, c).unwrap();
        }
        // The toggle scenes, last in SCENES: an "Amp" composite made from the VCA, once, with
        // its two-option "exponential" switch and its gain exposed. The face-toggle scenes give
        // it a face of the switch as a toggle, off or on, and the gain as a knob.
        let toggle = j.scene == "design-page-toggle" || j.scene.starts_with("face-toggle");
        if toggle && self.editor.state().composites.len() < 2 {
            use kabl_core::PortRef;
            // The mockup patch has no VCA: one goes beside the mixer.
            let vca = self
                .editor
                .add_module("vca", kabl_core::Vec2 { x: 904.0, y: 320.0 });
            let id = kabl_ui::composites::encapsulate(
                &mut self.editor,
                [vca].into(),
                Default::default(),
                "Amp",
            )
            .unwrap();
            for param in ["exponential", "gain"] {
                let target = PortRef::Param {
                    id: vca,
                    param: param.into(),
                };
                kabl_ui::composites::add_exposure(&mut self.editor, id, target, true).unwrap();
            }
        }
        if j.scene.starts_with("face-toggle") {
            use kabl_core::panel::{Kind, Panel, Placement};
            let (&id, c) = self.editor.state().composites.iter().next_back().unwrap();
            let mut c = c.clone();
            let keys: Vec<u64> = c.controls.keys().copied().collect();
            let mut panel = Panel::default();
            for (key, kind, x, w, h) in [
                (keys[0], Kind::Toggle, 12.0, 72.0, 60.0),
                (keys[1], Kind::Knob, 96.0, 84.0, 110.0),
            ] {
                panel.placements.insert(
                    key,
                    Placement {
                        kind,
                        x,
                        y: 66.0,
                        width: w,
                        height: h,
                        source: None,
                        label: None,
                        icons: Vec::new(),
                    },
                );
            }
            c.panel = Some(Box::new(panel));
            let vca = *c.members.iter().next().unwrap();
            kabl_ui::composites::set(&mut self.editor, id, c).unwrap();
            let on = if j.scene == "face-toggle-on" {
                1.0
            } else {
                0.0
            };
            self.editor.set_param(vca, "exponential", on);
            if j.scene == "face-toggle-mod" {
                let lfo = self
                    .editor
                    .add_module("lfo", kabl_core::Vec2 { x: 904.0, y: 520.0 });
                self.editor.connect_route(
                    kabl_core::PortRef::Module {
                        id: lfo,
                        port: "out".into(),
                    },
                    vca,
                    "exponential",
                );
                ui.cable_view = kabl_ui::CableView::Hidden;
            }
        }
        // The icon scenes, last in SCENES: a "Shapes" composite of an LFO and a VCA with the
        // LFO's waveform, the VCA's two-option switch and the LFO's rate exposed. The face-icons
        // scenes draw the waveform with the built-in glyphs or with PNGs (and then the switch
        // too), at zoom 1 or at the smallest zoom ("-min").
        if j.scene.contains("-icons") {
            use kabl_core::PortRef;
            let lfo = self
                .editor
                .add_module("lfo", kabl_core::Vec2 { x: 904.0, y: 320.0 });
            let vca = self.editor.add_module(
                "vca",
                kabl_core::Vec2 {
                    x: 1104.0,
                    y: 320.0,
                },
            );
            let id = kabl_ui::composites::encapsulate(
                &mut self.editor,
                [lfo, vca].into(),
                Default::default(),
                "Shapes",
            )
            .unwrap();
            for (m, param) in [(lfo, "waveform"), (vca, "exponential"), (lfo, "rate_hz")] {
                let target = PortRef::Param {
                    id: m,
                    param: param.into(),
                };
                kabl_ui::composites::add_exposure(&mut self.editor, id, target, true).unwrap();
            }
            self.editor.set_param(lfo, "waveform", 2.0);
        }
        // The display scenes, last in SCENES: "Scopes" holds an FM oscillator and "Mid", which
        // holds "Deep", which holds a VA oscillator. The face scenes show both oscillators'
        // displays on the closed "Scopes" face, live from the engine rendered offline (see `ui`).
        self.engine = None;
        if j.scene.contains("-display") {
            use kabl_core::panel::{Kind, Panel, Placement, Source};
            // Faces ask for taps only while audio runs.
            ui.inspect.audio = true;
            let fm = self
                .editor
                .add_module("osc.fm", kabl_core::Vec2 { x: 904.0, y: 320.0 });
            let va = self.editor.add_module(
                "osc.va",
                kabl_core::Vec2 {
                    x: 1104.0,
                    y: 320.0,
                },
            );
            let composites = kabl_ui::composites::encapsulate;
            let deep = composites(&mut self.editor, [va].into(), Default::default(), "Deep");
            let mid = composites(
                &mut self.editor,
                Default::default(),
                [deep.unwrap()].into(),
                "Mid",
            );
            let id = composites(
                &mut self.editor,
                [fm].into(),
                [mid.unwrap()].into(),
                "Scopes",
            )
            .unwrap();
            if j.scene.starts_with("face-display") {
                let mut c = self.editor.state().composites[&id].clone();
                let mut panel = Panel {
                    width: 420.0,
                    ..Panel::default()
                };
                for (leaf, x) in [(fm, 12.0), (va, 210.0)] {
                    panel.placements.insert(
                        c.next_interface,
                        Placement {
                            kind: Kind::Display,
                            x,
                            y: 66.0,
                            width: 198.0,
                            height: 120.0,
                            source: Some(Source::Module {
                                id: leaf,
                                action: None,
                            }),
                            label: None,
                            icons: Vec::new(),
                        },
                    );
                    c.next_interface += 1;
                }
                c.panel = Some(Box::new(panel));
                kabl_ui::composites::set(&mut self.editor, id, c).unwrap();
            }
        }
        // The button scenes, last in SCENES: "Top" holds the performance patch's clock, a cues
        // module whose cue 1, "Intro", sets both sequencers to bank B, and "Mid", which holds the
        // bass and "Deep", which holds the arp. Deep's face has the arp's bank B button; Top's has
        // the cue, the bass's bank B, Deep's button through Mid and the clock's Run. The bass
        // plays bank B, so its button is the one lit.
        if j.scene.contains("-buttons") || BLOCKS.contains(&j.scene) {
            use kabl_core::panel::{Kind, Panel, Placement, Source};
            let (clock, bass, arp) = (1, 3, 4);
            let cues = self
                .editor
                .add_module("cues", kabl_core::Vec2 { x: 30.0, y: 10.0 });
            let n = kabl_ui::cues::add(&mut self.editor, cues, &|_| 0).unwrap();
            kabl_ui::cues::rename(&mut self.editor, cues, n, "Intro");
            for seq in [bass, arp] {
                kabl_ui::cues::set_target(&mut self.editor, cues, n, seq, Some(1));
            }
            let composites = kabl_ui::composites::encapsulate;
            let deep = composites(&mut self.editor, [arp].into(), Default::default(), "Deep");
            let deep = deep.unwrap();
            let mid = composites(&mut self.editor, [bass].into(), [deep].into(), "Mid").unwrap();
            let top = composites(&mut self.editor, [clock, cues].into(), [mid].into(), "Top");
            let top = top.unwrap();
            let button = |action: (u64, &str)| Source::Module {
                id: action.0,
                action: Some(action.1.into()),
            };
            let mut place = |id, sources: Vec<Source>| {
                let mut c = self.editor.state().composites[&id].clone();
                let mut panel = Panel {
                    width: 570.0,
                    ..Panel::default()
                };
                let mut keys = Vec::new();
                for (i, source) in sources.into_iter().enumerate() {
                    panel.placements.insert(
                        c.next_interface,
                        Placement {
                            kind: Kind::Button,
                            x: 12.0 + 138.0 * i as f32,
                            y: 66.0,
                            width: 132.0,
                            height: 48.0,
                            source: Some(source),
                            label: None,
                            icons: Vec::new(),
                        },
                    );
                    keys.push(c.next_interface);
                    c.next_interface += 1;
                }
                c.panel = Some(Box::new(panel));
                kabl_ui::composites::set(&mut self.editor, id, c).unwrap();
                keys
            };
            let arp_b = place(deep, vec![button((arp, "bank.1"))])[0];
            if j.scene == "face-buttons" {
                place(
                    top,
                    vec![
                        button((cues, "cue.1")),
                        button((bass, "bank.1")),
                        Source::Face {
                            composite: deep,
                            key: arp_b,
                        },
                        button((clock, "run")),
                    ],
                );
            }
            ui.seq_banks.insert(bass, (1, None));
            ui.seq_banks.insert(arp, (0, None));
            // "face-snapshots": Top's tempo exposed, three snapshots of it in a strip, a button
            // for the first, and the second lit as the last recalled.
            if j.scene == "face-snapshots" {
                let bpm = kabl_core::PortRef::Param {
                    id: clock,
                    param: "bpm".into(),
                };
                kabl_ui::composites::add_exposure(&mut self.editor, top, bpm.clone(), true)
                    .unwrap();
                let mut c = self.editor.state().composites[&top].clone();
                let key = *c.controls.iter().find(|(_, e)| e.target == bpm).unwrap().0;
                let mut snaps = Vec::new();
                for (name, v) in [("Slow", 90.0), ("Groove", 120.0), ("Drive", 140.0)] {
                    c.snapshots.push(kabl_core::composite::Snapshot {
                        id: c.next_interface,
                        name: name.into(),
                        values: [(key, v)].into(),
                        morph_beats: 4.0,
                        clock: Some(clock),
                    });
                    snaps.push(c.next_interface);
                    c.next_interface += 1;
                }
                let mut panel = Panel {
                    width: 570.0,
                    ..Panel::default()
                };
                for (kind, source, x, width) in [
                    (Kind::Snapshots, None, 12.0, 408.0),
                    (
                        Kind::Button,
                        Some(Source::Snapshot { id: snaps[0] }),
                        426.0,
                        132.0,
                    ),
                ] {
                    panel.placements.insert(
                        c.next_interface,
                        Placement {
                            kind,
                            x,
                            y: 66.0,
                            width,
                            height: 48.0,
                            source,
                            label: None,
                            icons: Vec::new(),
                        },
                    );
                    c.next_interface += 1;
                }
                c.panel = Some(Box::new(panel));
                kabl_ui::composites::set(&mut self.editor, top, c).unwrap();
                ui.last_snapshot.insert(top, snaps[1]);
            }
            // "face-blocks": Top's face with the bass's gate length (two composites down) as a
            // "Bass gate" knob and the clock's transport, the bass's banks and the cue pads as
            // whole blocks. "perform-face-pin": the same face with that knob pinned as its
            // "Pin to Perform" does, and the Perform panel open on the pin.
            if j.scene != "face-snapshots" && BLOCKS.contains(&j.scene) {
                let gate = kabl_core::PortRef::Param {
                    id: bass,
                    param: "gate_len".into(),
                };
                kabl_ui::composites::add_exposure(&mut self.editor, top, gate.clone(), true)
                    .unwrap();
                let mut c = self.editor.state().composites[&top].clone();
                let key = *c.controls.iter().find(|(_, e)| e.target == gate).unwrap().0;
                c.controls.get_mut(&key).unwrap().label = "Bass gate".into();
                // The compact scenes fold the face past the banks, leaving the cue pads beyond.
                let mut panel = Panel {
                    width: 840.0,
                    compact_width: j.scene.starts_with("face-compact").then_some(480.0),
                    ..Panel::default()
                };
                let block = |kind, id, x, y, width, height| Placement {
                    kind,
                    x,
                    y,
                    width,
                    height,
                    source: Some(Source::Module { id, action: None }),
                    label: None,
                    icons: Vec::new(),
                };
                panel.placements.insert(
                    key,
                    Placement {
                        source: None,
                        ..block(Kind::Knob, 0, 12.0, 72.0, 84.0, 110.0)
                    },
                );
                for (kind, id, x, y, w, h) in [
                    (Kind::Transport, clock, 108.0, 72.0, 240.0, 36.0),
                    (Kind::Banks, bass, 108.0, 120.0, 372.0, 18.0),
                    (Kind::CuePads, cues, 492.0, 72.0, 336.0, 150.0),
                ] {
                    panel
                        .placements
                        .insert(c.next_interface, block(kind, id, x, y, w, h));
                    c.next_interface += 1;
                }
                c.panel = Some(Box::new(panel));
                kabl_ui::composites::set(&mut self.editor, top, c).unwrap();
                if j.scene == "perform-face-pin" {
                    let order = kabl_ui::perform::pins(self.editor.state())
                        .last()
                        .map_or(0.0, |p| p.order.floor() + 1.0);
                    self.editor.edit(vec![
                        kabl_core::Op::SetParam {
                            target: kabl_core::ParamTarget::Module {
                                id: bass,
                                param: "pin.gate_len".into(),
                            },
                            value: order,
                        },
                        kabl_core::Op::SetLabel {
                            id: bass,
                            key: "pin.gate_len".into(),
                            text: Some("Bass gate".into()),
                        },
                    ]);
                }
            }
        }
        if j.scene.starts_with("face-icons") {
            use kabl_core::panel::{Kind, Panel, Placement};
            let png = j.scene.starts_with("face-icons-png");
            let (&id, c) = self.editor.state().composites.iter().next_back().unwrap();
            let mut c = c.clone();
            let keys: Vec<u64> = c.controls.keys().copied().collect();
            let mut panel = Panel::default();
            let (wave, switch, switch_kind) = if png {
                (icon_set(0..5), icon_set(5..7), Kind::Icons)
            } else {
                (Vec::new(), Vec::new(), Kind::Selector)
            };
            for (key, kind, icons, x, w, h) in [
                (keys[0], Kind::Icons, wave, 12.0, 150.0, 60.0),
                (keys[1], switch_kind, switch, 174.0, 96.0, 60.0),
                (keys[2], Kind::Knob, Vec::new(), 12.0, 84.0, 110.0),
            ] {
                panel.placements.insert(
                    key,
                    Placement {
                        kind,
                        x,
                        y: if kind == Kind::Knob { 132.0 } else { 66.0 },
                        width: w,
                        height: h,
                        source: None,
                        label: None,
                        icons,
                    },
                );
            }
            c.panel = Some(Box::new(panel));
            kabl_ui::composites::set(&mut self.editor, id, c).unwrap();
        }
        {
            use kabl_ui::browser::{Dialog, Pending};
            let save_as = |error: Option<&str>| Dialog::SaveAs {
                name: "Warm pad".into(),
                category: "Pad".into(),
                tags: "slow, wide".into(),
                taken: None,
                then: None,
                error: error.map(Into::into),
            };
            match j.scene {
                "dlg-unsaved" => {
                    if let Some(d) = ui.doc.as_mut() {
                        d.name = "Untitled".into();
                    }
                    ui.browser.dialog = Some(Dialog::Unsaved {
                        then: Pending::New,
                        error: None,
                    });
                }
                "dlg-save-as" => ui.browser.dialog = Some(save_as(None)),
                "dlg-save-error" => {
                    ui.browser.dialog = Some(save_as(Some(
                        "Permission denied \u{b7} ~/kabl/sounds/warm-pad.kabl",
                    )))
                }
                "dlg-rename" => {
                    ui.browser.dialog = Some(Dialog::Rename {
                        id: "user:warm-pad".into(),
                        name: "Warm pad".into(),
                        error: None,
                    })
                }
                "dlg-restore" => {
                    ui.compare.capture(&self.editor, "you");
                    ui.browser.dialog = Some(Dialog::Restore);
                }
                "about" => ui.about.open = true,
                _ => {}
            }
        }
        if j.scene == "compare" {
            ui.drawer_open = true;
            ui.compare.open = true;
            ui.compare.capture(&self.editor, "you");
        }
        // KABL_CAPTURE_SEQ_LEN=16|32 lengthens every sequencer bank (steps past 8 get a pattern);
        // KABL_CAPTURE_PAGE=0..3 puts every sequencer's face and drawer on that page.
        let seqs: Vec<_> = self
            .editor
            .state()
            .modules
            .iter()
            .filter(|(_, m)| m.kind == "seq")
            .map(|(&id, _)| id)
            .collect();
        if let Some(n) = std::env::var("KABL_CAPTURE_SEQ_LEN")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
        {
            for &id in &seqs {
                for pre in ["", "b.", "c.", "d."] {
                    self.editor.set_param(id, &format!("{pre}length"), n);
                    for i in 9..=n as usize {
                        let v = ((i * 7) % 60) as f32 + 40.0;
                        let gate = if i % 3 != 0 { 1.0 } else { 0.0 };
                        self.editor.set_param(id, &format!("{pre}g{i}"), gate);
                        self.editor.set_param(id, &format!("{pre}v{i}"), v);
                        self.editor.set_param(
                            id,
                            &format!("{pre}p{i}"),
                            ((i * 5) % 13) as f32 - 4.0,
                        );
                    }
                }
            }
        }
        if let Some(pg) = std::env::var("KABL_CAPTURE_PAGE")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
        {
            for &id in &seqs {
                ui.pick_page(id, pg);
            }
        }
        ui.perform_open = j.scene == "perform" || j.scene == "perform-face-pin";
        ui.perform_tall = j.scene == "perform" || j.scene == "perform-face-pin";
        if std::env::var("KABL_CAPTURE_MAPPING").is_ok() {
            ui.show_mapping = true;
            ui.midi_input = Some("KL Essential 61 mk3 MIDI".into());
        }
        if j.scene == "perform-face-pin" {
            ui.pin_reveal = Some((3, "gate_len".into()));
        }
        let state = self.editor.state();
        let ids = |kind: &str| -> Vec<kabl_core::ModuleId> {
            state
                .modules
                .iter()
                .filter(|(_, m)| m.kind == kind)
                .map(|(&id, _)| id)
                .collect()
        };
        // Every scene's clock stands at bar 17 beat 3, so the status bar shows the patch's own
        // tempo and that position, as a running host would.
        for c in ids("clock") {
            ui.clock_pos.insert(c, 16.0 * 16.0 + 2.0 * 4.0 + 1.0);
        }
        if j.scene == "perform" {
            // A moving show: the first scene playing, the second queued for the next bar, and a
            // playhead on every sequencer.
            for s in ids("seq") {
                ui.seq_steps.insert(s, 0);
            }
            for cues in ids("cues") {
                let all = kabl_ui::cues::cues(state, cues);
                if let Some(first) = all.get(2).or(all.first()) {
                    for &(s, bank) in &first.targets {
                        ui.seq_banks.insert(s, (bank, None));
                    }
                    // KABL_CAPTURE_CUE=N: the cue last launched, landed (default the one
                    // playing).
                    let last = std::env::var("KABL_CAPTURE_CUE")
                        .ok()
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(first.n);
                    launched_and_landed(&mut ui, state, cues, last);
                    // With groups: Drums 3 plays and Stab 4 waits for the next bar, two beats
                    // away; no section waits.
                    if std::env::var("KABL_CAPTURE_GROUPS").is_ok() {
                        let clock = first.clock.expect("the mockup's cues follow its clock");
                        let pos = ui.clock_pos[&clock];
                        for (g, place, at) in
                            [(1, 3, None), (2, 4, Some((pos / 16.0).ceil() * 16.0))]
                        {
                            let n = all
                                .iter()
                                .filter(|c| kabl_ui::cues::group_of(state, cues, c.n) == g)
                                .nth(place - 1)
                                .expect("the capture's group cues")
                                .n;
                            ui.cue_active
                                .insert((cues, g), kabl_ui::cues::Active { n, clock, at });
                        }
                    } else {
                        // The next scene that plays a different bank is the queued one.
                        let next = all
                            .iter()
                            .skip(all.len().min(3))
                            .chain(all.iter())
                            .find(|c| {
                                c.targets
                                    .iter()
                                    .any(|&(s, b)| ui.seq_banks.get(&s).is_some_and(|e| e.0 != b))
                            });
                        for &(s, bank) in next.iter().flat_map(|c| c.targets.iter()) {
                            if let Some(e) = ui.seq_banks.get_mut(&s) {
                                if e.0 != bank {
                                    e.1 = Some(bank);
                                }
                            }
                        }
                    }
                }
            }
        }
        // Like the mockup: the oscillator-to-filter cable and the filter are selected.
        ui.selected_route = self
            .editor
            .state()
            .cables
            .iter()
            .find(|(_, c)| matches!(&c.to, kabl_core::PortRef::Module { port, .. } if port == "in"))
            .map(|(&id, _)| id);
        ui.selected_module = self
            .editor
            .state()
            .modules
            .iter()
            .find(|(_, m)| m.kind == "filter.svf")
            .map(|(&id, _)| id);
        if j.scene == "inspect" || j.scene == "names-why-no-sound" {
            ui.selected_module = None;
        }
        ui.inspect.why = j.scene == "names-why-no-sound";
        if j.scene == "seq-pattern-editor" {
            // The mockup's state: editing A, B playing, step 5 under the playhead.
            let seq = self
                .editor
                .state()
                .modules
                .iter()
                .find(|(_, m)| m.kind == "seq")
                .map(|(&id, _)| id)
                .unwrap();
            let gate = [1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 0.0, 1.0];
            let vel = [100.0, 80.0, 80.0, 60.0, 100.0, 50.0, 70.0, 90.0];
            let prob = [100.0, 100.0, 100.0, 75.0, 100.0, 50.0, 100.0, 100.0];
            let ratch = [1.0, 1.0, 1.0, 2.0, 1.0, 1.0, 1.0, 3.0];
            for i in 0..8 {
                self.editor.set_param(seq, &format!("g{}", i + 1), gate[i]);
                self.editor.set_param(seq, &format!("v{}", i + 1), vel[i]);
                self.editor.set_param(seq, &format!("r{}", i + 1), prob[i]);
                self.editor.set_param(seq, &format!("k{}", i + 1), ratch[i]);
            }
            ui.selected_module = Some(seq);
            ui.selected_route = None;
            ui.edit_bank.insert(seq, 0);
            ui.seq_banks.insert(seq, (1, None));
            ui.seq_steps.insert(seq, 4);
        }
        if j.scene == "wavetable-editor" {
            let wt = self
                .editor
                .state()
                .modules
                .iter()
                .find(|(_, m)| m.kind == "osc.wt")
                .map(|(&id, _)| id)
                .unwrap();
            kabl_ui::tables::open(&self.editor, &mut ui, wt);
            // Like the mockup: frame 7 of 16 selected, the oscillator's position at 0.40.
            ui.tables.select(6);
            self.editor.set_param(wt, "position", 0.4);
        }
        if j.scene == "cable-pattern-editor" {
            // The mockup's state: Seq Pitch to VA Osc Pitch with a 16-step pattern, chance
            // 100 %, morph 35 % moved by the Bite macro, glide 40 ms, and no clock.
            let cable = self
                .editor
                .state()
                .cables
                .iter()
                .find(|(_, c)| {
                    matches!(&c.to, kabl_core::PortRef::Module { port, .. } if port == "pitch")
                })
                .map(|(&id, _)| id)
                .unwrap();
            let on = [1, 1, 0, 1, 1, 0, 1, 1, 1, 0, 1, 1, 0, 1, 1, 1];
            let chance = [
                1.0, 1.0, 1.0, 0.75, 1.0, 1.0, 0.5, 1.0, 1.0, 1.0, 1.0, 0.75, 1.0, 1.0, 0.5, 1.0,
            ];
            let mut set = |slot: usize, v: f32| {
                self.editor.set_param_gesture(
                    kabl_core::ParamTarget::Cable {
                        id: cable,
                        param: kabl_cables::slot_name(slot),
                    },
                    v,
                    true,
                );
            };
            set(0, 16.0);
            set(1, 100.0);
            for k in 0..16 {
                set(kabl_cables::LEVEL0 + k, on[k] as f32);
                set(kabl_cables::CHANCE0 + k, chance[k] * 100.0);
            }
            set(kabl_cables::MORPH, 0.35);
            set(kabl_cables::GLIDE, 40.0);
            let mac = self
                .editor
                .add_module("macro", kabl_core::Vec2 { x: 24.0, y: 640.0 });
            self.editor.set_label(mac, "name.m1", Some("Bite".into()));
            self.editor.connect_cable_route(
                kabl_core::PortRef::Module {
                    id: mac,
                    port: "m1".into(),
                },
                cable,
                "morph",
            );
            ui.cable_fn = Some(cable);
            ui.selected_route = Some(cable);
            ui.selected_module = None;
        }
        if matches!(j.scene, "cues-editor" | "cues-face") {
            // The mockup's state: Bass, Drums and Lead sequencers (two more in a third row,
            // below the view), four cues, Drop playing and Break queued.
            let at = |x: f32, y: f32| kabl_core::Vec2 { x, y };
            let bass = self
                .editor
                .state()
                .modules
                .iter()
                .find(|(_, m)| m.kind == "seq")
                .map(|(&id, _)| id)
                .unwrap();
            let drums = self.editor.add_module("seq", at(24.0, 640.0));
            let lead = self.editor.add_module("seq", at(724.0, 640.0));
            let cues = self.editor.add_module("cues", at(1424.0, 640.0));
            for (s, name) in [(bass, "Bass"), (drums, "Drums"), (lead, "Lead")] {
                kabl_ui::perform::rename_pin(&mut self.editor, s, kabl_ui::perform::BANKS, name);
            }
            // Banks of (Bass, Drums, Lead) per cue; None leaves it ("off" in the mockup).
            let scenes: [(&str, [Option<usize>; 3]); 4] = [
                ("Intro", [Some(0), Some(0), None]),
                ("Build", [Some(0), Some(1), Some(0)]),
                ("Drop", [Some(1), Some(0), Some(2)]),
                ("Break", [None, Some(3), Some(1)]),
            ];
            for (k, (name, banks)) in scenes.into_iter().enumerate() {
                kabl_ui::cues::add(&mut self.editor, cues, &|_| 0);
                kabl_ui::cues::rename(&mut self.editor, cues, k + 1, name);
                for (s, b) in [bass, drums, lead].into_iter().zip(banks) {
                    kabl_ui::cues::set_target(&mut self.editor, cues, k + 1, s, b);
                }
            }
            // With KABL_CAPTURE_GROUPS: Drums (the Drums sequencer's patterns) and Stab (macro
            // moves) lanes, each section picking from them. `conflict`: Intro sets Drums too and
            // Break holds 16 macro targets; `include`: a new, empty Keys group.
            if let Ok(mode) = std::env::var("KABL_CAPTURE_GROUPS") {
                use kabl_ui::cues as c;
                let e = &mut self.editor;
                // Stab moves macros: a macro module below the view.
                let mac = e.add_module("macro", at(724.0, 1700.0));
                for n in 1..=4 {
                    if mode != "conflict" || n != 1 {
                        c::set_target(e, cues, n, drums, None);
                    }
                }
                let (g1, g2) = (
                    c::add_group(e, cues).unwrap(),
                    c::add_group(e, cues).unwrap(),
                );
                c::rename_group(e, cues, g1, "Drums");
                c::rename_group(e, cues, g2, "Stab");
                let mut d = Vec::new();
                for (b, name) in ["Four", "Hats off", "Broken", "Full"]
                    .into_iter()
                    .enumerate()
                {
                    let n = c::add_to(e, cues, g1, &[(drums, b)], &[]).unwrap();
                    c::rename(e, cues, n, name);
                    d.push(n);
                }
                let mut s = Vec::new();
                for (k, name) in ["Low", "Rise", "Squeal", "Ring"].into_iter().enumerate() {
                    let v = 0.25 * (k + 1) as f32;
                    let n = c::add_to(e, cues, g2, &[], &[(mac, k as u8, v)]).unwrap();
                    c::rename(e, cues, n, name);
                    s.push(n);
                }
                for (section, (dp, sp)) in [
                    (1, (0, Some(0))),
                    (2, (1, Some(1))),
                    (3, (2, Some(2))),
                    (4, (3, None)),
                ] {
                    c::set_pick(e, cues, section, g1, Some(d[dp]));
                    c::set_pick(e, cues, section, g2, sp.map(|k| s[k]));
                }
                if mode == "conflict" {
                    for y in [2000.0, 2300.0] {
                        let m = e.add_module("macro", at(24.0, y));
                        for k in 0..8 {
                            c::set_macro(e, cues, 4, m, k, Some(0.5));
                        }
                    }
                }
                if mode == "include" {
                    let g3 = c::add_group(e, cues).unwrap();
                    c::rename_group(e, cues, g3, "Keys");
                }
            }
            ui.selected_module = (j.scene == "cues-editor").then_some(cues);
            ui.selected_route = None;
            // Drop plays; Break is queued (Drums waits for D, Lead for B; Bass keeps B).
            ui.seq_banks.insert(bass, (1, None));
            ui.seq_banks.insert(drums, (0, Some(3)));
            ui.seq_banks.insert(lead, (2, Some(1)));
            launched_and_landed(&mut ui, self.editor.state(), cues, 3);
        }
        if j.scene.starts_with("cable-routes") {
            // The mockup's state: the filter's cutoff at 1 kHz, moved by the envelope (+30 %,
            // selected) and the Bite macro (+38 %, its module below the view).
            let find = |kind: &str| {
                self.editor
                    .state()
                    .modules
                    .iter()
                    .find(|(_, m)| m.kind == kind)
                    .map(|(&id, _)| id)
                    .unwrap()
            };
            let (svf, adsr) = (find("filter.svf"), find("env.adsr"));
            let mac = self
                .editor
                .add_module("macro", kabl_core::Vec2 { x: 24.0, y: 640.0 });
            self.editor.set_label(mac, "name.m1", Some("Bite".into()));
            self.editor.set_param(svf, "cutoff_hz", 1000.0);
            let m = |id, port: &str| kabl_core::PortRef::Module {
                id,
                port: port.into(),
            };
            let env = kabl_ui::routing::routes_into(self.editor.state(), svf, "cutoff_hz")
                .into_iter()
                .find(|r| r.from_id == adsr)
                .unwrap()
                .cable;
            self.editor.set_route_amount(env, 0.30, true);
            let bite = self.editor.connect_route(m(mac, "m1"), svf, "cutoff_hz");
            self.editor.set_route_amount(bite, 0.38, true);
            ui.inspected = Some((svf, "cutoff_hz".into()));
            ui.selected_route = Some(env);
            // At rest the lanes are collapsed; "opening" inspects 3 frames before the shot.
            if j.scene != "cable-routes-drawer" {
                self.inspect_later = ui.inspected.take();
            }
        }
        self.ui = ui;
        self.f = 0;
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        // A headless window has no focus: text fields would show no caret.
        raw.focused = true;
        // Modals centre on the screen rect: make it the capture size, not the real window.
        if let Some(j) = self.jobs.get(self.i) {
            raw.screen_rect = Some(Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(j.size.0 as f32, j.size.1 as f32),
            ));
            // A patch's rack and faces show no hover: the headless pointer rests mid-window,
            // where it hovers a control and covers it with a tooltip or value pill.
            if matches!(j.scene, "rack" | "patch-face")
                && std::env::var("KABL_CAPTURE_PATCH").is_ok()
            {
                raw.events.push(egui::Event::PointerGone);
            }
        }
        // The animation runs on a fixed 60 fps clock, whatever the real frame rate.
        if self.anim {
            raw.time = Some(self.tick as f64 / 60.0);
            raw.predicted_dt = 1.0 / 60.0;
            self.tick += 1;
        }
        raw.events.append(&mut self.inject);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // No window manager under xvfb: say the window has focus so a focused field shows it.
        ctx.input_mut(|i| i.focused = true);
        if self.f == 0 {
            // Each scene opens its dialog anew: it asks for focus again.
            ctx.data_mut(|d| d.remove::<bool>(egui::Id::new("dlg-focused")));
        }
        if self.i >= self.jobs.len() {
            return;
        }
        let mut shot = None;
        for e in ctx.input(|i| i.raw.events.clone()) {
            if let egui::Event::Screenshot { image, .. } = e {
                shot = Some(image);
            }
        }
        if let (Some(img), true) = (shot.as_ref(), self.anim) {
            // A 2x crop of the filter's face, one PNG per frame.
            let svf = self
                .editor
                .state()
                .modules
                .iter()
                .find(|(_, m)| m.kind == "filter.svf")
                .map(|(&id, _)| id)
                .unwrap();
            let r = self.ui.hits[&format!("module:{svf}")].expand(8.0);
            let [w, h] = img.size;
            let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            let full = RgbaImage::from_raw(w as u32, h as u32, raw).unwrap();
            let (x, y) = ((r.left() * 2.0) as u32, (r.top().max(0.0) * 2.0) as u32);
            let cw = ((r.width() * 2.0) as u32).min(w as u32 - x) & !1;
            let ch = ((r.height() * 2.0) as u32).min(h as u32 - y) & !1;
            let crop = image::imageops::crop_imm(&full, x, y, cw, ch).to_image();
            let j = &self.jobs[self.i];
            let name = format!(
                "anim__{}__{:03}.png",
                if j.dark { "dark" } else { "light" },
                self.saved
            );
            crop.save(self.dir.join(&name)).unwrap();
            self.saved += 1;
            if self.saved == ANIM_FRAMES {
                println!("wrote {} frames", self.saved);
                self.saved = 0;
                self.i += 1;
                if self.i >= self.jobs.len() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                self.prepare();
            }
        } else if let Some(img) = shot {
            let j = &self.jobs[self.i];
            let [w, h] = img.size;
            let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            let full = RgbaImage::from_raw(w as u32, h as u32, raw).unwrap();
            let crop = image::imageops::crop_imm(
                &full,
                0,
                0,
                j.size.0.min(w as u32),
                j.size.1.min(h as u32),
            )
            .to_image();
            let name = format!(
                "{}__{}__{}x{}.png",
                j.scene,
                if j.dark { "dark" } else { "light" },
                j.size.0,
                j.size.1
            );
            crop.save(self.dir.join(&name)).unwrap();
            println!("wrote {name}");
            self.i += 1;
            if self.i >= self.jobs.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            // Modals keep their position in memory: a smaller size must re-centre them.
            ctx.memory_mut(|m| m.reset_areas());
            self.prepare();
        }
        let size = self.jobs[self.i].size;
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(size.0 as f32, size.1 as f32),
            )),
        );
        if self.f == 6
            && matches!(
                self.jobs[self.i].scene,
                "drawer"
                    | "seq-pattern-editor"
                    | "cues-editor"
                    | "cable-pattern-editor"
                    | "cable-routes-drawer"
                    | "cable-routes-rest"
                    | "cable-routes-opening"
            )
        {
            // After the first frame: a compact window closes the drawer there, the user opens it.
            self.ui.drawer_open = true;
        }
        show(&mut self.editor, &mut self.ui, &mut root);
        // The mockup's rack zoom (95 %, 78 % at 1180); the extra modules sit below the view.
        if self.f == 6
            && matches!(
                self.jobs[self.i].scene,
                "cues-editor"
                    | "cable-pattern-editor"
                    | "cable-routes-drawer"
                    | "cable-routes-rest"
                    | "cable-routes-opening"
            )
        {
            self.ui.zoom = if self.jobs[self.i].size.0 < 1280 {
                0.78
            } else {
                0.95
            };
        }
        // KABL_CAPTURE_BARE=1: the rack as in the mockup stills, 100 % and no drawer.
        if self.f == 6
            && self.jobs[self.i].scene == "rack"
            && std::env::var("KABL_CAPTURE_BARE").is_ok()
        {
            self.ui.zoom = 1.0;
            self.ui.drawer_open = false;
        }
        // The cues face at full size: the third row, where the extra sequencers and the cues sit.
        if self.f == 6 && self.jobs[self.i].scene == "cues-face" {
            self.ui.zoom = 1.0;
            self.ui.pan = egui::vec2(-700.0, -560.0);
        }
        // The cue groups editor: Intro open (Break, with its Stab picks open, for `conflict`), or
        // the Keys group's first cue asking which sequencers to include, Lead ticked.
        let groups_mode = std::env::var("KABL_CAPTURE_GROUPS").unwrap_or_default();
        if self.jobs[self.i].scene == "cues-editor" && !groups_mode.is_empty() {
            let cues = self.ui.selected_module.expect("the cues editor's module");
            if self.f == 6 && groups_mode == "include" {
                let banks = format!(
                    "{}{}",
                    kabl_ui::perform::PIN_PREFIX,
                    kabl_ui::perform::BANKS
                );
                let state = self.editor.state();
                let lead = state
                    .modules
                    .keys()
                    .copied()
                    .find(|&s| state.label(s, &banks) == Some("Lead"))
                    .expect("the Lead sequencer");
                ctx.data_mut(|d| {
                    d.insert_temp(
                        egui::Id::new(("cue-include", cues)),
                        Some((3usize, vec![lead])),
                    )
                });
            } else if self.f == 6 {
                let open: Option<usize> = Some(if groups_mode == "conflict" { 4 } else { 1 });
                ctx.data_mut(|d| d.insert_temp(egui::Id::new(("cue-open", cues)), open));
            }
            // The previous theme's job left the dropdown open: a click would close it.
            if self.f == 6 {
                egui::Popup::close_all(&ctx);
            }
            if matches!(self.f, 8 | 9) && groups_mode == "conflict" {
                let at = self.ui.hits[&format!("cue-pick:{cues}.4.2")].center();
                self.inject.push(egui::Event::PointerMoved(at));
                self.inject.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: self.f == 8,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            // The prompt sits under the Keys heading, below the fold.
            if self.f == 8 && groups_mode == "include" {
                let at = self.ui.hits[&format!("cue-group-add:{cues}")].center();
                self.inject.push(egui::Event::PointerMoved(at));
                self.inject.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -2000.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        // The Filter movement lesson, started the way its card starts it: its first step with
        // the Cutoff knob ringed, or (learn-done) its end page.
        if self.f == 6 && matches!(self.jobs[self.i].scene, "learn-step" | "learn-done") {
            let i = kabl_ui::lessons::all()
                .iter()
                .position(|l| l.id == "filter-movement")
                .expect("the filter-movement lesson");
            kabl_ui::lessons::start(&mut self.editor, &mut self.ui, i);
        }
        if self.f == 12 && self.jobs[self.i].scene == "learn-done" {
            if let Some(a) = self.ui.lessons.active.as_mut() {
                a.step = kabl_ui::lessons::all()[a.lesson].steps.len();
            }
        }
        // The design page opens once the first frames, which reset its state, are past.
        let scene = self.jobs[self.i].scene;
        // Lesson 6 on "Launch a scene" with Perform docked; lesson 8 on its lane step in the
        // plugin, and on its one standalone step in the app; lessons 4, 5 and 7 on one step each,
        // lesson 7 with the Composites window open.
        if let Some((id, step)) = match scene {
            "learn-perform" => Some(("perform", 1)),
            "learn-daw-plugin" => Some(("kabl-in-a-daw", 2)),
            "learn-daw-standalone" => Some(("kabl-in-a-daw", 4)),
            "learn-voice" => Some(("build-a-voice", 3)),
            "learn-movement" => Some(("movement", 1)),
            "learn-reusable" => Some(("reusable-modules", 0)),
            _ => None,
        } {
            if self.f == 6 {
                let i = kabl_ui::lessons::all()
                    .iter()
                    .position(|l| l.id == id)
                    .expect("the lesson");
                kabl_ui::lessons::start(&mut self.editor, &mut self.ui, i);
            }
            if self.f == 12 {
                if let Some(a) = self.ui.lessons.active.as_mut() {
                    a.step = step;
                }
                self.ui.perform_open = scene == "learn-perform";
                self.ui.composites.panel = scene == "learn-reusable";
            }
        }
        if self.f == 12 && scene == "names-encapsulate" {
            self.ui.composites.panel = true;
        }
        if self.f == 6 && scene.starts_with("design-page") {
            // The toggle, icon and display scenes design the composite made last, the others the
            // "Voice".
            let mut all = self.editor.state().composites.iter();
            let last = scene == "design-page-toggle" || scene.contains("-icons");
            let (&id, c) = if last || scene.contains("-display") || scene.contains("-buttons") {
                all.next_back()
            } else {
                all.next()
            }
            .unwrap();
            kabl_ui::panels::open(&mut self.ui, id, c);
        }
        // Both oscillators' displays placed from the Displays list.
        if self.f == 6 && scene == "design-page-displays" {
            let state = self.editor.state();
            let page = self.ui.panels.page.as_mut().unwrap();
            for (leaf, _) in kabl_ui::design_page::displays(state, page.id) {
                page.add_display(state, leaf).unwrap();
            }
        }
        // Deep's button and the cue placed from the Buttons list.
        if self.f == 6 && scene == "design-page-buttons" {
            let state = self.editor.state();
            let page = self.ui.panels.page.as_mut().unwrap();
            for (source, _) in kabl_ui::design_page::buttons(state, page.id) {
                use kabl_core::panel::Source;
                let cue = matches!(&source, Source::Module { action: Some(a), .. } if a == "cue.1");
                if cue || matches!(source, Source::Face { .. }) {
                    page.add_button(state, source).unwrap();
                }
            }
        }
        // The design page with every exposure placed and the cutoff knob selected; the red-drop
        // scene then drops a jack onto the knob.
        let other = ["design-page-displays", "design-page-buttons"];
        if self.f == 6 && scene.starts_with("design-page") && !other.contains(&scene) {
            let state = self.editor.state();
            let page = self.ui.panels.page.as_mut().unwrap();
            let c = &state.composites[&page.id];
            let keys: Vec<u64> = c.controls.keys().chain(c.ports.keys()).copied().collect();
            // The drag scenes leave the last jack in the palette to be dragged.
            let drag = scene.starts_with("design-page-drag");
            for (i, &key) in keys[..keys.len() - usize::from(drag)].iter().enumerate() {
                page.add(state, key).unwrap();
                // The slider scene turns the cutoff knob into a slider before the jacks go on.
                if i == 0 && scene == "design-page-slider" {
                    page.set_kind(state, key, kabl_core::panel::Kind::Slider)
                        .unwrap();
                }
                // The toggle scene turns the "exponential" selector into a toggle.
                if i == 0 && scene == "design-page-toggle" {
                    page.set_kind(state, key, kabl_core::panel::Kind::Toggle)
                        .unwrap();
                }
            }
            page.selected = (!drag).then_some(keys[0]);
            // The waveform's PNGs imported in the inspector: three of five, or all of them.
            if scene.contains("-icons") {
                let n = if scene.ends_with("-done") { 5 } else { 3 };
                for (k, art) in icon_set(0..n).into_iter().enumerate() {
                    page.set_icon(state, keys[0], k, art).unwrap();
                }
            }
            if scene == "design-page-red-drop" {
                let knob = &page.draft.panel.placements[&keys[0]];
                let at = [knob.x + 24.0, knob.y + 30.0, 64.0, 58.0];
                assert!(page.place(state, keys[2], at).is_err());
                page.selected = Some(keys[2]);
            }
        }
        // Three snapshots of the cutoff in the list, one renamed with a morph length, the
        // strip and the first one's button on the face.
        if self.f == 6 && scene == "design-page-snapshots" {
            let c = self.editor.state().composites.values().next().unwrap();
            let svf = c.controls.values().next().unwrap().target.clone();
            let mut snaps = Vec::new();
            for hz in [400.0, 1200.0, 3000.0] {
                if let kabl_core::PortRef::Param { id, param } = &svf {
                    self.editor.set_param(*id, param, hz);
                }
                let state = self.editor.state();
                let page = self.ui.panels.page.as_mut().unwrap();
                snaps.push(page.capture(state).unwrap());
            }
            let state = self.editor.state();
            let page = self.ui.panels.page.as_mut().unwrap();
            page.rename(snaps[2], "Open").unwrap();
            page.set_morph(state, snaps[2], 4.0, None).unwrap();
            page.add_strip(state).unwrap();
            page.add_button(state, kabl_core::panel::Source::Snapshot { id: snaps[0] })
                .unwrap();
            page.selected = None;
        }
        if self.f == 6 && scene.starts_with("design-page-icons") {
            self.ui.panels.path = "icons/shape-4.png".into();
        }
        // The icon faces at zoom 1 or the smallest zoom, the "Shapes" face near the top left.
        // The display faces at zoom 1 or the smallest zoom, the "Scopes" face near the top left.
        if self.f == 6 && scene.starts_with("face-display") {
            self.ui.zoom = if scene.ends_with("-min") {
                kabl_ui::MIN_ZOOM
            } else {
                1.0
            };
            self.ui.pan = egui::vec2(-860.0, -240.0) * self.ui.zoom;
        }
        // The Drum Kit, Sequenced Part, Glue Bus, Analog Voice, Tone Stage, Amp Env, Dual Osc and
        // Stereo Sum faces at zoom 1, at the top left; their design pages. Glue Bus is the last
        // card of its scene.
        let glue = scene.starts_with("glue-bus");
        let factory = scene.starts_with("drum-kit")
            || scene.starts_with("sequenced-part")
            || glue
            || scene.starts_with("analog-voice")
            || scene.starts_with("tone-stage")
            || scene.starts_with("amp-env")
            || scene.starts_with("dual-osc")
            || scene.starts_with("stereo-sum");
        if self.f == 6 && factory && scene.ends_with("-face") {
            self.ui.zoom = 1.0;
            self.ui.drawer_open = false;
            self.ui.pan = egui::Vec2::ZERO;
            // Glue Bus sits two rack rows down, under the bass voice (`scene::GLUE`): bring its
            // card to where the other faces' cards are.
            if glue {
                self.ui.pan = egui::vec2(-704.0, -740.0);
            }
        }
        // "patch-face": composite KABL_CAPTURE_FACE of the loaded patch, opened, its whole card
        // inside the rack viewport with a margin; zoom 1 unless the card does not fit there.
        if scene == "patch-face" {
            let id: kabl_core::CompositeId = std::env::var("KABL_CAPTURE_FACE")
                .expect("patch-face needs KABL_CAPTURE_FACE")
                .parse()
                .expect("KABL_CAPTURE_FACE is a composite id");
            if self.f == 6 {
                self.ui.zoom = 1.0;
                self.ui.drawer_open = false;
                self.ui.pan = egui::Vec2::ZERO;
                self.ui.expanded_composites = [id].into();
            }
            let view = self.ui.rack_canvas().shrink(24.0);
            let key = format!("composite:{id}:body");
            if self.f == 8 {
                let card = self.ui.hits[&key];
                let fit = (view.width() / card.width()).min(view.height() / card.height());
                if fit < 1.0 {
                    eprintln!("patch-face: composite {id} does not fit at zoom 1; zoom {fit:.2}");
                    self.ui.zoom *= fit;
                }
            }
            if self.f == 10 {
                let card = self.ui.hits[&key];
                self.ui.pan += view.min - card.min;
            }
        }
        if self.f == 6 && factory && scene.ends_with("-design") {
            let (&id, c) = self.editor.state().composites.iter().next_back().unwrap();
            kabl_ui::panels::open(&mut self.ui, id, c);
        }
        // Analog Voice's design page with its Env Depth knob taken off the face, so the palette
        // offers that route amount again; the palette is scrolled to it below.
        if self.f == 6 && scene == "analog-voice-design-env" {
            let (&id, c) = self.editor.state().composites.iter().next_back().unwrap();
            let key = *c
                .controls
                .iter()
                .find(|(_, e)| e.label == "Env Depth")
                .unwrap()
                .0;
            kabl_ui::panels::open(&mut self.ui, id, c);
            let page = self.ui.panels.page.as_mut().unwrap();
            page.draft.panel.placements.remove(&key);
        }
        // The "Top" face, first in the rack, at zoom 1.
        if self.f == 6 && (scene == "face-buttons" || BLOCKS.contains(&scene)) {
            self.ui.zoom = 1.0;
            self.ui.pan = egui::Vec2::ZERO;
        }
        // The fold open, as its chip opens it.
        if self.f == 6 && scene == "face-compact-open" {
            let state = self.editor.state();
            let top = state
                .composites
                .iter()
                .find(|(_, c)| c.panel.as_ref().is_some_and(|p| p.compact_width.is_some()));
            self.ui.expanded_composites.insert(*top.unwrap().0);
        }
        // The Voice face widened to 360 points and folded at the first rack unit that lands
        // inside a placed element, which is marked as crossing.
        if self.f == 6 && scene == "design-page-fold" {
            let state = self.editor.state();
            let page = self.ui.panels.page.as_mut().unwrap();
            page.set_width(state, 360.0).unwrap();
            let inside = |f: f32| {
                page.draft
                    .panel
                    .placements
                    .values()
                    .any(|p| p.x < f && f < p.x + p.width)
            };
            let fold = (6..12).map(|u| u as f32 * 30.0).find(|&f| inside(f));
            page.set_compact(state, fold.or(Some(180.0))).unwrap();
            assert!(!page.crossing().is_empty(), "no element crosses the fold");
        }
        // The display and factory composite scenes' audio, rendered offline: the engine is built
        // once the scene is set up, then each frame takes the taps the faces ask for, renders a
        // frame's worth of blocks with a held note and hands the face reports back.
        if self.f >= 6 && (scene.contains("-display") || factory) {
            use kabl_engine::{graph::BLOCK, keyboard::KeyEvent, patch_engine::PatchEngine};
            const SR: f32 = 48000.0;
            let state = self.editor.state();
            let (engine, _) = self.engine.get_or_insert_with(|| {
                let collector = basedrop::Collector::new();
                let mut engine = PatchEngine::new(&collector.handle(), state, SR, 8).unwrap();
                engine.key(KeyEvent::On {
                    note: 45,
                    velocity: 100,
                });
                (engine, collector)
            });
            for c in std::mem::take(&mut self.ui.launches) {
                engine.command(&c);
            }
            let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
            let now = ctx.input(|i| i.time);
            for _ in 0..(SR as usize / 60).div_ceil(BLOCK) {
                engine.process_block(&mut l, &mut r);
                if let Some(rep) = engine.take_face_report() {
                    self.ui.live.accept(&rep, now);
                }
            }
        }
        if self.f == 6 && scene.starts_with("face-icons") {
            self.ui.zoom = if scene.ends_with("-min") {
                kabl_ui::MIN_ZOOM
            } else {
                1.0
            };
            self.ui.pan = egui::vec2(-860.0, -240.0) * self.ui.zoom;
        }
        // The last jack dragged from the palette and held over the face: onto a free spot, or
        // onto the knob for the red scene. The button stays down through the shot.
        if (10..=20).contains(&self.f) && scene.starts_with("design-page-drag") {
            let page = self.ui.panels.page.as_ref().unwrap();
            let c = &page.draft.base;
            let keys: Vec<u64> = c.controls.keys().chain(c.ports.keys()).copied().collect();
            let (knob, jack) = (keys[0], keys[keys.len() - 1]);
            let from = self.ui.hits[&format!("design:palette:{jack}")].center();
            let k = &page.draft.panel.placements[&knob];
            let r = self.ui.hits[&format!("design:el:{knob}")];
            let z = r.width() / k.width;
            let at = if scene == "design-page-drag-red" {
                egui::pos2(k.x + 40.0, k.y + 60.0)
            } else {
                egui::pos2(180.0, 220.0)
            };
            let to = r.min + (at - egui::pos2(k.x, k.y)) * z;
            let t = (self.f - 10) as f32 / 10.0;
            self.inject
                .push(egui::Event::PointerMoved(from + (to - from) * t));
            if self.f == 10 {
                self.inject.push(egui::Event::PointerButton {
                    pos: from,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        // The mockup's More controls: the wavetable oscillator's, Controls tab (once the first
        // frames, which reset the view, are past).
        if self.f == 6 && self.jobs[self.i].scene.starts_with("more-controls") {
            let wt = self
                .editor
                .state()
                .modules
                .iter()
                .find(|(_, m)| m.kind == "osc.va")
                .map(|(&id, _)| id)
                .unwrap();
            self.ui.expanded.insert(wt);
            self.ui.more_tab = usize::from(self.jobs[self.i].scene == "more-controls-face");
        }
        // The menus: a right-click on the sequencer's title bar, or on a cable's middle. The
        // previous job's menu is still open in egui's memory (the press would only close it):
        // Escape it first.
        if self.f == 6
            && matches!(
                self.jobs[self.i].scene,
                "menu-module"
                    | "menu-cable"
                    | "settings"
                    | "settings-knobs-setup"
                    | "settings-knobs-saved"
                    | "settings-knobs-builtin"
            )
        {
            self.inject.push(egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        if matches!(self.f, 8 | 9)
            && matches!(self.jobs[self.i].scene, "menu-module" | "menu-cable")
        {
            let state = self.editor.state();
            let find = |kind: &str| {
                state
                    .modules
                    .iter()
                    .find(|(_, m)| m.kind == kind)
                    .map(|(&id, _)| id)
                    .unwrap()
            };
            let at = if self.jobs[self.i].scene == "menu-module" {
                let r = self.ui.hits[&format!("module:{}", find("seq"))];
                r.left_top() + egui::vec2(r.width() * 0.25, 22.0)
            } else {
                let (osc, svf) = (find("osc.va"), find("filter.svf"));
                let c = state
                    .cables
                    .iter()
                    .find(|(_, c)| {
                        matches!((&c.from, &c.to), (
                            kabl_core::PortRef::Module { id: a, .. },
                            kabl_core::PortRef::Module { id: b, .. },
                        ) if *a == osc && *b == svf)
                    })
                    .map(|(&id, _)| id)
                    .unwrap();
                self.ui.hits[&format!("cable:{c}")].center()
            };
            self.inject.push(egui::Event::PointerMoved(at));
            self.inject.push(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Secondary,
                pressed: self.f == 8,
                modifiers: egui::Modifiers::NONE,
            });
        }
        // KABL_CAPTURE_HOVER_CUE=N: the pointer over cue N's pad on the Perform page, or over
        // its card in the cues editor, where the drawer then shows its scroll bar.
        let prefix = match self.jobs[self.i].scene {
            "perform" => Some("pcue:"),
            "cues-editor" => Some("cue-card:"),
            _ => None,
        };
        if let Some(prefix) = prefix.filter(|_| self.f >= 8) {
            if let Some(n) = std::env::var("KABL_CAPTURE_HOVER_CUE")
                .ok()
                .and_then(|n| n.parse::<usize>().ok())
            {
                let suffix = format!(".{n}");
                if let Some(r) = self
                    .ui
                    .hits
                    .iter()
                    .find(|(k, _)| k.starts_with(prefix) && k.ends_with(&suffix))
                    .map(|(_, r)| *r)
                {
                    self.inject.push(egui::Event::PointerMoved(r.center()));
                }
            }
        }
        // The palette scrolled down to the Buttons list's nested entries.
        if self.f == 8 && self.jobs[self.i].scene == "design-page-buttons" {
            // The clock's Run / Stop entry, module 1 of the performance patch.
            let at = self.ui.hits["design:button:1.run"].center();
            self.inject.push(egui::Event::PointerMoved(at));
            self.inject.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -2000.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            });
        }
        if self.f == 8 && self.jobs[self.i].scene == "analog-voice-design-env" {
            let at = self.ui.hits["design:palette:9"].center();
            self.inject.push(egui::Event::PointerMoved(at));
            self.inject.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -2000.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            });
        }
        // The settings menu: a click on the rail's gear.
        if matches!(self.f, 8 | 9) && self.jobs[self.i].scene.starts_with("settings") {
            let at = self.ui.hits["view-menu"].center();
            self.inject.push(egui::Event::PointerMoved(at));
            self.inject.push(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: self.f == 8,
                modifiers: egui::Modifiers::NONE,
            });
        }
        if self.f > 9
            && self.jobs[self.i].scene == "settings-knobs-setup"
            && self.ui.knob_setup.is_none()
        {
            let mut setup = kabl_ui::perform::KnobSetup::new("Arturia MiniLab mkII 24:0".into());
            setup.take(0, 74, 0.0);
            setup.take(0, 71, 10.0);
            self.ui.knob_setup = Some(setup);
        }
        // The lanes' animation runs on the clock: give the routes scenes time to settle.
        if self.jobs[self.i].scene == "sounds-preview" {
            use kabl_ui::sound_preview::ClipLook;
            use std::sync::atomic::Ordering;
            let id = "factory:presets/acid-line";
            let clips = &mut self.ui.browser.clips;
            if matches!(clips.look(id), ClipLook::Ready(_)) && clips.playing().is_none() {
                clips.play(id);
            }
            // Playing, 40 % through, at a lively level.
            if let Some(status) = clips.status() {
                status.gen.store(1, Ordering::Relaxed);
                status.active.store(true, Ordering::Relaxed);
                status.len.store(192_000, Ordering::Relaxed);
                status.pos.store(76_800, Ordering::Relaxed);
                for l in &status.level {
                    l.store(0.55f32.to_bits(), Ordering::Relaxed);
                }
            }
        }
        if self.jobs[self.i].scene == "perform" {
            // The engine's face tap for the LFO that modulates Bite: a steady 0.2 above rest.
            let lfo = self
                .editor
                .state()
                .modules
                .iter()
                .find(|(_, m)| m.kind == "lfo")
                .map(|(&id, _)| id);
            if let Some(id) = lfo {
                let t = ctx.input(|i| i.time);
                self.ui.live.set_tap(
                    id,
                    0,
                    kabl_ui::displays::LiveTap {
                        last: 0.2,
                        min: -0.2,
                        max: 0.2,
                        view: kabl_modules::ModuleView {
                            valid: false,
                            position: 0.0,
                            cycle: [0.0; kabl_modules::VIEW_CYCLE],
                        },
                        at: t,
                    },
                );
            }
        }
        if self.jobs[self.i].scene.starts_with("first-run") {
            // The engine's face tap for the envelope that opens the filter: mid-note.
            let env = self
                .editor
                .state()
                .modules
                .iter()
                .find(|(_, m)| m.kind == "env.adsr")
                .map(|(&id, _)| id);
            if let Some(id) = env {
                let t = ctx.input(|i| i.time);
                self.ui.live.set_tap(
                    id,
                    0,
                    kabl_ui::displays::LiveTap {
                        last: 0.7,
                        min: 0.0,
                        max: 1.0,
                        view: kabl_modules::ModuleView {
                            valid: false,
                            position: 0.0,
                            cycle: [0.0; kabl_modules::VIEW_CYCLE],
                        },
                        at: t,
                    },
                );
            }
        }
        let shot = if self.jobs[self.i].scene == "sounds-preview" {
            240
        } else if self.jobs[self.i].scene.starts_with("cable-routes")
            || self.jobs[self.i].scene.starts_with("menu-")
            || self.jobs[self.i].scene.starts_with("more-controls")
            || self.jobs[self.i].scene.starts_with("design-page")
            || self.jobs[self.i].scene.starts_with("settings")
            || self.jobs[self.i].scene.starts_with("learn-")
            || self.jobs[self.i].scene == "names-encapsulate"
            || (self.jobs[self.i].scene == "cues-editor"
                && std::env::var("KABL_CAPTURE_GROUPS").is_ok_and(|m| m == "conflict"))
        {
            30
        } else {
            12
        };
        if self.f == shot - 3 && self.jobs[self.i].scene == "cable-routes-opening" {
            self.ui.inspected = self.inspect_later.take();
        }
        if self.anim {
            // The face alone: no drawer over the filter.
            self.ui.drawer_open = false;
            let t = self.f.wrapping_sub(ANIM_START);
            if t == ANIM_OPEN_AT {
                self.ui.inspected = self.inspect_later.take();
            }
            if t == ANIM_CLOSE_AT {
                self.inspect_later = self.ui.inspected.take();
            }
            if self.f >= ANIM_START && t < ANIM_FRAMES {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            self.f += 1;
            ctx.request_repaint();
            return;
        }
        self.f += 1;
        if self.f == shot {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        ctx.request_repaint();
    }
}

/// Icon PNGs `shape-<i>.png` for the icon scenes: white shapes on transparency (circle, ring,
/// square, triangle, diamond, plus, cross), 48 points square.
fn icon_set(shapes: std::ops::Range<usize>) -> Vec<kabl_core::panel::Artwork> {
    shapes
        .map(|i| {
            let img = RgbaImage::from_fn(48, 48, |x, y| {
                let (x, y) = (x as f32 - 23.5, y as f32 - 23.5);
                let r = (x * x + y * y).sqrt();
                let inside = match i {
                    0 => r < 18.0,
                    1 => (12.0..19.0).contains(&r),
                    2 => x.abs() < 16.0 && y.abs() < 16.0,
                    3 => y < 16.0 && y > -18.0 && x.abs() < (y + 18.0) * 0.55,
                    4 => x.abs() + y.abs() < 20.0,
                    5 => (x.abs() < 5.0 || y.abs() < 5.0) && r < 20.0,
                    _ => ((x - y).abs() < 7.0 || (x + y).abs() < 7.0) && r < 20.0,
                };
                image::Rgba([255, 255, 255, if inside { 255 } else { 0 }])
            });
            let mut png = std::io::Cursor::new(Vec::new());
            img.write_to(&mut png, image::ImageFormat::Png).unwrap();
            kabl_core::panel::Artwork {
                name: format!("shape-{i}.png"),
                png: png.into_inner(),
            }
        })
        .collect()
}

/// The file browser scenes' folders, as in the mockup: `HOME/Music/kabl/patches` with patch
/// folders of fixed dates, and an empty `empty-set` beside it. HOME is pointed at the tree's
/// root so the breadcrumb starts at Home. Called before any thread starts (it sets HOME).
fn file_tree() {
    let home = std::env::temp_dir().join("kabl-capture-home");
    let patches = std::env::temp_dir().join(PATCHES);
    std::fs::create_dir_all(patches.with_file_name("empty-set")).unwrap();
    // Real folders, then `.kabl` patch files with the mockup's dates (UTC).
    for name in ["composition-batch", "cue-macros", "effects"] {
        std::fs::create_dir_all(patches.join(name)).unwrap();
    }
    for (name, at) in [
        ("acid-line", 1_793_644_800u64),
        ("dense-composition", 1_793_571_300),
        ("rope-walk", 1_793_476_920),
        ("slab-city", 1_793_360_820),
        ("warm-pad", 1_793_179_800),
    ] {
        let f = patches.join(format!("{name}.kabl"));
        kabl_core::format::save_kabl(&f, &kabl_core::PatchLog::new()).unwrap();
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(at);
        let _ = std::fs::File::open(&f).and_then(|f| f.set_modified(t));
    }
    std::env::set_var("HOME", &home);
}

/// The patches folder of [`file_tree`], under the temporary folder.
const PATCHES: &str = "kabl-capture-home/Music/kabl/patches";

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.get(1).is_none_or(|w| w == "all" || w.contains("file-")) {
        file_tree();
    }
    let dir = PathBuf::from(a.first().cloned().unwrap_or_else(|| "target/chrome".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let want = a.get(1).cloned().unwrap_or_else(|| "all".into());
    let theme = a
        .get(2)
        .cloned()
        .unwrap_or_else(|| "kabl.line_solid".into());
    let anim = std::env::var("KABL_ANIM").is_ok();
    let mut jobs = Vec::new();
    if anim {
        for dark in [true, false] {
            jobs.push(Job {
                scene: "cable-routes-rest",
                dark,
                size: (1440, 900),
            });
        }
    }
    // KABL_CAPTURE_SIZE=WxH (at most 1440x900) captures that size instead of the three.
    let sizes: Vec<(u32, u32)> = match std::env::var("KABL_CAPTURE_SIZE") {
        Ok(s) => {
            let (w, h) = s.split_once('x').expect("KABL_CAPTURE_SIZE=WxH");
            vec![(
                w.parse::<u32>().expect("width").min(1440),
                h.parse::<u32>().expect("height").min(900),
            )]
        }
        Err(_) => SIZES.to_vec(),
    };
    for scene in SCENES.iter().copied().filter(|_| !anim) {
        if want != "all" && !want.split(',').any(|w| w == scene) {
            continue;
        }
        // It needs a patch and a composite id from the environment: only on request.
        if want == "all" && scene == "patch-face" {
            continue;
        }
        for dark in [true, false] {
            for &size in &sizes {
                jobs.push(Job { scene, dark, size });
            }
        }
    }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(if anim {
                [2880.0, 1800.0]
            } else {
                [1440.0, 900.0]
            })
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "chrome capture",
        opts,
        Box::new(move |cc| {
            cc.egui_ctx.set_pixels_per_point(1.0);
            if anim {
                cc.egui_ctx.set_zoom_factor(2.0);
            }
            let mut app = App {
                jobs,
                i: 0,
                f: 0,
                dir,
                theme,
                editor: PatchEditor::seed_from(&Default::default()),
                ui: UiState::default(),
                _user: tempfile::tempdir().unwrap(),
                engine: None,
                inspect_later: None,
                anim,
                tick: 0,
                saved: 0,
                inject: Vec::new(),
            };
            app.prepare();
            Ok(Box::new(app))
        }),
    )
    .unwrap();
}
