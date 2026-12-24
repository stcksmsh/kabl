//! The factory presets under `patches/presets/` keep to docs/presets/BRIEF.md: one macro
//! module whose macros are named for what they do (on CC 20 and up, pinned in order; a piece
//! may add a second for its part levels), a keyboard input, a category from the library
//! vocabulary and a description. A drum hit needs no macro and no keyboard, and a kit
//! may have one macro module. The level rule is `factory_levels_hold_the_target` in
//! `factory_bank.rs`, which renders every patch.

use std::path::Path;

use kabl_core::{ModuleId, PatchState};
use kabl_ui::library::{Meta, CATEGORIES};

/// What the Sounds browser needs of every preset.
fn assert_listed(name: &str, meta: &Meta) {
    assert!(!meta.name.is_empty(), "{name}: has a name");
    assert!(
        CATEGORIES.contains(&meta.category.as_str()),
        "{name}: category"
    );
    assert!(!meta.tags.is_empty(), "{name}: has tags");
    assert!(meta.description.len() > 60, "{name}: has a description");
}

/// The preset's own macros, in the module `id`.
fn assert_macros(name: &str, state: &PatchState, id: ModuleId, meta: &Meta) {
    let params = &state.modules[&id].params;
    // Each preset names its own macros after what they do: four is typical, more is
    // discouraged, and the module holds four. Named ones come first, on CC 20 and up.
    let named: Vec<String> = (1..=4)
        .map_while(|k| state.labels[&id].get(&format!("name.m{k}")).cloned())
        .collect();
    assert!(!named.is_empty(), "{name}: has named macros");
    for (k, label) in named.iter().enumerate() {
        let key = format!("m{}", k + 1);
        assert!(!label.trim().is_empty(), "{name}: macro {key} has a name");
        assert_eq!(
            params.get(&format!("cc.{key}")),
            Some(&(20.0 + k as f32)),
            "{name}: {label} is on CC {}",
            20 + k
        );
        assert!(
            params.contains_key(&format!("pin.{key}")),
            "{name}: {label} is pinned"
        );
        assert!(
            meta.description.contains(label.as_str()),
            "{name}: the description says what {label} does"
        );
    }
}

#[test]
fn every_preset_keeps_to_the_brief() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets");
    let mut seen = 0;
    for dir in std::fs::read_dir(&root)
        .unwrap()
        .flatten()
        .map(|e| e.path())
    {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let state = kabl_core::load(&dir).unwrap().state().clone();
        let meta: Meta =
            toml::from_str(&std::fs::read_to_string(dir.join("sound.toml")).unwrap()).unwrap();

        // A drum hit is one voice behind a pad: it has no macros and no keyboard.
        let has = |kind: &str| state.modules.values().any(|m| m.kind == kind);
        if has("drum.pad") && !has("drum.kit") {
            assert_eq!(
                (meta.keys, meta.sequence),
                Meta::play_of(&state),
                "{name}: play flags"
            );
            assert_eq!(meta.category, "Percussion", "{name}: category");
            assert_listed(&name, &meta);
            seen += 1;
            continue;
        }

        // A kit is played through its pads. It has at most one macro module.
        if has("kit") {
            let mut macros = state.modules.iter().filter(|(_, m)| m.kind == "macro");
            if let Some((&id, _)) = macros.next() {
                assert_macros(&name, &state, id, &meta);
            }
            assert!(macros.next().is_none(), "{name}: one macro module at most");
            assert_eq!(
                (meta.keys, meta.sequence),
                Meta::play_of(&state),
                "{name}: play flags"
            );
            assert_eq!(meta.category, "Percussion", "{name}: category");
            assert!(meta.description.len() <= 160, "{name}: short description");
            assert_listed(&name, &meta);
            seen += 1;
            continue;
        }

        let macros: Vec<_> = state
            .modules
            .iter()
            .filter(|(_, m)| m.kind == "macro")
            .collect();
        // A piece may add a second macro module for its part levels, which its cues morph.
        let most = if meta.category == "Piece" { 2 } else { 1 };
        assert!(
            (1..=most).contains(&macros.len()),
            "{name}: {} macro modules, allowed 1 to {most}",
            macros.len()
        );
        // The preset's own macros are the module on the Perform panel and CC 20 and up.
        let (&id, _) = *macros
            .iter()
            .find(|(_, m)| m.params.contains_key("pin.m1"))
            .unwrap_or(&macros[0]);
        // A piece's part levels stay off the Perform panel and off the controller: only the
        // preset's own macros are pinned and on a CC.
        for (other, m) in macros.iter().filter(|(&o, _)| o != id) {
            assert!(
                !m.params
                    .keys()
                    .any(|k| k.starts_with("pin.") || k.starts_with("cc.")),
                "{name}: macro module {other} is pinned or on a CC"
            );
        }
        assert_macros(&name, &state, id, &meta);
        assert!(meta.keys, "{name}: plays from MIDI");
        assert_eq!(
            (meta.keys, meta.sequence),
            Meta::play_of(&state),
            "{name}: play flags"
        );
        assert_listed(&name, &meta);
        seen += 1;
    }
    assert!(seen >= 8, "the pilot presets are there");
}
