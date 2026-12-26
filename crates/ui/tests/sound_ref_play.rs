//! A Sound reference plays in the app: the controller compiles its expansion
//! (`kabl_engine::sound_ref::expand`), on the synchronous and the background compile path, and
//! the rack names a reference whose Sound cannot be found as missing. So does a drum kit, which
//! takes the keyboard as a part does.

use std::sync::Arc;
use std::time::{Duration, Instant};

use basedrop::{Collector, Owned};
use kabl_core::sound_ref::{Linker, SoundRef, KIT_KIND, SLOT_KIND, SOUND_KIND};
use kabl_core::{Op, ParamTarget, PatchLog, PatchState, PortRef, Source, Vec2};
use kabl_engine::compile::{compile, CompiledPatch};
use kabl_engine::runtime::{Feedback, ToAudio};
use kabl_engine::sound_ref::{expand, expand_for, namespaced};
use kabl_ui::control::{self, Delivery, Outcome};
use kabl_ui::{names, PatchEditor, UiState};

const SR: f32 = 48000.0;
const VOICES: usize = 8;
const AFTERGLOW: &str = "factory:presets/afterglow";

/// Reference 1 to `preset` (stored as `name`) with `m1`, cabled to output 2.
fn reference(preset: &str, name: &str, m1: f32) -> PatchState {
    reference_log(preset, name, m1).state().clone()
}

/// [`reference`] as the log of the edits that made it.
fn reference_log(preset: &str, name: &str, m1: f32) -> PatchLog {
    let mut log = PatchLog::new();
    let mut apply = |op| log.append_new(op, 0, Source::User);
    for (id, kind) in [(1, SOUND_KIND), (2, "out")] {
        apply(Op::AddModule {
            id,
            kind: kind.into(),
            pos: Vec2::default(),
        });
    }
    apply(Op::SetParam {
        target: ParamTarget::Module {
            id: 1,
            param: "m1".into(),
        },
        value: m1,
    });
    apply(Op::SetSound {
        id: 1,
        value: Some(SoundRef {
            preset: preset.into(),
            hash: String::new(),
            name: name.into(),
        }),
    });
    apply(Op::Connect {
        id: 1,
        from: PortRef::Module {
            id: 1,
            port: "out".into(),
        },
        to: PortRef::Module {
            id: 2,
            port: "in".into(),
        },
    });
    log
}

/// Both channels of 600 blocks with a keyboard note on voice 0 held for the first 400.
fn play(g: &mut CompiledPatch) -> Vec<u32> {
    let mut out = Vec::new();
    for b in 0..600 {
        if b == 0 {
            g.note_on(0, 0.0, 0.8);
        }
        if b == 400 {
            g.note_off(0);
        }
        g.process_block();
        out.extend(g.left().iter().chain(g.right()).map(|s| s.to_bits()));
    }
    out
}

fn silent(bits: &[u32]) -> bool {
    bits.iter().all(|&b| f32::from_bits(b) == 0.0)
}

/// What `compile(expand(doc))` plays.
fn expected(doc: &PatchState) -> Vec<u32> {
    play(&mut compile(&expand(doc, &kabl_ui::library::linker()), SR, VOICES).unwrap())
}

struct H {
    d: Delivery,
    rx: rtrb::Consumer<ToAudio>,
    _collector: Collector,
}

impl H {
    fn new(playing: Option<&PatchState>) -> Self {
        let collector = Collector::new();
        let (tx, rx) = rtrb::RingBuffer::new(control::QUEUE);
        let d = Delivery::new(
            Some(tx),
            collector.handle(),
            Arc::new(Feedback::default()),
            SR,
            VOICES,
            playing,
        );
        H {
            d,
            rx,
            _collector: collector,
        }
    }

    /// The next graph the controller sends, waiting for a background compile.
    fn graph(&mut self) -> Owned<CompiledPatch> {
        let start = Instant::now();
        loop {
            self.d.flush();
            match self.rx.pop() {
                Ok(ToAudio::Graph(g)) => return g,
                Ok(_) => {}
                Err(_) => {
                    assert!(start.elapsed() < Duration::from_secs(20), "no graph sent");
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
    }
}

#[test]
fn the_controller_compiles_the_expansion_of_a_reference() {
    let doc = reference(AFTERGLOW, "Afterglow", 0.9);
    let want = expected(&doc);
    assert!(!silent(&want), "Afterglow is silent");
    // The unexpanded reference is the silent stub, so matching `want` takes the expansion.
    assert!(silent(&play(&mut compile(&doc, SR, VOICES).unwrap())));

    for background in [false, true] {
        let mut h = H::new(None);
        h.d.async_compile = background;
        assert_eq!(h.d.sync(&doc, true, false), Outcome::Compiled);
        let got = play(&mut h.graph());
        assert!(got == want, "background compile: {background}");
    }
}

#[test]
fn a_macro_on_a_reference_moves_its_sound_as_a_runtime_value() {
    let mut h = H::new(None);
    assert_eq!(
        h.d.sync(&reference(AFTERGLOW, "Afterglow", 0.9), true, false),
        Outcome::Compiled
    );
    let out =
        h.d.sync(&reference(AFTERGLOW, "Afterglow", 0.1), false, false);
    assert!(matches!(out, Outcome::Values(n) if n > 0), "{out:?}");
}

#[test]
fn a_document_first_played_unexpanded_compiles_its_expansion_on_the_first_delivery() {
    let doc = reference(AFTERGLOW, "Afterglow", 0.9);
    let mut editor = PatchEditor::from_log(reference_log(AFTERGLOW, "Afterglow", 0.9));
    editor.take_dirty();
    let mut h = H::new(Some(editor.state()));
    let mut ui = UiState::default();
    assert_eq!(
        control::deliver(&mut editor, &mut ui, &mut h.d),
        Outcome::Compiled
    );
    assert!(play(&mut h.graph()) == expected(&doc));
    assert_eq!(
        control::deliver(&mut editor, &mut ui, &mut h.d),
        Outcome::Nothing
    );
}

#[test]
fn a_missing_reference_is_named_missing_and_the_patch_still_compiles() {
    let missing = reference("factory:presets/no-such-sound", "Glow", 0.9);
    assert_eq!(names::rack_title(&missing, 1), "Glow (missing)");
    let found = reference(AFTERGLOW, "Afterglow", 0.9);
    assert_eq!(names::rack_title(&found, 1), "Afterglow");
    // The same reference is missing for a linker that has no factory Sounds.
    assert_eq!(
        names::sound_title(&found, 1, &Linker::new(None, None)).as_deref(),
        Some("Afterglow (missing)")
    );
    // A module that is not a reference keeps its rack name.
    assert_eq!(names::rack_title(&found, 2), names::rack_name("out"));

    let mut h = H::new(None);
    assert_eq!(h.d.sync(&missing, true, false), Outcome::Compiled);
    assert!(silent(&play(&mut h.graph())));
}

const A: u64 = 1;
const B: u64 = 3;
const C: u64 = 5;
const OUT: u64 = 2;
const MIXER: u64 = 7;
const MIDI: u64 = 8;

/// Afterglow parts `A` (rack-first) and `B` into a mixer's `in1`/`in2` at `levels`, the
/// mixer to the out, and part `C` with its gate cabled from a `midi.in` and its Out unpatched.
fn parts_log(levels: [f32; 2]) -> PatchLog {
    let mut log = PatchLog::new();
    let mut apply = |op| log.append_new(op, 0, Source::User);
    for (id, kind, x) in [
        (A, SOUND_KIND, 0.0),
        (OUT, "out", 100.0),
        (B, SOUND_KIND, 400.0),
        (C, SOUND_KIND, 800.0),
        (MIXER, "mixer", 1200.0),
        (MIDI, "midi.in", 1600.0),
    ] {
        apply(Op::AddModule {
            id,
            kind: kind.into(),
            pos: Vec2 { x, y: 0.0 },
        });
    }
    for id in [A, B, C] {
        apply(Op::SetSound {
            id,
            value: Some(SoundRef {
                preset: AFTERGLOW.into(),
                hash: String::new(),
                name: "Afterglow".into(),
            }),
        });
    }
    for (i, level) in levels.into_iter().enumerate() {
        apply(Op::SetParam {
            target: ParamTarget::Module {
                id: MIXER,
                param: format!("level{}", i + 1),
            },
            value: level,
        });
    }
    let jack = |id, port: &str| PortRef::Module {
        id,
        port: port.into(),
    };
    for (cid, from, to) in [
        (1, jack(A, "out"), jack(MIXER, "in1")),
        (2, jack(B, "out"), jack(MIXER, "in2")),
        (3, jack(MIXER, "out"), jack(OUT, "in")),
        (4, jack(MIDI, "gate"), jack(C, "gate")),
    ] {
        apply(Op::Connect { id: cid, from, to });
    }
    log
}

fn parts(levels: [f32; 2]) -> PatchState {
    parts_log(levels).state().clone()
}

/// The modules and cables of reference `r`'s expansion.
fn of_part(p: &PatchState, r: u64) -> (Vec<(u64, String)>, Vec<u64>) {
    let mine = |id: u64| id >= 1 << 62 && (id & !(1 << 62)) >> 24 == r;
    (
        p.modules
            .iter()
            .filter(|(&id, _)| mine(id))
            .map(|(&id, m)| (id, format!("{m:?}")))
            .collect(),
        p.cables.keys().copied().filter(|&id| mine(id)).collect(),
    )
}

#[test]
fn only_the_keyed_part_plays_from_the_keyboard() {
    let linker = kabl_ui::library::linker();
    let doc = parts([1.0, 1.0]);
    assert_eq!(expand(&doc, &linker), expand_for(&doc, &linker, None));

    let keyed = expand_for(&doc, &linker, Some(A));
    let glow = linker.link(AFTERGLOW).unwrap();
    let midi = *glow
        .state
        .modules
        .iter()
        .find(|(_, m)| m.kind == "midi.in")
        .unwrap()
        .0;
    assert!(keyed.modules.contains_key(&namespaced(A, midi)));
    assert!(!keyed.modules.contains_key(&namespaced(B, midi)));
    assert!(!keyed.modules.contains_key(&namespaced(C, midi)));
    // With no part named, both uncabled parts keep theirs.
    let open = expand(&doc, &linker);
    assert!(open.modules.contains_key(&namespaced(B, midi)));
    // The cabled part expands the same either way.
    assert_eq!(of_part(&keyed, C), of_part(&open, C));

    // A held key: A alone makes the whole output, B adds nothing.
    // As values: a silent B may turn a -0.0 sample into 0.0.
    let render = |levels| -> Vec<f32> {
        play(&mut compile(&expand_for(&parts(levels), &linker, Some(A)), SR, VOICES).unwrap())
            .into_iter()
            .map(f32::from_bits)
            .collect()
    };
    let both = render([1.0, 1.0]);
    assert!(both.iter().any(|&s| s != 0.0), "A sounds");
    assert!(both == render([1.0, 0.0]), "B is silent");
    assert!(
        render([0.0, 1.0]).iter().all(|&s| s == 0.0),
        "only A sounds"
    );
    // Without a keyed part, B plays too.
    let all = |levels| play(&mut compile(&expand(&parts(levels), &linker), SR, VOICES).unwrap());
    assert!(all([1.0, 1.0]) != all([1.0, 0.0]));
}

#[test]
fn the_keyboard_follows_the_selected_part_and_stays_on_it() {
    let doc = parts([1.0, 1.0]);
    // Nothing selected yet: the first uncabled part in rack order.
    assert_eq!(control::keys_part(&doc, None, None), Some(A));
    // It follows a selected uncabled part.
    assert_eq!(control::keys_part(&doc, Some(B), Some(A)), Some(B));
    // A selected non-part, or the cabled part, leaves it where it was.
    assert_eq!(control::keys_part(&doc, Some(OUT), Some(B)), Some(B));
    assert_eq!(control::keys_part(&doc, Some(C), Some(B)), Some(B));
    assert_eq!(control::keys_part(&doc, Some(C), None), Some(A));
    // The keyed part deleted: back to the first uncabled part.
    let mut gone = doc.clone();
    gone.apply(&Op::RemoveModule { id: B });
    assert_eq!(control::keys_part(&gone, Some(OUT), Some(B)), Some(A));
    // Only a cabled part: none.
    gone.apply(&Op::RemoveModule { id: A });
    assert_eq!(control::keys_part(&gone, Some(C), Some(A)), None);
}

#[test]
fn a_missing_part_first_in_rack_order_leaves_the_keyboard_to_the_next_part() {
    let mut doc = parts([1.0, 1.0]);
    doc.apply(&Op::SetSound {
        id: A,
        value: Some(SoundRef {
            preset: "user:no-such-part-sound-ref-3a".into(),
            hash: String::new(),
            name: "Gone".into(),
        }),
    });
    // The default skips a part that would not play.
    assert_eq!(control::keys_part(&doc, None, None), Some(B));
    // So does a part the keyboard played before that has since gone missing.
    assert_eq!(control::keys_part(&doc, None, Some(A)), Some(B));
    // The user may still pick it.
    assert_eq!(control::keys_part(&doc, Some(A), Some(B)), Some(A));
}

#[test]
fn selecting_another_part_recompiles_once_and_leaves_the_document_alone() {
    let mut editor = PatchEditor::from_log(parts_log([1.0, 1.0]));
    editor.take_dirty();
    let mut h = H::new(Some(editor.state()));
    let mut ui = UiState::default();
    assert_eq!(
        control::deliver(&mut editor, &mut ui, &mut h.d),
        Outcome::Compiled
    );
    h.graph();
    assert_eq!(ui.keys_part, Some(A));
    let log = editor.log().all_entries().len();
    let undo = editor.can_undo();

    ui.selected_module = Some(B);
    assert_eq!(
        control::deliver(&mut editor, &mut ui, &mut h.d),
        Outcome::Compiled
    );
    h.graph();
    assert_eq!(ui.keys_part, Some(B));
    assert_eq!(
        control::deliver(&mut editor, &mut ui, &mut h.d),
        Outcome::Nothing
    );
    // Re-selecting it, or selecting a non-part, compiles nothing.
    for selected in [Some(B), Some(OUT), None] {
        ui.selected_module = selected;
        assert_eq!(
            control::deliver(&mut editor, &mut ui, &mut h.d),
            Outcome::Nothing
        );
    }
    assert_eq!(ui.keys_part, Some(B));
    assert_eq!(editor.log().all_entries().len(), log);
    assert_eq!(editor.can_undo(), undo);
}

#[test]
fn a_missing_sound_is_looked_up_once_until_the_library_rescans() {
    let preset = "user:no-such-sound-sound-ref-3a";
    let doc = reference(preset, "Ghost", 0.9);
    for _ in 0..200 {
        assert_eq!(names::rack_title(&doc, 1), "Ghost (missing)");
    }
    assert_eq!(kabl_ui::library::missing_lookups(preset), 1);
    let root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-user-root");
    // Opening a library rescans it.
    kabl_ui::library::Library::open(None, root);
    assert_eq!(kabl_ui::library::missing_lookups(preset), 0);
    names::rack_title(&doc, 1);
    assert_eq!(kabl_ui::library::missing_lookups(preset), 1);
}

const KIT: u64 = 20;
/// A slot of `KIT`, and in the preset `kit` a slot of its kit.
const SLOT: u64 = 21;

fn jack(id: u64, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

fn add(e: &mut PatchState, id: u64, kind: &str, x: f32) {
    e.apply(&Op::AddModule {
        id,
        kind: kind.into(),
        pos: Vec2 { x, y: 0.0 },
    });
}

fn connect(p: &mut PatchState, id: u64, from: PortRef, to: PortRef) {
    p.apply(&Op::Connect { id, from, to });
}

fn refer(p: &mut PatchState, id: u64, name: &str) {
    p.apply(&Op::SetSound {
        id,
        value: Some(SoundRef {
            preset: format!("user:{name}"),
            hash: String::new(),
            name: name.into(),
        }),
    });
}

/// `KIT` at `x` with `SLOT` on the hit `name`, cabled to the out `OUT`.
fn kit(name: &str, x: f32) -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, KIT, KIT_KIND, x);
    add(&mut p, SLOT, SLOT_KIND, x);
    add(&mut p, OUT, "out", 2000.0);
    refer(&mut p, SLOT, name);
    connect(&mut p, 1, jack(KIT, "out"), jack(OUT, "in"));
    connect(&mut p, 2, jack(SLOT, "out"), jack(KIT, "slots"));
    p
}

/// A library with the hit `kick` and the drum kit preset `kit`, whose one slot plays it.
fn drums() -> (tempfile::TempDir, Arc<Linker>) {
    let dir = tempfile::tempdir().unwrap();
    let mut kick = PatchState::new();
    for (id, kind) in [(1, "drum.pad"), (2, "drum.kick"), (3, "out")] {
        add(&mut kick, id, kind, 0.0);
    }
    connect(&mut kick, 1, jack(1, "gate"), jack(2, "gate"));
    connect(&mut kick, 2, jack(1, "velocity"), jack(2, "velocity"));
    connect(&mut kick, 3, jack(2, "out"), jack(3, "in"));
    for (name, p) in [("kick", kick), ("kit", kit("kick", 0.0))] {
        kabl_core::save(&dir.path().join(name), PatchEditor::seed_from(&p).log()).unwrap();
    }
    let linker = Arc::new(Linker::new(None, Some(dir.path().into())));
    (dir, linker)
}

/// Whether `g` sounds after a note on 36, the note of a slot by default.
fn struck(g: &mut CompiledPatch) -> bool {
    g.for_each_drum_pad(|d| d.note_on(0, 36, 100));
    (0..100).any(|_| {
        g.process_block();
        g.left().iter().any(|s| s.abs() > 0.01)
    })
}

#[test]
fn an_inline_kit_plays_in_the_app() {
    let (_dir, linker) = drums();
    let mut editor = PatchEditor::seed_from(&kit("kick", 0.0));
    let mut ui = UiState::default();
    // A document the first graph played, and one that is delivered whole.
    for playing in [true, false] {
        let mut h = H::new(playing.then(|| editor.state()));
        h.d.linker = linker.clone();
        if !playing {
            assert_eq!(h.d.sync(editor.state(), true, false), Outcome::Compiled);
        } else {
            let out = control::deliver(&mut editor, &mut ui, &mut h.d);
            assert_eq!(out, Outcome::Compiled);
        }
        assert!(struck(&mut h.graph()), "first played: {playing}");

        editor.set_param(SLOT, "level_db", if playing { -6.0 } else { -9.0 });
        let out = h.d.sync(editor.state(), false, false);
        assert!(matches!(out, Outcome::Values(n) if n > 0), "{out:?}");
        editor.take_dirty();
    }
}

#[test]
fn the_keyboard_can_play_a_kit() {
    let (_dir, linker) = drums();
    const LFO: u64 = 30;
    let part = |p: &mut PatchState, id, x| {
        add(p, id, SOUND_KIND, x);
        refer(p, id, "kit");
    };
    // `keys_part` after a delivery with each selection in turn, and whether the last graph sent sounds.
    let keys = |doc: &PatchState, selections: &[Option<u64>]| {
        let mut editor = PatchEditor::seed_from(doc);
        let mut h = H::new(Some(doc));
        h.d.linker = linker.clone();
        let mut ui = UiState::default();
        let mut sounds = false;
        let keys: Vec<_> = selections
            .iter()
            .map(|&s| {
                ui.selected_module = s;
                if control::deliver(&mut editor, &mut ui, &mut h.d) == Outcome::Compiled {
                    sounds = struck(&mut h.graph());
                }
                ui.keys_part
            })
            .collect();
        (keys, sounds)
    };
    let cabled = |doc: &PatchState, id: u64, port: &str| {
        let mut doc = doc.clone();
        add(&mut doc, LFO, "lfo", 0.0);
        connect(&mut doc, LFO, jack(LFO, "out"), jack(id, port));
        doc
    };

    // Only a kit: it has the keyboard, and selecting its slot changes nothing.
    let alone = kit("kick", 0.0);
    let (got, sounds) = keys(&alone, &[None, Some(SLOT)]);
    assert_eq!(got, [Some(KIT); 2]);
    assert!(sounds);

    // A part first in rack order has it until the kit is selected. Only the kit is cabled out.
    let mut both = kit("kick", 400.0);
    part(&mut both, A, 0.0);
    let (got, sounds) = keys(&both, &[None]);
    assert_eq!(got, [Some(A)]);
    assert!(!sounds, "the kit is off the keyboard");
    let (got, sounds) = keys(&both, &[Some(KIT)]);
    assert_eq!(got, [Some(KIT)]);
    assert!(sounds);
    let (got, _) = keys(&both, &[None, Some(KIT), None, Some(SLOT)]);
    assert_eq!(got, [Some(A), Some(KIT), Some(KIT), Some(KIT)]);

    // A sequenced kit is never chosen, selected or not. A cabled velocity or accent is no notes.
    for (id, port) in [
        (KIT, "gate"),
        (KIT, "pitch"),
        (KIT, "velocity"),
        (SLOT, "gate"),
        (SLOT, "open"),
    ] {
        let (got, _) = keys(&cabled(&alone, id, port), &[None, Some(KIT)]);
        assert_eq!(got, [None, None], "{id} {port}");
        let (got, _) = keys(&cabled(&both, id, port), &[Some(KIT)]);
        assert_eq!(got, [Some(A)], "{id} {port}");
    }
    for port in ["velocity", "accent"] {
        let (got, _) = keys(&cabled(&alone, SLOT, port), &[None]);
        assert_eq!(got, [Some(KIT)], "{port}");
    }

    // The same for the slot jacks of a part.
    for (port, want) in [("gate", KIT), ("open", KIT), ("velocity", A), ("accent", A)] {
        let doc = cabled(&both, A, &format!("{port}.{SLOT}"));
        assert_eq!(keys(&doc, &[None]).0, [Some(want)], "{port}");
    }

    // A kit whose hits are missing has it only while selected.
    let mut missing = both.clone();
    refer(&mut missing, SLOT, "no-such-hit");
    let (got, _) = keys(&missing, &[None, Some(KIT), None]);
    assert_eq!(got, [Some(A), Some(KIT), Some(A)]);
    let (got, _) = keys(&kit("no-such-hit", 0.0), &[None, Some(KIT)]);
    assert_eq!(got, [None, Some(KIT)]);
}

#[test]
fn a_part_on_a_kit_without_hits_leaves_the_keyboard_to_the_next() {
    let (dir, linker) = drums();
    let empty = kit("no-such-hit", 0.0);
    let log = PatchEditor::seed_from(&empty);
    kabl_core::save(&dir.path().join("empty"), log.log()).unwrap();
    let mut doc = kit("kick", 400.0);
    add(&mut doc, A, SOUND_KIND, 0.0);
    refer(&mut doc, A, "empty");
    let mut h = H::new(None);
    h.d.linker = linker;
    let mut ui = UiState::default();
    let mut editor = PatchEditor::seed_from(&PatchState::new());
    editor.edit(kabl_ui::compare::diff(editor.state(), &doc).unwrap());
    control::deliver(&mut editor, &mut ui, &mut h.d);
    assert_eq!(ui.keys_part, Some(KIT));
}

#[test]
fn slot_jacks_do_not_stop_a_patch_from_opening() {
    let mut e = PatchEditor::seed_from(&reference("user:no-such-kit-sound-ref", "Gone", 0.5));
    let lfo = e.add_module("lfo", Vec2::default());
    let mixer = e.add_module("mixer", Vec2::default());
    e.connect(jack(lfo, "out"), jack(1, "gate.2"));
    e.connect(jack(1, "out.2"), jack(mixer, "in1"));
    let route = e.connect_route(jack(lfo, "out"), 1, "m1");
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("piece.kabl");
    kabl_core::format::save_kabl(&file, e.log()).unwrap();

    let log = kabl_ui::library::read_patch(&file, &Default::default()).unwrap();
    assert_eq!(log.state(), e.state());
    let to = PortRef::Param {
        id: 1,
        param: "m1".into(),
    };
    assert_eq!(log.state().cables[&route].to, to);
    assert_eq!(kabl_ui::inspect::engine_output(log.state()), Ok(Some(OUT)));
}

/// Runs `body` in a process of its own, for the test `name`, whose user library holds the preset
/// `BROKEN`: it links, but has a module of an unknown kind. The linker of a process keeps the
/// library it first saw, so the other tests here cannot share it.
fn with_a_broken_preset(name: &str, body: impl FnOnce(PatchEditor)) {
    const CHILD: &str = "KABL_TEST_BROKEN_PRESET";
    if std::env::var_os(CHILD).is_some() {
        let doc = reference(BROKEN, "Broken", 0.5);
        let linked = kabl_ui::library::linker().link(BROKEN).unwrap();
        assert!(linked.supported);
        return body(PatchEditor::seed_from(&doc));
    }
    let dir = tempfile::tempdir().unwrap();
    let mut p = PatchState::new();
    add(&mut p, 1, "no.such.kind", 0.0);
    add(&mut p, 2, "out", 100.0);
    connect(&mut p, 1, jack(1, "out"), jack(2, "in"));
    let sounds = dir.path().join("sounds");
    std::fs::create_dir(&sounds).unwrap();
    let file = sounds.join("broken.kabl");
    kabl_core::format::save_kabl(&file, PatchEditor::seed_from(&p).log()).unwrap();
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture"])
        .env(CHILD, "1")
        .env("KABL_USER_DIR", dir.path())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("1 passed"),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

const BROKEN: &str = "user:broken";

#[test]
fn a_piece_on_a_preset_that_does_not_compile_opens() {
    with_a_broken_preset("a_piece_on_a_preset_that_does_not_compile_opens", |e| {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("piece.kabl");
        kabl_core::format::save_kabl(&file, e.log()).unwrap();
        let log = kabl_ui::library::read_patch(&file, &Default::default()).unwrap();
        assert_eq!(log.state(), e.state());

        // The first delivery names the preset and plays without it.
        let mut editor = PatchEditor::from_log(log);
        let mut h = H::new(Some(editor.state()));
        let mut ui = UiState::default();
        control::deliver(&mut editor, &mut ui, &mut h.d);
        assert_eq!(h.d.compile_error, None);
        let error = &h.d.broken[BROKEN].error;
        assert!(error.contains("no.such.kind"), "{error}");
        editor.edit(vec![Op::RemoveModule { id: 1 }]);
        control::deliver(&mut editor, &mut ui, &mut h.d);
        assert_eq!(h.d.compile_error, None);
    });
}

#[test]
fn a_composite_edit_works_beside_a_preset_that_does_not_compile() {
    with_a_broken_preset(
        "a_composite_edit_works_beside_a_preset_that_does_not_compile",
        |mut e| {
            let vca = e.add_module("vca", Vec2::default());
            let id =
                kabl_ui::composites::encapsulate(&mut e, [vca].into(), Default::default(), "Level")
                    .unwrap();
            kabl_ui::composites::duplicate(&mut e, id).unwrap();
            assert_eq!(e.state().composites.len(), 2);
        },
    );
}
