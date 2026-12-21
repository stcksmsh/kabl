//! `kabl-render <patch> --score <score.json> --seed N --sr 48000 --out out.wav [--factory <dir>]`
//!
//! Renders a patch directory or a packed `.kabl` under a `kabl-score/1` cue score to a stereo
//! float32 WAV, offline. Prints one JSON line on success; on failure, one line on stderr and a
//! non-zero exit.
//!
//! Sound references (`factory:<rel>`) resolve under `--factory`, else `KABL_FACTORY_DIR`. One
//! that cannot be found or played renders silent, and one warning line on stderr names them.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use kabl_core::sound_ref::{Linker, SOUND_KIND};
use kabl_core::PatchState;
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

/// `state` with its Sound references expanded from the factory Sounds under `factory`, and a
/// warning naming every reference that cannot be found or played (those render silent).
fn link(state: &PatchState, factory: Option<PathBuf>) -> (PatchState, Option<String>) {
    let linker = Linker::new(factory, None);
    let missing: Vec<String> = state
        .modules
        .iter()
        .filter(|(_, m)| m.kind == SOUND_KIND)
        .filter_map(|(id, _)| match state.sounds.get(id) {
            Some(r) if linker.link(&r.preset).is_some_and(|l| l.supported) => None,
            Some(r) => Some(format!("{} ({})", r.name, r.preset)),
            None => Some(format!("module {id} (no reference)")),
        })
        .collect();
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
