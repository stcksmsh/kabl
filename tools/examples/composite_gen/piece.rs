//! The Piece presets' migration to factory composites (docs/composites/MIGRATION.md), a child
//! of `presets_piece`: which pieces are migrated, the flat build and the scripted clip the test
//! `migration_lichen` and `migration_laundromat` compare.
use super::*;

#[path = "migrate.rs"]
mod migrate;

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

/// The piece as written: the flat build with the piece's composite instances appended.
pub(crate) fn migrated(slug: &str) -> kabl_core::PatchLog {
    let mut log = flat(slug);
    if slug == "lichen" {
        lichen_composites(&mut log);
    }
    if slug == "laundromat" {
        laundromat_composites(&mut log);
    }
    log
}

/// `log.jsonl` for `log`, every entry stamped at t = 0: the editor stamps the wall clock, which
/// would make each run's bytes differ. Only undo coalescing reads the time.
pub(crate) fn log_jsonl(log: &kabl_core::PatchLog) -> String {
    log.entries()
        .iter()
        .map(|e| {
            let e = kabl_core::Entry {
                t_ms: 0,
                ..e.clone()
            };
            serde_json::to_string(&e).expect("serialise an entry") + "\n"
        })
        .collect()
}

/// The piece's scripted clip (`clips`): its phrase, with its cues launched on their bars when
/// `cues` is set.
pub(crate) fn clip(slug: &str, state: &kabl_core::PatchState, cues: bool) -> (Vec<f32>, Vec<f32>) {
    let p = preset(slug);
    let (_, defs) = (p.build)();
    let secs = 0.5 + p.bars * 240.0 / p.bpm + 3.0;
    render(state, &(p.phrase)(), secs, cues.then_some((&defs, p.bpm)))
}

/// Lichen's groups that match a factory definition exactly. Left flat (MIGRATION.md): the drum
/// kit (Focus routes into the hat, snare and tom levels have no Drum Kit port), the bus
/// (vestigial unity mixers between drive, ladder and gain, and one compressor, not Glue Bus's
/// two), the keys' ladder and gain (no drive: Tone Stage leaves drive-less stages flat) and the
/// keys' echo (delay → reverb → split, not Space's split → delay → reverb).
fn lichen_composites(log: &mut kabl_core::PatchLog) {
    use migrate::{next, wrap};
    let p = log.state().clone();
    let of = |kind: &str| -> Vec<ModuleId> {
        p.modules
            .iter()
            .filter(|(_, m)| m.kind == kind)
            .map(|(&id, _)| id)
            .collect()
    };
    // The bass, stab and pad lines; the pad's clock dividers stay outside.
    for seq in of("seq") {
        let (osc, env) = (next(&p, seq, "pitch"), next(&p, seq, "gate"));
        let vca = next(&p, env, "out");
        let gain = next(&p, vca, "out");
        wrap(
            log,
            "sequenced-part",
            &[seq, osc, env, vca, gain, next(&p, gain, "out")],
        );
    }
    // The keys voice's and the two random lines' envelope and VCA.
    for env in of("env.adsr") {
        if !log
            .state()
            .composites
            .values()
            .any(|c| c.members.contains(&env))
        {
            wrap(log, "amp-env", &[env, next(&p, env, "out")]);
        }
    }
    // The drums' send: its echo and room, then the stereo return summed with the dry drums.
    for split in of("split") {
        let delay = next(&p, split, "left");
        if p.modules[&delay].kind != "delay" {
            continue;
        }
        let reverb = next(&p, delay, "out");
        wrap(log, "space", &[split, delay, reverb]);
        let ret = next(&p, reverb, "out");
        let (l, r) = (next(&p, ret, "left"), next(&p, ret, "right"));
        wrap(log, "stereo-sum", &[ret, l, r, next(&p, l, "out")]);
    }
}

/// Laundromat's groups that match a factory definition exactly.
fn laundromat_composites(log: &mut kabl_core::PatchLog) {
    use migrate::{fed, next, wrap};
    let p = log.state().clone();
    let of = |kind: &str| -> Vec<ModuleId> {
        p.modules
            .iter()
            .filter(|(_, m)| m.kind == kind)
            .map(|(&id, _)| id)
            .collect()
    };
    // The bass and the two stabs; the bass's clock divider stays outside.
    for seq in of("seq") {
        let (osc, env) = (next(&p, seq, "pitch"), next(&p, seq, "gate"));
        let vca = next(&p, env, "out");
        let gain = next(&p, vca, "out");
        wrap(
            log,
            "sequenced-part",
            &[seq, osc, env, vca, gain, next(&p, gain, "out")],
        );
    }
    // The keys voice's envelope and VCA.
    for env in of("env.adsr") {
        if !log
            .state()
            .composites
            .values()
            .any(|c| c.members.contains(&env))
        {
            wrap(log, "amp-env", &[env, next(&p, env, "out")]);
        }
    }
    // The drum kit: the kick also keys the duck's sidechain through the Kick port, and Sweep
    // moves the hats' ladder through Tone mod.
    for grid in of("drum.grid") {
        let [kick, snare, clap, hat, tom] =
            ["kick", "snare", "clap", "chat", "tom"].map(|port| next(&p, grid, port));
        let kick_mix = fed(&p, kick, "out")
            .into_iter()
            .find(|&m| p.modules[&m].kind == "mixer")
            .expect("the kick's mixer");
        let top = next(&p, clap, "out");
        let lad = next(&p, top, "out");
        wrap(
            log,
            "drum-kit",
            &[
                grid,
                kick,
                snare,
                clap,
                hat,
                tom,
                kick_mix,
                top,
                lad,
                next(&p, kick_mix, "out"),
            ],
        );
    }
    // The bus's stereo return summed with the dry drums.
    for split in of("split") {
        let (l, r) = (next(&p, split, "left"), next(&p, split, "right"));
        wrap(log, "stereo-sum", &[split, l, r, next(&p, l, "out")]);
    }
}
