//! Gantry's parts as song-local composites (docs/composites/MIGRATION.md, "Gantry"). The
//! committed patch must be the generator's flat build with composites added and its top-level
//! modules moved into the rack's rows, nothing else: the same modules (positions aside), cables,
//! labels and tables, the same bytes as the generator writes, and the same scripted song with
//! its sections, part-group cues and macro routes. Includes the generator, so its flat build is
//! the reference, not a copy of an old file.

#[path = "../../../tools/examples/presets_piece.rs"]
mod generator;

use generator::migration::{clip, flat, log_jsonl, migrated};
use kabl_core::PatchState;
use std::collections::BTreeSet;
use std::path::Path;

fn dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/presets/gantry")
}

fn committed() -> PatchState {
    kabl_core::load(&dir())
        .expect("load gantry")
        .state()
        .clone()
}

/// The state with every module at the origin: what no sound depends on.
fn unplaced(p: &PatchState) -> PatchState {
    let mut p = p.clone();
    for m in p.modules.values_mut() {
        m.pos = kabl_core::Vec2 { x: 0.0, y: 0.0 };
    }
    p.composites.clear();
    p
}

#[test]
fn replays_the_flat_build_with_only_composites_added() {
    let (flat, now) = (flat("gantry").state().clone(), committed());
    assert!(flat.composites.is_empty());
    assert_eq!(now.cables, flat.cables);
    assert_eq!(now.labels, flat.labels);
    assert_eq!(now.tables, flat.tables);
    // Nothing but `composites` and module positions differs.
    assert_eq!(unplaced(&now), unplaced(&flat));
    let parts: Vec<(&str, &str, usize)> = now
        .composites
        .values()
        .map(|c| (c.name.as_str(), c.definition.id.as_str(), c.members.len()))
        .collect();
    assert_eq!(
        parts,
        [
            ("Drums", "gantry-drums", 10),
            ("Rumble", "gantry-rumble", 8),
            ("Stab", "gantry-stab", 29),
            ("Keys", "gantry-keys", 5),
            ("Pads", "gantry-pads", 14),
            ("Mix", "gantry-mix", 13),
            ("Riser", "gantry-riser", 2),
        ]
    );
    // The macros, cues, clock, MIDI input and output stay at the top level, where Perform and
    // the cues reach them; nothing else does.
    let owned: BTreeSet<_> = now.composites.values().flat_map(|c| &c.members).collect();
    let mut top: Vec<&str> = now
        .modules
        .iter()
        .filter(|(id, _)| !owned.contains(id))
        .map(|(_, m)| m.kind.as_str())
        .collect();
    top.sort();
    assert_eq!(top, ["clock", "cues", "macro", "macro", "midi.in", "out"]);
    // Only top-level modules moved.
    for (id, m) in &now.modules {
        if owned.contains(id) {
            assert_eq!(m.pos, flat.modules[id].pos, "#{id} moved");
        }
    }
    assert!(now.composites.values().all(|c| c.parent.is_none()));
}

#[test]
fn the_committed_log_is_what_the_generator_writes() {
    let text = std::fs::read_to_string(dir().join("log.jsonl")).expect("read log.jsonl");
    assert!(text == log_jsonl(&migrated("gantry")), "regenerate Gantry");
}

/// The scripted clip launches Gantry's sections and part-group cues on their bars, so the
/// macro morphs, the routes they move (the Acid knob among them) and the bank picks all play. A
/// host's saved state carries the patch as JSON (`SoundState.patch`); the recalled patch must
/// be the committed one and sound as the flat build does, sample for sample.
#[test]
fn the_cued_song_after_a_recall_matches_the_flat_build() {
    let now = committed();
    let recalled: PatchState =
        serde_json::from_str(&serde_json::to_string(&now).expect("save")).expect("recall");
    assert_eq!(recalled, now);
    let (a, b) = (
        clip("gantry", flat("gantry").state(), true),
        clip("gantry", &recalled, true),
    );
    assert!(a.0.iter().any(|s| s.abs() > 0.1), "the song plays");
    assert!(a == b, "the grouped song differs from the flat build's");
    assert!(
        clip("gantry", &recalled, false) != b,
        "the cues change nothing"
    );
}
