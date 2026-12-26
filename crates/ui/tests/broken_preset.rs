//! A preset that does not compile silences only the parts and drums on it. Their cards are grey
//! and say why, and a popup names the presets when the piece opens.

use std::path::Path;
use std::sync::Arc;

use basedrop::{Collector, Owned};
use egui::{vec2, Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::sound_ref::{Linker, SoundRef, KIT_KIND, SLOT_KIND, SOUND_KIND};
use kabl_core::{Op, ParamTarget, PatchState, PortRef, Vec2};
use kabl_engine::compile::CompiledPatch;
use kabl_engine::runtime::{Feedback, ToAudio};
use kabl_ui::control::{self, BrokenNotice, Delivery};
use kabl_ui::{show, PatchEditor, UiState};

const GOOD: u64 = 1;
const BAD: u64 = 2;
const MIXER: u64 = 3;
const OUT: u64 = 4;
const KIT: u64 = 10;
const KICK: u64 = 11;
const SNARE: u64 = 12;

fn jack(id: u64, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

fn add(p: &mut PatchState, id: u64, kind: &str, x: f32) {
    p.apply(&Op::AddModule {
        id,
        kind: kind.into(),
        pos: Vec2 { x, y: 0.0 },
    });
}

fn connect(p: &mut PatchState, from: PortRef, to: PortRef) {
    let id = p.cables.keys().last().map_or(1, |id| id + 1);
    p.apply(&Op::Connect { id, from, to });
}

/// `id` plays `user:<file>`, stored under the same name.
fn refer(p: &mut PatchState, id: u64, file: &str) {
    p.apply(&Op::SetSound {
        id,
        value: Some(SoundRef {
            preset: format!("user:{file}"),
            hash: String::new(),
            name: file.into(),
        }),
    });
}

/// A tone that sounds without a note, at the pitch of the keyboard; `broken` adds a module of an
/// unknown kind.
fn tone(broken: bool) -> PatchState {
    let mut p = PatchState::new();
    for (id, kind) in [(1, "midi.in"), (2, "osc.va"), (3, "out")] {
        add(&mut p, id, kind, 0.0);
    }
    connect(&mut p, jack(1, "pitch"), jack(2, "pitch"));
    connect(&mut p, jack(2, "out"), jack(3, "in"));
    if broken {
        add(&mut p, 9, "no.such.kind", 0.0);
    }
    p
}

fn hit(broken: bool) -> PatchState {
    let mut p = PatchState::new();
    for (id, kind) in [(1, "drum.pad"), (2, "drum.kick"), (3, "out")] {
        add(&mut p, id, kind, 0.0);
    }
    connect(&mut p, jack(1, "gate"), jack(2, "gate"));
    connect(&mut p, jack(1, "velocity"), jack(2, "velocity"));
    connect(&mut p, jack(2, "out"), jack(3, "in"));
    if broken {
        add(&mut p, 9, "no.such.kind", 0.0);
    }
    p
}

fn save(dir: &Path, name: &str, p: &PatchState) {
    let file = dir.join(format!("{name}.kabl"));
    kabl_core::format::save_kabl(&file, PatchEditor::seed_from(p).log()).unwrap();
}

/// The presets `lead` and `kick`, and `bad-lead` and `bad-snare` that do not compile.
fn presets(dir: &Path) {
    save(dir, "lead", &tone(false));
    save(dir, "bad-lead", &tone(true));
    save(dir, "kick", &hit(false));
    save(dir, "bad-snare", &hit(true));
}

/// The user library of this process, which it reads once: set before any test looks at it.
fn user_library() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("broken-preset-user");
        std::fs::create_dir_all(root.join("sounds")).unwrap();
        presets(&root.join("sounds"));
        std::env::set_var("KABL_USER_DIR", &root);
    });
}

/// Two parts on `sounds` through a mixer, `BAD` first in the rack.
fn parts(sounds: [&str; 2]) -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, GOOD, SOUND_KIND, 400.0);
    add(&mut p, BAD, SOUND_KIND, 0.0);
    add(&mut p, MIXER, "mixer", 800.0);
    add(&mut p, OUT, "out", 1200.0);
    for (id, sound, input) in [(GOOD, sounds[0], "in1"), (BAD, sounds[1], "in2")] {
        refer(&mut p, id, sound);
        connect(&mut p, jack(id, "out"), jack(MIXER, input));
    }
    connect(&mut p, jack(MIXER, "out"), jack(OUT, "in"));
    p
}

/// A kit with `KICK` on note 36 and `SNARE`, whose preset is broken, on note 38.
fn kit() -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, KIT, KIT_KIND, 0.0);
    add(&mut p, OUT, "out", 1600.0);
    connect(&mut p, jack(KIT, "out"), jack(OUT, "in"));
    for (id, sound, note) in [(KICK, "kick", 36.0), (SNARE, "bad-snare", 38.0)] {
        add(&mut p, id, SLOT_KIND, 3000.0 + id as f32 * 200.0);
        refer(&mut p, id, sound);
        connect(&mut p, jack(id, "out"), jack(KIT, "slots"));
        p.apply(&Op::SetParam {
            target: ParamTarget::Module {
                id,
                param: "note".into(),
            },
            value: note,
        });
    }
    p
}

/// An open piece, its library and the audio side of its delivery.
struct Piece {
    editor: PatchEditor,
    ui: UiState,
    d: Delivery,
    rx: rtrb::Consumer<ToAudio>,
    dir: tempfile::TempDir,
    _collector: Collector,
}

impl Piece {
    fn open(doc: &PatchState) -> Self {
        user_library();
        let dir = tempfile::tempdir().unwrap();
        presets(dir.path());
        let collector = Collector::new();
        let (tx, rx) = rtrb::RingBuffer::new(control::QUEUE);
        let feedback = Arc::new(Feedback::default());
        let handle = collector.handle();
        let mut d = Delivery::new(Some(tx), handle, feedback, 48000.0, 8, Some(doc));
        d.linker = Arc::new(Linker::new(None, Some(dir.path().into())));
        let mut p = Piece {
            editor: PatchEditor::seed_from(doc),
            ui: UiState::default(),
            d,
            rx,
            dir,
            _collector: collector,
        };
        p.deliver();
        p
    }

    fn deliver(&mut self) {
        control::deliver(&mut self.editor, &mut self.ui, &mut self.d);
    }

    fn graph(&mut self) -> Owned<CompiledPatch> {
        match self.rx.pop() {
            Ok(ToAudio::Graph(g)) => g,
            _ => panic!("no graph sent"),
        }
    }

    fn broken(&self) -> Vec<&str> {
        assert!(Arc::ptr_eq(&self.ui.broken, &self.d.broken));
        self.d.broken.keys().map(String::as_str).collect()
    }
}

/// The loudest sample of 100 blocks, after a note on `note` for the drums.
fn peak(g: &mut CompiledPatch, note: u8) -> f32 {
    g.for_each_drum_pad(|d| d.note_on(0, note, 100));
    let mut peak = 0.0f32;
    for _ in 0..100 {
        g.process_block();
        let out = g.left().iter().chain(g.right());
        peak = out.fold(peak, |m, s| m.max(s.abs()));
    }
    peak
}

fn samples(g: &mut CompiledPatch) -> Vec<u32> {
    let mut out = Vec::new();
    for _ in 0..200 {
        g.process_block();
        out.extend(g.left().iter().chain(g.right()).map(|s| s.to_bits()));
    }
    out
}

#[test]
fn the_other_part_plays_as_beside_a_missing_preset() {
    let mut p = Piece::open(&parts(["lead", "bad-lead"]));
    assert_eq!(p.d.compile_error, None);
    assert_eq!(p.broken(), ["user:bad-lead"]);
    assert!(p.d.broken["user:bad-lead"].error.contains("no.such.kind"));
    let got = samples(&mut p.graph());
    assert!(got.iter().any(|&b| f32::from_bits(b).abs() > 0.01));

    let mut missing = Piece::open(&parts(["lead", "no-such-preset"]));
    assert!(missing.broken().is_empty());
    assert_eq!(got, samples(&mut missing.graph()));
}

#[test]
fn a_background_compile_leaves_the_broken_part_out_too() {
    let mut p = Piece::open(&parts(["lead", "lead"]));
    p.graph();
    p.d.async_compile = true;
    p.editor = PatchEditor::seed_from(&parts(["lead", "bad-lead"]));
    p.editor.mark_dirty();
    p.ui.loaded = true;
    p.d.compile_delay_ms = 50;
    p.deliver();
    assert_eq!(p.ui.broken_notice, BrokenNotice::Pending);
    let start = std::time::Instant::now();
    while p.ui.broken_notice == BrokenNotice::Pending {
        assert!(start.elapsed().as_secs() < 20, "no compile ended");
        std::thread::sleep(std::time::Duration::from_millis(1));
        p.deliver();
    }
    assert_eq!(p.ui.broken_notice, BrokenNotice::Open);
    assert_eq!(p.d.compile_error, None);
    assert_eq!(p.broken(), ["user:bad-lead"]);
    assert!(peak(&mut p.graph(), 0) > 0.01);
}

#[test]
fn a_broken_hit_silences_only_its_drum() {
    let mut p = Piece::open(&kit());
    assert_eq!(p.d.compile_error, None);
    assert_eq!(p.broken(), ["user:bad-snare"]);
    let mut g = p.graph();
    assert_eq!(peak(&mut g, 38), 0.0);
    assert!(peak(&mut g, 36) > 0.01);
}

#[test]
fn a_piece_of_broken_presets_opens_silent() {
    let mut p = Piece::open(&parts(["bad-lead", "bad-lead"]));
    assert_eq!(p.d.compile_error, None);
    assert_eq!(p.broken(), ["user:bad-lead"]);
    assert_eq!(p.ui.broken_notice, BrokenNotice::Open);
    assert_eq!(p.ui.keys_part, None);
    assert_eq!(peak(&mut p.graph(), 0), 0.0);
}

#[test]
fn a_broken_part_does_not_take_the_keyboard() {
    let mut p = Piece::open(&parts(["lead", "bad-lead"]));
    assert_eq!(p.ui.keys_part, Some(GOOD));
    p.ui.selected_module = Some(BAD);
    p.deliver();
    assert_eq!(p.ui.keys_part, Some(GOOD));
}

#[test]
fn an_error_of_the_piece_is_still_reported() {
    // Beside a broken preset, the error of the piece is the one that is left.
    for (sound, broken) in [("lead", &[][..]), ("bad-lead", &["user:bad-lead"])] {
        let mut doc = parts(["lead", sound]);
        add(&mut doc, 99, "not.a.module", 0.0);
        let p = Piece::open(&doc);
        assert_eq!(p.broken(), broken);
        let error = p.d.compile_error.clone().unwrap();
        assert!(error.contains("not.a.module"), "{error}");
    }
}

#[test]
fn a_repair_and_a_break_while_the_piece_is_open_show_without_a_popup() {
    let mut p = Piece::open(&parts(["lead", "bad-lead"]));
    p.graph();
    p.ui.broken_notice = BrokenNotice::Closed;

    // The library reads the repaired preset, as after a save in the app.
    save(p.dir.path(), "bad-lead", &tone(false));
    p.d.linker.forget();
    p.deliver();
    assert!(p.broken().is_empty());
    let repaired = samples(&mut p.graph());
    let mut good = Piece::open(&parts(["lead", "lead"]));
    assert_eq!(repaired, samples(&mut good.graph()));

    save(p.dir.path(), "lead", &tone(true));
    p.d.linker.forget();
    p.editor.add_module("lfo", Vec2::default());
    p.deliver();
    assert_eq!(p.d.compile_error, None);
    assert_eq!(p.broken(), ["user:lead"]);
    assert_eq!(p.ui.broken_notice, BrokenNotice::Closed);

    // A preset that no part uses any more is off the list.
    p.editor.edit(vec![Op::SetSound {
        id: GOOD,
        value: None,
    }]);
    p.deliver();
    assert!(p.broken().is_empty());
}

/// The app's window over a piece whose presets are in the user library.
struct Window {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    d: Delivery,
    events: Vec<Event>,
    t: f64,
    _collector: Collector,
}

const SIZE: egui::Vec2 = vec2(1600.0, 700.0);

impl Window {
    fn open(doc: &PatchState) -> Self {
        user_library();
        let mut ui = UiState::default();
        ui.browser_open = false;
        ui.drawer_open = false;
        let collector = Collector::new();
        let feedback = Arc::new(Feedback::default());
        let d = Delivery::new(None, collector.handle(), feedback, 48000.0, 8, Some(doc));
        let mut w = Window {
            ctx: egui::Context::default(),
            editor: PatchEditor::seed_from(doc),
            ui,
            d,
            events: Vec::new(),
            t: 0.0,
            _collector: collector,
        };
        w.frames();
        w
    }

    /// One frame of the app, returning the texts it painted and where.
    fn frame(&mut self) -> Vec<(String, Rect)> {
        fn walk(s: egui::Shape, out: &mut Vec<(String, Rect)>) {
            match s {
                egui::Shape::Vec(v) => v.into_iter().for_each(|s| walk(s, out)),
                egui::Shape::Text(t) => {
                    let at = t.galley.rect.translate(t.pos.to_vec2());
                    out.push((t.galley.text().to_string(), at));
                }
                _ => {}
            }
        }
        let screen = Rect::from_min_size(Pos2::ZERO, SIZE);
        self.ctx.begin_pass(RawInput {
            screen_rect: Some(screen),
            events: std::mem::take(&mut self.events),
            time: Some(self.t),
            ..Default::default()
        });
        self.t += 1.0 / 60.0;
        let mut root = egui::Ui::new(
            self.ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        show(&mut self.editor, &mut self.ui, &mut root);
        let shapes = self.ctx.end_pass().shapes;
        control::deliver(&mut self.editor, &mut self.ui, &mut self.d);
        let mut out = Vec::new();
        shapes.into_iter().for_each(|c| walk(c.shape, &mut out));
        out
    }

    /// Frames until a popup that opens or closes has settled; the texts of the last one.
    fn frames(&mut self) -> Vec<String> {
        for _ in 0..30 {
            self.frame();
        }
        self.frame().into_iter().map(|(text, _)| text).collect()
    }

    fn texts_in(&mut self, key: &str) -> Vec<String> {
        let r = self.ui.hits[key];
        let mut texts = self.frame();
        texts.retain(|(_, t)| r.contains(t.center()));
        texts.into_iter().map(|(text, _)| text).collect()
    }

    fn close_popup(&mut self) {
        let pos = self.ui.hits["broken-preset:close"].center();
        self.events.push(Event::PointerMoved(pos));
        self.frame();
        for pressed in [true, false] {
            self.events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.frame();
        }
        self.frames();
    }
}

const TITLE: &str = "Broken presets";
const MARK: &str = "Broken preset";

fn count(texts: &[String], text: &str) -> usize {
    texts.iter().filter(|t| *t == text).count()
}

#[test]
fn the_card_of_a_broken_part_says_so() {
    let mut w = Window::open(&parts(["lead", "bad-lead"]));
    w.close_popup();
    let bad = w.texts_in(&format!("module:{BAD}"));
    assert_eq!(count(&bad, MARK), 1, "{bad:?}");
    let good = w.texts_in(&format!("module:{GOOD}"));
    assert_eq!(count(&good, MARK), 0, "{good:?}");

    let mut w = Window::open(&parts(["bad-lead", "bad-lead"]));
    w.close_popup();
    for id in [GOOD, BAD] {
        let card = w.texts_in(&format!("module:{id}"));
        assert_eq!(count(&card, MARK), 1, "{card:?}");
    }
}

#[test]
fn the_row_of_a_broken_drum_says_so() {
    let mut w = Window::open(&kit());
    w.close_popup();
    let bad = w.texts_in(&format!("kit-row:{SNARE}"));
    assert_eq!(count(&bad, MARK), 1, "{bad:?}");
    assert_eq!(count(&bad, "bad-snare"), 1, "{bad:?}");
    let good = w.texts_in(&format!("kit-row:{KICK}"));
    assert_eq!(count(&good, MARK), 0, "{good:?}");
}

#[test]
fn the_popup_names_each_broken_preset_once_and_stays_closed() {
    let mut doc = parts(["bad-lead", "bad-lead"]);
    let drums = kit();
    for id in [KIT, KICK, SNARE] {
        doc.modules.insert(id, drums.modules[&id].clone());
    }
    doc.sounds.extend(drums.sounds);
    connect(&mut doc, jack(KICK, "out"), jack(KIT, "slots"));
    connect(&mut doc, jack(SNARE, "out"), jack(KIT, "slots"));
    let mut w = Window::open(&doc);
    let texts = w.frames();
    assert_eq!(count(&texts, TITLE), 1, "{texts:?}");
    assert_eq!(count(&texts, "bad-lead"), 1, "{texts:?}");
    let used: Vec<_> = texts.iter().filter(|t| t.contains("Used by")).collect();
    assert_eq!(used.len(), 2, "{used:?}");
    assert!(used[0].contains("bad-lead (1), bad-lead (2)"), "{used:?}");
    assert!(used[1].contains("bad-snare in Kit"), "{used:?}");

    w.close_popup();
    assert_eq!(count(&w.frames(), TITLE), 0);
    // Not after an edit either.
    w.editor.add_module("lfo", Vec2 { x: 0.0, y: 400.0 });
    assert_eq!(count(&w.frames(), TITLE), 0);
    // The next piece has its own.
    w.editor = PatchEditor::seed_from(&parts(["lead", "bad-lead"]));
    w.editor.mark_dirty();
    w.ui.loaded = true;
    assert_eq!(count(&w.frames(), TITLE), 1);
}

#[test]
fn a_piece_without_a_broken_preset_has_no_popup() {
    let mut w = Window::open(&parts(["lead", "lead"]));
    let texts = w.frames();
    assert_eq!(w.ui.broken_notice, BrokenNotice::Closed);
    assert_eq!(count(&texts, TITLE), 0);
    assert_eq!(count(&texts, MARK), 0);
}
