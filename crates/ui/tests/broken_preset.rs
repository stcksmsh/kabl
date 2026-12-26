//! A preset that does not compile silences only the parts and drums on it. Their cards are grey
//! and say why, and a popup names the presets when the piece opens.

use std::path::Path;
use std::sync::Arc;

use basedrop::{Collector, Owned};
use egui::{vec2, Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::sound_ref::{Linker, SoundRef, KIT_KIND, SLOT_KIND, SOUND_KIND};
use kabl_core::{Op, ParamTarget, PatchState, PortRef, Vec2};
use kabl_engine::compile::CompiledPatch;
use kabl_engine::patch_engine::Command;
use kabl_engine::probe::{ProbeReport, ProbeStatus};
use kabl_engine::runtime::{Feedback, ToAudio};
use kabl_ui::control::{self, BrokenNotice, Delivery};
use kabl_ui::inspect::Sel;
use kabl_ui::{kit, library, show, PatchEditor, UiState, MIN_ZOOM};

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

/// The presets `lead` and `kick`, and `bad-lead` and `bad-snare` that do not compile. The kit
/// presets `drums`, whose snare is `bad-snare`, `drums-missing` whose snare is not there,
/// `mute-drums` with nothing but `bad-snare`, and `bad-drums`, which has a fault of its own too.
fn presets(dir: &Path) {
    save(dir, "lead", &tone(false));
    save(dir, "bad-lead", &tone(true));
    save(dir, "kick", &hit(false));
    save(dir, "bad-snare", &hit(true));
    save(dir, "drums", &kit());
    let mut p = kit();
    refer(&mut p, SNARE, "no-such-hit");
    save(dir, "drums-missing", &p);
    let mut p = kit();
    refer(&mut p, KICK, "bad-snare");
    save(dir, "mute-drums", &p);
    let mut p = kit();
    add(&mut p, 99, "no.such.kind", 0.0);
    save(dir, "bad-drums", &p);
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

/// A kit with `KICK` on note 36 and `SNARE`, whose preset is broken, on note 38. Each chokes the
/// other.
fn kit() -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, KIT, KIT_KIND, 0.0);
    add(&mut p, OUT, "out", 1600.0);
    connect(&mut p, jack(KIT, "out"), jack(OUT, "in"));
    for (id, sound, note) in [(KICK, "kick", 36.0), (SNARE, "bad-snare", 38.0)] {
        add(&mut p, id, SLOT_KIND, 3000.0 + id as f32 * 200.0);
        refer(&mut p, id, sound);
        connect(&mut p, jack(id, "out"), jack(KIT, "slots"));
        for (param, value) in [("note", note), ("choke", 1.0)] {
            p.apply(&Op::SetParam {
                target: ParamTarget::Module {
                    id,
                    param: param.into(),
                },
                value,
            });
        }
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
    let error = &p.d.broken["user:bad-lead"].error;
    assert_eq!(error, "unknown module \"no.such.kind\"");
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

/// `GOOD` on the kit preset `drums`, and nothing on `BAD`.
fn kit_part(drums: &str) -> PatchState {
    let mut p = parts([drums, "lead"]);
    p.apply(&Op::SetSound {
        id: BAD,
        value: None,
    });
    p
}

#[test]
fn a_broken_hit_of_a_kit_preset_silences_only_its_drum() {
    let mut p = Piece::open(&kit_part("drums"));
    assert_eq!(p.d.compile_error, None);
    assert_eq!(p.broken(), ["user:bad-snare"]);
    assert_eq!(p.ui.keys_part, Some(GOOD));
    let mut g = p.graph();
    assert_eq!(peak(&mut g, 38), 0.0);
    assert!(peak(&mut g, 36) > 0.01);

    // The silent drum does not choke the kick, as a missing one would not.
    let play = |drums: &str| {
        let mut g = Piece::open(&kit_part(drums)).graph();
        g.for_each_drum_pad(|d| d.note_on(0, 36, 100));
        for _ in 0..20 {
            g.process_block();
        }
        g.for_each_drum_pad(|d| d.note_on(0, 38, 100));
        samples(&mut g)
    };
    let got = play("drums");
    assert!(got.iter().any(|&b| f32::from_bits(b).abs() > 0.01));
    assert_eq!(got, play("drums-missing"));

    // The library reads the repaired hit.
    save(p.dir.path(), "bad-snare", &hit(false));
    p.d.linker.forget();
    p.deliver();
    assert!(p.broken().is_empty());
    assert!(peak(&mut p.graph(), 38) > 0.01);
}

#[test]
fn a_kit_preset_with_a_fault_of_its_own_is_named_beside_its_broken_hit() {
    let mut p = Piece::open(&kit_part("bad-drums"));
    assert_eq!(p.d.compile_error, None);
    assert_eq!(p.broken(), ["user:bad-drums", "user:bad-snare"]);
    assert_eq!(peak(&mut p.graph(), 36), 0.0);
}

#[test]
fn a_kit_preset_without_a_drum_that_plays_does_not_take_the_keyboard() {
    // `BAD` is first in the rack.
    let p = Piece::open(&parts(["lead", "mute-drums"]));
    assert_eq!(p.broken(), ["user:bad-snare"]);
    assert_eq!(p.ui.keys_part, Some(GOOD));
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
    size: egui::Vec2,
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
            size: SIZE,
            t: 0.0,
            _collector: collector,
        };
        w.frames();
        w
    }

    /// One frame of the app, returning the texts it painted and where.
    fn frame(&mut self) -> Vec<(String, Rect)> {
        self.paint().0
    }

    /// One frame of the app: the texts it painted and where, and its amber outlines.
    fn paint(&mut self) -> (Vec<(String, Rect)>, Vec<Rect>) {
        let amber = kit::tone(&self.ui.style, kit::Tone::Warn);
        type Painted = (Vec<(String, Rect)>, Vec<Rect>);
        fn walk(s: egui::Shape, amber: egui::Color32, out: &mut Painted) {
            match s {
                egui::Shape::Vec(v) => v.into_iter().for_each(|s| walk(s, amber, out)),
                egui::Shape::Rect(r) if r.stroke.color == amber => out.1.push(r.rect),
                egui::Shape::Text(t) => {
                    let at = t.galley.rect.translate(t.pos.to_vec2());
                    out.0.push((t.galley.text().to_string(), at));
                }
                _ => {}
            }
        }
        let screen = Rect::from_min_size(Pos2::ZERO, self.size);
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
        let mut out = Painted::default();
        shapes
            .into_iter()
            .for_each(|c| walk(c.shape, amber, &mut out));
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

    /// Whether an amber outline goes around the whole of `key`.
    fn outlined(&mut self, key: &str) -> bool {
        let (_, outlines) = self.paint();
        let r = self.ui.hits[key];
        outlines.iter().any(|o| {
            let d = (o.min - r.min).abs() + (o.max - r.max).abs();
            d.max_elem() < 0.5
        })
    }

    fn zoom(&mut self, zoom: f32) {
        self.ui.zoom = zoom;
        self.frames();
        assert_eq!(self.ui.zoom, zoom);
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

#[test]
fn the_popup_names_a_broken_hit_of_a_kit_preset_with_the_part_on_it() {
    let mut w = Window::open(&kit_part("drums"));
    let texts = w.frames();
    assert_eq!(count(&texts, "bad-snare"), 1, "{texts:?}");
    let used: Vec<_> = texts.iter().filter(|t| t.contains("Used by")).collect();
    let line = "Used by bad-snare in drums. Error: unknown module \"no.such.kind\".";
    assert_eq!(used, [line]);
}

#[test]
fn a_popup_with_nothing_left_to_name_closes() {
    let mut w = Window::open(&parts(["lead", "bad-lead"]));
    assert_eq!(count(&w.frames(), TITLE), 1);
    let mut lead = PatchState::new();
    add(&mut lead, BAD, SOUND_KIND, 0.0);
    refer(&mut lead, BAD, "lead");
    w.editor.edit(vec![Op::SetSound {
        id: BAD,
        value: lead.sounds.remove(&BAD),
    }]);
    assert_eq!(count(&w.frames(), TITLE), 0);
    assert_eq!(w.ui.broken_notice, BrokenNotice::Closed);
}

#[test]
fn the_close_button_of_a_long_popup_stays_in_a_low_window() {
    user_library();
    let sounds = Path::new(env!("CARGO_TARGET_TMPDIR")).join("broken-preset-user/sounds");
    let mut doc = PatchState::new();
    add(&mut doc, OUT, "out", 0.0);
    for id in 100..120 {
        let name = format!("many-{id}");
        save(&sounds, &name, &tone(true));
        add(&mut doc, id, SOUND_KIND, id as f32 * 300.0);
        refer(&mut doc, id, &name);
    }
    let mut w = Window::open(&doc);
    w.size = vec2(1180.0, 680.0);
    w.frames();
    assert_eq!(w.ui.broken.len(), 20);
    let close = w.ui.hits["broken-preset:close"];
    let window = Rect::from_min_size(Pos2::ZERO, w.size);
    assert!(window.contains_rect(close), "{close:?}");
    w.close_popup();
    assert_eq!(count(&w.frames(), TITLE), 0);
}

/// What the inspector says with "Why no sound?" open and `focus` selected.
fn why(doc: &PatchState, focus: u64) -> String {
    let mut w = Window::open(doc);
    w.close_popup();
    w.ui.drawer_open = true;
    w.ui.inspect.open = true;
    w.ui.inspect.why = true;
    w.ui.selected_module = Some(focus);
    w.frames().join("\n")
}

const FROZEN: &str = "audio keeps playing the last version that did";

#[test]
fn why_no_sound_blames_the_broken_preset_only_for_what_it_silences() {
    let doc = parts(["lead", "bad-lead"]);
    let fact = "is silent: its preset \"bad-lead\" is broken (unknown module \"no.such.kind\").";
    let bad = why(&doc, BAD);
    assert!(bad.contains(fact), "{bad}");
    assert!(
        !bad.contains(FROZEN) && !bad.contains("Signal path"),
        "{bad}"
    );
    let good = why(&doc, GOOD);
    assert!(
        !good.contains("is broken") && !good.contains(FROZEN),
        "{good}"
    );
    assert!(good.contains("Signal path from lead"), "{good}");

    let snare = "bad-snare is silent: its preset \"bad-snare\" is broken";
    for (focus, blamed) in [(SNARE, true), (KIT, true), (KICK, false)] {
        let text = why(&kit(), focus);
        assert_eq!(text.contains(snare), blamed, "{focus}: {text}");
    }
    let drums = why(&kit_part("drums"), GOOD);
    let snare = "bad-snare in drums is silent: its preset \"bad-snare\" is broken";
    assert!(drums.contains(snare), "{drums}");
    assert!(drums.contains("Signal path from drums"), "{drums}");
}

#[test]
fn why_no_sound_still_reports_an_error_of_the_piece() {
    let mut doc = parts(["lead", "bad-lead"]);
    add(&mut doc, 99, "not.a.module", 0.0);
    let text = why(&doc, GOOD);
    assert!(text.contains("The patch does not compile"), "{text}");
    assert!(
        text.contains("not.a.module") && text.contains(FROZEN),
        "{text}"
    );
}

#[test]
fn an_inspected_output_of_a_broken_part_says_why_it_measures_nothing() {
    let mut w = Window::open(&parts(["lead", "bad-lead"]));
    w.close_popup();
    w.ui.drawer_open = true;
    let sel = |id| Sel {
        id,
        port: "out".into(),
    };
    for (id, broken) in [(BAD, true), (GOOD, false)] {
        w.ui.inspect.select(sel(id), w.t);
        w.ui.inspect.audio = true;
        let Some(Command::Inspect(Some(target))) = w.ui.inspect.frame(&w.editor, true, w.t) else {
            panic!("no tap asked for");
        };
        let report = ProbeReport {
            token: target.token,
            generation: w.d.generation,
            seq: 0,
            end_sample: 0,
            status: ProbeStatus::NotInGraph,
            fading: false,
            samples: 0,
            lanes: 0,
            lanes_total: 0,
            voiced: false,
            lane: Default::default(),
            view: Default::default(),
        };
        assert!(w.ui.inspect.accept(report, w.t, 0.0));
        let texts = w.frame();
        let says = |s: &str| texts.iter().any(|(t, _)| t.contains(s));
        assert_eq!(says("its preset is broken"), broken, "{texts:?}");
        assert_eq!(says("it is being rebuilt"), !broken, "{texts:?}");
    }
}

#[test]
fn a_broken_part_or_drum_is_marked_at_the_lowest_zoom() {
    let mut w = Window::open(&kit());
    w.close_popup();
    for zoom in [1.0, MIN_ZOOM] {
        w.zoom(zoom);
        assert!(w.outlined(&format!("kit-row:{SNARE}")), "{zoom}");
        assert!(!w.outlined(&format!("kit-row:{KICK}")), "{zoom}");
    }
    let mut w = Window::open(&parts(["lead", "bad-lead"]));
    w.close_popup();
    w.zoom(MIN_ZOOM);
    assert!(w.outlined(&format!("module:{BAD}")));
    assert!(!w.outlined(&format!("module:{GOOD}")));
}

/// Stores the kit preset `name` with the hits `sounds` on its two drums and pinned knobs that
/// fill the card of a part.
fn save_drums(name: &str, sounds: [&str; 2]) {
    user_library();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("broken-preset-user/sounds");
    let mut p = kit();
    refer(&mut p, KICK, sounds[0]);
    refer(&mut p, SNARE, sounds[1]);
    let mixer = 20;
    add(&mut p, mixer, "mixer", 800.0);
    for param in kabl_modules::registry::info_for("mixer").unwrap().params {
        p.apply(&Op::SetParam {
            target: ParamTarget::Module {
                id: mixer,
                param: format!("pin.{}", param.name),
            },
            value: 1.0,
        });
    }
    save(&dir, name, &p);
}

#[test]
fn the_card_of_a_part_names_the_broken_drums_of_its_kit_preset() {
    save_drums("one-broken", ["kick", "bad-snare"]);
    save_drums("two-broken", ["bad-snare", "bad-snare"]);
    save_drums("none-broken", ["kick", "kick"]);
    let card = format!("module:{GOOD}");
    let tag = format!("part-broken-drums:{GOOD}");
    for (drums, text, names) in [
        ("one-broken", "Broken drum", "bad-snare"),
        ("two-broken", "Broken drums", "bad-snare (1), bad-snare (2)"),
    ] {
        let mut w = Window::open(&kit_part(drums));
        w.close_popup();
        for zoom in [1.0, 0.56] {
            w.zoom(zoom);
            let texts = w.texts_in(&card);
            assert_eq!(count(&texts, text), 1, "{zoom}: {texts:?}");
            assert_eq!(count(&texts, MARK), 0, "{zoom}: {texts:?}");
            assert!(!w.outlined(&card), "{zoom}");
            let at = w.ui.hits[&tag];
            assert!(w.ui.hits[&card].contains_rect(at), "{zoom}: {at:?}");
            let mut on_card = vec!["part:", "part-fx:", "part-changed:"];
            // A kit without a drum that plays does not take the keyboard.
            if drums == "one-broken" {
                on_card.push("part-keys:");
            }
            for kind in on_card {
                let prefix = format!("{kind}{GOOD}");
                let hits = w.ui.hits.iter().filter(|(key, _)| key.starts_with(&prefix));
                let hits: Vec<_> = hits.collect();
                assert!(!hits.is_empty(), "{zoom}: no {prefix}");
                for (key, r) in hits {
                    let over = r.intersect(at).size();
                    assert!(over.min_elem() < 0.5, "{zoom}: {key} {r:?} under {at:?}");
                }
            }
        }
        w.zoom(1.0);
        w.events.push(Event::PointerMoved(w.ui.hits[&tag].center()));
        // The tip opens after half a second.
        w.frames();
        let texts = w.frames();
        let tip = format!("Silent, their presets are broken: {names}");
        assert_eq!(count(&texts, &tip), 1, "{texts:?}");

        w.zoom(MIN_ZOOM);
        assert!(w.outlined(&card));
    }

    let mut w = Window::open(&kit_part("none-broken"));
    for zoom in [1.0, MIN_ZOOM] {
        w.zoom(zoom);
        assert!(!w.ui.hits.contains_key(&tag));
        assert!(!w.outlined(&card));
    }
}

#[test]
fn the_tag_of_a_broken_drum_goes_with_the_repair() {
    user_library();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("broken-preset-user/sounds");
    save(&dir, "repaired-snare", &hit(true));
    save_drums("repaired", ["kick", "repaired-snare"]);
    let mut w = Window::open(&kit_part("repaired"));
    w.close_popup();
    let tag = format!("part-broken-drums:{GOOD}");
    assert!(w.ui.hits.contains_key(&tag));

    save(&dir, "repaired-snare", &hit(false));
    library::linker().forget();
    w.frames();
    assert!(w.ui.broken.is_empty());
    assert!(!w.ui.hits.contains_key(&tag));
    assert!(!w.outlined(&format!("module:{GOOD}")));
}
