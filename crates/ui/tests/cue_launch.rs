//! Scene pads on `patches/cue-macros` through real egui input: a click morphs (a cue with no
//! morph length gets the 4-beat default), a double-click jumps, and the jump replaces the morph
//! its first click started in the engine.

use basedrop::Collector;
use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::ModuleId;
use kabl_engine::graph::BLOCK;
use kabl_engine::patch_engine::{Command, PatchEngine, Timing};
use kabl_engine::runtime::RuntimeTarget;
use kabl_modules::builtins::Transport;
use kabl_ui::{cues, show, PatchEditor, UiState};

const CLOCK: ModuleId = 1;
const MACRO: ModuleId = 12;
const CUES: ModuleId = 13;

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    events: Vec<Event>,
    t: f64,
}

impl H {
    fn new() -> Self {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/cue-macros");
        let mut h = H {
            ctx: egui::Context::default(),
            editor: PatchEditor::from_log(kabl_core::load(&dir).unwrap()),
            ui: UiState::default(),
            events: Vec::new(),
            t: 0.0,
        };
        h.ui.perform_open = true;
        h.ui.perform_tall = true;
        h.ui.drawer_open = false;
        for _ in 0..30 {
            h.frame();
        }
        h
    }

    fn frame(&mut self) {
        let size = egui::vec2(1440.0, 900.0);
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events: std::mem::take(&mut self.events),
            time: Some(self.t),
            ..Default::default()
        };
        self.t += 1.0 / 60.0;
        self.ctx.begin_pass(raw);
        let mut root = egui::Ui::new(
            self.ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
        );
        show(&mut self.editor, &mut self.ui, &mut root);
        drop(self.ctx.end_pass());
    }

    /// `clicks` presses and releases on cue `n`'s pad, one frame apart.
    fn press(&mut self, n: usize, clicks: usize) {
        let p = self.ui.hits[&format!("pcue:{CUES}.{n}")].center();
        self.events.push(Event::PointerMoved(p));
        self.frame();
        for _ in 0..clicks {
            for pressed in [true, false] {
                self.events.push(Event::PointerButton {
                    pos: p,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
                self.frame();
            }
        }
    }

    /// The morph length in pulses of every launch sent, in order; clears them.
    fn morphs(&mut self) -> Vec<f32> {
        self.ui
            .launches
            .drain(..)
            .map(|c| match c {
                Command::Launch(l) => l.morph_pulses,
                other => panic!("{other:?}"),
            })
            .collect()
    }
}

#[test]
fn the_patch_has_a_cue_without_morph_and_ones_with_8_and_16_beats() {
    let h = H::new();
    let all = cues::cues(h.editor.state(), CUES);
    let beats: Vec<_> = all.iter().take(3).map(|c| c.morph_beats).collect();
    assert_eq!(beats, [0.0, 8.0, 16.0]);
}

#[test]
fn a_click_morphs_over_the_cues_length_or_the_4_beat_default() {
    let mut h = H::new();
    h.press(1, 1);
    assert_eq!(h.morphs(), [4.0 * cues::PULSES_PER_BEAT]);
    h.press(2, 1);
    assert_eq!(h.morphs(), [8.0 * cues::PULSES_PER_BEAT]);
    // The stored value is untouched: 0 still means "default".
    assert_eq!(cues::cues(h.editor.state(), CUES)[0].morph_beats, 0.0);
}

#[test]
fn a_double_click_jumps_whatever_the_cues_length() {
    let mut h = H::new();
    for n in [1, 3] {
        // Hold off until egui's double-click window has passed, so presses don't pair up.
        for _ in 0..60 {
            h.frame();
        }
        h.press(n, 2);
        // The first click morphs; the second, the double-click, sends the jump after it.
        let sent = h.morphs();
        assert_eq!(sent.len(), 2, "cue {n}: {sent:?}");
        assert!(sent[0] > 0.0, "cue {n}: {sent:?}");
        assert_eq!(sent[1], 0.0, "cue {n}: {sent:?}");
    }
    assert_eq!(h.ui.last_cue.get(&CUES), Some(&3));
}

#[test]
fn a_double_click_arms_the_cues_sequencer_once() {
    for timing in [Timing::Now, Timing::NextBar] {
        let mut h = H::new();
        let seq = *h
            .editor
            .state()
            .modules
            .iter()
            .find(|(_, m)| m.kind == "seq")
            .unwrap()
            .0;
        cues::set_target(&mut h.editor, CUES, 3, seq, Some(1));
        cues::set_timing(&mut h.editor, CUES, 3, timing);
        h.frame();
        h.press(3, 2);
        // A launch arms (and restarts) every sequencer it names: only the first click names it.
        let sent: Vec<_> =
            h.ui.launches
                .iter()
                .map(|c| match c {
                    Command::Launch(l) => {
                        (l.targets[..l.count].to_vec(), l.macro_count, l.morph_pulses)
                    }
                    other => panic!("{other:?}"),
                })
                .collect();
        assert_eq!(sent.len(), 2, "{timing:?}: {sent:?}");
        assert_eq!(sent[0].0, [(seq, 1)], "{timing:?}: {sent:?}");
        assert!(sent[0].2 > 0.0, "{timing:?}: {sent:?}");
        assert!(sent[1].0.is_empty(), "{timing:?}: {sent:?}");
        assert_eq!((sent[1].1, sent[1].2), (3, 0.0), "{timing:?}: {sent:?}");
    }
}

#[test]
fn scripted_renders_launch_at_the_stored_length() {
    let h = H::new();
    let mut out = Vec::new();
    for n in [1, 2] {
        cues::launch_stored(&mut out, h.editor.state(), CUES, n).unwrap();
    }
    let pulses: Vec<_> = out
        .iter()
        .map(|c| match c {
            Command::Launch(l) => l.morph_pulses,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(pulses, [0.0, 8.0 * cues::PULSES_PER_BEAT]);
}

#[test]
fn the_jump_replaces_the_morph_its_first_click_started() {
    let mut h = H::new();
    // Launch at once, so the first click's morph is already running when the jump comes.
    cues::set_timing(&mut h.editor, CUES, 3, Timing::Now);
    let collector = Collector::new();
    let mut engine = PatchEngine::new(&collector.handle(), h.editor.state(), 48000.0, 8).unwrap();
    engine.transport(CLOCK, Transport::Run);
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    let mut run = |engine: &mut PatchEngine, blocks: usize| {
        for _ in 0..blocks {
            engine.process_block(&mut l, &mut r);
        }
    };
    run(&mut engine, 50);
    let m1 = RuntimeTarget::Param {
        id: MACRO,
        kind: "macro",
        index: 0,
    };
    let start = engine.active_mut().runtime_value(m1).unwrap();
    let to = cues::cues(h.editor.state(), CUES)[2].macros[0].2;
    assert!((to - start).abs() > 0.1, "{start} -> {to}");

    h.press(3, 2);
    let launches = std::mem::take(&mut h.ui.launches);
    assert_eq!(launches.len(), 2);
    // The first click's launch, then a few frames of glide before the second click lands.
    engine.command(&launches[0]);
    run(&mut engine, 20);
    let mid = engine.active_mut().runtime_value(m1).unwrap();
    assert!(mid != start && mid != to, "gliding: {start} {mid} {to}");
    engine.command(&launches[1]);
    run(&mut engine, 1);
    assert_eq!(engine.active_mut().runtime_value(m1).unwrap(), to);
    let mut running = Vec::new();
    engine.morphs(|id, k, _, _, progress| {
        if progress < 1.0 {
            running.push((id, k, progress));
        }
    });
    assert!(running.is_empty(), "still morphing: {running:?}");
}
