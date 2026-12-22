//! `kabl-render <patch> --score <score.json> --seed N --sr 48000 --out out.wav [--factory <dir>]`
//!
//! Renders a patch directory or a packed `.kabl` under a `kabl-score/1` cue score to a stereo
//! float32 WAV, offline. Prints one JSON line on success; on failure, one line on stderr and a
//! non-zero exit.
//!
//! Sound references (`factory:<rel>`) resolve under `--factory`, else `KABL_FACTORY_DIR`. One
//! that cannot be found or played, a drum's hit included, renders silent, and one warning line
//! on stderr names them.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use kabl_core::sound_ref::{Linker, SLOT_KIND, SOUND_KIND};
use kabl_core::{ModuleId, PatchState};
use kabl_engine::sound_ref::expands;
use serde_json::json;

const USAGE: &str = "usage: kabl-render <patch> --score <score.json> --seed N --sr 48000 \
                     --out out.wav [--factory <dir>]";

struct Args {
    patch: PathBuf,
    score: PathBuf,
    seed: u64,
    sr: u32,
    out: PathBuf,
    factory: Option<PathBuf>,
}

fn args() -> Result<Args, String> {
    let mut patch = None;
    let (mut score, mut seed, mut sr, mut out) = (None, None, None, None);
    let mut factory = std::env::var_os("KABL_FACTORY_DIR").map(PathBuf::from);
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--score" => score = Some(PathBuf::from(value("--score")?)),
            "--seed" => {
                let v = value("--seed")?;
                seed = Some(
                    v.parse()
                        .map_err(|_| format!("--seed {v} is not a whole number"))?,
                );
            }
            "--sr" => {
                let v = value("--sr")?;
                sr = Some(
                    v.parse()
                        .map_err(|_| format!("--sr {v} is not a whole number"))?,
                );
            }
            "--out" => out = Some(PathBuf::from(value("--out")?)),
            "--factory" => factory = Some(PathBuf::from(value("--factory")?)),
            _ if a.starts_with("--") || patch.is_some() => return Err(format!("unexpected {a}")),
            _ => patch = Some(PathBuf::from(a)),
        }
    }
    Ok(Args {
        patch: patch.ok_or("missing <patch>")?,
        score: score.ok_or("missing --score")?,
        seed: seed.ok_or("missing --seed")?,
        sr: sr.ok_or("missing --sr")?,
        out: out.ok_or("missing --out")?,
        factory,
    })
}

fn load(path: &Path) -> Result<PatchState, String> {
    let log = if path.is_dir() {
        kabl_core::load(path)
    } else {
        kabl_core::format::load_kabl(path)
    };
    log.map(|l| l.state().clone())
        .map_err(|e| format!("patch {}: {e:?}", path.display()))
}

/// How the warning names module `id` of `doc`.
fn reference(doc: &PatchState, id: ModuleId) -> String {
    match doc.sounds.get(&id) {
        Some(r) => format!("{} ({})", r.name, r.preset),
        None => format!("module {id} (no reference)"),
    }
}

/// The drum slots of `doc` that name no hit, so play nothing.
fn missing_hits<'a>(
    doc: &'a PatchState,
    linker: &'a Linker,
) -> impl Iterator<Item = ModuleId> + 'a {
    let slots = doc.modules.iter().filter(|(_, m)| m.kind == SLOT_KIND);
    slots.map(|(&id, _)| id).filter(|id| {
        let hit = doc.sounds.get(id).and_then(|r| linker.link(&r.preset));
        !hit.is_some_and(|l| l.hit)
    })
}

/// `state` with its Sound references expanded from the factory Sounds under `factory`, and a
/// warning naming every part and drum hit that cannot be found or played (those render silent).
fn link(state: &PatchState, factory: Option<PathBuf>) -> (PatchState, Option<String>) {
    let linker = Linker::new(factory, None);
    let silent_slots: Vec<ModuleId> = missing_hits(state, &linker).collect();
    let mut missing = Vec::new();
    for (&id, m) in &state.modules {
        if silent_slots.contains(&id) {
            missing.push(reference(state, id));
        }
        if m.kind != SOUND_KIND {
            continue;
        }
        if !expands(state, &linker, id) {
            missing.push(reference(state, id));
            continue;
        }
        // Only a drum kit preset has slots.
        let part = &state.sounds[&id];
        if let Some(l) = linker.link(&part.preset) {
            let hits = missing_hits(&l.state, &linker);
            missing.extend(hits.map(|s| format!("{} in {}", reference(&l.state, s), part.name)));
        }
    }
    let warning = (!missing.is_empty()).then(|| {
        format!(
            "warning: Sound references that cannot be played render silent: {}",
            missing.join(", ")
        )
    });
    (kabl_engine::sound_ref::expand(state, &linker), warning)
}

fn write_wav(path: &Path, sr: u32, left: &[f32], right: &[f32]) -> Result<(), String> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: sr,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let err = |e: hound::Error| format!("writing {}: {e}", path.display());
    let mut w = hound::WavWriter::create(path, spec).map_err(err)?;
    for (&l, &r) in left.iter().zip(right) {
        w.write_sample(l).map_err(err)?;
        w.write_sample(r).map_err(err)?;
    }
    w.finalize().map_err(err)
}

fn run(a: &Args) -> Result<serde_json::Value, String> {
    let text = std::fs::read_to_string(&a.score)
        .map_err(|e| format!("score {}: {e}", a.score.display()))?;
    let score = kabl_render::parse_score(&text, a.seed)?;
    let (state, warning) = link(&load(&a.patch)?, a.factory.clone());
    if let Some(w) = warning {
        eprintln!("kabl-render: {w}");
    }
    let began = Instant::now();
    let r = {
        let _ftz = kabl_engine::ftz::FtzGuard::new();
        kabl_render::render(&state, &score, a.sr)?
    };
    let render_seconds = began.elapsed().as_secs_f64();
    write_wav(&a.out, a.sr, &r.left, &r.right)?;
    let seconds = r.report.frames as f64 / a.sr as f64;
    Ok(json!({
        "frames": r.report.frames,
        "seconds": seconds,
        "render_seconds": render_seconds,
        "realtime_factor": seconds / render_seconds.max(1e-9),
        "events_applied": {
            "cue": r.report.cues,
            "macro": r.report.macros,
            "morph": r.report.morphs,
        },
        "warnings": r.report.warnings,
        "seed": score.seed,
        "sections": score.sections,
    }))
}

fn main() -> ExitCode {
    let a = match args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("kabl-render: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&a) {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("kabl-render: {}", e.replace('\n', " "));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kabl_core::sound_ref::SoundRef;
    use kabl_core::{Op, ParamTarget, PatchLog, PortRef, Source, Vec2};

    fn factory() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches")
    }

    fn jack(id: u64, port: &str) -> PortRef {
        PortRef::Module {
            id,
            port: port.into(),
        }
    }

    /// A `.kabl` read back from its bytes: a clock gating reference 2 to Afterglow (m1 = 0.9)
    /// into the output.
    fn song() -> PatchState {
        let mut log = PatchLog::new();
        for (id, kind) in [(1, "clock"), (2, SOUND_KIND), (3, "out")] {
            log.append_new(
                Op::AddModule {
                    id,
                    kind: kind.into(),
                    pos: Vec2::default(),
                },
                0,
                Source::User,
            );
        }
        let ops = [
            Op::SetParam {
                target: ParamTarget::Module {
                    id: 2,
                    param: "m1".into(),
                },
                value: 0.9,
            },
            Op::SetSound {
                id: 2,
                value: Some(SoundRef {
                    preset: "factory:presets/afterglow".into(),
                    hash: String::new(),
                    name: "Afterglow".into(),
                }),
            },
            Op::Connect {
                id: 1,
                from: jack(1, "gate"),
                to: jack(2, "gate"),
            },
            Op::Connect {
                id: 2,
                from: jack(2, "out"),
                to: jack(3, "in"),
            },
        ];
        for op in ops {
            log.append_new(op, 0, Source::User);
        }
        let mut bytes = Vec::new();
        kabl_core::format::write_kabl(&mut bytes, &log).unwrap();
        kabl_core::format::read_kabl(&bytes[..])
            .unwrap()
            .state()
            .clone()
    }

    fn render(state: &PatchState) -> f32 {
        let score = kabl_render::parse_score(
            r#"{"schema": "kabl-score/1", "tempo_bpm": 120, "meter": [4, 4], "total_bars": 2,
                "seed": 7, "sections": [{"name": "a", "start_bar": 0, "bars": 2}],
                "events": []}"#,
            7,
        )
        .unwrap();
        let r = kabl_render::render(state, &score, 48000).unwrap();
        r.left
            .iter()
            .chain(&r.right)
            .fold(0.0, |m, s: &f32| m.max(s.abs()))
    }

    fn add(p: &mut PatchState, id: u64, kind: &str) {
        p.apply(&Op::AddModule {
            id,
            kind: kind.into(),
            pos: Vec2::default(),
        });
    }

    fn wire(p: &mut PatchState, from: (u64, &str), to: (u64, &str)) {
        p.apply(&Op::Connect {
            id: p.cables.keys().max().map_or(1, |m| m + 1),
            from: jack(from.0, from.1),
            to: jack(to.0, to.1),
        });
    }

    /// Makes module `id` name the factory preset `preset`.
    fn refer(p: &mut PatchState, id: u64, preset: &str, name: &str) {
        p.apply(&Op::SetSound {
            id,
            value: Some(SoundRef {
                preset: format!("factory:{preset}"),
                hash: String::new(),
                name: name.into(),
            }),
        });
    }

    /// Writes `p` as the preset `name` of the factory folder `root`.
    fn save(root: &Path, name: &str, p: &PatchState) {
        let mut ops = Vec::new();
        for (&id, m) in &p.modules {
            let (kind, pos) = (m.kind.clone(), m.pos);
            ops.push(Op::AddModule { id, kind, pos });
        }
        for (&id, sound) in &p.sounds {
            let value = Some(sound.clone());
            ops.push(Op::SetSound { id, value });
        }
        for (&id, c) in &p.cables {
            let (from, to) = (c.from.clone(), c.to.clone());
            ops.push(Op::Connect { id, from, to });
        }
        let mut log = PatchLog::new();
        log.append_new(Op::Group { ops }, 0, Source::User);
        let file = std::fs::File::create(root.join(format!("{name}.kabl"))).unwrap();
        kabl_core::format::write_kabl(file, &log).unwrap();
    }

    /// Kit 1 into out 2, with a slot from id 10 up for each preset.
    fn kit(slots: &[Option<&str>]) -> PatchState {
        let mut p = PatchState::new();
        add(&mut p, 1, "kit");
        add(&mut p, 2, "out");
        wire(&mut p, (1, "out"), (2, "in"));
        for (id, preset) in (10..).zip(slots) {
            add(&mut p, id, SLOT_KIND);
            if let Some(preset) = preset {
                refer(&mut p, id, preset, preset);
            }
            wire(&mut p, (id, "out"), (1, "slots"));
        }
        p
    }

    /// A clock (id 3) on the input `port` of module `id`. A slot's own gate: the kit's would
    /// only play the slot whose note the pitch matches.
    fn clocked(p: &mut PatchState, id: u64, port: &str) {
        if !p.modules.contains_key(&3) {
            add(p, 3, "clock");
        }
        wire(p, (3, "gate"), (id, port));
    }

    /// A clocked part per id on the kit preset `drums`, all into out 2.
    fn parts(ids: &[u64]) -> PatchState {
        let mut p = PatchState::new();
        add(&mut p, 2, "out");
        for &id in ids {
            add(&mut p, id, SOUND_KIND);
            refer(&mut p, id, "drums", "Drums");
            clocked(&mut p, id, "gate.10");
            wire(&mut p, (id, "out"), (2, "in"));
        }
        p
    }

    #[test]
    fn a_missing_hit_warns() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut hit = PatchState::new();
        add(&mut hit, 1, "drum.pad");
        add(&mut hit, 2, "drum.kick");
        add(&mut hit, 3, "out");
        wire(&mut hit, (1, "gate"), (2, "gate"));
        wire(&mut hit, (1, "velocity"), (2, "velocity"));
        wire(&mut hit, (2, "out"), (3, "in"));
        save(root, "kick", &hit);
        // Exists and plays as a part, but has no `drum.pad`.
        let mut tone = PatchState::new();
        add(&mut tone, 1, "out");
        save(root, "tone", &tone);
        save(
            root,
            "drums",
            &kit(&[Some("kick"), Some("gone"), Some("tone")]),
        );
        save(root, "full", &kit(&[Some("kick")]));
        let warn = |p: &PatchState| link(p, Some(root.into()));
        let line = |list: &str| {
            Some(format!(
                "warning: Sound references that cannot be played render silent: {list}"
            ))
        };
        let in_drums = "gone (factory:gone) in Drums, tone (factory:tone) in Drums";

        // Inline: slot 12 is loose, and the last one has no reference.
        let mut inline = kit(&[Some("kick"), Some("gone"), Some("tone"), None]);
        inline.cables.retain(|_, c| c.from != jack(11, "out"));
        clocked(&mut inline, 10, "gate");
        let (state, warning) = warn(&inline);
        assert_eq!(
            warning,
            line("gone (factory:gone), tone (factory:tone), module 13 (no reference)")
        );
        assert!(render(&state) > 0.01, "the kick still plays");

        let (state, warning) = warn(&parts(&[5]));
        assert_eq!(warning, line(in_drums));
        assert!(render(&state) > 0.01, "the kick still plays");

        let (_, warning) = warn(&parts(&[5, 6]));
        assert_eq!(warning, line(&format!("{in_drums}, {in_drums}")));

        // Too high an id for a part on a kit preset, so it is left out as a whole.
        let (state, warning) = warn(&parts(&[1 << 22]));
        assert_eq!(warning, line("Drums (factory:drums)"));
        assert_eq!(render(&state), 0.0);

        let mut full = kit(&[Some("kick")]);
        add(&mut full, 5, SOUND_KIND);
        refer(&mut full, 5, "full", "Full");
        assert_eq!(warn(&full).1, None);
    }

    #[test]
    fn a_factory_reference_renders_and_a_missing_one_warns_and_renders_silent() {
        let song = song();
        assert_eq!(song.sounds.len(), 1);

        let (state, warning) = link(&song, Some(factory()));
        assert_eq!(warning, None);
        assert!(render(&state) > 0.01, "the reference renders Afterglow");

        let (state, warning) = link(&song, None);
        assert_eq!(
            warning.as_deref(),
            Some(
                "warning: Sound references that cannot be played render silent: \
                 Afterglow (factory:presets/afterglow)"
            )
        );
        assert_eq!(render(&state), 0.0, "the missing reference is silent");
    }
}
