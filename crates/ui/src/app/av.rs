//! The picture process (cargo feature `av`). `KABL_AV="<program> <arguments>"` starts it with
//! the audio, and a thread of its own (the pump) writes the engine's telemetry to its stdin.
//! Whatever the picture does, the audio thread only ever fills a ring: a picture that dies is
//! started once more, a picture that hangs blocks the pump and nothing else.

#[cfg(not(unix))]
compile_error!("the feature `av` needs a Unix system: its records carry CLOCK_MONOTONIC times");

use std::io::Write;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use kabl_telemetry::{Kind, Record};
use rtrb::{Consumer, Producer, RingBuffer};

/// Records the ring holds: seconds of events while the picture starts or hangs. The engine
/// leaves out lines once it is a quarter full, and levels once it is half full.
const RING: usize = 1 << 13;
/// How long a picture may take to end after its input has ended.
const GRACE: Duration = Duration::from_secs(1);
/// How long closing the host waits in all, for what even a kill does not end: a program stuck in
/// a driver, or one that left the picture's group and holds the pipe.
const LIMIT: Duration = Duration::from_millis(1500);

/// The picture of one `AudioHost`. Drop it after the engine: that waits for the picture to end,
/// for `LIMIT` at most.
pub(crate) struct Picture {
    /// `None` once it has been reaped: its id may then belong to another program.
    child: Arc<Mutex<Option<Child>>>,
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
        // A group of its own, so that `kill` also reaches the programs it starts.
        command.args(words).stdin(Stdio::piped()).process_group(0);
        let (child, stdin) = spawn(&mut command)?;
        let child = Arc::new(Mutex::new(Some(child)));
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
            let waited = start.elapsed();
            if waited > LIMIT {
                log::warn!(target: "audio", "the picture does not end: going on without it");
                // The pump stays behind and reaps it if it ever ends.
                return;
            }
            // Frozen: the pump may be stuck in a write, which ends with the picture.
            if waited > GRACE {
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
    child: &Mutex<Option<Child>>,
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
            // That may have taken long enough for the host to have gone.
            if rx.is_abandoned() {
                return;
            }
            if restarted {
                log::warn!(target: "audio", "the picture died again ({e}, {status}): it stays off");
                return;
            }
            restarted = true;
            log::warn!(target: "audio", "the picture died ({e}, {status}): starting it once more");
            let Some((new, new_stdin)) = spawn(&mut command) else {
                return;
            };
            *child.lock().unwrap() = Some(new);
            stdin = new_stdin;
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
/// it meanwhile. What the picture has started and left running ends with it.
fn reap(child: &Mutex<Option<Child>>) -> String {
    loop {
        let mut shared = child.lock().unwrap();
        let Some(picture) = shared.as_mut() else {
            return "already reaped".into();
        };
        let ended = match picture.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) => Some(status.to_string()),
            Err(e) => Some(e.to_string()),
        };
        if let Some(status) = ended {
            // The id is free only now, and the system gives out all others before it again.
            kill_group(picture);
            *shared = None;
            return status;
        }
        drop(shared);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn kill(child: &Mutex<Option<Child>>) {
    if let Some(picture) = child.lock().unwrap().as_ref() {
        kill_group(picture);
    }
}

/// Kills the picture and every program it started that is still in its group. That none is left
/// is no error; one that cannot be killed shows in `Picture::drop`.
fn kill_group(picture: &Child) {
    extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    // SAFETY: `kill` (libc, always linked by std on Unix) takes two numbers and touches no memory
    // of ours. The group is the picture's own: `Picture::open` makes it with `process_group(0)`.
    unsafe { kill(-(picture.id() as i32), SIGKILL) };
}

/// Keeps what a restarted picture has to be told: the table, where each sequencer stands and
/// the number of drops. The next callback brings the clock, and a line of every voice that has
/// played comes within a tenth of a second or so.
fn remember(known: &mut Vec<Record>, record: Record) {
    match record.kind {
        Kind::Table => known.retain(|k| k.kind == Kind::Drops),
        Kind::Source | Kind::Step | Kind::Drops => {}
        Kind::Clock | Kind::GateOn | Kind::GateOff | Kind::Scalar | Kind::Line => return,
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
    use basedrop::{Collector, Owned};
    use kabl_core::{CableState, ModuleState, PatchState, PortRef, Vec2};
    use kabl_engine::compile::compile;
    use kabl_engine::graph::BLOCK;
    use kabl_engine::keyboard::KeyEvent;
    use kabl_engine::patch_engine::PatchEngine;
    use kabl_engine::runtime::{Feedback, ToAudio};
    use kabl_engine::timeline::Timeline;
    use kabl_standalone::RingBuffer as Samples;
    use kabl_telemetry::{Line, LineReader, Role, LINE_POINTS};
    use kabl_ui::record;
    use std::io::Read;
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

    /// Fills the pipe and the ring: the pump takes no more once it is stuck in a write.
    fn flood(tx: &mut Producer<Record>) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(200) {
            while tx.push(rec(Kind::Clock, 0, 0)).is_ok() {}
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!(tx.is_full());
    }

    /// `kill SIGNAL PID`: whether there was such a process.
    fn signal(signal: &str, pid: &str) -> bool {
        let mut kill = Command::new("kill");
        kill.args([signal, pid]).stderr(Stdio::null());
        kill.status().unwrap().success()
    }

    fn pid(picture: &Picture) -> String {
        let child = picture.child.lock().unwrap();
        child.as_ref().unwrap().id().to_string()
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
        let shape = Record {
            role: Role::Line,
            ..rec(Kind::Source, 2, 0)
        };
        let table = [
            rec(Kind::Table, 0, 3),
            rec(Kind::Source, 0, 0),
            rec(Kind::Source, 1, 0),
            shape,
            rec(Kind::Step, 1, 7),
        ];
        let line = Line {
            pos: 0,
            source: 2,
            voice: 0,
            held: true,
            resting: false,
            points: [0.5; LINE_POINTS],
        };
        let line: Vec<Record> = line.records().collect();
        let step = [rec(Kind::Step, 1, 6)];
        let sent = [&old[..], &table[..4], &line, &step, &table[4..]].concat();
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

    /// The voice has long been quiet when the picture dies: the next one still gets its line.
    #[test]
    fn a_restarted_picture_gets_the_line_of_a_resting_voice() {
        let module = |kind: &str| ModuleState {
            kind: kind.into(),
            pos: Vec2 { x: 0.0, y: 0.0 },
            params: Default::default(),
        };
        let mut patch = PatchState::new();
        for (id, kind) in [(1, "midi.in"), (2, "shape"), (3, "out")] {
            patch.modules.insert(id, module(kind));
        }
        for (id, from, to) in [
            (1, (1, "pitch"), (2, "pitch")),
            (2, (1, "gate"), (2, "gate")),
            (3, (2, "out"), (3, "in")),
        ] {
            let port = |(id, port): (u64, &str)| PortRef::Module {
                id,
                port: port.into(),
            };
            let cable = CableState {
                from: port(from),
                to: port(to),
                params: Default::default(),
                steps: Vec::new(),
            };
            patch.cables.insert(id, cable);
        }
        let collector = Collector::new();
        let mut engine = PatchEngine::new(&collector.handle(), &patch, 48000.0, 4).unwrap();
        let (tx, mut rx) = RingBuffer::new(RING);
        engine.telemetry(Some(tx));

        let dir = tempfile::tempdir().unwrap();
        let script = "if [ -e DIR/first ]; then exec cat > DIR/second; fi
            : > DIR/first
            exec cat > /dev/null";
        let (picture, mut to_picture) = Picture::open(&stand_in(dir.path(), script)).unwrap();
        let start = Instant::now();
        while !dir.path().join("first").exists() {
            assert!(start.elapsed() < Duration::from_secs(10), "it never came");
            std::thread::sleep(Duration::from_millis(1));
        }
        // Renders one block and hands its records on; returns the last line in them.
        let mut lines = LineReader::new();
        let mut block = |engine: &mut PatchEngine| {
            engine.process_block(&mut [0.0; BLOCK], &mut [0.0; BLOCK]);
            let mut last = None;
            while let Ok(record) = rx.pop() {
                last = lines.read(&record).copied().or(last);
                while to_picture.is_full() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                to_picture.push(record).unwrap();
            }
            last
        };
        let note = 45;
        engine.key(KeyEvent::On {
            note,
            velocity: 100,
        });
        for _ in 0..100 {
            block(&mut engine);
        }
        engine.key(KeyEvent::Off { note });
        let mut blocks = 0..30 * 750;
        assert!(blocks.any(|_| block(&mut engine).is_some_and(|l| l.resting)));

        assert!(signal("-9", &pid(&picture)));
        let died = engine.rendered_samples();
        let second = dir.path().join("second");
        let start = Instant::now();
        let line = loop {
            assert!(start.elapsed() < Duration::from_secs(10), "no line came");
            block(&mut engine);
            std::thread::sleep(Duration::from_millis(1));
            // The file is not there until the next picture has started.
            if !second.exists() {
                continue;
            }
            let mut reader = LineReader::new();
            let got = std::fs::read(&second).unwrap();
            let (records, _) = got.as_chunks();
            let records = records.iter().filter_map(Record::from_bytes);
            let mut lines = records.filter_map(|r| reader.read(&r).copied());
            if let Some(line) = lines.find(|l| l.pos > died) {
                break line;
            }
        };
        assert!(line.resting && !line.held);
        assert!(line.points.iter().any(|y| y.abs() > 0.1));
    }

    #[test]
    fn closing_the_host_never_waits_for_a_frozen_picture() {
        let (picture, mut tx) = Picture::open("sleep 1000").unwrap();
        let pid = pid(&picture);
        flood(&mut tx);
        assert!(signal("-0", &pid));
        let host = AudioHost {
            _picture: Some(picture),
            ..AudioHost::offline(Collector::new(), String::new())
        };
        drop(tx);
        let start = Instant::now();
        drop(host);
        let took = start.elapsed();
        assert!(took < Duration::from_secs(2), "{took:?}");
        assert!(!signal("-0", &pid));
    }

    /// The picture starts a program that holds the pipe and never reads: first one that ends with
    /// the picture's group, then one that has left it, which only the time limit helps against.
    #[test]
    fn closing_the_host_never_waits_for_a_grandchild() {
        for (start, in_group) in [("", true), ("setsid ", false)] {
            let dir = tempfile::tempdir().unwrap();
            let script = format!("{start}sh -c 'echo $$ > DIR/pid; exec sleep 1000'\n:");
            let (picture, mut tx) = Picture::open(&stand_in(dir.path(), &script)).unwrap();
            let mut grandchild = String::new();
            play(&mut tx, || {
                // The file is not there until the grandchild has started.
                let read = std::fs::File::open(dir.path().join("pid"))
                    .and_then(|mut file| file.read_to_string(&mut grandchild));
                read.is_ok() && grandchild.ends_with('\n')
            });
            let pids = [pid(&picture), grandchild.trim().to_string()];
            flood(&mut tx);
            assert!(pids.iter().all(|pid| signal("-0", pid)));
            drop(tx);
            let (done, closed) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                drop(picture);
                done.send(())
            });
            let in_time = closed.recv_timeout(Duration::from_secs(2)).is_ok();
            // The end of the grandchild also frees a pump that is still in its write.
            if !in_group || !in_time {
                signal("-9", &pids[1]);
            }
            let start = Instant::now();
            while pids.iter().any(|pid| signal("-0", pid)) {
                if start.elapsed() > Duration::from_secs(5) {
                    signal("-9", &pids[1]);
                    panic!("left behind: one of {pids:?}, in the group: {in_group}");
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(in_time, "in the group: {in_group}");
        }
    }

    #[test]
    fn a_missing_program_gives_no_ring() {
        assert!(Picture::open("/nowhere/kabl-visual --headless").is_none());
        assert!(Picture::open(" ").is_none());
    }

    /// The production callback on `patches/composition`, from the first one, which sends the
    /// table: a ring that is read, across an edit of the patch, and then one that is full.
    #[test]
    fn av_callback_does_not_allocate() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/composition");
        let log = kabl_core::load(&dir).unwrap();
        let collector = Collector::new();
        let mut engine = PatchEngine::new(&collector.handle(), log.state(), 48000.0, 8).unwrap();
        let (tx, mut rx) = RingBuffer::new(RING);
        engine.telemetry(Some(tx));
        let (mut control_tx, control_rx) = RingBuffer::new(1);
        let (_, preview_voice) = kabl_ui::sound_preview::channel(collector.handle());
        let mut callback = OutputCallback {
            engine,
            control_rx,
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
            // Counts from the first callback.
            warmups: 2,
        };
        let mut data = [0.0; 2 * 512];
        let mut kinds = Vec::new();
        for n in 0..1000 {
            if n == 500 {
                let mut edited = compile(log.state(), 48000.0, 8).unwrap();
                edited.rev = 1;
                let edited = Owned::new(&collector.handle(), edited);
                assert!(control_tx.push(ToAudio::Graph(edited)).is_ok());
            }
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
        let tables = kinds.iter().filter(|&&k| k == Kind::Table).count();
        assert_eq!(tables, 2, "one for each patch");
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
