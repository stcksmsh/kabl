//! `kabl-visual`: draws what the audio engine plays. It reads telemetry records from stdin, a
//! file or a synthetic player and shows them with one of two looks, in a window or without one.

mod gpu;
// Public because it is a copy of the record contract, which will be another crate's public API.
pub mod record;
mod scene;
mod source;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs::File;
use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use wgpu::{CurrentSurfaceTexture, PresentMode, Surface, SurfaceConfiguration, TextureFormat};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::monitor::MonitorHandle;
use winit::window::{Fullscreen, Window, WindowId};

use gpu::{Device, Gpu, Look};
use record::monotonic_ns;
use scene::Scene;
use source::{next_record, spawn, synthetic, Bytes, Paced};

const USAGE: &str = "usage: kabl-visual [--look lattice|rings] [--synthetic | --replay FILE]
    [--list-displays] [--display N] [--fullscreen] [--headless]
    [--secs N] [--metrics FILE] [--crash-after SECS]
Records come from stdin unless --synthetic or --replay is given.";

const HEADLESS_SIZE: (u32, u32) = (1920, 1200);
const HEADLESS_PERIOD: Duration = Duration::from_nanos(1_000_000_000 / 60);

enum Input {
    Stdin,
    Synthetic,
    Replay(PathBuf),
}

struct Args {
    look: Look,
    input: Input,
    list_displays: bool,
    display: Option<usize>,
    fullscreen: bool,
    headless: bool,
    secs: Option<f64>,
    metrics: Option<PathBuf>,
    crash_after: Option<f64>,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut out = Args {
        look: Look::Lattice,
        input: Input::Stdin,
        list_displays: false,
        display: None,
        fullscreen: false,
        headless: false,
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
                out.look = match value()?.as_str() {
                    "lattice" => Look::Lattice,
                    "rings" => Look::Rings,
                    other => return Err(format!("no look named {other}")),
                }
            }
            "--synthetic" => out.input = Input::Synthetic,
            "--replay" => out.input = Input::Replay(value()?.into()),
            "--list-displays" => out.list_displays = true,
            "--display" => out.display = number(&flag, value()?)?,
            "--fullscreen" => out.fullscreen = true,
            "--headless" => out.headless = true,
            "--secs" => out.secs = number(&flag, value()?)?,
            "--metrics" => out.metrics = Some(value()?.into()),
            "--crash-after" => out.crash_after = number(&flag, value()?)?,
            _ => return Err(format!("unknown argument {flag}")),
        }
    }
    Ok(out)
}

/// Milliseconds counted in steps of 0.05, so that a long run costs no memory and no sorting.
#[derive(Default)]
struct Times {
    counts: BTreeMap<u32, u64>,
    samples: u64,
    max: f64,
}

impl Times {
    fn add(&mut self, ms: f64) {
        // Below 0: the frame was done before the time the event is meant for.
        *self.counts.entry((ms / 0.05) as u32).or_default() += 1;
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

/// One run: takes the input, keeps the scene and measures. The window and the headless loop
/// both call `frame`, draw, then `drawn`.
struct Player {
    scene: Scene,
    input: Receiver<Bytes>,
    input_ended: bool,
    adapter: String,
    /// Refresh period of the display in seconds.
    period: f64,
    latency: Times,
    interval: Times,
    missed: u64,
    start: Instant,
    last: Option<Instant>,
    written: Instant,
    secs: Option<f64>,
    metrics: Option<PathBuf>,
    crash_after: Option<f64>,
}

impl Player {
    fn new(args: &Args, input: Receiver<Bytes>, adapter: String, period: f64) -> Player {
        let now = Instant::now();
        Player {
            scene: Scene::new(),
            input,
            input_ended: false,
            adapter,
            period,
            latency: Times::default(),
            interval: Times::default(),
            missed: 0,
            start: now,
            last: None,
            written: now,
            secs: args.secs,
            metrics: args.metrics.clone(),
            crash_after: args.crash_after,
        }
    }

    /// Moves the scene to now with the records that have arrived. `false` when the run is over.
    fn frame(&mut self) -> bool {
        let now = Instant::now();
        let elapsed = (now - self.start).as_secs_f64();
        if self.crash_after.is_some_and(|s| elapsed >= s) {
            panic!("--crash-after");
        }
        if self.input_ended || self.secs.is_some_and(|s| elapsed >= s) {
            return false;
        }
        if let Some(last) = self.last.replace(now) {
            let dt = (now - last).as_secs_f64();
            self.interval.add(dt * 1e3);
            self.missed += (dt > 1.5 * self.period) as u64;
            self.scene.advance(dt.min(0.1) as f32);
        }
        // Bounded, so that a flood of records cannot hold up the frame.
        for _ in 0..1 << 16 {
            match self.input.try_recv() {
                Ok(bytes) => self.scene.apply(&bytes),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.input_ended = true;
                    break;
                }
            }
        }
        true
    }

    /// The GPU has finished the frame.
    fn drawn(&mut self) {
        let now = monotonic_ns() as f64;
        for event in self.scene.undrawn.drain(..) {
            self.latency.add((now - event) / 1e6);
        }
        if self.written.elapsed() >= Duration::from_secs(1) {
            self.written = Instant::now();
            self.write_metrics();
        }
    }

    fn report(&self) -> String {
        let mut out = String::new();
        let mut line = |name: &str, value: String| {
            writeln!(out, "{name}: {value}").expect("a String takes everything")
        };
        line("adapter", self.adapter.clone());
        line("events", self.scene.events.to_string());
        line("drops reported", self.scene.drops.to_string());
        line("unknown records", self.scene.unknown.to_string());
        line("event to GPU done", self.latency.line());
        line("frame interval", self.interval.line());
        line(
            "missed frames",
            format!("{} (over 1.5 x {:.2} ms)", self.missed, self.period * 1e3),
        );
        out
    }

    fn write_metrics(&self) -> bool {
        let Some(path) = &self.metrics else {
            return true;
        };
        let result = std::fs::write(path, self.report());
        if let Err(e) = &result {
            eprintln!("kabl-visual: {}: {e}", path.display());
        }
        result.is_ok()
    }

    fn finish(&self) -> u8 {
        print!("{}", self.report());
        !self.write_metrics() as u8
    }
}

fn headless(mut player: Player, mut draw: impl FnMut(&Scene)) -> u8 {
    let mut next = Instant::now();
    while player.frame() {
        draw(&player.scene);
        player.drawn();
        next = (next + HEADLESS_PERIOD).max(Instant::now());
        std::thread::sleep(next - Instant::now());
    }
    player.finish()
}

fn open_input(input: &Input) -> Result<Receiver<Bytes>, String> {
    Ok(match input {
        Input::Stdin => spawn(std::io::stdin()),
        Input::Synthetic => spawn(Paced::new(synthetic())),
        Input::Replay(path) => {
            let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut file = std::io::BufReader::new(file);
            spawn(Paced::new(std::iter::from_fn(move || {
                next_record(&mut file)
            })))
        }
    })
}

struct View {
    window: Arc<Window>,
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
            .with_inner_size(PhysicalSize::new(1280, 800));
        if self.args.fullscreen {
            attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(monitor.clone())));
        } else if let Some(m) = &monitor {
            attributes = attributes.with_position(m.position());
        }
        let window = event_loop
            .create_window(attributes)
            .map_err(|e| format!("cannot open a window: {e}"))?;
        let window = Arc::new(window);
        let instance = gpu::instance();
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| format!("cannot draw to the window with Vulkan: {e}"))?;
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
        window.request_redraw();
        Ok(View {
            window,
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
    fn redraw(&mut self) -> bool {
        // This waits for the display, so the input is taken after it, as fresh as can be.
        let texture = self.surface.get_current_texture();
        if !self.player.frame() {
            return false;
        }
        match texture {
            CurrentSurfaceTexture::Success(t) | CurrentSurfaceTexture::Suboptimal(t) => {
                let view = t.texture.create_view(&Default::default());
                self.gpu.draw(&self.player.scene, &view);
                t.present();
                self.gpu.finish();
                self.player.drawn();
            }
            CurrentSurfaceTexture::Outdated
            | CurrentSurfaceTexture::Lost
            | CurrentSurfaceTexture::Validation => {
                self.configure();
            }
            // Nobody sees the window: look again a frame later.
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => {
                std::thread::sleep(HEADLESS_PERIOD);
            }
        }
        self.window.request_redraw();
        true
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
            WindowEvent::CloseRequested => false,
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                (view.config.width, view.config.height) = (size.width, size.height);
                view.configure();
                view.gpu.resize((size.width, size.height));
                true
            }
            _ => true,
        };
        if !running {
            self.code = view.player.finish();
            self.view = None;
            event_loop.exit();
        }
    }
}

fn fail(message: &str) -> u8 {
    eprintln!("kabl-visual: {message}");
    1
}

fn run_headless(args: &Args) -> Result<u8, String> {
    let device = Device::open(&gpu::instance(), None)?;
    let mut gpu = Gpu::new(device, args.look, TextureFormat::Rgba8Unorm, HEADLESS_SIZE);
    let target = gpu.offscreen().create_view(&Default::default());
    let input = open_input(&args.input)?;
    let player = Player::new(
        args,
        input,
        gpu.adapter_name(),
        HEADLESS_PERIOD.as_secs_f64(),
    );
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
    use crate::record::{Kind, Record, Role};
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
}
