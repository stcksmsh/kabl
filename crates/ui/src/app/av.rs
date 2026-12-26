//! The picture process (cargo feature `av`). It opens and closes with the piece: a piece with a
//! picture side starts the `kabl-visual` beside this program. `KABL_AV="<program> <arguments>"`
//! starts that program instead, with any piece; set but empty, there is no picture at all.
//!
//! A thread of its own (the pump) starts and ends the picture and writes the engine's telemetry to
//! its stdin. Whatever the picture does, the audio thread only ever fills a ring, and the editor
//! only says what it wants (`Wish`). A picture that crashes is started once more; one that ends
//! well was closed by hand and stays closed until the next piece with a picture side.

#[cfg(not(unix))]
compile_error!("the feature `av` needs a Unix system: its records carry CLOCK_MONOTONIC times");

use std::ffi::OsString;
use std::io::{self, ErrorKind, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use kabl_telemetry::{Kind, Record};
use kabl_ui::{planes, PatchEditor};
use rtrb::{Consumer, Producer, RingBuffer};

/// Records the ring holds: seconds of events while the picture starts or hangs. The engine
/// leaves out lines once it is a quarter full, and levels once it is half full.
const RING: usize = 1 << 13;
/// How long a picture may take to end after its input has ended.
const GRACE: Duration = Duration::from_secs(1);
/// How long closing the host waits in all. The pump never waits for the picture, so this is only
/// for a picture that even a kill does not end (it is stuck in a driver).
const LIMIT: Duration = Duration::from_millis(1500);
/// How often a picture is started for one piece: once, and once more after a crash.
const STARTS: u8 = 2;

/// The picture the app wants. It outlives the audio hosts, so that a picture closed by hand stays
/// closed when the audio device changes.
pub(crate) struct Wish {
    /// The program and its arguments. Empty: there is never a picture.
    command: Vec<OsString>,
    /// `KABL_AV` is set: the picture belongs to no piece.
    always: bool,
    now: Mutex<Now>,
}

struct Now {
    on: bool,
    /// `PatchEditor::instance` of the last piece with a picture side: each load makes a new one.
    piece: u64,
    /// Starts left: one is lost with a crash, all when the picture was closed or is missing.
    starts: u8,
}

impl Wish {
    pub(crate) fn from_env() -> Arc<Wish> {
        let own = std::env::current_exe().map(|exe| exe.with_file_name("kabl-visual"));
        Wish::new(std::env::var_os("KABL_AV"), own.ok())
    }

    fn new(kabl_av: Option<OsString>, own: Option<PathBuf>) -> Arc<Wish> {
        let always = kabl_av.is_some();
        let command: Vec<OsString> = match kabl_av {
            Some(line) => (line.to_string_lossy().split_whitespace())
                .map(OsString::from)
                .collect(),
            None => own.into_iter().map(OsString::from).collect(),
        };
        let now = Mutex::new(Now {
            on: always,
            piece: 0,
            starts: STARTS,
        });
        Arc::new(Wish {
            command,
            always,
            now,
        })
    }

    /// Called in every frame: whether the piece has a picture side now, and whether it is another.
    pub(crate) fn follow(self: &Arc<Self>, editor: &PatchEditor, picture: Option<&mut Picture>) {
        let side = planes::has_picture_side(editor.state());
        let mut now = self.now.lock().unwrap();
        now.on = self.always || side;
        if side && now.piece != editor.instance() {
            now.piece = editor.instance();
            now.starts = STARTS;
        }
        drop(now);
        if let Some(picture) = picture {
            picture.attach(self);
        }
    }

    fn on(&self) -> bool {
        self.now.lock().unwrap().on
    }

    fn may_start(&self) -> bool {
        let now = self.now.lock().unwrap();
        now.on && now.starts > 0 && !self.command.is_empty()
    }

    /// The picture ended without being asked to.
    fn ended(&self, pid: u32, status: io::Result<ExitStatus>) {
        let mut now = self.now.lock().unwrap();
        let status = match status {
            Ok(status) if status.success() => {
                now.starts = 0;
                log::info!(target: "audio", "the picture was closed (pid={pid}): it stays closed");
                return;
            }
            Ok(status) => status.to_string(),
            Err(e) => e.to_string(),
        };
        now.starts = now.starts.saturating_sub(1);
        if now.starts == 0 {
            log::warn!(target: "audio", "the picture died again (pid={pid}, {status}): it stays off");
        } else {
            log::warn!(target: "audio", "the picture died (pid={pid}, {status}): starting it once more");
        }
    }

    /// `None` is logged, and not tried again for this piece.
    fn start(&self) -> Option<Running> {
        let mut command = Command::new(&self.command[0]);
        // A group of its own, so that `kill_group` also reaches the programs it starts.
        command.args(&self.command[1..]).process_group(0);
        // A socket, not a pipe: writing to it can be made to never wait.
        let started = UnixStream::pair().and_then(|(input, stdin)| {
            input.set_nonblocking(true)?;
            let child = command.stdin(OwnedFd::from(stdin)).spawn()?;
            Ok((child, input))
        });
        match started {
            Ok((child, input)) => {
                log::info!(target: "audio", "picture started: {command:?} pid={}", child.id());
                Some(Running {
                    child,
                    input: Some(input),
                    asked: false,
                    ending: None,
                })
            }
            Err(e) => {
                log::error!(target: "audio", "cannot start the picture {command:?}: {e}");
                self.now.lock().unwrap().starts = 0;
                None
            }
        }
    }
}

/// The picture's end of one `AudioHost`. Drop it after the engine: that waits for the picture to
/// end, for `LIMIT` at most.
pub(crate) struct Picture {
    /// The engine's records, until `attach` gives them to the pump.
    records: Option<Consumer<Record>>,
    /// Ends once the engine is gone and the picture has ended.
    pump: Option<JoinHandle<()>>,
}

impl Picture {
    /// With the ring for the engine. No picture starts before `attach`.
    pub(crate) fn new() -> (Picture, Producer<Record>) {
        let (tx, rx) = RingBuffer::new(RING);
        let picture = Picture {
            records: Some(rx),
            pump: None,
        };
        (picture, tx)
    }

    fn attach(&mut self, wish: &Arc<Wish>) {
        let Some(records) = self.records.take() else {
            return;
        };
        let wish = wish.clone();
        let pump = std::thread::Builder::new()
            .name("kabl-av".into())
            .spawn(move || pump(records, &wish))
            .expect("spawn the picture thread");
        self.pump = Some(pump);
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        let Some(pump) = self.pump.take() else { return };
        let start = Instant::now();
        while !pump.is_finished() {
            if start.elapsed() > LIMIT {
                log::warn!(target: "audio", "the picture does not end: going on without it");
                // The pump stays behind and reaps it if it ever ends.
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if pump.join().is_err() {
            log::error!(target: "audio", "the picture thread panicked");
        }
    }
}

struct Running {
    child: Child,
    /// `None` once its input has ended.
    input: Option<UnixStream>,
    /// It ends because the app wants no picture, so how it ends does not count.
    asked: bool,
    /// Since when it should end; after `GRACE` it is killed.
    ending: Option<Instant>,
}

impl Running {
    fn end(&mut self, asked: bool) {
        self.asked |= asked;
        self.ending.get_or_insert_with(Instant::now);
    }

    /// Writes as much of `bytes` as the picture takes now, and leaves the rest.
    fn write(&mut self, bytes: &mut Vec<u8>) {
        while let Some(input) = self.input.as_mut().filter(|_| !bytes.is_empty()) {
            match input.write(bytes) {
                Ok(n) => drop(bytes.drain(..n)),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => return,
                // It may have closed its input and still run.
                Err(_) => {
                    self.input = None;
                    self.end(false);
                }
            }
        }
    }

    /// How it ended, once it has. What it has started and left running ends with it.
    fn poll(&mut self) -> Option<io::Result<ExitStatus>> {
        let ended = match has_ended(&self.child) {
            Ok(ended) => ended,
            Err(e) => return Some(Err(e)),
        };
        if ended || self.ending.is_some_and(|since| since.elapsed() > GRACE) {
            kill_group(&self.child);
        }
        ended.then(|| self.child.wait())
    }
}

/// Keeps the picture as `wish` says and writes the ring to it, until the engine is gone; leaves no
/// picture behind. It never waits for the picture: one that takes nothing leaves the ring to fill.
fn pump(mut rx: Consumer<Record>, wish: &Wish) {
    let mut picture: Option<Running> = None;
    let mut known = Vec::new();
    // Not yet written; empty without a picture that reads.
    let mut bytes = Vec::new();
    loop {
        // Asked before the ring is emptied, so that the engine's last records go out too.
        let over = rx.is_abandoned();
        if bytes.is_empty() {
            let reads = picture.as_ref().is_some_and(|p| p.input.is_some());
            for _ in 0..rx.slots() {
                let Ok(record) = rx.pop() else { break };
                remember(&mut known, record);
                if reads {
                    bytes.extend_from_slice(&record.to_bytes());
                }
            }
        }
        if let Some(p) = &mut picture {
            if let Some(status) = p.poll() {
                if !p.asked {
                    wish.ended(p.child.id(), status);
                }
                picture = None;
            } else {
                p.write(&mut bytes);
                let off = !wish.on();
                if over || off {
                    p.end(true);
                }
                if off || (over && bytes.is_empty() && rx.is_empty()) {
                    p.input = None;
                }
            }
        } else if over {
            return;
        } else if wish.may_start() {
            picture = wish.start();
            bytes.extend(known.iter().flat_map(Record::to_bytes));
        }
        if picture.as_ref().is_none_or(|p| p.input.is_none()) {
            bytes.clear();
        }
        let pause = if picture.is_some() { 1 } else { 10 };
        std::thread::sleep(Duration::from_millis(pause));
    }
}

/// Whether the picture has ended. Unlike `Child::try_wait` this does not reap it, so its id still
/// belongs to it and `kill_group` can reach nobody else. An error means that the id is not held.
fn has_ended(picture: &Child) -> io::Result<bool> {
    extern "C" {
        fn waitid(id_type: i32, id: u32, info: *mut u64, options: i32) -> i32;
    }
    const P_PID: i32 = 1;
    const WNOHANG: i32 = 1;
    const WEXITED: i32 = 4;
    const WNOWAIT: i32 = if cfg!(target_os = "linux") {
        0x0100_0000
    } else {
        0x20
    };
    // At least as large and as aligned as `siginfo_t` (128 bytes on Linux).
    let mut info = [0u64; 32];
    // SAFETY: `waitid` (libc, always linked by std on Unix) writes one `siginfo_t` to `info`.
    let failed = unsafe {
        waitid(
            P_PID,
            picture.id(),
            info.as_mut_ptr(),
            WEXITED | WNOHANG | WNOWAIT,
        )
    } != 0;
    if failed {
        return Err(io::Error::last_os_error());
    }
    // The info starts with the signal number: SIGCHLD, or still 0 if the picture runs.
    Ok(info[0] != 0)
}

/// Kills the picture and every program it started that is still in its group. Only for a picture
/// that has not been reaped: after that its id may be someone else's. That none is left is no
/// error; one that cannot be killed shows in `Picture::drop`.
fn kill_group(picture: &Child) {
    extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    // -1 would be every process of the user, and 0 our own group.
    let Some(id) = i32::try_from(picture.id()).ok().filter(|&id| id > 1) else {
        return;
    };
    // SAFETY: `kill` (libc, always linked by std on Unix) takes two numbers and touches no memory
    // of ours. The group is the picture's own: `Wish::start` makes it with `process_group(0)`.
    unsafe { kill(-id, SIGKILL) };
}

/// Keeps what a picture that starts later has to be told: the table, where each sequencer stands and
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
    use super::super::*;
    use super::*;
    use basedrop::{Collector, Owned};
    use kabl_core::{CableState, ModuleState, PatchLog, PatchState, PortRef, Vec2};
    use kabl_engine::compile::compile;
    use kabl_engine::graph::BLOCK;
    use kabl_engine::keyboard::KeyEvent;
    use kabl_engine::patch_engine::PatchEngine;
    use kabl_engine::runtime::{Feedback, ToAudio};
    use kabl_engine::timeline::Timeline;
    use kabl_standalone::RingBuffer as Samples;
    use kabl_telemetry::{Line, LineReader, Role, LINE_POINTS};
    use kabl_ui::{browser, record, UiState};
    use std::path::Path;
    use std::process::Stdio;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Once;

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

    /// How many lines have been logged that contain `text`, from the first call on.
    fn logged(text: &str) -> usize {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            log::set_logger(&LINES).unwrap();
            log::set_max_level(log::LevelFilter::Info);
        });
        let lines = LINES.0.lock().unwrap();
        lines.iter().filter(|l| l.contains(text)).count()
    }

    /// The picture that `KABL_AV` names.
    fn open(command: &str) -> (Picture, Producer<Record>) {
        let (mut picture, tx) = Picture::new();
        picture.attach(&Wish::new(Some(command.into()), None));
        (picture, tx)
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

    /// Writes a program. Another process does it: one that this process has open for writing while
    /// another test starts a process cannot be run (ETXTBSY).
    fn program(place: &str, script: &str) {
        let write = format!("printf %s \"$1\" > '{place}' && chmod +x '{place}'");
        let mut sh = Command::new("sh");
        sh.args(["-c", &write, "sh", script]);
        assert!(sh.status().unwrap().success());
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

    /// Fills the picture's input and the ring: the pump takes no more from the ring while it has
    /// records that the picture does not read.
    fn flood(tx: &mut Producer<Record>) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(200) {
            while tx.push(rec(Kind::Clock, 0, 0)).is_ok() {}
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!(tx.is_full());
    }

    /// A process id, never one that `kill` takes for a group (0, negative) or for init.
    fn one(pid: &str) -> i32 {
        let id = pid.parse().unwrap();
        assert!(id > 1, "{pid}");
        id
    }

    fn runs(pid: &str) -> bool {
        let mut kill = Command::new("kill");
        kill.args(["-0", &one(pid).to_string()])
            .stderr(Stdio::null());
        kill.status().unwrap().success()
    }

    /// Kills a picture that this test program has started and that still runs.
    fn crash(pid: &str) {
        let id = one(pid).to_string();
        let parent = Command::new("ps").args(["-o", "ppid=", "-p", &id]).output();
        let parent = String::from_utf8(parent.unwrap().stdout).unwrap();
        assert_eq!(parent.trim(), std::process::id().to_string(), "not ours");
        let mut kill = Command::new("kill");
        assert!(kill.args(["-9", &id]).status().unwrap().success());
    }

    fn wait(what: &str, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(10), "{what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// What stand-ins have written to a file: nothing before the first one has made it.
    fn written(path: &Path) -> String {
        match std::fs::read_to_string(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            text => text.unwrap(),
        }
    }

    /// The first line of a file that a stand-in writes.
    fn first_line(path: &Path) -> String {
        let mut text = String::new();
        wait("it never came", || {
            text = written(path);
            text.contains('\n')
        });
        text.lines().next().unwrap().into()
    }

    /// The app without a sound card, and the picture it opens.
    struct Stage {
        /// The engine's end of the ring; dropped first, since the app waits for that.
        records: Producer<Record>,
        app: App,
        ctx: egui::Context,
        dir: tempfile::TempDir,
    }

    /// A stand-in that notes its start and ends well once its input ends or `DIR/close` is there.
    const PICTURE: &str = "#!/bin/sh
        echo $$ >> STARTS
        exec 3<&0
        (cat <&3 > /dev/null; : > DIR/$$.end) &
        while [ ! -e DIR/close ] && [ ! -e DIR/$$.end ]; do sleep 0.01; done
        exit 0";

    impl Stage {
        /// With a sound-only piece. The stand-in `kabl-visual` lies beside the app, `other.sh` is
        /// another one for `KABL_AV`.
        fn new(kabl_av: impl Fn(&Path) -> Option<String>) -> Stage {
            let dir = tempfile::tempdir().unwrap();
            for name in ["kabl-visual", "other.sh"] {
                let place = dir.path().join(name).display().to_string();
                let script = PICTURE
                    .replace("STARTS", &format!("{place}.starts"))
                    .replace("DIR", &dir.path().display().to_string());
                program(&place, &script);
            }
            let own = Some(dir.path().join("kabl-visual"));
            let wish = Wish::new(kabl_av(dir.path()).map(OsString::from), own);
            let (audio, records) = host();
            let editor = PatchEditor::from_log(piece(false));
            let delivery = audio.offline_delivery(editor.state());
            let now = Instant::now();
            let app = App {
                compile_notice: CompileNotice::new(&delivery),
                core: Arc::new(Mutex::new(Core {
                    editor,
                    ui: UiState::default(),
                    delivery,
                    latency: None,
                    progress: None,
                    record_finish: None,
                    record_dir: String::new(),
                    record_last: None,
                    cc_cutoff: f64::NEG_INFINITY,
                    stale_cc: 0,
                })),
                latency_at: now,
                line: None,
                audio,
                wish,
                midi: Midi::new(RingBuffer::new(1).0).0,
                hits_file: None,
                hits_written: String::new(),
                stats_file: None,
                peaks: Arc::default(),
                meter_at: now,
                watchdog: (0, now),
                log: None,
                health: Health::new(),
                request: AudioRequest {
                    rate: None,
                    frames: None,
                    realtime: false,
                    device: None,
                    input: false,
                },
                outputs: Vec::new(),
                asio_fallback: None,
                asio_failed: None,
                output_scanned: now,
                phase: AudioPhase::Unavailable,
                retry: None,
                session: 1,
                pending_notes: None,
                pending_recorder: None,
                record_finish: None,
                record_last: None,
                control_stop: Arc::new(AtomicBool::new(false)),
                control_thread: None,
            };
            let mut stage = Stage {
                app,
                ctx: egui::Context::default(),
                records,
                dir,
            };
            stage.frame();
            stage
        }

        fn frame(&mut self) {
            self.ctx.begin_pass(egui::RawInput::default());
            let builder = egui::UiBuilder::new();
            let mut ui = egui::Ui::new(self.ctx.clone(), egui::Id::new("root"), builder);
            let mut frame = eframe::Frame::_new_kittest();
            eframe::App::ui(&mut self.app, &mut ui, &mut frame);
            let _ = self.ctx.end_pass();
        }

        /// From now on `kabl-visual` never reads and does not end with its input. It ends by itself
        /// long after `wait` has given up.
        fn freeze(&self) {
            let place = self.dir.path().join("kabl-visual").display().to_string();
            let script = format!("#!/bin/sh\necho $$ >> {place}.starts\nexec sleep 30");
            program(&place, &script);
        }

        fn edit(&mut self, edit: impl FnOnce(&mut PatchEditor)) {
            edit(&mut self.app.core.lock().unwrap().editor);
            self.frame();
        }

        fn load(&mut self, picture_side: bool) {
            {
                let core = &mut *self.app.core.lock().unwrap();
                browser::replace_patch(&mut core.editor, &mut core.ui, piece(picture_side));
            }
            self.frame();
        }

        /// Another audio device: the old engine goes, then its host, and a new one comes.
        fn reopen_audio(&mut self) {
            let (audio, records) = host();
            self.records = records;
            self.app.audio = audio;
            self.frame();
        }

        /// The ids of all pictures started so far from `name`.
        fn starts(&self, name: &str) -> Vec<String> {
            let path = self.dir.path().join(format!("{name}.starts"));
            let text = written(&path);
            text.lines().map(String::from).collect()
        }

        /// Waits until `n` pictures have been started: the last one runs and no other.
        fn runs(&mut self, n: usize) -> String {
            wait("no picture", || self.starts("kabl-visual").len() >= n);
            self.settle();
            let starts = self.starts("kabl-visual");
            assert_eq!(starts.len(), n, "started too often");
            let (last, before) = starts.split_last().unwrap();
            assert!(runs(last), "it does not run");
            assert!(!before.iter().any(|pid| runs(pid)), "two at once");
            last.clone()
        }

        /// Waits until no picture runs; `n` have been started so far.
        fn none(&mut self, n: usize) {
            wait("it still runs", || {
                let starts = self.starts("kabl-visual");
                !starts.iter().any(|pid| runs(pid))
            });
            self.settle();
            assert_eq!(self.starts("kabl-visual").len(), n);
        }

        /// Frames for long enough that a picture which should not start would have.
        fn settle(&mut self) {
            for _ in 0..10 {
                self.frame();
                std::thread::sleep(Duration::from_millis(30));
            }
        }
    }

    /// An offline host with a picture's end, as `AudioHost::start` makes one.
    fn host() -> (AudioHost, Producer<Record>) {
        let (picture, records) = Picture::new();
        let host = AudioHost {
            picture: Some(picture),
            ..AudioHost::offline(Collector::new(), String::new())
        };
        (host, records)
    }

    fn piece(picture_side: bool) -> PatchLog {
        let mut editor = PatchEditor::seed_from(&kabl_standalone::default_patch());
        planes::set_picture_side(&mut editor, picture_side);
        assert_eq!(planes::has_picture_side(editor.state()), picture_side);
        editor.log().clone()
    }

    #[test]
    fn the_picture_opens_and_closes_with_the_piece() {
        let mut stage = Stage::new(|_| None);
        stage.none(0);
        stage.load(true);
        let first = stage.runs(1);
        // Another piece with a picture side: the same picture goes on.
        stage.load(true);
        assert_eq!(stage.runs(1), first);
        stage.load(false);
        stage.none(1);
        stage.edit(|editor| planes::set_picture_side(editor, true));
        stage.runs(2);
        stage.edit(|editor| assert!(editor.undo()));
        stage.none(2);
        stage.edit(|editor| assert!(editor.redo()));
        stage.runs(3);
        // The picture comes back with the sound.
        stage.reopen_audio();
        stage.runs(4);
        stage.load(false);
        stage.none(4);
    }

    #[test]
    fn a_closed_picture_stays_closed_until_the_next_piece() {
        logged("");
        let mut stage = Stage::new(|_| None);
        stage.load(true);
        let pid = stage.runs(1);
        let close = stage.dir.path().join("close");
        std::fs::write(&close, "").unwrap();
        stage.none(1);
        std::fs::remove_file(&close).unwrap();
        assert_eq!(logged(&format!("was closed (pid={pid})")), 1);
        stage.edit(|editor| planes::set_picture_side(editor, false));
        stage.settle();
        stage.edit(|editor| assert!(editor.undo()));
        stage.none(1);
        stage.reopen_audio();
        stage.none(1);
        stage.load(false);
        stage.none(1);
        stage.load(true);
        stage.runs(2);
    }

    #[test]
    fn a_killed_picture_is_started_once_more_for_each_piece() {
        logged("");
        let mut stage = Stage::new(|_| None);
        stage.load(true);
        crash(&stage.runs(1));
        let second = stage.runs(2);
        crash(&second);
        stage.none(2);
        assert_eq!(logged(&format!("died again (pid={second},")), 1);
        stage.reopen_audio();
        stage.none(2);
        stage.load(true);
        crash(&stage.runs(3));
        stage.runs(4);
    }

    /// The picture reads nothing and the pump has more for it, and the piece still ends it.
    #[test]
    fn loading_a_sound_only_piece_ends_a_frozen_picture() {
        let mut stage = Stage::new(|_| None);
        stage.freeze();
        stage.load(true);
        stage.runs(1);
        flood(&mut stage.records);
        stage.load(false);
        stage.none(1);
        assert!(!stage.records.is_full(), "the pump is stuck");
    }

    /// The old picture has not ended yet when the side is there again: the next one waits for it,
    /// and the end of the old one does not count as a crash.
    #[test]
    fn the_picture_side_comes_back_before_the_old_picture_has_ended() {
        logged("");
        let mut stage = Stage::new(|_| None);
        stage.freeze();
        stage.load(true);
        let first = stage.runs(1);
        stage.edit(|editor| planes::set_picture_side(editor, false));
        std::thread::sleep(GRACE / 4);
        stage.edit(|editor| planes::set_picture_side(editor, true));
        assert!(runs(&first));
        stage.runs(2);
        assert_eq!(logged(&format!("(pid={first}")), 0);
    }

    #[test]
    fn kabl_av_wins() {
        let mut stage = Stage::new(|dir| Some(format!("sh {}/other.sh", dir.display())));
        wait("no picture", || stage.starts("other.sh").len() == 1);
        for side in [true, false] {
            stage.load(side);
            stage.none(0);
            let starts = stage.starts("other.sh");
            assert_eq!(starts.len(), 1);
            assert!(runs(&starts[0]));
        }
        // Set but empty.
        let mut stage = Stage::new(|_| Some(String::new()));
        stage.load(true);
        stage.none(0);
    }

    #[test]
    fn a_missing_program_gives_one_log_line() {
        logged("");
        let mut stage = Stage::new(|_| None);
        let program = stage.dir.path().join("kabl-visual");
        std::fs::remove_file(&program).unwrap();
        stage.load(true);
        let line = format!("cannot start the picture \"{}\"", program.display());
        wait("no line", || logged(&line) > 0);
        stage.edit(|editor| planes::set_picture_side(editor, false));
        stage.settle();
        stage.edit(|editor| assert!(editor.undo()));
        stage.settle();
        stage.reopen_audio();
        stage.settle();
        assert_eq!(logged(&program.display().to_string()), 1);
    }

    #[test]
    fn a_dying_picture_starts_exactly_twice() {
        logged("");
        let dir = tempfile::tempdir().unwrap();
        let command = stand_in(dir.path(), "echo $$ >> DIR/starts; exit 1");
        let (_picture, mut tx) = open(&command);
        let starts = || written(&dir.path().join("starts"));
        let off = || {
            let starts = starts();
            let again = |pid| logged(&format!("died again (pid={pid},"));
            starts.lines().map(again).sum::<usize>()
        };
        play(&mut tx, || off() == 1);
        // The engine lives on: that the picture stays off is not the end of the pump.
        let start = Instant::now();
        play(&mut tx, || start.elapsed() > Duration::from_millis(300));
        assert_eq!(starts().lines().count(), 2, "{}", starts());
        assert_eq!(off(), 1);
    }

    #[test]
    fn a_restarted_picture_gets_the_table_again() {
        let dir = tempfile::tempdir().unwrap();
        let script = "if [ -e DIR/first ]; then exec cat > DIR/second; fi
            head -c 160 > DIR/first; exit 1";
        let (picture, mut tx) = open(&stand_in(dir.path(), script));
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
            sounding: true,
            strikes: 0,
            loudness: 7,
            pitch: 0.0,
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
            echo $$ > DIR/first
            exec cat > /dev/null";
        let (_picture, mut to_picture) = open(&stand_in(dir.path(), script));
        let pid = first_line(&dir.path().join("first"));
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

        crash(&pid);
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
        let dir = tempfile::tempdir().unwrap();
        let script = "echo $$ > DIR/pid; exec sleep 20";
        let (picture, mut tx) = open(&stand_in(dir.path(), script));
        let pid = first_line(&dir.path().join("pid"));
        flood(&mut tx);
        assert!(runs(&pid));
        let host = AudioHost {
            picture: Some(picture),
            ..AudioHost::offline(Collector::new(), String::new())
        };
        drop(tx);
        let start = Instant::now();
        drop(host);
        let took = start.elapsed();
        assert!(took < Duration::from_secs(2), "{took:?}");
        assert!(!runs(&pid));
    }

    /// The picture starts a program that holds its input and never reads: first one that ends with
    /// the picture's group, then one that has left the group and is not waited for.
    #[test]
    fn closing_the_host_never_waits_for_a_grandchild() {
        for (start, in_group) in [("", true), ("setsid ", false)] {
            let dir = tempfile::tempdir().unwrap();
            // It ends by itself, but not before the checks below are over.
            let script = format!("{start}sh -c 'echo $PPID $$ > DIR/pid; exec sleep 10'\n:");
            let (picture, mut tx) = open(&stand_in(dir.path(), &script));
            let line = first_line(&dir.path().join("pid"));
            let pids: Vec<&str> = line.split(' ').collect();
            flood(&mut tx);
            assert!(pids.iter().all(|pid| runs(pid)));
            drop(tx);
            let start = Instant::now();
            drop(picture);
            let took = start.elapsed();
            assert!(took < LIMIT, "{took:?}, in the group: {in_group}");
            assert!(!runs(pids[0]));
            if in_group {
                // Whoever inherits it has to reap it first.
                while runs(pids[1]) {
                    assert!(start.elapsed() < Duration::from_secs(5), "left behind");
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }

    /// A picture that no kill ends cannot be made here, but a pump that goes on can: its engine is
    /// still there.
    #[test]
    fn closing_the_host_waits_for_the_limit_at_most() {
        let dir = tempfile::tempdir().unwrap();
        let (picture, tx) = open(&stand_in(
            dir.path(),
            "echo $$ > DIR/pid; exec cat > /dev/null",
        ));
        let pid = first_line(&dir.path().join("pid"));
        let start = Instant::now();
        drop(picture);
        let took = start.elapsed();
        assert!(took >= LIMIT && took < LIMIT * 2, "{took:?}");
        assert!(runs(&pid));
        drop(tx);
        wait("it still runs", || !runs(&pid));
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
