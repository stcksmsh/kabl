//! The grooves' and the keys' migration to factory composites (docs/composites/MIGRATION.md), a
//! child of `presets_groove` and of `presets_keys_pluck`, whose `Preset`, `presets`, `level_trim`
//! and `render` have the same shapes: which patches are migrated, their flat build and the clip
//! the tests `migration_corner_store` and `migration_willow` compare. The grouping itself is the
//! pieces' (`piece_composites`).
use super::*;

#[path = "migrate.rs"]
mod migrate;
pub(crate) use migrate::log_jsonl;

pub(crate) fn preset(slug: &str) -> Preset {
    presets()
        .into_iter()
        .find(|p| p.slug == slug)
        .unwrap_or_else(|| panic!("no preset {slug}"))
}

/// The patch as built, before any composite: what a migration must leave unchanged.
pub(crate) fn flat(slug: &str) -> kabl_core::PatchLog {
    let mut rack = (preset(slug).build)();
    rack.trim(level_trim(slug));
    rack.e.log().clone()
}

/// The patch as written: the flat build with its composite instances appended, and for Corner
/// Store the top level packed left (`migrate::repack`). Corner Store's keys chain ends in a gain
/// on the next generator row (y 620), which the rack draws merged with the bus row below it, so
/// the keys' row stops after Amp Env: that row's items (the keys' gain, the clock and the two
/// sequenced parts) are lifted onto the end of the keys' row. Left flat in
/// Corner Store (MIGRATION.md): the drum kit (no ladder on the hats, one mixer chain), the bus
/// (no duck gain before the second compressor, and the Wah and Bite macros route into the
/// ladder's resonance and the drive's levels, which Tone Stage has no port for), the keys'
/// single oscillator and their filter envelope. Left flat in Willow: the FM voice and the chorus.
pub(crate) fn migrated(slug: &str) -> kabl_core::PatchLog {
    let mut log = flat(slug);
    match slug {
        "corner-store" => {
            migrate::piece_composites(&mut log, &["space"]);
            migrate::repack(&mut log, &[(620.0, 1)]);
        }
        "willow" => migrate::piece_composites(&mut log, &["tone-stage", "space"]),
        _ => {}
    }
    log
}

/// The patch's clip (`clips`): its phrase, played over the running groove if it has one.
pub(crate) fn clip(slug: &str, state: &kabl_core::PatchState) -> (Vec<f32>, Vec<f32>) {
    let p = preset(slug);
    render(state, &(p.phrase)(), p.secs)
}
