//! The Piece presets' migration to factory composites (docs/composites/MIGRATION.md), a child
//! of `presets_piece`: which pieces are migrated, the flat build and the scripted clip the test
//! `migration_lichen`, `migration_laundromat` and `migration_balcony` compare.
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
        "laundromat" => piece_composites(&mut log, &["drum-kit", "stereo-sum"]),
        "balcony" => piece_composites(&mut log, &["drum-kit", "space"]),
        _ => {}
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

/// Wraps a piece's groups that match a factory definition exactly: every sequenced line (with
/// its sub oscillator, if any) and every envelope with its VCA, then `groups` in order. "space" is a send's split → delay →
/// reverb with its stereo return summed with the dry signal; "stereo-sum" is a bare split
/// summed with a dry signal; "drum-kit" is the grid, its drums, mixers and ladder.
fn piece_composites(log: &mut kabl_core::PatchLog, groups: &[&str]) {
    use migrate::{fed, next, wrap};
    let p = log.state().clone();
    let of = |kind: &str| -> Vec<ModuleId> {
        p.modules
            .iter()
            .filter(|(_, m)| m.kind == kind)
            .map(|(&id, _)| id)
            .collect()
    };
    // The sequenced lines, with a sub oscillator when the pitch feeds two; clock dividers stay
    // outside.
    for seq in of("seq") {
        let env = next(&p, seq, "gate");
        let vca = next(&p, env, "out");
        let gain = next(&p, vca, "out");
        let tone = next(&p, gain, "out");
        match fed(&p, seq, "pitch")[..] {
            [osc, sub] => {
                let mix = next(&p, osc, "out");
                wrap(
                    log,
                    "sequenced-part-sub",
                    &[seq, osc, sub, env, mix, vca, gain, tone],
                );
            }
            _ => {
                let osc = next(&p, seq, "pitch");
                wrap(log, "sequenced-part", &[seq, osc, env, vca, gain, tone]);
            }
        }
    }
    // The other voices' envelope and VCA.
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
    let sum = |log: &mut kabl_core::PatchLog, split: ModuleId| {
        let (l, r) = (next(&p, split, "left"), next(&p, split, "right"));
        wrap(log, "stereo-sum", &[split, l, r, next(&p, l, "out")]);
    };
    for &group in groups {
        match group {
            // The kick also keys a duck's sidechain through the Kick port, and a macro may move
            // the hats' ladder through Tone mod.
            "drum-kit" => {
                for grid in of("drum.grid") {
                    let [kick, snare, clap, hat, tom] =
                        ["kick", "snare", "clap", "chat", "tom"].map(|port| next(&p, grid, port));
                    let kick_mix = fed(&p, kick, "out")
                        .into_iter()
                        .find(|&m| p.modules[&m].kind == "mixer")
                        .expect("the kick's mixer");
                    let top = next(&p, clap, "out");
                    let lad = next(&p, top, "out");
                    let leaves = [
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
                    ];
                    wrap(log, "drum-kit", &leaves);
                }
            }
            "space" => {
                for split in of("split") {
                    let delay = next(&p, split, "left");
                    if p.modules[&delay].kind != "delay" {
                        continue;
                    }
                    let reverb = next(&p, delay, "out");
                    wrap(log, "space", &[split, delay, reverb]);
                    sum(log, next(&p, reverb, "out"));
                }
            }
            "stereo-sum" => {
                for split in of("split") {
                    sum(log, split);
                }
            }
            _ => panic!("no migration for group {group}"),
        }
    }
}
