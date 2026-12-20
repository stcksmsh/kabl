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
use kabl_engine::sound_ref::expand;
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
