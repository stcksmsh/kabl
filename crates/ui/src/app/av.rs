//! The picture process (cargo feature `av`). `KABL_AV="<program> <arguments>"` starts it with
//! the audio, and a thread of its own (the pump) writes the engine's telemetry to its stdin.
//! Whatever the picture does, the audio thread only ever fills a ring: a picture that dies is
//! started once more, a picture that hangs blocks the pump and nothing else.

use std::io::Write;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use kabl_telemetry::{Kind, Record};
use rtrb::{Consumer, Producer, RingBuffer};

/// Records the ring holds: seconds of events while the picture starts or hangs. The engine
/// leaves out levels once it is half full.
const RING: usize = 1 << 13;
/// How long a picture may take to end after its input has ended.
const GRACE: Duration = Duration::from_secs(1);

/// The picture of one `AudioHost`. Drop it after the engine: that waits for the picture to end.
pub(crate) struct Picture {
    child: Arc<Mutex<Child>>,
    /// Ends once the picture has ended for good.
    pump: Option<JoinHandle<()>>,
}

impl Picture {
    /// The picture that `KABL_AV` names and the ring for the engine; `None` without one.
    pub(crate) fn start() -> Option<(Picture, Producer<Record>)> {
        Picture::open(&std::env::var("KABL_AV").ok()?)
    }

    fn open(command: &str) -> Option<(Picture, Producer<Record>)> {
        let mut words = command.split_whitespace();
        let mut command = Command::new(words.next()?);
        command.args(words).stdin(Stdio::piped());
        let (child, stdin) = spawn(&mut command)?;
        let child = Arc::new(Mutex::new(child));
        let (tx, rx) = RingBuffer::new(RING);
        let shared = child.clone();
        let pump = std::thread::Builder::new()
            .name("kabl-av".into())
            .spawn(move || pump(rx, command, &shared, stdin))
            .expect("spawn the picture thread");
        let pump = Some(pump);
        Some((Picture { child, pump }, tx))
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        let Some(pump) = self.pump.take() else { return };
        let start = Instant::now();
        while !pump.is_finished() {
            // Frozen: the pump may be stuck in a write, which ends with the picture.
            if start.elapsed() > GRACE {
                kill(&self.child);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if pump.join().is_err() {
            log::error!(target: "audio", "the picture thread panicked");
        }
    }
}

/// `None` is logged.
fn spawn(command: &mut Command) -> Option<(Child, ChildStdin)> {
    match command.spawn() {
        Ok(mut child) => {
            log::info!(target: "audio", "picture started: {command:?} pid={}", child.id());
            let stdin = child.stdin.take().expect("stdin is piped");
            Some((child, stdin))
        }
        Err(e) => {
            log::error!(target: "audio", "cannot start the picture {command:?}: {e}");
            None
        }
    }
}

/// Writes the ring to the picture until the engine is gone or the picture has died twice, and
/// leaves no picture behind.
fn pump(
    mut rx: Consumer<Record>,
    mut command: Command,
    child: &Mutex<Child>,
    mut stdin: ChildStdin,
) {
    let mut restarted = false;
    let mut known = Vec::new();
    let mut bytes = Vec::new();
    loop {
        // Asked before the ring is emptied, so that the engine's last records go out too.
        let over = rx.is_abandoned();
        for _ in 0..rx.slots() {
            let Ok(record) = rx.pop() else { break };
            remember(&mut known, record);
            bytes.extend_from_slice(&record.to_bytes());
        }
        if let Err(e) = stdin.write_all(&bytes) {
            if rx.is_abandoned() {
                break;
            }
            // It may have closed its input and still run.
            kill(child);
            let status = reap(child);
            if restarted {
                log::warn!(target: "audio", "the picture died again ({e}, {status}): it stays off");
                return;
            }
            restarted = true;
            log::warn!(target: "audio", "the picture died ({e}, {status}): starting it once more");
            let Some(new) = spawn(&mut command) else {
                return;
            };
            (*child.lock().unwrap(), stdin) = new;
            bytes = known.iter().flat_map(Record::to_bytes).collect();
            continue;
        }
        bytes.clear();
        if over {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(stdin);
    reap(child);
}

/// Waits for the end of the picture without holding the lock, so that `Picture::drop` can kill
/// it meanwhile.
fn reap(child: &Mutex<Child>) -> String {
    loop {
        let ended = child.lock().unwrap().try_wait();
        match ended {
            Ok(Some(status)) => return status.to_string(),
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => return e.to_string(),
        }
    }
}

fn kill(child: &Mutex<Child>) {
    if let Err(e) = child.lock().unwrap().kill() {
        log::error!(target: "audio", "cannot kill the picture: {e}");
    }
}

/// Keeps what a restarted picture has to be told: the table, where each sequencer stands and
/// the number of drops. The next callback brings the clock.
fn remember(known: &mut Vec<Record>, record: Record) {
    match record.kind {
        Kind::Table => known.retain(|k| k.kind == Kind::Drops),
        Kind::Source | Kind::Step | Kind::Drops => {}
        Kind::Clock | Kind::GateOn | Kind::GateOff | Kind::Scalar => return,
    }
    let same = |k: &&mut Record| (k.kind, k.source) == (record.kind, record.source);
    match known.iter_mut().find(same) {
        Some(k) => *k = record,
        None => known.push(record),
    }
}

#[cfg(test)]
mod tests {
    use super::super::alloc_count::{ALLOCS, DEALLOCS};
    use super::super::{AudioHost, OutputCallback, RING_CAPACITY};
    use super::*;
    use basedrop::Collector;
    use kabl_engine::patch_engine::PatchEngine;
    use kabl_engine::runtime::Feedback;
    use kabl_engine::timeline::Timeline;
    use kabl_standalone::RingBuffer as Samples;
    use kabl_telemetry::Role;
    use kabl_ui::record;
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Lines(Mutex<Vec<String>>);
    static LINES: Lines = Lines(Mutex::new(Vec::new()));

    impl log::Log for Lines {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }
        fn log(&self, r: &log::Record) {
            if r.target() == "audio" {
                self.0.lock().unwrap().push(r.args().to_string());
            }
        }
        fn flush(&self) {}
    }

    fn rec(kind: Kind, source: u16, index: u16) -> Record {
        Record {
            pos: 0,
            data: 0,
            value: 1.0,
            aux: 0.0,
            source,
            index,
            kind,
            role: Role::Step,
            voice: 0,
            held: 0,
        }
    }

    /// Writes a stand-in picture; returns the command that runs it.
    fn stand_in(dir: &Path, script: &str) -> String {
        let path = dir.join("picture.sh");
        std::fs::write(&path, script.replace("DIR", &dir.display().to_string())).unwrap();
        format!("sh {}", path.display())
    }

    /// Plays clock records until `done`.
    fn play(tx: &mut Producer<Record>, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(10), "it never came");
            if !tx.is_full() {
                tx.push(rec(Kind::Clock, 0, 0)).unwrap();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_dying_picture_starts_exactly_twice() {
        log::set_logger(&LINES).unwrap();
        log::set_max_level(log::LevelFilter::Info);
        let dir = tempfile::tempdir().unwrap();
        let command = stand_in(dir.path(), "echo $$ >> DIR/starts");
        let (picture, mut tx) = Picture::open(&command).unwrap();
        let pump = picture.pump.as_ref().unwrap();
        // The engine lives on, so the pump ends only because the picture died again.
        play(&mut tx, || pump.is_finished());
        let starts = std::fs::read_to_string(dir.path().join("starts")).unwrap();
        assert_eq!(starts.lines().count(), 2, "{starts}");
        let lines = LINES.0.lock().unwrap();
        let with = |text: &str| lines.iter().filter(|l| l.contains(text)).count();
        assert_eq!(with("it stays off"), 1, "{lines:?}");
    }

    #[test]
    fn a_restarted_picture_gets_the_table_again() {
        let dir = tempfile::tempdir().unwrap();
        let script = "if [ -e DIR/first ]; then exec cat > DIR/second; fi
            head -c 160 > DIR/first";
        let (picture, mut tx) = Picture::open(&stand_in(dir.path(), script)).unwrap();
        let old = [rec(Kind::Table, 0, 9), rec(Kind::Source, 5, 0)];
        let table = [
            rec(Kind::Table, 0, 2),
            rec(Kind::Source, 0, 0),
            rec(Kind::Source, 1, 0),
            rec(Kind::Step, 1, 7),
        ];
        let sent = [&old[..], &table[..3], &[rec(Kind::Step, 1, 6)], &table[3..]].concat();
        for r in sent {
            tx.push(r).unwrap();
        }
        let second = dir.path().join("second");
        play(&mut tx, || {
            std::fs::metadata(&second).is_ok_and(|m| m.len() > 160)
        });
        drop(tx);
        drop(picture);
        let got = std::fs::read(&second).unwrap();
        let expected: Vec<u8> = table.iter().flat_map(Record::to_bytes).collect();
        assert_eq!(got[..expected.len()], expected);
    }

    #[test]
    fn closing_the_host_never_waits_for_a_frozen_picture() {
        let (picture, mut tx) = Picture::open("sleep 1000").unwrap();
        let pid = picture.child.lock().unwrap().id().to_string();
        let alive = || {
            let mut kill = Command::new("kill");
            kill.args(["-0", &pid]).stderr(Stdio::null());
            kill.status().unwrap().success()
        };
        // The pump takes no more once it is stuck in a write.
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(200) {
            while tx.push(rec(Kind::Clock, 0, 0)).is_ok() {}
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!(tx.is_full());
        assert!(alive());
        let host = AudioHost {
            _picture: Some(picture),
            ..AudioHost::offline(Collector::new(), String::new())
        };
        drop(tx);
        let start = Instant::now();
        drop(host);
        let took = start.elapsed();
        assert!(took < Duration::from_secs(2), "{took:?}");
        assert!(!alive());
    }

    #[test]
    fn a_missing_program_gives_no_ring() {
        assert!(Picture::open("/nowhere/kabl-visual --headless").is_none());
        assert!(Picture::open(" ").is_none());
    }

    /// The production callback on `patches/composition`, with a ring that is read and then one
    /// that is full.
    #[test]
    fn av_callback_does_not_allocate() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/composition");
        let log = kabl_core::load(&dir).unwrap();
        let collector = Collector::new();
        let mut engine = PatchEngine::new(&collector.handle(), log.state(), 48000.0, 8).unwrap();
        let (tx, mut rx) = RingBuffer::new(RING);
        engine.telemetry(Some(tx));
        let (_, preview_voice) = kabl_ui::sound_preview::channel(collector.handle());
        let mut callback = OutputCallback {
            engine,
            control_rx: RingBuffer::new(1).1,
            fb: Arc::new(Feedback::default()),
            preview_voice,
            measure: false,
            applied_tx: RingBuffer::new(1).0,
            last_applied: 0,
            midi_consumer: RingBuffer::new(1).1,
            last_start: None,
            t: Arc::default(),
            timeline: Box::new(Timeline::new()),
            left_ring: Samples::new(RING_CAPACITY),
            right_ring: Samples::new(RING_CAPACITY),
            take_input: false,
            input_rx: RingBuffer::new(1).1,
            steps_tx: RingBuffer::new(1).0,
            clocks_tx: RingBuffer::new(1).0,
            delays_tx: RingBuffer::new(1).0,
            lfos_tx: RingBuffer::new(1).0,
            morphs_tx: RingBuffer::new(1).0,
            keys: Arc::default(),
            probe_tx: RingBuffer::new(1).0,
            face_tx: RingBuffer::new(1).0,
            audio_gate: Arc::new(AtomicU64::new(u64::MAX)),
            ready_for: 0,
            ready_frames: 0,
            tap: record::pair(48000).1,
            peaks: Arc::default(),
            fault: None,
            fault_after: 0,
            fault_sent: false,
            sample_rate: 48000.0,
            channels: 2,
            rt_tried: true,
            #[cfg(not(windows))]
            _rt_handle: None,
            warmups: 0,
        };
        let mut data = [0.0; 2 * 512];
        let mut kinds = Vec::new();
        for _ in 0..500 {
            callback.process(&mut data);
            while let Ok(record) = rx.pop() {
                kinds.push(record.kind);
            }
        }
        for kind in [
            Kind::Table,
            Kind::Source,
            Kind::Clock,
            Kind::GateOn,
            Kind::Step,
            Kind::Scalar,
        ] {
            assert!(kinds.contains(&kind), "{kind:?}");
        }
        let mut callbacks = 0;
        while callback.engine.telemetry_dropped() == 0 {
            callback.process(&mut data);
            callbacks += 1;
            assert!(callbacks < 100_000, "the ring never filled");
        }
        assert_eq!(ALLOCS.load(Ordering::Relaxed), 0);
        assert_eq!(DEALLOCS.load(Ordering::Relaxed), 0);
    }
}
