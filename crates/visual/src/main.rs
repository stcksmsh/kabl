//! `kabl-visual`: draws what the audio engine plays. It reads telemetry records from stdin, a
//! file or a synthetic player and shows them with one of its looks, in a window or without one.

mod gpu;
mod lines;
mod scene;
mod source;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use wgpu::{
    CurrentSurfaceTexture, Instance, PresentMode, Surface, SurfaceConfiguration, TextureFormat,
};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::monitor::MonitorHandle;
use winit::window::{Fullscreen, Window, WindowId};

use gpu::{Device, Gpu, Look};
#[cfg(unix)]
use kabl_telemetry::monotonic_ns;
use scene::Scene;
use source::{next_record, spawn, synthetic, Bytes, Paced};

const USAGE: &str = "usage: kabl-visual [--look lines|lattice|rings] [--synthetic | --replay FILE]
    [--list-displays] [--display N] [--fullscreen] [--headless] [--size WxH]
    [--secs N] [--metrics FILE] [--crash-after SECS]
Records come from stdin unless --synthetic or --replay is given. Without --look the picture shows
the lines of the Shape voices, or the lattice for a piece without a Shape.";

/// The records use a clock that only Unix has; elsewhere `main` ends before anything asks for it.
#[cfg(not(unix))]
fn monotonic_ns() -> u64 {
    0
}

const HEADLESS_SIZE: (u32, u32) = (1920, 1200);
const HEADLESS_PERIOD: Duration = Duration::from_nanos(1_000_000_000 / 60);

enum Input {
    Stdin,
    Synthetic,
    Replay(PathBuf),
}

struct Args {
    look: Option<Look>,
    input: Input,
    list_displays: bool,
    display: Option<usize>,
    fullscreen: bool,
    headless: bool,
    size: Option<(u32, u32)>,
    secs: Option<f64>,
    metrics: Option<PathBuf>,
    crash_after: Option<f64>,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut out = Args {
        look: None,
        input: Input::Stdin,
        list_displays: false,
        display: None,
        fullscreen: false,
        headless: false,
        size: None,
        secs: None,
        metrics: None,
        crash_after: None,
    };
    fn number<T: FromStr>(flag: &str, text: String) -> Result<Option<T>, String> {
        let value = text
            .parse()
            .map_err(|_| format!("{flag}: bad number {text}"))?;
        Ok(Some(value))
    }
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--look" => {
                out.look = Some(match value()?.as_str() {
                    "lines" => Look::Lines,
                    "lattice" => Look::Lattice,
                    "rings" => Look::Rings,
                    other => return Err(format!("no look named {other}")),
                })
            }
            "--synthetic" => out.input = Input::Synthetic,
            "--replay" => out.input = Input::Replay(value()?.into()),
            "--list-displays" => out.list_displays = true,
            "--display" => out.display = number(&flag, value()?)?,
            "--fullscreen" => out.fullscreen = true,
            "--headless" => out.headless = true,
            "--size" => {
                let text = value()?;
                let size = text.split_once('x').and_then(|(w, h)| {
                    let side = |s: &str| s.parse().ok().filter(|n| (1..=8192).contains(n));
                    Some((side(w)?, side(h)?))
                });
                out.size = Some(size.ok_or(format!("--size: bad size {text}"))?);
            }
            "--secs" => out.secs = number(&flag, value()?)?,
            "--metrics" => out.metrics = Some(value()?.into()),
            "--crash-after" => out.crash_after = number(&flag, value()?)?,
            _ => return Err(format!("unknown argument {flag}")),
        }
    }
    Ok(out)
}

/// The last step of `Times`, 10 s: a writer of broken events can claim any delay, and each step
/// in use takes memory.
const LAST_STEP: u32 = 200_000;

/// Milliseconds counted in steps of 0.05, so that a long run costs no memory and no sorting.
/// Times over 10 s count as 10 s, except in `max`.
#[derive(Default)]
struct Times {
    counts: BTreeMap<u32, u64>,
    samples: u64,
    max: f64,
}

impl Times {
    fn add(&mut self, ms: f64) {
        // Below 0: the frame was done before the time the event is meant for.
        let step = ((ms / 0.05) as u32).min(LAST_STEP);
        *self.counts.entry(step).or_default() += 1;
        self.max = if self.samples == 0 {
            ms
        } else {
            self.max.max(ms)
        };
        self.samples += 1;
    }

    fn percentile(&self, part: f64) -> f64 {
        let mut left = (self.samples as f64 * part).ceil() as u64;
        for (step, count) in &self.counts {
            if left <= *count {
                return *step as f64 * 0.05;
            }
            left -= count;
        }
        0.0
    }

    fn line(&self) -> String {
        format!(
            "p50 {:.2} ms, p99 {:.2} ms, max {:.2} ms, {} samples",
            self.percentile(0.5),
            self.percentile(0.99),
            self.max,
            self.samples
        )
    }
}

/// The file for the numbers of a run. The disk can take long, so a thread writes it during the run.
struct Metrics {
    /// Taken for the last report, so that no older one is written after it.
    path: Arc<Mutex<Option<PathBuf>>>,
    reports: SyncSender<String>,
}

impl Metrics {
    fn new(path: PathBuf) -> Metrics {
        let path = Arc::new(Mutex::new(Some(path)));
        let (reports, queue) = sync_channel(1);
        let open = path.clone();
        std::thread::spawn(move || {
            for report in queue {
                if let Some(path) = &*open.lock().unwrap() {
                    write_report(path, report);
                }
            }
        });
        Metrics { path, reports }
    }

    /// While the disk is busy, reports are left out.
    fn update(&self, report: String) {
        let _ = self.reports.try_send(report);
    }

    fn finish(&self, report: String) -> bool {
        let path = self.path.lock().unwrap().take();
        path.is_none_or(|path| write_report(&path, report))
    }
}

fn write_report(path: &Path, report: String) -> bool {
    let result = std::fs::write(path, report);
    if let Err(e) = &result {
        eprintln!("kabl-visual: {}: {e}", path.display());
    }
    result.is_ok()
}

/// The numbers of a run. They live apart from the scene because wgpu reports a lost GPU from
/// inside a drawing call, which borrows the scene.
struct Stats {
    adapter: String,
    /// Refresh period of the display in seconds.
    period: f64,
    events: u64,
    drops: u64,
    unknown: u64,
    latency: Times,
    /// From the engine's callback that made a line to the first finished frame with it.
    line_latency: Times,
    interval: Times,
    missed: u64,
    metrics: Option<Metrics>,
}

/// One run: takes the input, keeps the scene and measures. The window and the headless loop
/// both call `frame`, draw, then `drawn`.
struct Player {
    scene: Scene,
    input: Receiver<io::Result<Bytes>>,
    input_ended: bool,
    /// Nothing could be drawn since the last finished frame.
    hidden: bool,
    stats: Arc<Mutex<Stats>>,
    start: Instant,
    last: Option<Instant>,
    /// Seconds from the frame before to this one.
    dt: Option<f64>,
    written: Instant,
    secs: Option<f64>,
    crash_after: Option<f64>,
}

impl Player {
    fn new(
        args: &Args,
        input: Receiver<io::Result<Bytes>>,
        adapter: String,
        period: f64,
    ) -> Player {
        let now = Instant::now();
        Player {
            scene: Scene::new(),
            input,
            input_ended: false,
            hidden: false,
            stats: Arc::new(Mutex::new(Stats {
                adapter,
                period,
                events: 0,
                drops: 0,
                unknown: 0,
                latency: Times::default(),
                line_latency: Times::default(),
                interval: Times::default(),
                missed: 0,
                metrics: args.metrics.clone().map(Metrics::new),
            })),
            start: now,
            last: None,
            dt: None,
            written: now,
            secs: args.secs,
            crash_after: args.crash_after,
        }
    }

    /// Moves the scene to now with the records that have arrived. `false` when the run is over.
    fn frame(&mut self) -> Result<bool, String> {
        let now = Instant::now();
        let elapsed = (now - self.start).as_secs_f64();
        if self.crash_after.is_some_and(|s| elapsed >= s) {
            panic!("--crash-after");
        }
        if self.input_ended || self.secs.is_some_and(|s| elapsed >= s) {
            return Ok(false);
        }
        let last = self.last.replace(now);
        self.dt = last.map(|last| (now - last).as_secs_f64());
        if let Some(dt) = self.dt {
            self.scene.advance(dt.min(0.1) as f32);
        }
        // Bounded, and cheap for every record, so that a flood cannot hold up the frame.
        let mut result = Ok(true);
        for _ in 0..1 << 16 {
            match self.input.try_recv() {
                Ok(Ok(bytes)) => self.scene.apply(&bytes),
                Ok(Err(e)) => {
                    result = Err(format!("cannot read the records: {e}"));
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.input_ended = true;
                    break;
                }
            }
        }
        self.scene.lines.arrange(self.dt.unwrap_or(0.0) as f32);
        let mut stats = self.stats.lock().unwrap();
        (stats.events, stats.drops) = (self.scene.events, self.scene.drops);
        stats.unknown = self.scene.unknown;
        // Here and not in `drawn`, so that the file stays fresh while nothing can be drawn.
        if self.written.elapsed() >= Duration::from_secs(1) {
            self.written = Instant::now();
            if let Some(metrics) = &stats.metrics {
                metrics.update(stats.report());
            }
        }
        result
    }

    /// The frame could not be drawn. Its events get no latency and it gets no interval: how long
    /// they waited says nothing about this program.
    fn not_drawn(&mut self) {
        self.hidden = true;
        self.scene.undrawn.clear();
        self.scene.lines.take_undrawn().for_each(drop);
    }

    /// The GPU has finished the frame.
    fn drawn(&mut self) {
        let mut stats = self.stats.lock().unwrap();
        // The first frame after a hidden time also holds events that came during it, and its
        // interval is that time.
        if std::mem::take(&mut self.hidden) {
            self.scene.undrawn.clear();
            self.scene.lines.take_undrawn().for_each(drop);
        } else if let Some(dt) = self.dt {
            stats.interval.add(dt * 1e3);
            stats.missed += (dt > 1.5 * stats.period) as u64;
        }
        let now = monotonic_ns() as f64;
        for event in self.scene.undrawn.drain(..) {
            stats.latency.add((now - event) / 1e6);
        }
        for made in self.scene.lines.take_undrawn() {
            stats.line_latency.add((now - made) / 1e6);
        }
    }

    /// From now on a lost GPU ends the program with the numbers so far.
    fn report_lost(&self, gpu: &Gpu) {
        let stats = self.stats.clone();
        gpu.on_lost(move |message| stats.lock().unwrap().finish(Err(message)));
    }

    fn finish(&self, end: Result<(), String>) -> u8 {
        self.stats.lock().unwrap().finish(end)
    }
}

impl Stats {
    fn report(&self) -> String {
        let mut out = String::new();
        let mut line = |name: &str, value: String| {
            writeln!(out, "{name}: {value}").expect("a String takes everything")
        };
        line("adapter", self.adapter.clone());
        line("events", self.events.to_string());
        line("drops reported", self.drops.to_string());
        line("unknown records", self.unknown.to_string());
        line("event to GPU done", self.latency.line());
        line("line to GPU done", self.line_latency.line());
        line("frame interval", self.interval.line());
        line(
            "missed frames",
            format!("{} (over 1.5 x {:.2} ms)", self.missed, self.period * 1e3),
        );
        out
    }

    /// Reports how the run went; `end` is why it is over. Returns the exit code.
    fn finish(&self, end: Result<(), String>) -> u8 {
        print!("{}", self.report());
        let metrics = self.metrics.as_ref();
        let written = metrics.is_none_or(|m| m.finish(self.report()));
        match end {
            Ok(()) => !written as u8,
            Err(e) => fail(&e),
        }
    }
}

fn headless(mut player: Player, mut draw: impl FnMut(&Scene)) -> u8 {
    let mut next = Instant::now();
    let end = loop {
        match player.frame() {
            Ok(true) => {}
            Ok(false) => break Ok(()),
            Err(e) => break Err(e),
        }
        draw(&player.scene);
        player.drawn();
        next = (next + HEADLESS_PERIOD).max(Instant::now());
        std::thread::sleep(next - Instant::now());
    };
    player.finish(end)
}

fn open_input(input: &Input) -> Result<Receiver<io::Result<Bytes>>, String> {
    Ok(match input {
        Input::Stdin => spawn(io::stdin()),
        Input::Synthetic => spawn(Paced::new(synthetic().map(Ok))),
        Input::Replay(path) => {
            let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut file = io::BufReader::new(file);
            spawn(Paced::new(std::iter::from_fn(move || {
                next_record(&mut file).transpose()
            })))
        }
    })
}

fn create_surface(instance: &Instance, window: &Arc<Window>) -> Result<Surface<'static>, String> {
    instance
        .create_surface(window.clone())
        .map_err(|e| format!("cannot draw to the window with Vulkan: {e}"))
}

struct View {
    window: Arc<Window>,
    instance: Instance,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    gpu: Gpu,
    player: Player,
}

/// The window. `code` is the exit code once the event loop has ended.
struct App {
    args: Args,
    view: Option<View>,
    code: u8,
}

impl App {
    fn open(
        &self,
        event_loop: &ActiveEventLoop,
        monitor: Option<MonitorHandle>,
    ) -> Result<View, String> {
        let mut attributes = Window::default_attributes()
            .with_title("kabl")
            .with_inner_size(PhysicalSize::<u32>::from(
                self.args.size.unwrap_or((1280, 800)),
            ));
        if self.args.fullscreen {
            attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(monitor.clone())));
        } else if let Some(m) = &monitor {
            attributes = attributes.with_position(m.position());
        }
        let window = event_loop
            .create_window(attributes)
            .map_err(|e| format!("cannot open a window: {e}"))?;
        let window = Arc::new(window);
        window.set_cursor_visible(!self.args.fullscreen);
        let instance = gpu::instance();
        let surface = create_surface(&instance, &window)?;
        let device = Device::open(&instance, Some(&surface))?;

        let size = window.inner_size();
        let size = (size.width.max(1), size.height.max(1));
        // The shaders apply the gamma themselves, so the format must not do it again.
        let formats = surface.get_capabilities(&device.adapter).formats;
        let format = [TextureFormat::Bgra8Unorm, TextureFormat::Rgba8Unorm]
            .into_iter()
            .find(|f| formats.contains(f))
            .ok_or("the display offers no 8-bit linear format")?;
        let mut config = surface
            .get_default_config(&device.adapter, size.0, size.1)
            .ok_or("the adapter cannot draw to this window")?;
        config.format = format;
        config.present_mode = PresentMode::Fifo;
        config.desired_maximum_frame_latency = 1;
        surface.configure(&device.device, &config);

        let refresh = window
            .current_monitor()
            .or(monitor)
            .and_then(|m| m.refresh_rate_millihertz())
            .filter(|&mhz| mhz > 0)
            .unwrap_or(60_000);
        let gpu = Gpu::new(device, self.args.look, format, size);
        let input = open_input(&self.args.input)?;
        let period = 1000.0 / refresh as f64;
        let player = Player::new(&self.args, input, gpu.adapter_name(), period);
        player.report_lost(&gpu);
        window.request_redraw();
        Ok(View {
            window,
            instance,
            surface,
            config,
            gpu,
            player,
        })
    }
}

impl View {
    fn configure(&self) {
        self.surface.configure(self.gpu.device(), &self.config);
    }

    /// `false` when the run is over.
    fn redraw(&mut self) -> Result<bool, String> {
        // This waits for the display, so the input is taken after it, as fresh as can be.
        let texture = self.surface.get_current_texture();
        if !self.player.frame()? {
            return Ok(false);
        }
        match texture {
            CurrentSurfaceTexture::Success(t) | CurrentSurfaceTexture::Suboptimal(t) => {
                let view = t.texture.create_view(&Default::default());
                self.gpu.draw(&self.player.scene, &view);
                t.present();
                self.gpu.finish();
                self.player.drawn();
            }
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Validation => {
                // A lost device also ends up here, and this call notices it.
                self.gpu.finish();
                self.player.not_drawn();
                self.configure();
            }
            CurrentSurfaceTexture::Lost => {
                self.player.not_drawn();
                self.surface = create_surface(&self.instance, &self.window)?;
                self.configure();
            }
            // Nobody sees the window: look again a frame later.
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => {
                self.player.not_drawn();
                std::thread::sleep(HEADLESS_PERIOD);
            }
        }
        self.window.request_redraw();
        Ok(true)
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.view.is_some() {
            return;
        }
        let monitors: Vec<_> = event_loop.available_monitors().collect();
        let print_displays = || {
            for (n, m) in monitors.iter().enumerate() {
                let (size, at) = (m.size(), m.position());
                println!(
                    "{n}: {} {}x{} at {},{}",
                    m.name().unwrap_or_default(),
                    size.width,
                    size.height,
                    at.x,
                    at.y
                );
            }
        };
        if self.args.list_displays {
            print_displays();
            return event_loop.exit();
        }
        let monitor = self.args.display.map(|n| monitors.get(n).cloned());
        if let Some(None) = monitor {
            eprintln!("kabl-visual: no such display; the displays are");
            print_displays();
            self.code = 2;
            return event_loop.exit();
        }
        match self.open(event_loop, monitor.flatten()) {
            Ok(view) => self.view = Some(view),
            Err(e) => {
                self.code = fail(&e);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(view) = &mut self.view else {
            return;
        };
        let running = match event {
            WindowEvent::RedrawRequested => view.redraw(),
            WindowEvent::CloseRequested => Ok(false),
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                (view.config.width, view.config.height) = (size.width, size.height);
                view.configure();
                view.gpu.resize((size.width, size.height));
                Ok(true)
            }
            _ => Ok(true),
        };
        let end = match running {
            Ok(true) => return,
            Ok(false) => Ok(()),
            Err(e) => Err(e),
        };
        self.code = view.player.finish(end);
        self.view = None;
        event_loop.exit();
    }
}

fn fail(message: &str) -> u8 {
    eprintln!("kabl-visual: {message}");
    1
}

fn run_headless(args: &Args) -> Result<u8, String> {
    let device = Device::open(&gpu::instance(), None)?;
    let size = args.size.unwrap_or(HEADLESS_SIZE);
    let mut gpu = Gpu::new(device, args.look, TextureFormat::Rgba8Unorm, size);
    let target = gpu.offscreen().create_view(&Default::default());
    let input = open_input(&args.input)?;
    let player = Player::new(
        args,
        input,
        gpu.adapter_name(),
        HEADLESS_PERIOD.as_secs_f64(),
    );
    player.report_lost(&gpu);
    Ok(headless(player, |scene| {
        gpu.draw(scene, &target);
        gpu.finish();
    }))
}

fn run_window(args: Args) -> Result<u8, String> {
    let event_loop = EventLoop::new().map_err(|e| format!("cannot reach a display: {e}"))?;
    let mut app = App {
        args,
        view: None,
        code: 0,
    };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    Ok(app.code)
}

fn main() -> ExitCode {
    if cfg!(not(unix)) {
        return ExitCode::from(fail("this program runs on Linux only"));
    }
    let args = match parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("kabl-visual: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = if args.headless && !args.list_displays {
        run_headless(&args)
    } else {
        run_window(args)
    };
    ExitCode::from(result.unwrap_or_else(|e| fail(&e)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kabl_telemetry::{Kind, Record, Role};
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    /// Set in the child that `ends_with_its_input` starts.
    const CHILD: &str = "KABL_VISUAL_TEST_CHILD";

    /// The test runs itself again as a child that plays its stdin with the real reader and
    /// loop, only without a GPU.
    #[test]
    fn ends_with_its_input() {
        if std::env::var_os(CHILD).is_some() {
            let args = parse(std::iter::empty()).unwrap();
            let input = open_input(&args.input).unwrap();
            let player = Player::new(&args, input, "none".into(), 1.0 / 60.0);
            std::process::exit(headless(player, |_| {}).into());
        }
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::ends_with_its_input", "--nocapture"])
            .env(CHILD, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let drops = Record {
            pos: 0,
            data: 41,
            value: 0.0,
            aux: 0.0,
            source: 0,
            index: 0,
            kind: Kind::Drops,
            role: Role::None,
            voice: 0,
            held: 0,
        };
        let mut unknown = drops.to_bytes();
        unknown[28] = 99;
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(&drops.to_bytes()).unwrap();
        stdin.write_all(&unknown).unwrap();
        stdin.write_all(&unknown[..20]).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(child.try_wait().unwrap().is_none(), "ended with open input");
        drop(stdin);

        let closed = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if closed.elapsed() > Duration::from_secs(10) {
                child.kill().unwrap();
                panic!("still running 10 s after its input closed");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{text}");
        assert!(
            text.contains("drops reported: 41\nunknown records: 1\n"),
            "{text}"
        );
    }

    fn player(input: Receiver<io::Result<Bytes>>) -> Player {
        let args = parse(std::iter::empty()).unwrap();
        Player::new(&args, input, "none".into(), 1.0 / 60.0)
    }

    fn step(kind: Kind, source: u16, index: u16) -> Bytes {
        let rec = Record {
            pos: 0,
            data: monotonic_ns(),
            value: 48000.0,
            aux: 0.0,
            source,
            index,
            kind,
            role: Role::Step,
            voice: 0,
            held: 1,
        };
        rec.to_bytes()
    }

    #[test]
    fn hidden_events_have_no_latency() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut p = player(rx);
        let send = |bytes| tx.send(Ok(bytes)).unwrap();
        send(step(Kind::Table, 0, 1));
        send(step(Kind::Source, 0, 0));
        send(step(Kind::Clock, 0, 0));
        for _ in 0..3 {
            send(step(Kind::GateOn, 0, 0));
            assert!(p.frame().unwrap());
            p.not_drawn();
            assert!(p.scene.undrawn.is_empty());
        }
        let counts = |p: &Player| {
            let s = p.stats.lock().unwrap();
            (s.events, s.latency.samples, s.interval.samples)
        };
        // This one may have come while the window was still hidden.
        send(step(Kind::GateOn, 0, 0));
        assert!(p.frame().unwrap());
        p.drawn();
        assert_eq!(counts(&p), (4, 0, 0));
        send(step(Kind::GateOn, 0, 0));
        assert!(p.frame().unwrap());
        p.drawn();
        assert_eq!(counts(&p), (5, 1, 1));
    }

    #[test]
    fn lines_have_their_own_latency() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut p = player(rx);
        let line = kabl_telemetry::Line {
            pos: 64,
            source: 0,
            voice: 0,
            held: true,
            resting: false,
            sounding: true,
            strikes: 0,
            loudness: 7,
            pitch: 0.0,
            points: [0.0; kabl_telemetry::LINE_POINTS],
        };
        let mut shape = Record::from_bytes(&step(Kind::Source, 0, 0)).unwrap();
        shape.role = Role::Line;
        let clock = step(Kind::Clock, 0, 0);
        for bytes in [step(Kind::Table, 0, 1), shape.to_bytes(), clock] {
            tx.send(Ok(bytes)).unwrap();
        }
        for frame in 0..3 {
            // Both lines wait for the first two frames, which show only the newer one.
            for r in line.records().chain(line.records()) {
                if frame < 2 {
                    tx.send(Ok(r.to_bytes())).unwrap();
                }
            }
            assert!(p.frame().unwrap());
            if frame == 0 {
                p.not_drawn();
                p.hidden = false;
            } else {
                p.drawn();
            }
        }
        let stats = p.stats.lock().unwrap();
        assert_eq!((stats.line_latency.samples, stats.latency.samples), (1, 0));
    }

    #[test]
    fn sizes() {
        let size = |text: &str| {
            let args = ["--size", text].map(String::from);
            parse(args.into_iter()).map(|a| a.size)
        };
        assert_eq!(size("3840x2160").unwrap(), Some((3840, 2160)));
        for bad in ["", "1920", "0x100", "100x-1", "9000x100", "1x2x3"] {
            assert!(size(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn metrics_stay_fresh_while_hidden() {
        let file = std::env::temp_dir().join(format!("kabl-visual-{}", std::process::id()));
        let (_tx, rx) = std::sync::mpsc::channel();
        let mut p = player(rx);
        p.stats.lock().unwrap().metrics = Some(Metrics::new(file.clone()));
        p.written -= Duration::from_secs(2);
        assert!(p.frame().unwrap());
        p.not_drawn();
        let start = Instant::now();
        let mut text = String::new();
        while !text.contains("missed frames: 0") {
            assert!(start.elapsed() < Duration::from_secs(10), "{text}");
            std::thread::sleep(Duration::from_millis(1));
            text = match std::fs::read_to_string(&file) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                read => read.unwrap(),
            };
        }

        // The last report stays.
        assert_eq!(p.finish(Ok(())), 0);
        std::fs::write(&file, "last").unwrap();
        p.written -= Duration::from_secs(2);
        p.frame().unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "last");
        std::fs::remove_file(&file).unwrap();
    }

    /// A pipe that nobody reads stands for a disk that never answers.
    #[cfg(unix)]
    #[test]
    fn a_slow_disk_does_not_hold_up_the_frame() {
        let name = format!("kabl-visual-pipe-{}", std::process::id());
        let file = std::env::temp_dir().join(name);
        let made = std::process::Command::new("mkfifo").arg(&file).status();
        assert!(made.unwrap().success());
        let (_tx, rx) = std::sync::mpsc::channel();
        let mut p = player(rx);
        p.stats.lock().unwrap().metrics = Some(Metrics::new(file.clone()));
        let (done, frames) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for _ in 0..5 {
                p.written -= Duration::from_secs(2);
                p.frame().unwrap();
                p.drawn();
            }
            done.send(()).unwrap();
        });
        let result = frames.recv_timeout(Duration::from_secs(10));
        std::fs::remove_file(&file).unwrap();
        result.expect("the frames wait for the file");
    }

    /// Tables that claim every slot, each with a source in the last one.
    #[test]
    fn flood_of_tables_does_not_hold_up_the_frame() {
        let (tx, rx) = std::sync::mpsc::channel();
        for n in 0..1 << 16 {
            let kind = [Kind::Table, Kind::Source][n % 2];
            tx.send(Ok(step(kind, u16::MAX - 1, u16::MAX))).unwrap();
        }
        let mut p = player(rx);
        let start = Instant::now();
        assert!(p.frame().unwrap());
        let took = start.elapsed();
        assert!(matches!(p.input.try_recv(), Err(TryRecvError::Empty)));
        // Milliseconds; it was seconds when each table allocated its slots.
        assert!(took < Duration::from_secs(1), "{took:?}");
    }

    /// A directory opens but cannot be read.
    #[test]
    fn read_error_ends_the_run_with_a_message() {
        let input = open_input(&Input::Replay(env!("CARGO_MANIFEST_DIR").into())).unwrap();
        let mut p = player(input);
        let start = Instant::now();
        let error = loop {
            match p.frame() {
                Ok(running) => assert!(running, "a clean end"),
                Err(e) => break e,
            }
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(1));
        };
        assert!(error.starts_with("cannot read the records: "), "{error}");
        assert_eq!(p.finish(Err(error)), 1);
    }

    #[test]
    fn events_before_a_read_error_count() {
        let (tx, rx) = std::sync::mpsc::channel();
        for bytes in [
            step(Kind::Table, 0, 1),
            step(Kind::Source, 0, 0),
            step(Kind::Clock, 0, 0),
            step(Kind::GateOn, 0, 0),
            step(Kind::GateOn, 0, 0),
        ] {
            tx.send(Ok(bytes)).unwrap();
        }
        tx.send(Err(io::ErrorKind::Other.into())).unwrap();
        let mut p = player(rx);
        assert!(p.frame().is_err());
        assert_eq!(p.stats.lock().unwrap().events, 2);
    }

    #[test]
    fn percentiles_and_maximum() {
        let mut t = Times::default();
        assert_eq!(t.percentile(0.5), 0.0);
        for ms in 1..=100 {
            t.add(ms as f64 + 0.01);
        }
        assert!((t.percentile(0.5) - 50.0).abs() < 0.06);
        assert!((t.percentile(0.99) - 99.0).abs() < 0.06);
        assert_eq!((t.max, t.samples), (100.01, 100));
    }

    #[test]
    fn broken_events_cannot_fill_the_memory() {
        let mut t = Times::default();
        for step in 0..1_000_000 {
            t.add(step as f64 * 0.05);
        }
        assert!(t.counts.len() <= 200_001, "{} steps", t.counts.len());
        assert_eq!(t.percentile(1.0), 10_000.0);
        assert_eq!((t.max, t.samples), (999_999.0 * 0.05, 1_000_000));
    }
}
