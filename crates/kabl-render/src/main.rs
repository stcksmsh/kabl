//! `kabl-render <patch> --score <score.json> --seed N --sr 48000 --out out.wav`
//!
//! Renders a patch directory or a packed `.kabl` under a `kabl-score/1` cue score to a stereo
//! float32 WAV, offline. Prints one JSON line on success; on failure, one line on stderr and a
//! non-zero exit.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use kabl_core::PatchState;
use serde_json::json;

const USAGE: &str =
    "usage: kabl-render <patch> --score <score.json> --seed N --sr 48000 --out out.wav";

struct Args {
    patch: PathBuf,
    score: PathBuf,
    seed: u64,
    sr: u32,
    out: PathBuf,
}

fn args() -> Result<Args, String> {
    let mut patch = None;
    let (mut score, mut seed, mut sr, mut out) = (None, None, None, None);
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
    let state = load(&a.patch)?;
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
