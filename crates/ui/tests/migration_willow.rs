//! Willow's migration to factory composites (docs/composites/MIGRATION.md). The committed patch
//! must be the generator's flat build with composite instances added and nothing else changed:
//! the same modules, cables, labels and tables, the same bytes as the generator writes, and the
//! same clip. Includes the generator, so its flat build is the reference, not a copy of an old
//! file.

#[path = "../../../tools/examples/presets_keys_pluck.rs"]
mod generator;

use generator::migration::{clip, flat, log_jsonl, migrated};
use kabl_core::PatchState;
use std::path::Path;

fn dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/willow")
}

fn committed() -> PatchState {
    kabl_core::load(&dir())
        .expect("load willow")
        .state()
        .clone()
}

#[test]
fn replays_the_flat_build_with_only_composites_added() {
    let (flat, now) = (flat("willow").state().clone(), committed());
    assert!(flat.composites.is_empty());
    assert_eq!(now.modules, flat.modules);
    assert_eq!(now.cables, flat.cables);
    assert_eq!(now.labels, flat.labels);
    assert_eq!(now.tables, flat.tables);
    let defs: Vec<_> = now
        .composites
        .values()
        .map(|c| c.definition.id.as_str())
        .collect();
    assert_eq!(defs, ["kabl.tone-stage", "kabl.space"]);
    // Nothing but `composites` differs: the whole state with them removed is the flat build.
    let mut bare = now;
    bare.composites.clear();
    assert_eq!(bare, flat);
}

#[test]
fn the_committed_log_is_what_the_generator_writes() {
    let text = std::fs::read_to_string(dir().join("log.jsonl")).expect("read log.jsonl");
    assert!(text == log_jsonl(&migrated("willow")), "regenerate Willow");
}

/// `presets_keys_pluck -- write <dir> willow`, run twice, writes the committed files byte for
/// byte both times.
#[test]
fn writing_twice_gives_the_committed_files() {
    let tmp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("temp dir");
    for run in ["a", "b"] {
        let out = tmp.path().join(run);
        let args = [
            "presets_keys_pluck",
            "write",
            out.to_str().unwrap(),
            "willow",
        ];
        generator::run(&args.map(String::from));
        let written = out.join("presets/willow");
        let mut names: Vec<_> = std::fs::read_dir(&written)
            .expect("written dir")
            .map(|e| e.expect("entry").file_name())
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["checkpoint.json", "log.jsonl", "meta.toml", "sound.toml"]
        );
        for name in names {
            let read = |d: &Path| std::fs::read(d.join(&name)).expect("read");
            assert!(read(&written) == read(&dir()), "{name:?} differs ({run})");
        }
    }
}

/// Every macro at `v`: the routes they drive (Nail's index and partial levels, Ring's decays,
/// release and trim, Halo's detune, Hall's reverb decay and echo feedback) all move.
fn macros_at(state: &PatchState, v: f32) -> PatchState {
    let mut s = state.clone();
    let knob = s
        .modules
        .values_mut()
        .find(|m| m.kind == "macro")
        .expect("a macro module");
    for k in 1..=4 {
        knob.params.insert(format!("m{k}"), v);
    }
    s
}

/// A host's saved state carries the patch as JSON (`SoundState.patch`); the recalled patch must
/// be the committed one and sound as the flat build does, sample for sample, with its stored
/// macros and with every macro moved. Willow has no cues, so the macros stand in for them.
#[test]
fn the_clip_after_a_recall_matches_the_flat_build() {
    let now = committed();
    let recalled: PatchState =
        serde_json::from_str(&serde_json::to_string(&now).expect("save")).expect("recall");
    assert_eq!(recalled, now);
    let flat = flat("willow").state().clone();
    let (a, b) = (clip("willow", &flat), clip("willow", &recalled));
    assert!(a.0.iter().any(|s| s.abs() > 0.1), "the clip plays");
    assert!(a == b, "the migrated clip differs from the flat build's");
    let (a, moved) = (
        clip("willow", &macros_at(&flat, 1.0)),
        clip("willow", &macros_at(&recalled, 1.0)),
    );
    assert!(
        a == moved,
        "the migrated clip with the macros moved differs"
    );
    // The macros are audible: moving them changes the clip.
    assert!(moved != b, "the macros change nothing");
}
