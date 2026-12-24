//! Captures of a drum kit's card on the real rack (`kabl_ui::show`), in both default looks.
//!
//! `xvfb-run -a -s "-screen 0 2400x820x24" cargo run --release -p kabl-tools --example kit_card_capture -- OUT_DIR`
//!
//! Files: `kit__<1|5|16>__<graphite|paper>__z<100|58>.png`, and at 100 % `kit__cables`,
//! `kit__stubs`, `kit__hidden`, `kit__levels`, `kit__empty` and `kit__loose` in both looks. The hits are made in a temporary
//! library, so no user file is read or written.
use eframe::egui;
use egui::{Pos2, Rect};
use image::{imageops, RgbaImage};
use kabl_core::sound_ref::{SoundRef, KIT_KIND, SLOT_KIND, SOUND_KIND};
use kabl_core::{Op, ParamTarget, PatchState, PortRef, Vec2};
use kabl_ui::rack::ROW_PITCH;
use kabl_ui::{show, CableView, PatchEditor, UiState};
use std::path::{Path, PathBuf};

const WINDOW: (f32, f32) = (2400.0, 820.0);
const KIT: u64 = 100;

/// Name, notes (note, pedal, open), level, pan, choke: the kit of the mockup
/// (docs/presets/organisation/kit-in-rack.svg), then more drums.
type Drum = (&'static str, [f32; 3], f32, f32, f32);
const DRUMS: [Drum; 16] = [
    ("Kick", [36.0, -1.0, -1.0], 0.0, 0.0, 0.0),
    ("Snare", [38.0, -1.0, -1.0], 0.0, -0.1, 0.0),
    ("Clap", [39.0, -1.0, -1.0], -9.0, 0.1, 0.0),
    ("Hat", [42.0, 44.0, 46.0], -11.0, 0.25, 1.0),
    ("Tom", [45.0, -1.0, -1.0], -6.0, -0.2, 0.0),
    ("Rim", [37.0, -1.0, -1.0], -4.5, 0.3, 0.0),
    ("Low Tom", [41.0, -1.0, -1.0], -6.0, -0.4, 0.0),
    ("Crash", [49.0, -1.0, -1.0], -12.5, 0.5, 0.0),
    ("Ride", [51.0, -1.0, -1.0], -14.0, 0.35, 0.0),
    ("Cowbell", [56.0, -1.0, -1.0], -18.0, 0.2, 0.0),
    ("Shaker", [70.0, -1.0, -1.0], -16.0, -0.5, 0.0),
    ("Conga High", [62.0, -1.0, -1.0], -8.0, -0.3, 2.0),
    ("Conga Low", [64.0, -1.0, -1.0], -8.0, -0.3, 2.0),
    ("Clave", [75.0, -1.0, -1.0], -10.0, 0.6, 0.0),
    ("Reverse Cymbal Long", [57.0, -1.0, -1.0], -9.0, 0.0, 0.0),
    ("Zap", [80.0, -1.0, -1.0], -3.0, -1.0, 0.0),
];

fn jack(id: u64, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

fn add(p: &mut PatchState, id: u64, kind: &str, x: f32) {
    p.apply(&Op::AddModule {
        id,
        kind: kind.into(),
        pos: Vec2 { x, y: 0.0 },
    });
}

fn connect(p: &mut PatchState, from: PortRef, to: PortRef) {
    let id = p.cables.keys().last().map_or(1, |id| id + 1);
    p.apply(&Op::Connect { id, from, to });
}

fn set(p: &mut PatchState, id: u64, param: &str, value: f32) {
    p.apply(&Op::SetParam {
        target: ParamTarget::Module {
            id,
            param: param.into(),
        },
        value,
    });
}

fn refer(p: &mut PatchState, id: u64, preset: &str, name: &str) {
    p.apply(&Op::SetSound {
        id,
        value: Some(SoundRef {
            preset: preset.into(),
            hash: String::new(),
            name: name.into(),
        }),
    });
}

/// `KIT` with the slots 1 to `n`.
fn kit(n: usize) -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, KIT, KIT_KIND, 0.0);
    for (i, &(name, notes, level, pan, choke)) in DRUMS[..n].iter().enumerate() {
        let id = i as u64 + 1;
        add(&mut p, id, SLOT_KIND, 0.0);
        refer(&mut p, id, "user:hit", name);
        connect(&mut p, jack(id, "out"), jack(KIT, "slots"));
        let values = [
            ("note", notes[0]),
            ("pedal_note", notes[1]),
            ("open_note", notes[2]),
            ("level_db", level),
            ("pan", pan),
            ("choke", choke),
        ];
        for (param, value) in values {
            set(&mut p, id, param, value);
        }
    }
    p
}

/// A clock into the kick, which rests as a stub, a MIDI Note into the clap, an LFO into the
/// hat's `open`, and a tap from the snare.
fn cables() -> PatchState {
    let mut p = kit(5);
    set(&mut p, 1, "mute", 1.0);
    set(&mut p, 2, "solo", 1.0);
    set(&mut p, 5, "transpose", 3.0);
    add(&mut p, 201, "clock", -600.0);
    add(&mut p, 205, "midi.note", -400.0);
    add(&mut p, 202, "lfo", -200.0);
    add(&mut p, 203, "reverb", 700.0);
    add(&mut p, 204, "out", 1000.0);
    connect(&mut p, jack(201, "gate"), jack(1, "gate"));
    connect(&mut p, jack(205, "gate"), jack(3, "gate"));
    connect(&mut p, jack(202, "out"), jack(4, "open"));
    connect(&mut p, jack(2, "out"), jack(203, "in"));
    connect(&mut p, jack(KIT, "out"), jack(204, "in"));
    p
}

/// Clocks, whose cables rest as stubs: one in the rack row below into the kick, one just left of
/// the kit into the snare and the hat's `open`.
fn stubs() -> PatchState {
    let mut p = kit(5);
    add(&mut p, 201, "clock", -600.0);
    add(&mut p, 202, "clock", -210.0);
    p.apply(&Op::MoveModule {
        id: 201,
        pos: Vec2 {
            // The clock beside the kit moves it this far.
            x: 150.0,
            y: ROW_PITCH,
        },
    });
    connect(&mut p, jack(201, "gate"), jack(1, "gate"));
    connect(&mut p, jack(202, "gate"), jack(2, "gate"));
    connect(&mut p, jack(202, "gate"), jack(4, "open"));
    p
}

/// Cables on neighbouring jacks: for the badges of the Hidden cable view.
fn hidden() -> PatchState {
    let mut p = kit(8);
    add(&mut p, 201, "clock", -2.0);
    add(&mut p, 202, "lfo", -1.0);
    add(&mut p, 203, "mixer", 1300.0);
    add(&mut p, 204, "out", 1600.0);
    for id in 1..=8 {
        connect(&mut p, jack(201, "gate"), jack(id, "gate"));
        connect(&mut p, jack(202, "out"), jack(id, "velocity"));
    }
    for id in 1..=4 {
        connect(&mut p, jack(id, "out"), jack(203, &format!("in{id}")));
    }
    connect(&mut p, jack(201, "gate"), jack(4, "open"));
    connect(&mut p, jack(202, "out"), jack(4, "accent"));
    connect(&mut p, jack(2, "out"), jack(204, "in"));
    p
}

fn empty() -> PatchState {
    let mut p = kit(5);
    p.apply(&Op::SetSound { id: 2, value: None });
    refer(&mut p, 3, "user:gone", "Clap");
    p
}

/// A slot without a kit beside a part.
fn loose() -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, 1, SLOT_KIND, 0.0);
    refer(&mut p, 1, "user:hit", "Kick");
    add(&mut p, 2, SOUND_KIND, 300.0);
    refer(&mut p, 2, "factory:presets/afterglow", "Afterglow");
    p
}

struct Job {
    name: String,
    patch: PatchState,
    dark: bool,
    zoom: f32,
    /// The kit whose "Vel / Accent" jacks show.
    levels: bool,
    view: CableView,
}

struct App {
    jobs: Vec<Job>,
    i: usize,
    f: u32,
    dir: PathBuf,
    editor: PatchEditor,
    ui: UiState,
}

impl eframe::App for App {
    /// No pointer, so nothing is hovered.
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        raw.events
            .retain(|e| !matches!(e, egui::Event::PointerMoved(_)));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = shot {
            let cards = self
                .ui
                .hits
                .iter()
                .filter(|(k, _)| k.starts_with("module:"));
            let r = cards
                .fold(Rect::NOTHING, |all, (_, r)| all.union(*r))
                .expand(8.0);
            let [w, h] = img.size;
            let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            let full = RgbaImage::from_raw(w as u32, h as u32, raw).unwrap();
            let (x, y) = (r.min.x.max(0.0) as u32, r.min.y.max(0.0) as u32);
            let size = (
                (r.width() as u32).min(w as u32 - x),
                (r.height() as u32).min(h as u32 - y),
            );
            let name = format!("{}.png", self.jobs[self.i].name);
            imageops::crop_imm(&full, x, y, size.0, size.1)
                .to_image()
                .save(self.dir.join(&name))
                .unwrap();
            println!("wrote {name} {size:?}");
            self.i += 1;
            self.f = 0;
        }
        let Some(j) = self.jobs.get(self.i) else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        };
        if self.f == 0 {
            self.editor = PatchEditor::seed_from(&j.patch);
            self.ui.dark = j.dark;
            self.ui.cable_view = j.view;
        }
        self.ui.zoom = j.zoom;
        // The first frame of a new document closes them.
        self.ui.kit_levels = j.levels.then_some(KIT).into_iter().collect();
        let left = j
            .patch
            .modules
            .values()
            .map(|m| m.pos.x)
            .fold(0.0, f32::min);
        self.ui.pan = egui::vec2(12.0 - left * j.zoom, 12.0);
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, WINDOW.into())),
        );
        show(&mut self.editor, &mut self.ui, &mut root);
        self.f += 1;
        if self.f == 20 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        ctx.request_repaint();
    }
}

/// Makes `root` the user library, with the one hit every slot plays.
fn library(root: &Path) {
    let mut hit = PatchState::new();
    for (id, kind) in [(1, "drum.pad"), (2, "drum.kick"), (3, "out")] {
        add(&mut hit, id, kind, 0.0);
    }
    connect(&mut hit, jack(1, "gate"), jack(2, "gate"));
    connect(&mut hit, jack(1, "velocity"), jack(2, "velocity"));
    connect(&mut hit, jack(2, "out"), jack(3, "in"));
    let sounds = root.join("sounds");
    std::fs::create_dir_all(&sounds).unwrap();
    let hit = PatchEditor::seed_from(&hit);
    kabl_core::format::save_kabl(&sounds.join("hit.kabl"), hit.log()).unwrap();
    std::env::set_var("KABL_USER_DIR", root);
}

fn main() {
    let dir = std::env::args().nth(1).expect("OUT_DIR");
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let user = tempfile::tempdir().unwrap();
    library(user.path());

    let mut jobs = Vec::new();
    for (dark, look) in [(true, "graphite"), (false, "paper")] {
        for n in [1, 5, 16] {
            for zoom in [1.0, 0.58] {
                jobs.push(Job {
                    name: format!("kit__{n}__{look}__z{}", (zoom * 100.0_f32).round()),
                    patch: kit(n),
                    dark,
                    zoom,
                    levels: false,
                    view: CableView::All,
                });
            }
        }
        for (name, patch) in [
            ("cables", cables()),
            ("stubs", stubs()),
            ("hidden", hidden()),
            ("levels", kit(5)),
            ("empty", empty()),
            ("loose", loose()),
        ] {
            jobs.push(Job {
                name: format!("kit__{name}__{look}__z100"),
                patch,
                dark,
                zoom: 1.0,
                levels: name == "levels",
                view: if name == "hidden" {
                    CableView::Hidden
                } else {
                    CableView::All
                },
            });
        }
    }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([WINDOW.0, WINDOW.1])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "kit card capture",
        opts,
        Box::new(move |cc| {
            cc.egui_ctx.set_pixels_per_point(1.0);
            let mut ui = UiState::default();
            ui.browser_open = false;
            ui.drawer_open = false;
            ui.theme = "kabl.line_solid".into();
            Ok(Box::new(App {
                jobs,
                i: 0,
                f: 0,
                dir,
                editor: PatchEditor::seed_from(&Default::default()),
                ui,
            }))
        }),
    )
    .unwrap();
}
