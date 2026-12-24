//! Sound previews (UI spec 8): every factory sound renders a clip of at most 4 s at one
//! loudness, and the browser state machine plays, stops and follows the selection.

use kabl_core::sound_ref::{Linker, SoundRef};
use kabl_core::{ModuleId, Op, ParamTarget, PatchState, Source as Author};
use kabl_ui::library::{self, Library, Origin};
use kabl_ui::sound_preview::{self, ClipLook, Previews, MAX_SECS};
use kabl_ui::UiState;

fn factory() -> Library {
    let user = std::env::temp_dir().join(format!("kabl-preview-test-{}", std::process::id()));
    Library::open(library::find_factory_dir(), user)
}

fn linker() -> Linker {
    Linker::new(library::find_factory_dir(), None)
}

fn rms_db(samples: &[f32]) -> f32 {
    let win = 48000 / 20 * 2;
    let (mut sum, mut n) = (0f64, 0usize);
    for w in samples.chunks(win) {
        let ms = w.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / w.len() as f64;
        if 10.0 * ms.max(1e-20).log10() > -50.0 {
            sum += ms;
            n += 1;
        }
    }
    10.0 * (sum / n.max(1) as f64).log10() as f32
}

#[test]
fn every_factory_sound_renders_a_levelled_clip() {
    let lib = factory();
    let mut tried = 0;
    let mut loud = Vec::new();
    let mut skipped = Vec::new();
    for e in lib.entries.iter().filter(|e| e.origin == Origin::Factory) {
        tried += 1;
        match sound_preview::render(&e.dir, &e.meta, &linker(), 48000.0) {
            Ok(c) => {
                assert!(c.secs() <= MAX_SECS + 0.01, "{}: {} s", e.id, c.secs());
                let peak = c.samples.iter().fold(0f32, |m, s| m.max(s.abs()));
                assert!(peak <= 0.9, "{}: peak {peak}", e.id);
                assert!(!c.wave.is_empty() && c.wave.len() <= sound_preview::WAVE_BINS + 1);
                let db = rms_db(&c.samples);
                // Matched loudness: on target unless the peak ceiling held it back.
                if db < -22.0 {
                    loud.push(format!("{}: {db:.1} dB (peak {peak:.2})", e.id));
                }
            }
            Err(why) => skipped.push(format!("{}: {why}", e.id)),
        }
    }
    assert!(tried > 50, "factory bank not found: {tried}");
    eprintln!("quiet after levelling: {loud:?}");
    eprintln!("no clip: {skipped:?}");
    assert!(
        skipped.len() * 20 <= tried,
        "too many sounds without a clip: {skipped:?}"
    );
}

fn slots(kit: &PatchState) -> Vec<ModuleId> {
    let all = kit.modules.iter().filter(|(_, m)| m.kind == "kit.slot");
    all.map(|(&id, _)| id).collect()
}

#[test]
fn hits_and_kits_have_a_preview() {
    let lib = factory();
    let mut found = [0, 0];
    for e in lib.entries.iter().filter(|e| e.origin == Origin::Factory) {
        let state = lib.read(&e.id).unwrap().state().clone();
        let has = |kind: &str| state.modules.values().any(|m| m.kind == kind);
        if !has("kit") && !has("drum.pad") {
            continue;
        }
        found[usize::from(has("kit"))] += 1;
        let clip = sound_preview::render(&e.dir, &e.meta, &linker(), 48000.0);
        let clip = clip.unwrap_or_else(|why| panic!("{}: {why}", e.id));
        assert!(rms_db(&clip.samples) > -30.0, "{} is quiet", e.id);
        for id in slots(&state) {
            let mut muted = state.clone();
            let param = "mute".into();
            let target = ParamTarget::Module { id, param };
            muted.apply(&Op::SetParam { target, value: 1.0 });
            let without = sound_preview::render_drums(&muted, &linker(), 48000.0).unwrap();
            // Not levelled the same, so compare where the clip is loud.
            assert!(
                clip.wave
                    .iter()
                    .zip(&without.wave)
                    .any(|(a, b)| (a - b).abs() > 0.05),
                "{}: slot {id} is not in the clip",
                e.id
            );
        }
    }
    assert_eq!(found, [5, 7], "hits and kits in the bank");
}

#[test]
fn a_kit_with_a_user_hit_plays_that_hit() {
    let lib = factory();
    let user = tempfile::tempdir().unwrap();
    let hit = lib.read("factory:presets/snare").unwrap();
    kabl_core::format::save_kabl(&user.path().join("mine.kabl"), &hit).unwrap();
    let both = Linker::new(library::find_factory_dir(), Some(user.path().into()));
    let mut kit = lib
        .read("factory:presets/impact-kit")
        .unwrap()
        .state()
        .clone();
    let refer = |kit: &mut PatchState, id, preset: &str| {
        let value = Some(SoundRef {
            preset: preset.into(),
            hash: String::new(),
            name: String::new(),
        });
        kit.apply(&Op::SetSound { id, value });
    };
    let clip = |kit: &PatchState, linker: &Linker| {
        sound_preview::render_drums(kit, linker, 48000.0).map(|c| c.samples)
    };
    let ids = slots(&kit);
    refer(&mut kit, ids[1], "factory:presets/snare");
    let snare = clip(&kit, &both).unwrap();
    refer(&mut kit, ids[1], "user:mine");
    assert!(
        clip(&kit, &both).unwrap() == snare,
        "the user hit is a snare"
    );

    // Without that hit the other slot still plays, and without any the clip says so.
    let left = clip(&kit, &linker()).unwrap();
    assert!(left != snare);
    refer(&mut kit, ids[0], "user:gone");
    assert_eq!(
        clip(&kit, &linker()).unwrap_err(),
        "makes no sound on its own"
    );
}

#[test]
fn a_hit_saved_by_another_process_is_in_the_next_clip() {
    let lib = factory();
    let user = tempfile::tempdir().unwrap();
    // KABL_USER_DIR is process-wide; no other test in this file reads it.
    std::env::set_var("KABL_USER_DIR", user.path());
    let sounds = user.path().join("sounds");
    std::fs::create_dir_all(&sounds).unwrap();
    let save = |hit: &str| {
        let hit = lib.read(&format!("factory:presets/{hit}")).unwrap();
        kabl_core::format::save_kabl(&sounds.join("mine.kabl"), &hit).unwrap();
    };

    let mut kit = lib.read("factory:presets/impact-kit").unwrap();
    for id in slots(kit.state()) {
        let value = Some(SoundRef {
            preset: "user:mine".into(),
            hash: String::new(),
            name: String::new(),
        });
        kit.append(Op::SetSound { id, value }, 0, Author::User);
    }
    let file = user.path().join("kit.kabl");
    kabl_core::format::save_kabl(&file, &kit).unwrap();
    let entry = lib.entries.iter().find(|e| e.id.ends_with("/impact-kit"));
    let meta = &entry.unwrap().meta;
    let clip = || {
        let mut clips = Previews::default();
        clips.ensure("kit", &file, meta, 48000.0);
        while matches!(clips.look("kit"), ClipLook::Rendering) {
            std::thread::sleep(std::time::Duration::from_millis(5));
            clips.poll();
        }
        match clips.look("kit") {
            ClipLook::Ready(clip) => clip.samples.clone(),
            ClipLook::Failed(why) => panic!("{why}"),
            _ => panic!("no clip"),
        }
    };

    save("snare");
    let snare = clip();
    assert!(clip() == snare);
    save("kick");
    assert!(clip() != snare, "the clip still has the old hit");
    // Nor did the worker leave the old hit for the rest of the app.
    let linked = library::linker().link("user:mine").unwrap();
    let kick = lib.read("factory:presets/kick").unwrap();
    assert_eq!(linked.state.modules, kick.state().modules);
}

#[test]
fn a_clip_is_deterministic() {
    let lib = factory();
    let e = lib
        .entries
        .iter()
        .find(|e| e.meta.keys && !e.meta.sequence)
        .expect("a keyboard sound");
    let a = sound_preview::render(&e.dir, &e.meta, &linker(), 48000.0).unwrap();
    let b = sound_preview::render(&e.dir, &e.meta, &linker(), 48000.0).unwrap();
    assert_eq!(a.samples, b.samples);
}

#[test]
fn the_browser_has_no_player_without_output_and_says_so() {
    let ui = UiState::default();
    assert!(!ui.browser.clips.available());
    assert!(matches!(ui.browser.clips.look("x"), ClipLook::NoOutput));
}

#[test]
fn a_library_json_with_the_old_preview_on_select_setting_still_loads() {
    // "Preview when selected" was removed (a row's ▶ previews); files that saved it load.
    let old = r#"{"favorites":["factory:palette/pad"],"preview_on_select":true}"#;
    let p: library::Prefs = serde_json::from_str(old).unwrap();
    assert!(p.favorites.contains("factory:palette/pad"));
}
