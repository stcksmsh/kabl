//! A Sound reference plays in the app: the controller compiles its expansion
//! (`kabl_engine::sound_ref::expand`), on the synchronous and the background compile path, and
//! the rack names a reference whose Sound cannot be found as missing.

use std::sync::Arc;
use std::time::{Duration, Instant};

use basedrop::{Collector, Owned};
use kabl_core::sound_ref::{Linker, SoundRef, SOUND_KIND};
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
