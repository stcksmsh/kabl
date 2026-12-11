//! The Piece presets' migration to factory composites (docs/composites/MIGRATION.md), a child
//! of `presets_piece`: which pieces are migrated, the flat build and the scripted clip the test
//! `migration_lichen`, `migration_laundromat` and `migration_balcony` compare.
use super::*;

#[path = "gantry.rs"]
mod gantry;
#[path = "migrate.rs"]
mod migrate;
pub(crate) use migrate::log_jsonl;
use migrate::piece_composites;

pub(crate) fn preset(slug: &str) -> Preset {
    presets()
        .into_iter()
        .find(|p| p.slug == slug)
        .unwrap_or_else(|| panic!("no piece {slug}"))
}

/// The piece as built, before any composite: what a migration must leave unchanged.
pub(crate) fn flat(slug: &str) -> kabl_core::PatchLog {
    let p = preset(slug);
    let (mut rack, _) = (p.build)();
    rack.trim(p.trim);
    rack.e.log().clone()
}

/// The piece as written: the flat build with the piece's composite instances appended, and for
/// Laundromat and Balcony the top level packed left (`repack`), which closes the gaps the
/// wrapped groups leave.
pub(crate) fn migrated(slug: &str) -> kabl_core::PatchLog {
    let mut log = flat(slug);
    // Each piece's groups beyond its lines and amp envelopes, in the order they are wrapped.
    // Left flat (MIGRATION.md) in Lichen: the drum kit (Focus routes into the hat, snare and tom
    // levels have no Drum Kit port), the bus (unity mixers between drive, ladder and gain, one
    // compressor where Glue Bus has two), the keys' drive-less ladder and gain, and the keys'
    // echo (delay → reverb → split, not Space's split → delay → reverb). In Laundromat: the bus
    // (a bitcrusher and unity mixers in the chain, no gain between the compressors) and the
    // keys' drive-less ladder and gain. In Balcony: the bus (unity mixers, no gain between the
    // compressors), the keys' drive-less ladder and gain, and the chorus.
    match slug {
        "lichen" => piece_composites(&mut log, &["space"]),
        "laundromat" => {
            piece_composites(&mut log, &["drum-kit", "stereo-sum"]);
            migrate::repack(&mut log, &[]);
        }
        "balcony" => {
            piece_composites(&mut log, &["drum-kit", "space"]);
            migrate::repack(&mut log, &[]);
        }
        // No group in Gantry matches a definition: its parts become song-local composites.
        "gantry" => gantry::gantry_composites(&mut log),
        _ => {}
    }
    log
}

/// The piece's scripted clip (`clips`): its phrase, with its cues launched on their bars when
/// `cues` is set.
pub(crate) fn clip(slug: &str, state: &kabl_core::PatchState, cues: bool) -> (Vec<f32>, Vec<f32>) {
    let p = preset(slug);
    let (_, defs) = (p.build)();
    let secs = 0.5 + p.bars * 240.0 / p.bpm + 3.0;
    render(state, &(p.phrase)(), secs, cues.then_some((&defs, p.bpm)))
}
