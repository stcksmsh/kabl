//! Renders a patch offline with a telemetry ring attached, writes every record to a file and
//! prints what the feed costs, and how many whole lines each voice of each Shape sent.
//!
//!     cargo run --release -p kabl-engine --features av --example telemetry_dump -- \
//!         patches/composition records.bin 30
//!
//! Arguments: patch folder, output file (raw 32-byte `kabl_telemetry::Record`s), seconds of
//! audio per run. An eight-note chord is held for three seconds of every four. The block times
//! pool three runs with the ring and three without, in turn; the first run with it is written.

use std::collections::BTreeMap;
use std::io::Write;
use std::time::Instant;

use basedrop::Collector;
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::KeyEvent;
use kabl_engine::patch_engine::PatchEngine;
use kabl_telemetry::{Kind, LineReader, Record};
use rtrb::RingBuffer;

const SR: f32 = 48000.0;
const VOICES: usize = 8;
const RING: usize = 8192;

/// Renders `blocks` blocks: the time of each in us, the records and the drop count.
fn render(patch: &kabl_core::PatchState, blocks: u64, ring: bool) -> (Vec<f64>, Vec<Record>, u64) {
    let c = Collector::new();
    let mut e = PatchEngine::new(&c.handle(), patch, SR, VOICES).expect("compiles");
    let (tx, mut rx) = RingBuffer::new(RING);
    if ring {
        e.telemetry(Some(tx));
    }
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    let (mut times, mut records) = (Vec::new(), Vec::new());
    let second = SR as u64 / BLOCK as u64;
    for block in 0..blocks {
        for note in (48..48 + 3 * VOICES as u8).step_by(3) {
            match block % (4 * second) {
                0 => e.key(KeyEvent::On {
                    note,
                    velocity: 100,
                }),
                b if b == 3 * second => e.key(KeyEvent::Off { note }),
                _ => {}
            }
        }
        let pos = block * BLOCK as u64;
        let start = Instant::now();
        if ring && pos.is_multiple_of(256) {
            e.telemetry_clock((pos as f64 * 1e9 / SR as f64) as u64);
        }
        e.process_block(&mut l, &mut r);
        std::hint::black_box((&l, &r));
        times.push(start.elapsed().as_secs_f64() * 1e6);
        records.extend(std::iter::from_fn(|| rx.pop().ok()));
    }
    (times, records, e.telemetry_dropped())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, out, seconds] = args.as_slice() else {
        eprintln!("usage: telemetry_dump PATCH_DIR OUT_FILE SECONDS");
        std::process::exit(2);
    };
    let seconds: f32 = seconds.parse().expect("SECONDS is a number");
    let _ftz = kabl_engine::ftz::FtzGuard::new();
    let log = kabl_core::load(std::path::Path::new(dir)).expect("loads");
    let blocks = (seconds * SR / BLOCK as f32) as u64;

    let mut times = [Vec::new(), Vec::new()];
    for run in 0..6 {
        let ring = run % 2 == 1;
        let (t, records, dropped) = render(log.state(), blocks, ring);
        times[ring as usize].extend(t);
        if run != 1 {
            continue;
        }
        let mut file = std::io::BufWriter::new(std::fs::File::create(out).expect("creates"));
        for r in &records {
            file.write_all(&r.to_bytes()).expect("writes");
        }
        file.flush().expect("writes");
        println!("{dir}: {seconds} s, {} records", records.len());
        for kind in Kind::ALL {
            let n = records.iter().filter(|r| r.kind == kind).count();
            println!("  {:<8} {n:>8}", format!("{kind:?}"));
        }
        println!("  dropped  {dropped:>8}");
        let mut reader = LineReader::new();
        let mut lines = BTreeMap::new();
        for r in &records {
            if let Some(l) = reader.read(r) {
                *lines.entry((l.source, l.voice)).or_insert(0) += 1;
            }
        }
        for ((source, voice), n) in lines {
            println!("  source {source} voice {voice}: {n} whole lines");
        }
    }
    println!("block time, us      median    p99.9");
    let [off, on] = times.map(|mut t| {
        t.sort_by(f64::total_cmp);
        [t[t.len() / 2], t[t.len() * 999 / 1000]]
    });
    println!("  without ring  {:>10.2} {:>8.2}", off[0], off[1]);
    println!("  with ring     {:>10.2} {:>8.2}", on[0], on[1]);
    println!(
        "  added         {:>10.2} {:>8.2}",
        on[0] - off[0],
        on[1] - off[1]
    );
}
