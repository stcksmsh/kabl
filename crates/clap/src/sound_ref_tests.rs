//! A Sound reference in the plugin state plays its Sound, and the state keeps the reference.
use super::*;
use kabl_core::sound_ref::{SoundRef, SOUND_KIND};
use kabl_core::{Op, ParamTarget, PatchState, PortRef, Vec2};
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::KeyEvent;

const AFTERGLOW: &str = "factory:presets/afterglow";

/// Reference 1 to Afterglow with m1 = 0.9, cabled to output 2.
fn reference() -> PatchState {
    let mut p = PatchState::new();
    for (id, kind) in [(1, SOUND_KIND), (2, "out")] {
        p.apply(&Op::AddModule {
            id,
            kind: kind.into(),
            pos: Vec2::default(),
        });
    }
    p.apply(&Op::SetParam {
        target: ParamTarget::Module {
            id: 1,
            param: "m1".into(),
        },
        value: 0.9,
    });
    p.apply(&Op::SetSound {
        id: 1,
        value: Some(SoundRef {
            preset: AFTERGLOW.into(),
            hash: String::new(),
            name: "Afterglow".into(),
        }),
    });
    p.apply(&Op::Connect {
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
    p
}

/// Runs the control worker as the plugin does (`Control::pump`, which syncs the editor's
/// document to the audio side), then holds a note and returns the loudest sample of
/// `p.render`, both channels.
fn peak(p: &mut Instrument) -> f32 {
    p.accept_loads();
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    for _ in 0..4 {
        p.shared.control.lock().unwrap().pump();
        p.render(&mut l, &mut r);
    }
    p.session.as_mut().unwrap().engine.key(KeyEvent::On {
        note: 60,
        velocity: 100,
    });
    let mut peak = 0.0f32;
    for _ in 0..400 {
        p.render(&mut l, &mut r);
        peak = l.iter().chain(&r).fold(peak, |m, s| m.max(s.abs()));
    }
    peak
}

#[test]
fn a_reference_in_the_state_plays_and_saves_as_the_reference() {
    let p = tests::instrument();
    let mut state = p.shared.snapshot();
    state.patch = reference();
    state.lanes = crate::automation::per_slot_serde::empty();
    let bytes = serde_json::to_vec(&state).unwrap();

    let mut p = tests::instrument();
    p.shared.load(SoundState::decode(&bytes).unwrap()).unwrap();
    let level = peak(&mut p);
    assert!(level > 0.01, "the reference plays Afterglow (peak {level})");

    // The editor, and so every later edit and save, holds the reference after the worker ran.
    assert_eq!(
        *p.shared.control.lock().unwrap().editor.state(),
        reference()
    );
    let saved = p.shared.snapshot_for_save().0.patch;
    assert_eq!(
        saved,
        reference(),
        "the state keeps the reference, not its expansion"
    );
    assert_eq!(saved.modules[&1].kind, SOUND_KIND);
    assert_eq!(saved.sounds[&1].preset, AFTERGLOW);
}

#[test]
fn prepare_plays_the_expansion_and_does_not_compile_it_again() {
    let scope = kabl_modules::code::CodeScope::new();
    let collector = Collector::new();
    let (_, mut delivery, ..) =
        prepare(&reference(), 48000.0, &collector.handle(), 0, 1.0, &scope).unwrap();
    let mut editor = PatchEditor::seed_from(&reference());
    editor.take_dirty();
    let mut view = UiState::default();
    for _ in 0..2 {
        assert_eq!(
            kabl_ui::control::deliver(&mut editor, &mut view, &mut delivery),
            kabl_ui::control::Outcome::Nothing
        );
    }
    assert_eq!(delivery.generation, 1, "no compile after prepare");
    drop(delivery);

    // Through the plugin's own load: the prepared engine sounds a held key, uncompiled again.
    let p = tests::instrument();
    let mut state = p.shared.snapshot();
    state.patch = reference();
    state.lanes = crate::automation::per_slot_serde::empty();
    let bytes = serde_json::to_vec(&state).unwrap();
    let mut p = tests::instrument();
    p.shared.load(SoundState::decode(&bytes).unwrap()).unwrap();
    let level = peak(&mut p);
    assert!(
        level > 0.01,
        "the prepared engine plays Afterglow (peak {level})"
    );
    assert_eq!(p.shared.control.lock().unwrap().delivery.generation, 1);
}

/// References 1 (rack-first) and 3 to Afterglow, 1 cabled to output 2, 3 unpatched.
fn two_parts() -> PatchState {
    let mut p = reference();
    p.apply(&Op::AddModule {
        id: 3,
        kind: SOUND_KIND.into(),
        pos: Vec2 { x: 800.0, y: 0.0 },
    });
    p.apply(&Op::SetSound {
        id: 3,
        value: Some(SoundRef {
            preset: AFTERGLOW.into(),
            hash: String::new(),
            name: "Afterglow".into(),
        }),
    });
    p
}

#[test]
fn a_host_load_keys_the_default_part_without_a_second_compile() {
    let p = tests::instrument();
    let mut state = p.shared.snapshot();
    state.patch = two_parts();
    state.lanes = crate::automation::per_slot_serde::empty();
    let bytes = serde_json::to_vec(&state).unwrap();

    let mut p = tests::instrument();
    {
        // The view still holds the previous document's selection and part, an id that names
        // the second part of the state about to load.
        let mut c = p.shared.control.lock().unwrap();
        c.view.selected_module = Some(3);
        c.view.keys_part = Some(3);
    }
    p.shared.load(SoundState::decode(&bytes).unwrap()).unwrap();
    let level = peak(&mut p);
    assert!(level > 0.01, "the first part plays (peak {level})");
    let c = p.shared.control.lock().unwrap();
    assert_eq!(c.view.keys_part, Some(1));
    assert_eq!(c.view.selected_module, None);
    assert_eq!(c.delivery.generation, 1, "no compile after the load");
}

#[test]
fn prepare_keeps_the_part_the_keyboard_played() {
    let scope = kabl_modules::code::CodeScope::new();
    let collector = Collector::new();
    // As on re-activation: the same document, the view keyed to the second part.
    let (_, mut delivery, ..) = prepare_keyed(
        &two_parts(),
        48000.0,
        &collector.handle(),
        0,
        1.0,
        &scope,
        Some(3),
    )
    .unwrap();
    let mut editor = PatchEditor::seed_from(&two_parts());
    editor.take_dirty();
    let mut view = UiState::default();
    view.keys_part = Some(3);
    assert_eq!(
        kabl_ui::control::deliver(&mut editor, &mut view, &mut delivery),
        kabl_ui::control::Outcome::Nothing
    );
    assert_eq!(view.keys_part, Some(3));
    assert_eq!(delivery.generation, 1, "no compile after prepare");
}

#[test]
fn a_browser_load_starts_on_the_default_part() {
    let mut p = tests::instrument();
    {
        // As the editor's browser opens a document: the view still holds the previous one's
        // selection and part, an id that names the second part of the new document.
        let mut c = p.shared.control.lock().unwrap();
        c.editor = PatchEditor::seed_from(&two_parts());
        c.view.loaded = true;
        c.view.selected_module = Some(3);
        c.view.keys_part = Some(3);
        assert!(c.pump(), "the plugin's load published the document");
        assert_eq!(c.view.keys_part, None, "the old part is forgotten");
        assert_eq!(c.view.selected_module, None);
    }
    let level = peak(&mut p);
    assert!(level > 0.01, "the first part plays (peak {level})");
    assert_eq!(p.shared.control.lock().unwrap().view.keys_part, Some(1));
}

/// A host's activation context that does nothing.
struct Host;

impl ActivateContext<Instrument> for Host {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }
    fn execute(&self, _: ()) {}
    fn set_latency_samples(&self, _: u32) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}

#[test]
fn reactivation_keeps_the_part_the_keyboard_played() {
    let p = tests::instrument();
    let mut state = p.shared.snapshot();
    state.patch = two_parts();
    state.lanes = crate::automation::per_slot_serde::empty();
    let bytes = serde_json::to_vec(&state).unwrap();
    let mut p = tests::instrument();
    p.shared.load(SoundState::decode(&bytes).unwrap()).unwrap();
    peak(&mut p);
    p.shared.control.lock().unwrap().view.keys_part = Some(3);

    // The host re-activates, at a new rate, on the same document.
    let config = BufferConfig {
        sample_rate: 44100.0,
        min_buffer_size: None,
        max_buffer_size: 512,
        process_mode: ProcessMode::Realtime,
    };
    assert!(p.activate(&Instrument::AUDIO_IO_LAYOUTS[0], &config, &mut Host));
    // Part 3 has no cable to the output, so the held key is silent; the delivery says which
    // part the new engine keys.
    peak(&mut p);
    let c = p.shared.control.lock().unwrap();
    assert_eq!(c.view.keys_part, Some(3), "the keyboard stays on part 3");
    assert_eq!(c.delivery.generation, 1, "no compile after activation");
}
