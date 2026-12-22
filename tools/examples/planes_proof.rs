//! Throwaway prototype of the "two planes" space: sound and picture as two parallel planes joined
//! by pillars and through-wires. Dummy modules, no sound, no real picture: it exists so that the
//! views can be tried by hand and compared.
//!
//! Interactive: `cargo run -p kabl-tools --example planes_proof`
//! Captures: `xvfb-run -a -s "-screen 0 1440x900x24" cargo run -p kabl-tools --example planes_proof -- --capture DIR`
use eframe::egui;
use egui::{
    pos2, vec2, Align2, Color32, CursorIcon, Event, FontFamily, FontId, Key, Painter,
    PointerButton, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
};
use std::path::PathBuf;
use Plane::{Picture, Sound};

const BAR: f32 = 40.0;
const FOOT: f32 = 32.0;
const DIVIDER: f32 = 26.0;
/// A rack panel's height and the distance between two rack rows.
const PH: f32 = 363.0;
const PITCH: f32 = 406.0;
const ROW0: f32 = 69.0;
/// Every eyelet stands on the rail this far below the top of its sound module.
const EYELET: f32 = PH + 21.0;
const CAP: f32 = 29.0;
const FLIP: f64 = 0.4;
const GLANCE: f64 = 0.10;
/// Pointer travel, in pixels, that turns a click into a drag.
const SLOP: f32 = 4.0;
/// Below this scale a title bar cannot hold its name: plates name the modules, and wire tags go.
const FAR: f32 = 0.4;

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
const RACK: Color32 = rgb(0x0C0D0E);
const RAIL: Color32 = rgb(0x1B1C1F);
const PANEL: Color32 = rgb(0x111213);
const SURF: Color32 = rgb(0x1A1B1E);
const INSET: Color32 = rgb(0x0B0C0D);
const LINE: Color32 = rgb(0x45484E);
const TX: Color32 = rgb(0xECEAE6);
const TX2: Color32 = rgb(0xA29F99);
const STEEL: Color32 = rgb(0xB9BEC7);
const CAP_INK: Color32 = rgb(0x17181B);
const AMBER: Color32 = rgb(0xF59E3B);
const PINK: Color32 = rgb(0xF472B0);
const SEQ: Color32 = rgb(0x7CC0EA);
const OSC: Color32 = rgb(0xF0876A);
const FLT: Color32 = rgb(0x8FCFB0);
const MOD: Color32 = rgb(0xABA2F5);
const OUT: Color32 = rgb(0xE5C76B);

/// Socket kinds are letters: `a` sound, `l` level, `h` hit, `n` note, `p` picture.
fn kind_color(k: char) -> Color32 {
    match k {
        'a' => AMBER,
        'l' => rgb(0x38C6B2),
        'h' => rgb(0xA68BFA),
        'n' => rgb(0x5BA8F7),
        _ => PINK,
    }
}

fn kind_name(k: char) -> &'static str {
    match k {
        'a' => "sound",
        'l' => "level",
        'h' => "hit",
        'n' => "note",
        _ => "picture",
    }
}

fn sans() -> FontFamily {
    FontFamily::Name("kabl-sans-medium".into())
}
fn cond() -> FontFamily {
    FontFamily::Name("kabl-cond-semibold".into())
}
fn mono() -> FontFamily {
    FontFamily::Name("kabl-mono-medium".into())
}

fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

// ---------------------------------------------------------------- the patch

#[derive(Clone, Copy, PartialEq, Debug)]
enum Plane {
    Sound,
    Picture,
}

impl Plane {
    fn other(self) -> Plane {
        match self {
            Sound => Picture,
            Picture => Sound,
        }
    }
    fn color(self) -> Color32 {
        match self {
            Sound => AMBER,
            Picture => PINK,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Sound => "SOUND",
            Picture => "PICTURE",
        }
    }
}

/// Module index, socket index.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Sock(usize, usize);

struct Socket {
    name: &'static str,
    kind: char,
    out: bool,
    plane: Plane,
    off: Vec2,
}

struct Knob {
    name: &'static str,
    v: f32,
    off: Vec2,
    r: f32,
    /// Width of a slider bar; 0 is a round knob.
    bar: f32,
    /// `None` is a pillar's core: the same knob on both planes.
    plane: Option<Plane>,
}

impl Knob {
    fn bar_rect(&self) -> Rect {
        Rect::from_min_size(
            (self.off + vec2(13.0, -11.0)).to_pos2(),
            vec2(self.bar, 22.0),
        )
    }
}

struct Module {
    name: &'static str,
    hue: Color32,
    /// `None` is a pillar.
    home: Option<Plane>,
    pos: Pos2,
    size: Vec2,
    socks: Vec<Socket>,
    knobs: Vec<Knob>,
}

/// `"Pitch:n,Gate:h"` as (name, kind) pairs.
fn ports(spec: &'static str) -> Vec<(&'static str, char)> {
    spec.split(',')
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (n, k) = s.split_once(':').expect("name:kind");
            (n, k.chars().next().unwrap())
        })
        .collect()
}

impl Module {
    fn new(name: &'static str, hue: Color32, home: Option<Plane>, pos: Pos2, size: Vec2) -> Module {
        Module {
            name,
            hue,
            home,
            pos,
            size,
            socks: Vec::new(),
            knobs: Vec::new(),
        }
    }
    fn on(&self, p: Plane) -> bool {
        self.home.is_none_or(|h| h == p)
    }
    fn rect(&self) -> Rect {
        Rect::from_min_size(self.pos, self.size)
    }
    fn socket(&mut self, plane: Plane, out: bool, (name, kind): (&'static str, char), off: Vec2) {
        self.socks.push(Socket {
            name,
            kind,
            out,
            plane,
            off,
        });
    }
    /// Round knobs in a grid from `(x, y)` to the right edge.
    fn grid(&mut self, spec: &'static str, plane: Option<Plane>, x: f32, y: f32, r: f32) {
        let names: Vec<_> = spec.split(',').filter(|s| !s.is_empty()).collect();
        let room = self.size.x - x - 6.0;
        // At most two rows: a third would stand under the strip that names a pillar's side.
        let cols = ((room / 50.0) as usize).clamp(names.len().div_ceil(2), names.len().max(1));
        for (i, name) in names.into_iter().enumerate() {
            let cell = room / cols as f32;
            self.knobs.push(Knob {
                name,
                v: 0.2 + ((i * 37 + name.len() * 13) % 70) as f32 / 100.0,
                off: vec2(
                    x + cell * ((i % cols) as f32 + 0.5),
                    y + 70.0 * (i / cols) as f32,
                ),
                r,
                bar: 0.0,
                plane,
            });
        }
    }
    /// Jacks from the left edge (inputs) or the right edge (outputs).
    fn jacks(&mut self, spec: &'static str, out: bool, y: f32, step: f32) {
        let p = ports(spec);
        let n = p.len();
        let step = step.min((self.size.x - 12.0) / n.max(1) as f32);
        for (i, s) in p.into_iter().enumerate() {
            let x = 6.0 + step * (i as f32 + 0.5);
            let x = if out {
                self.size.x - 6.0 - step * ((n - i) as f32 - 0.5)
            } else {
                x
            };
            self.socket(Sound, out, s, vec2(x, y));
        }
    }
    /// Picture rows: a socket on the left edge with its slider, or an output on the right edge.
    fn rows(&mut self, spec: &'static str, out: bool, y: f32, bar: f32) {
        for (i, s) in ports(spec).into_iter().enumerate() {
            let off = vec2(if out { self.size.x } else { 0.0 }, y + 27.0 * i as f32);
            self.socket(Picture, out, s, off);
            if !out && s.1 == 'l' {
                self.knobs.push(Knob {
                    name: s.0,
                    v: 0.15 + ((i * 31 + s.0.len() * 17) % 70) as f32 / 100.0,
                    off,
                    r: 0.0,
                    bar,
                    plane: Some(Picture),
                });
            }
        }
    }
}

fn row_y(row: usize) -> f32 {
    ROW0 + PITCH * row as f32
}

fn rack(
    (name, hue): (&'static str, Color32),
    (x, row, w): (f32, usize, f32),
    knobs: &'static str,
    ins: &'static str,
    outs: &'static str,
) -> Module {
    let mut m = Module::new(name, hue, Some(Sound), pos2(x, row_y(row)), vec2(w, PH));
    m.grid(knobs, Some(Sound), 6.0, 164.0, 17.0);
    m.jacks(ins, false, 296.0, 48.0);
    m.jacks(outs, true, 342.0, 48.0);
    m
}

fn node(
    (name, hue): (&'static str, Color32),
    (x, y, w): (f32, f32, f32),
    outs: &'static str,
    ins: &'static str,
) -> Module {
    let image = w * 9.0 / 16.0;
    let (n_out, n) = (ports(outs).len(), ports(outs).len() + ports(ins).len());
    let size = vec2(w, 40.0 + image + 27.0 * n as f32);
    let mut m = Module::new(name, hue, Some(Picture), pos2(x, y), size);
    m.rows(outs, true, 50.0 + image, 0.0);
    m.rows(ins, false, 50.0 + image + 27.0 * n_out as f32, w - 25.0);
    m
}

/// A pillar: core knobs, then the sound side's knobs and jacks, then the picture side's rows.
fn pillar(
    (name, hue): (&'static str, Color32),
    (x, row, w): (f32, usize, f32),
    (core, side): (&'static str, &'static str),
    (ins, outs): (&'static str, &'static str),
    (pic_ins, pic_outs): (&'static str, &'static str),
) -> Module {
    let mut m = Module::new(name, hue, None, pos2(x, row_y(row)), vec2(w, PH));
    let left = if w >= 240.0 { 150.0 } else { 6.0 };
    m.grid(core, None, left, 76.0, 16.0);
    m.grid(side, Some(Sound), left, 250.0, 14.0);
    let step = (w - 12.0) / (ports(ins).len() + ports(outs).len()) as f32;
    m.jacks(ins, false, 330.0, step.min(48.0));
    m.jacks(outs, true, 330.0, step.min(48.0));
    m.rows(pic_ins, false, 232.0, w * 0.54);
    m.rows(pic_outs, true, 232.0, 0.0);
    m
}

struct Patch {
    title: &'static str,
    mods: Vec<Module>,
    /// Output, input.
    wires: Vec<(Sock, Sock)>,
    extent: Rect,
}

impl Patch {
    fn new(
        title: &'static str,
        size: Vec2,
        mut mods: Vec<Module>,
        wires: &[(&str, &str)],
    ) -> Patch {
        // Pillars are drawn last, so they are never under a plain module.
        mods.sort_by_key(|m| m.home.is_none());
        let mut p = Patch {
            title,
            mods,
            wires: Vec::new(),
            extent: Rect::from_min_size(pos2(0.0, 48.0), size),
        };
        p.wires = wires.iter().map(|(a, b)| (p.find(a), p.find(b))).collect();
        p
    }
    /// `"MODULE/Socket"` on the sound plane, `"MODULE~Socket"` on the picture plane.
    fn find(&self, id: &str) -> Sock {
        let plane = if id.contains('~') { Picture } else { Sound };
        let (m, s) = id.split_once(['/', '~']).expect("module and socket");
        let mi = self.mods.iter().position(|x| x.name == m).expect(id);
        let hit = |x: &Socket| x.name == s && x.plane == plane;
        Sock(mi, self.mods[mi].socks.iter().position(hit).expect(id))
    }
    fn sock(&self, k: Sock) -> &Socket {
        &self.mods[k.0].socks[k.1]
    }
    fn label(&self, k: Sock) -> String {
        format!("{} {}", self.mods[k.0].name, self.sock(k).name)
    }
    fn crosses(&self, (a, b): (Sock, Sock)) -> bool {
        self.sock(a).plane != self.sock(b).plane
    }
    /// The two sockets as (output, input) when a wire may join them.
    fn fits(&self, a: Sock, b: Sock) -> Option<(Sock, Sock)> {
        let (x, y) = (self.sock(a), self.sock(b));
        let ok = x.kind == y.kind && x.out != y.out && a.0 != b.0;
        ok.then_some(if x.out { (a, b) } else { (b, a) })
    }
    fn all_socks(&self) -> impl Iterator<Item = Sock> + '_ {
        let each = |(m, x): (usize, &Module)| (0..x.socks.len()).map(move |s| Sock(m, s));
        self.mods.iter().enumerate().flat_map(each)
    }
}

fn small() -> Patch {
    let mods = vec![
        pillar(
            ("MACROS", OUT),
            (15.0, 0, 152.0),
            ("Bloom,Dust,Heat,Drift", ""),
            ("", "Bloom:l,Dust:l,Heat:l"),
            ("", "Bloom:l,Dust:l,Heat:l"),
        ),
        rack(
            ("ADSR ENVELOPE", MOD),
            (167.0, 0, 240.0),
            "Attack,Decay,Sustain,Release",
            "Gate:h",
            "Out:l",
        ),
        pillar(
            ("SHAPE", AMBER),
            (435.0, 0, 272.0),
            ("Tension,Damping,Force,Corners", "Tune,Level"),
            ("Pitch:n,Pluck:h,Push:l", "Out:a"),
            ("Push:l,Push at:l,Size:l,Width:l,Hue:l", "Picture:p"),
        ),
        rack(
            ("SEQUENCER", SEQ),
            (16.0, 1, 450.0),
            "1,2,3,4,5,6,7,8",
            "Clock:h,Reset:h",
            "Step:h,Gate:h,Pitch:n,Vel:l",
        ),
        rack(
            ("VA OSCILLATOR", OSC),
            (466.0, 1, 210.0),
            "Freq,Fine,Width",
            "Pitch:n,Sync:h",
            "Out:a",
        ),
        rack(
            ("MIXER", OUT),
            (676.0, 1, 120.0),
            "Osc,Shape",
            "In 1:a,In 2:a",
            "Out:a",
        ),
        rack(
            ("SVF FILTER", FLT),
            (796.0, 1, 210.0),
            "Cutoff,Reso",
            "In:a,Cut CV:l,Res CV:l",
            "LP:a,BP:a,HP:a",
        ),
        rack(
            ("VCA", OUT),
            (1006.0, 1, 149.0),
            "Gain",
            "In:a,CV:l",
            "Out:a",
        ),
        pillar(
            ("OUTPUT", PINK),
            (1155.0, 1, 272.0),
            ("Fade,Trim", "Level"),
            ("In:a", ""),
            ("Picture:p,Dim:l", ""),
        ),
        node(
            ("Field", rgb(0x2F8F9D)),
            (208.0, 106.0, 180.0),
            "Picture:p,Light:l",
            "Scale:l,Brightness:l,Drift:l",
        ),
        node(
            ("Ring", PINK),
            (208.0, 494.0, 180.0),
            "Picture:p",
            "Spawn:h,Size:l,Width:l",
        ),
        node(
            ("Composite", rgb(0xC98A4B)),
            (772.0, 226.0, 160.0),
            "Picture:p",
            "A:p,B:p,C:p,Mix:l",
        ),
        node(
            ("Feedback", rgb(0x9A6BD8)),
            (966.0, 160.0, 160.0),
            "Picture:p,Light:l",
            "In:p,Amount:l,Zoom:l",
        ),
    ];
    Patch::new(
        "Slow Bloom",
        vec2(1440.0, 828.0),
        mods,
        &[
            ("MACROS/Bloom", "SVF FILTER/Cut CV"),
            ("ADSR ENVELOPE/Out", "VCA/CV"),
            ("SEQUENCER/Gate", "ADSR ENVELOPE/Gate"),
            ("SEQUENCER/Gate", "SHAPE/Pluck"),
            ("SEQUENCER/Pitch", "SHAPE/Pitch"),
            ("SEQUENCER/Pitch", "VA OSCILLATOR/Pitch"),
            ("VA OSCILLATOR/Out", "MIXER/In 1"),
            ("SHAPE/Out", "MIXER/In 2"),
            ("MIXER/Out", "SVF FILTER/In"),
            ("SVF FILTER/LP", "VCA/In"),
            ("VCA/Out", "OUTPUT/In"),
            ("SHAPE~Picture", "Composite~A"),
            ("Field~Picture", "Composite~B"),
            ("Ring~Picture", "Composite~C"),
            ("Composite~Picture", "Feedback~In"),
            ("Feedback~Picture", "OUTPUT~Picture"),
            ("MACROS~Bloom", "Field~Scale"),
            ("Field~Light", "SHAPE~Push"),
            ("ADSR ENVELOPE/Out", "Field~Brightness"),
            ("SEQUENCER/Step", "Ring~Spawn"),
            ("Feedback~Light", "SVF FILTER/Res CV"),
        ],
    )
}

fn stress() -> Patch {
    let steps = "1,2,3,4,5,6,7,8";
    let seq_out = "Step:h,Gate:h,Pitch:n,Vel:l";
    let osc = |name, x| {
        let (k, i) = ("Freq,Fine,Width", "Pitch:n,Sync:h,PWM:l");
        rack((name, OSC), (x, 1, 210.0), k, i, "Out:a")
    };
    let lfo = |name, x| rack((name, MOD), (x, 0, 120.0), "Rate,Depth", "Sync:h", "Out:l");
    let filter = |name, x| {
        let i = "In:a,Cut CV:l,Res CV:l";
        rack(
            (name, FLT),
            (x, 1, 210.0),
            "Cutoff,Reso,Drive",
            i,
            "LP:a,BP:a,HP:a",
        )
    };
    let adsr = |name, x| {
        let k = "Attack,Decay,Sustain,Release";
        rack((name, MOD), (x, 2, 240.0), k, "Gate:h", "Out:l")
    };
    let vca = |name, x| rack((name, OUT), (x, 2, 120.0), "Gain", "In:a,CV:l", "Out:a");
    let drum = |name, x| {
        rack(
            (name, OSC),
            (x, 2, 150.0),
            "Tune,Decay",
            "Hit:h",
            "Out:a,Hit:h",
        )
    };
    let fx = |name, x, w| rack((name, FLT), (x, 3, w), "Time,Mix", "In:a,CV:l", "Out:a");
    let mix = |name, at, k, i| rack((name, OUT), at, k, i, "Out:a");
    let small_pillar = |name, hue, at| {
        pillar(
            (name, hue),
            at,
            ("Amount,Size,Speed", "Tune"),
            ("Pitch:n,Hit:h", "Out:a"),
            ("Push:l,Hue:l,Size:l", "Picture:p"),
        )
    };
    let pic = |name, hue, x, y, ins| node((name, hue), (x, y, 180.0), "Picture:p,Light:l", ins);
    let mods = vec![
        pillar(
            ("MACROS", OUT),
            (16.0, 0, 152.0),
            ("Bloom,Dust,Heat,Drift", ""),
            ("", "Bloom:l,Dust:l,Heat:l"),
            ("", "Bloom:l,Dust:l,Heat:l"),
        ),
        rack(("CLOCK", SEQ), (168.0, 0, 100.0), "Rate", "", "Beat:h"),
        rack(
            ("SEQ A", SEQ),
            (268.0, 0, 450.0),
            steps,
            "Clock:h,Reset:h",
            seq_out,
        ),
        rack(
            ("SEQ B", SEQ),
            (718.0, 0, 450.0),
            steps,
            "Clock:h,Reset:h",
            seq_out,
        ),
        pillar(
            ("SCANNER", rgb(0x2F8F9D)),
            (1168.0, 0, 240.0),
            ("Line,Angle", "Tune"),
            ("Pitch:n,Line:l", "Out:a"),
            ("In:p,Line:l,Angle:l", "Picture:p,Light:l"),
        ),
        rack(
            ("DRUM GRID", SEQ),
            (1408.0, 0, 450.0),
            steps,
            "Clock:h,Reset:h",
            "Kick:h,Snare:h,Hat:h,Clap:h",
        ),
        lfo("LFO 1", 1858.0),
        lfo("LFO 2", 1978.0),
        lfo("LFO 3", 2098.0),
        pillar(
            ("COLLIDE", rgb(0x9A6BD8)),
            (2560.0, 0, 240.0),
            ("Gravity,Bounce", "Level"),
            ("Throw:h,Pitch:n", "Hit:h,Note:n"),
            ("Wind:l,Wind at:l,Dot size:l", "Picture:p,Crowd:l"),
        ),
        osc("OSC BASS", 16.0),
        osc("OSC LEAD", 226.0),
        osc("OSC PAD", 436.0),
        pillar(
            ("SHAPE", AMBER),
            (646.0, 1, 272.0),
            ("Tension,Damping,Force,Corners", "Tune,Level"),
            ("Pitch:n,Pluck:h,Push:l", "Out:a"),
            ("Push:l,Push at:l,Size:l,Width:l,Hue:l", "Picture:p"),
        ),
        osc("WAVETABLE", 918.0),
        mix("MIX A", (1128.0, 1, 150.0), "1,2,3,4", "1:a,2:a,3:a,4:a"),
        small_pillar("STRING", OSC, (1278.0, 1, 210.0)),
        filter("SVF A", 1488.0),
        filter("SVF B", 1698.0),
        filter("LADDER", 1908.0),
        small_pillar("GRAINS", FLT, (2338.0, 1, 210.0)),
        drum("KICK", 16.0),
        drum("SNARE", 166.0),
        small_pillar("SWARM", MOD, (316.0, 2, 240.0)),
        adsr("ADSR 1", 556.0),
        adsr("ADSR 2", 796.0),
        adsr("ADSR 3", 1036.0),
        small_pillar("PLATE", SEQ, (1376.0, 2, 210.0)),
        vca("VCA 1", 1586.0),
        vca("VCA 2", 1706.0),
        fx("DRIVE", 16.0, 120.0),
        fx("CHORUS", 136.0, 150.0),
        fx("DELAY", 286.0, 150.0),
        fx("REVERB", 436.0, 180.0),
        mix(
            "MIX B",
            (616.0, 3, 240.0),
            "1,2,3,4,Main",
            "1:a,2:a,3:a,4:a",
        ),
        small_pillar("TAPE", PINK, (1100.0, 3, 240.0)),
        pillar(
            ("OUTPUT", PINK),
            (2560.0, 3, 272.0),
            ("Fade,Trim", "Level"),
            ("In:a", ""),
            ("Picture:p,Dim:l", ""),
        ),
        pic("Field", rgb(0x2F8F9D), 330.0, 100.0, "Scale:l,Drift:l"),
        pic("Noise", rgb(0x5C7A4B), 760.0, 90.0, "Scale:l,Speed:l"),
        pic("Mask", STEEL, 1560.0, 110.0, "A:p,B:p,Flip:h"),
        pic("Mirror", SEQ, 2260.0, 90.0, "In:p,Flip:h"),
        pic("Ring", PINK, 300.0, 520.0, "Spawn:h,Size:l"),
        pic("Warp", OSC, 1000.0, 500.0, "In:p,Amount:l"),
        pic("Composite", rgb(0xC98A4B), 1640.0, 510.0, "A:p,B:p,Mix:l"),
        pic("Tint", rgb(0xD8B24B), 2040.0, 530.0, "In:p,Hue:l"),
        pic("Blur", MOD, 760.0, 900.0, "In:p,Amount:l"),
        pic("Levels", FLT, 1120.0, 930.0, "In:p,Gamma:l"),
        pic(
            "Feedback",
            rgb(0x9A6BD8),
            1900.0,
            920.0,
            "In:p,Amount:l,Zoom:l",
        ),
        pic("Grade", OUT, 2230.0, 1300.0, "In:p,Heat:l"),
    ];
    Patch::new(
        "Night Drive",
        vec2(2860.0, 1645.0),
        mods,
        &[
            ("CLOCK/Beat", "SEQ A/Clock"),
            ("CLOCK/Beat", "SEQ B/Clock"),
            ("CLOCK/Beat", "DRUM GRID/Clock"),
            ("SEQ A/Pitch", "OSC BASS/Pitch"),
            ("SEQ A/Pitch", "OSC LEAD/Pitch"),
            ("SEQ B/Pitch", "OSC PAD/Pitch"),
            ("SEQ B/Pitch", "SHAPE/Pitch"),
            ("SEQ B/Gate", "SHAPE/Pluck"),
            ("SEQ A/Gate", "ADSR 1/Gate"),
            ("SEQ B/Gate", "ADSR 2/Gate"),
            ("DRUM GRID/Kick", "KICK/Hit"),
            ("DRUM GRID/Snare", "SNARE/Hit"),
            ("OSC BASS/Out", "MIX A/1"),
            ("OSC LEAD/Out", "MIX A/2"),
            ("OSC PAD/Out", "MIX A/3"),
            ("SHAPE/Out", "MIX A/4"),
            ("MIX A/Out", "SVF A/In"),
            ("STRING/Out", "SVF B/In"),
            ("SVF A/LP", "VCA 1/In"),
            ("SVF B/LP", "VCA 2/In"),
            ("ADSR 1/Out", "VCA 1/CV"),
            ("VCA 1/Out", "DRIVE/In"),
            ("DRIVE/Out", "CHORUS/In"),
            ("CHORUS/Out", "DELAY/In"),
            ("DELAY/Out", "REVERB/In"),
            ("REVERB/Out", "MIX B/1"),
            ("KICK/Out", "MIX B/2"),
            ("SNARE/Out", "MIX B/3"),
            ("MIX B/Out", "OUTPUT/In"),
            ("Field~Picture", "Warp~In"),
            ("Noise~Picture", "SCANNER~In"),
            ("SCANNER~Picture", "Mask~A"),
            ("Ring~Picture", "Blur~In"),
            ("Blur~Picture", "Levels~In"),
            ("SHAPE~Picture", "Mask~B"),
            ("Warp~Picture", "Composite~A"),
            ("Mask~Picture", "Mirror~In"),
            ("Levels~Picture", "Feedback~In"),
            ("Composite~Picture", "Tint~In"),
            ("Tint~Picture", "Grade~In"),
            ("Feedback~Picture", "Composite~B"),
            ("Grade~Picture", "OUTPUT~Picture"),
            ("MACROS~Bloom", "Field~Scale"),
            // The twelve through-wires, four of them from the picture to the sound.
            ("SEQ A/Step", "Ring~Spawn"),
            ("DRUM GRID/Hat", "Mask~Flip"),
            ("SNARE/Hit", "Mirror~Flip"),
            ("LFO 1/Out", "Composite~Mix"),
            ("LFO 2/Out", "Tint~Hue"),
            ("LFO 3/Out", "Grade~Heat"),
            ("ADSR 2/Out", "Warp~Amount"),
            ("ADSR 3/Out", "Blur~Amount"),
            ("Feedback~Light", "SVF B/Res CV"),
            ("Tint~Light", "LADDER/Cut CV"),
            ("Levels~Light", "VCA 2/CV"),
            ("Ring~Light", "DELAY/CV"),
        ],
    )
}

// ---------------------------------------------------------------- the space on screen

/// One plane's coordinates on screen. Every view is two of these, so pointing works the same way
/// in all of them.
#[derive(Clone, Copy)]
struct Map {
    o: Pos2,
    x: Vec2,
    y: Vec2,
}

impl Map {
    fn toward(self, b: Map, t: f32) -> Map {
        Map {
            o: self.o.lerp(b.o, t),
            x: self.x + (b.x - self.x) * t,
            y: self.y + (b.y - self.y) * t,
        }
    }
    fn dir(&self, v: Vec2) -> Vec2 {
        self.x * v.x + self.y * v.y
    }
    fn at(&self, p: Pos2) -> Pos2 {
        self.o + self.dir(p.to_vec2())
    }
    fn back(&self, s: Pos2) -> Pos2 {
        let d = s - self.o;
        let det = self.x.x * self.y.y - self.y.x * self.x.y;
        pos2(
            (d.x * self.y.y - self.y.x * d.y) / det,
            (self.x.x * d.y - d.x * self.x.y) / det,
        )
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum View {
    Front,
    Tilted,
    Split,
    Peek,
}

/// How much of the other plane shows through in the front views.
#[derive(Clone, Copy, PartialEq, Debug)]
enum See {
    All,
    /// Only what is wired to the selection. It is drawn over the panels, not behind them:
    /// what was asked for must not be covered by chance.
    Connected,
    Off,
}

/// Paints in one module's or one plane's own coordinates.
struct Pen<'a> {
    p: &'a Painter,
    map: Map,
}

impl Pen<'_> {
    fn s(&self) -> f32 {
        self.map.x.x
    }
    fn flat(&self) -> bool {
        self.map.y.x == 0.0
    }
    fn stroke(&self, w: f32, c: Color32) -> Stroke {
        Stroke::new((w * self.s()).max(if w == 0.0 { 0.0 } else { 0.8 }), c)
    }
    fn rect(&self, r: Rect, round: f32, fill: Color32, w: f32, c: Color32) {
        if self.flat() {
            let r = Rect::from_min_max(self.map.at(r.min), self.map.at(r.max));
            let st = self.stroke(w, c);
            self.p
                .rect(r, round * self.s(), fill, st, StrokeKind::Middle);
        } else {
            let pts = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
            ];
            self.poly(pts.map(|p| self.map.at(p)).to_vec(), fill, w, c);
        }
    }
    fn poly(&self, pts: Vec<Pos2>, fill: Color32, w: f32, c: Color32) {
        self.p
            .add(Shape::convex_polygon(pts, fill, self.stroke(w, c)));
    }
    fn circle(&self, at: Pos2, r: f32, fill: Color32, w: f32, c: Color32) {
        let st = self.stroke(w, c);
        if self.flat() {
            self.p.circle(self.map.at(at), r * self.s(), fill, st);
        } else {
            self.poly(self.arc(at, r, 0.0, 1.0, 20), fill, w, c);
        }
    }
    /// Points on a circle from `a` to `b` turns, clockwise from the right.
    fn arc(&self, at: Pos2, r: f32, a: f32, b: f32, n: usize) -> Vec<Pos2> {
        (0..=n)
            .map(|i| {
                let t = (a + (b - a) * i as f32 / n as f32) * std::f32::consts::TAU;
                self.map.at(at + Vec2::angled(t) * r)
            })
            .collect()
    }
    fn line(&self, pts: &[Pos2], w: f32, c: Color32) {
        let pts = pts.iter().map(|&p| self.map.at(p)).collect();
        self.p.line(pts, self.stroke(w, c));
    }
    /// Text that scales with the plane. Too small to read, or on a tilted plane, it is left out.
    fn text(&self, at: Pos2, align: Align2, s: &str, size: f32, c: Color32, f: FontFamily) {
        let px = (size * self.s() * 2.0).round() / 2.0;
        if self.flat() && px >= 7.5 {
            self.p
                .text(self.map.at(at), align, s, FontId::new(px, f), c);
        }
    }
    /// A name that stays readable when the plane is small, as long as it fits in `room`. Returns
    /// where it can be seen.
    fn title(&self, at: Pos2, room: f32, s: &str, c: Color32, f: FontFamily) -> Option<Rect> {
        if !self.flat() || self.s() < FAR {
            return None;
        }
        let mut px = (13.5 * self.s() * 2.0).round().max(21.0) / 2.0;
        while px >= 8.0 {
            let g = self
                .p
                .layout_no_wrap(s.to_owned(), FontId::new(px, f.clone()), c);
            if g.size().x <= room * self.s() {
                let at = self.map.at(at) - vec2(0.0, g.size().y / 2.0);
                let r = Rect::from_min_size(at, g.size());
                self.p.galley(at, g, c);
                let r = r.intersect(self.p.clip_rect());
                return r.is_positive().then_some(r);
            }
            px -= 0.5;
        }
        None
    }
    /// A stand-in image: a few rings, different for each module.
    fn image(&self, r: Rect, m: &Module) {
        self.rect(r, 2.0, rgb(0x040509), 1.0, LINE);
        let seed: usize = m.name.bytes().map(usize::from).sum();
        let lobes = (2 + seed % 5) as f32;
        for k in 0..5 {
            let rad = r.width().min(r.height()) * (0.12 + 0.075 * k as f32);
            let pts: Vec<Pos2> = (0..=48)
                .map(|i| {
                    let t = i as f32 / 48.0 * std::f32::consts::TAU;
                    let wob = 1.0 + 0.16 * (t * lobes + k as f32 * 0.5).sin();
                    r.center() + Vec2::angled(t) * rad * wob
                })
                .collect();
            let c = m.hue.lerp_to_gamma(TX, 0.15 * k as f32);
            self.line(&pts, 1.6, c);
        }
    }
}

/// The line through `pts` touches `r`.
fn runs_through(pts: &[Pos2], r: Rect) -> bool {
    let near = Rect::from_points(pts).intersects(r);
    near && pts.windows(2).any(|w| {
        let side = |c: Pos2| (w[1] - w[0]).rot90().dot(c - w[0]) > 0.0;
        let c = [r.min, r.right_top(), r.max, r.left_bottom()].map(side);
        Rect::from_two_pos(w[0], w[1]).intersects(r) && c != [c[0]; 4]
    })
}

/// A tag to place. It must touch its wire: at `at`, the eyelet or socket it belongs to, or on the
/// upright stretch from there to `top`.
struct Tag {
    wire: usize,
    plane: Plane,
    at: Pos2,
    top: f32,
    text: String,
    c: Color32,
}

enum Held {
    Pan,
    Knob(usize, usize),
    /// A module, the plane it was taken on, and where in it the pointer holds.
    Move(usize, Plane, Vec2),
    Wire(Sock),
}

struct App {
    patch: Patch,
    which: usize,
    view: View,
    /// The Both variant that `B` returns to.
    both: View,
    front: Plane,
    /// The peek key is down.
    peek: bool,
    /// The flip under way: where it started (0 sound, 1 picture), when, and where it goes.
    turn: (f32, f64, Plane),
    /// 0 is sound in front, 1 is picture in front.
    mix: f32,
    /// The time of the last frame, and when the Tilted view was last left for a front view.
    now: f64,
    left: f64,
    behind: f32,
    see: See,
    canvas: Rect,
    centre: Pos2,
    zoom: f32,
    /// Split only: each pane's own vertical offset (sound, picture).
    pane_y: [f32; 2],
    /// Keep the whole patch in the window until the hand pans or zooms.
    fitted: bool,
    held: Option<Held>,
    ptr: Pos2,
    press: Pos2,
    moved: bool,
    lit: Option<usize>,
    /// The selected module.
    sel: Option<usize>,
    help: bool,
    /// What the last frame drew, for pointing: wires, titles, and the labels already placed.
    paths: Vec<(usize, Option<Plane>, Vec<Pos2>)>,
    titles: Vec<(usize, Plane, Rect)>,
    labels: Vec<Rect>,
    /// Where the last frame drew each pillar and eyelet.
    marks: Vec<(String, Plane, Pos2)>,
    /// The modules the last frame drew, on each plane.
    drawn: Vec<(usize, Plane)>,
    /// What a tag must not cover: the sockets and the names on the planes the hand works on.
    spots: Vec<(Sock, Pos2)>,
    names: Vec<Rect>,
    /// What a tag covers only when there is no other place near: knobs and socket names.
    spare: Vec<Rect>,
    /// Each tag: its wire, the eyelet or socket it belongs to, on which plane, and its box.
    tags: Vec<(usize, Plane, Pos2, Rect)>,
    /// The names of the two planes.
    corners: Vec<Rect>,
    capture: Option<Capture>,
    /// Captures only: hold the flip at this point.
    freeze: Option<f32>,
}

impl App {
    fn new(which: usize) -> App {
        App {
            patch: if which == 0 { small() } else { stress() },
            which,
            view: View::Front,
            both: View::Tilted,
            front: Sound,
            peek: false,
            turn: (0.0, 0.0, Sound),
            mix: 0.0,
            now: 0.0,
            left: f64::NEG_INFINITY,
            behind: 0.3,
            see: See::All,
            canvas: Rect::NOTHING,
            centre: Pos2::ZERO,
            zoom: 1.0,
            pane_y: [0.0; 2],
            fitted: true,
            held: None,
            ptr: Pos2::ZERO,
            press: Pos2::ZERO,
            moved: false,
            lit: None,
            sel: None,
            help: true,
            paths: Vec::new(),
            titles: Vec::new(),
            labels: Vec::new(),
            marks: Vec::new(),
            drawn: Vec::new(),
            spots: Vec::new(),
            names: Vec::new(),
            spare: Vec::new(),
            tags: Vec::new(),
            corners: Vec::new(),
            capture: None,
            freeze: None,
        }
    }

    // ------------------------------------------------------------ geometry

    fn one_plane(&self) -> bool {
        matches!(self.view, View::Front | View::Peek)
    }
    /// The plane in front, or on its way there: the one the pointer works on.
    fn shown(&self) -> Plane {
        if self.peek {
            self.front.other()
        } else {
            self.front
        }
    }
    fn live(&self, p: Plane) -> bool {
        !self.one_plane() || p == self.shown()
    }
    /// How far a flip has turned plane `p` to the front, 0 to 1.
    fn turned(&self, p: Plane) -> f32 {
        match p {
            Picture => ease(self.mix),
            Sound => 1.0 - ease(self.mix),
        }
    }
    /// How far plane `p` is in front, 0 to 1. In the Tilted view both are.
    fn weight(&self, p: Plane) -> f32 {
        if self.one_plane() {
            let w = self.turned(p);
            w + (1.0 - w) * self.tilt()
        } else {
            1.0
        }
    }
    fn opacity(&self, p: Plane) -> f32 {
        let least = if self.see == See::All {
            self.behind
        } else {
            0.0
        };
        least + (1.0 - least) * self.weight(p)
    }
    /// The selection reaches this wire.
    fn touches(&self, w: usize) -> bool {
        let (a, b) = self.patch.wires[w];
        self.lit == Some(w) || self.sel.is_some_and(|m| a.0 == m || b.0 == m)
    }
    /// The selected module, and every module one wire away from it.
    fn linked(&self, m: usize) -> bool {
        let ends = |w: usize| {
            let (a, b) = self.patch.wires[w];
            a.0 == m || b.0 == m
        };
        self.sel == Some(m) || (0..self.patch.wires.len()).any(|w| self.touches(w) && ends(w))
    }
    fn pane(&self, p: Plane) -> Rect {
        let mut r = self.canvas;
        if self.view == View::Split {
            let h = (r.height() - DIVIDER) / 2.0;
            match p {
                Picture => r.max.y = r.min.y + h,
                Sound => r.min.y = r.max.y - h,
            }
        }
        r
    }
    fn scale(&self) -> f32 {
        match self.view {
            // A pane keeps a margin, so that its divider does not cut the last eyelets.
            View::Split => self.zoom * (self.pane(Sound).height() - 12.0) / self.canvas.height(),
            _ => self.zoom,
        }
    }
    /// Where the pillars and the eyelets are. A front view that was opened from the Tilted one
    /// starts in its pose.
    fn map(&self, p: Plane) -> Map {
        self.map_in(self.view, p)
            .toward(self.map_in(View::Tilted, p), self.tilt())
    }
    /// What is left of the Tilted pose after leaving it for a front view, 1 to 0.
    fn tilt(&self) -> f32 {
        match self.view {
            View::Front => ease((1.0 - (self.now - self.left) / FLIP).clamp(0.0, 1.0) as f32),
            _ => 0.0,
        }
    }
    /// How far a flip has tipped the planes over, 0 to 1. A glance is too short to tip.
    fn turning(&self) -> f32 {
        match self.view {
            View::Front => ease(1.0 - (2.0 * self.mix - 1.0).abs()),
            _ => 0.0,
        }
    }
    fn lean(&self) -> f32 {
        self.turning().max(self.tilt())
    }
    /// No animation is running.
    fn settled(&self) -> bool {
        self.mix == self.shown() as usize as f32 && self.lean() == 0.0
    }
    /// Where the plane itself is: a flip tips it through the tilted view, while the pillars and
    /// eyelets stay where `map` has them.
    fn tipped(&self, p: Plane) -> Map {
        self.map_in(self.view, p)
            .toward(self.map_in(View::Tilted, p), self.lean())
    }
    fn map_in(&self, view: View, p: Plane) -> Map {
        let z = self.scale();
        let mut c = self.pane(p).center();
        let (mut x, mut y, mut eye) = (vec2(z, 0.0), vec2(0.0, z), self.centre);
        match view {
            View::Tilted => {
                (x, y) = (vec2(0.84, 0.0) * z, vec2(-0.12, 0.37) * z);
                let lift = self.patch.extent.height() * 0.2935 * z;
                c.y += if p == Picture { -lift } else { lift };
            }
            View::Split => eye.y += self.pane_y[p as usize],
            _ => {}
        }
        let flat = Map { o: c, x, y };
        Map {
            o: c - flat.dir(eye.to_vec2()),
            ..flat
        }
    }
    /// A module's own coordinates on screen. What is behind stands a little further away; a
    /// pillar is on both planes and never does.
    fn module_map(&self, m: usize, p: Plane) -> Map {
        let m = &self.patch.mods[m];
        let (map, s) = match m.home {
            None => (self.map(p), 1.0),
            _ => (self.tipped(p), 0.95 + 0.05 * self.weight(p)),
        };
        let half = m.size / 2.0;
        Map {
            o: map.at(m.pos + half) - map.dir(half) * s,
            x: map.x * s,
            y: map.y * s,
        }
    }
    fn sock_at(&self, k: Sock) -> Pos2 {
        let s = self.patch.sock(k);
        self.module_map(k.0, s.plane).at(s.off.to_pos2())
    }
    /// The eyelet of a through-wire stands on the rail under its sound end.
    fn eyelet(&self, sound_end: Sock) -> Pos2 {
        let m = &self.patch.mods[sound_end.0];
        m.pos + vec2(self.patch.sock(sound_end).off.x, EYELET)
    }
    fn plane_at(&self, s: Pos2) -> Option<Plane> {
        [Picture, Sound].into_iter().find(|&p| match self.view {
            View::Tilted => self.patch.extent.contains(self.map(p).back(s)),
            View::Split => self.pane(p).contains(s),
            _ => p == self.shown(),
        })
    }
    fn module_at(&self, p: Plane, s: Pos2) -> Option<usize> {
        let inside = |&m: &usize| {
            let x = &self.patch.mods[m];
            let local = self.module_map(m, p).back(s).to_vec2();
            x.on(p) && Rect::from_min_size(Pos2::ZERO, x.size).contains(local.to_pos2())
        };
        let any = self.live(p) && self.pane(p).contains(s);
        (0..self.patch.mods.len())
            .rev()
            .filter(|_| any)
            .find(inside)
    }
    /// The nearest socket within reach of `s`. One that lies under another panel cannot be seen,
    /// so it cannot be hit.
    fn socket_at(&self, s: Pos2, reach: f32, ok: impl Fn(Sock) -> bool) -> Option<Sock> {
        let seen = |k: &Sock| {
            let p = self.patch.sock(*k).plane;
            self.live(p) && self.pane(p).contains(s) && ok(*k)
        };
        self.patch
            .all_socks()
            .filter(seen)
            .map(|k| (k, self.sock_at(k).distance(s)))
            .filter(|&(k, d)| {
                let top = || self.module_at(self.patch.sock(k).plane, self.sock_at(k));
                d <= reach && top().is_none_or(|top| top <= k.0)
            })
            // Of two that are equally near, the later one is drawn on top.
            .reduce(|a, b| if b.1 <= a.1 { b } else { a })
            .map(|(k, _)| k)
    }
    fn grab_reach(&self) -> f32 {
        (13.0 * self.scale()).clamp(8.0, 16.0)
    }
    /// Where the wire in the hand would go if it were let go now.
    fn target(&self, from: Sock) -> Option<Sock> {
        let reach = (24.0 * self.scale()).clamp(12.0, 28.0);
        self.socket_at(self.ptr, reach, |k| self.patch.fits(from, k).is_some())
    }
    fn knob_at(&self, s: Pos2) -> Option<(usize, usize)> {
        [Picture, Sound].into_iter().find_map(|p| {
            let m = self.module_at(p, s)?;
            let map = self.module_map(m, p);
            let at = map.back(s);
            let hit = |(i, k): (usize, &Knob)| {
                let d = map.at(k.off.to_pos2()).distance(s);
                let inside = if k.bar > 0.0 {
                    k.bar_rect().contains(at)
                } else {
                    d < 8.0 || at.distance(k.off.to_pos2()) < k.r + 4.0
                };
                (inside && k.plane.is_none_or(|x| x == p)).then_some((i, d))
            };
            let knobs = self.patch.mods[m].knobs.iter().enumerate();
            // The tilt brings the rows of knobs closer than their hit areas: the nearest wins,
            // and of two equally near the one drawn on top.
            let near = knobs
                .filter_map(hit)
                .reduce(|a, b| if b.1 <= a.1 { b } else { a })?;
            Some((m, near.0))
        })
    }
    fn title_at(&self, s: Pos2) -> Option<(usize, Plane)> {
        let free = |m: usize, p: Plane| self.module_at(p, s).is_none_or(|top| top <= m);
        let hit = |t: &&(usize, Plane, Rect)| t.2.contains(s) && free(t.0, t.1);
        self.titles.iter().rev().find(hit).map(|t| (t.0, t.1))
    }
    fn wire_at(&self, s: Pos2) -> Option<usize> {
        let near = |pts: &[Pos2]| {
            pts.windows(2)
                .map(|w| {
                    let (d, v) = (w[1] - w[0], s - w[0]);
                    let t = (v.dot(d) / d.length_sq().max(1e-6)).clamp(0.0, 1.0);
                    (v - d * t).length()
                })
                .fold(f32::MAX, f32::min)
        };
        let visible = |p: Option<Plane>| {
            p.is_none_or(|p| {
                self.pane(p).contains(s)
                    && (self.live(p)
                        || self.see == See::Connected
                        || self.module_at(p.other(), s).is_none())
            })
        };
        self.paths
            .iter()
            .filter(|(_, p, _)| visible(*p))
            .map(|(w, _, pts)| (*w, near(pts)))
            .filter(|&(_, d)| d < 7.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(w, _)| w)
    }

    // ------------------------------------------------------------ the hand

    fn set_view(&mut self, v: View) {
        self.peek = false;
        if self.view == View::Tilted && v == View::Front {
            // Lands from the pose on screen, without a flip through the other plane first.
            self.left = self.now;
            self.mix = self.front as usize as f32;
            self.turn = (self.mix, self.now, self.front);
        }
        self.view = v;
        if v != View::Front {
            self.both = v;
        }
    }
    fn load(&mut self, which: usize) {
        *self = App {
            view: self.view,
            both: self.both,
            front: self.front,
            turn: self.turn,
            mix: self.mix,
            now: self.now,
            left: self.left,
            behind: self.behind,
            see: self.see,
            freeze: self.freeze,
            canvas: self.canvas,
            help: self.help,
            capture: self.capture.take(),
            ..App::new(which)
        };
    }
    fn shift(&mut self, p: Plane, by: Vec2) {
        let e = self.patch.extent;
        self.fitted = false;
        self.centre.x = (self.centre.x + by.x).clamp(e.min.x, e.max.x);
        if self.view == View::Split {
            let y = &mut self.pane_y[p as usize];
            *y = (*y + by.y).clamp(e.min.y - self.centre.y, e.max.y - self.centre.y);
        } else {
            self.centre.y = (self.centre.y + by.y).clamp(e.min.y, e.max.y);
        }
    }
    fn pan(&mut self, from: Pos2, to: Pos2) {
        let p = self.plane_at(self.press).unwrap_or(Sound);
        let map = self.map(p);
        self.shift(p, map.back(from) - map.back(to));
    }
    /// Zooms so that what is under `s` stays there.
    fn zoom_at(&mut self, s: Pos2, by: f32) {
        let p = self.plane_at(s).unwrap_or(Sound);
        let before = self.map(p).back(s);
        self.zoom = (self.zoom * by).clamp(0.2, 6.0);
        let after = self.map(p).back(s);
        self.shift(p, before - after);
    }
    fn zoom_to_fit(&mut self) {
        let e = self.patch.extent;
        let k = self.canvas.size() / e.size();
        self.zoom = k.x.min(k.y);
        self.centre = e.center();
        self.pane_y = [0.0; 2];
        self.fitted = true;
    }

    fn down(&mut self, s: Pos2) {
        self.ptr = s;
        if !self.canvas.contains(s) {
            return;
        }
        (self.press, self.moved) = (s, false);
        self.held = Some(
            if let Some(k) = self.socket_at(s, self.grab_reach(), |_| true) {
                Held::Wire(k)
            } else if let Some((m, k)) = self.knob_at(s) {
                Held::Knob(m, k)
            } else if let Some((m, p)) = self.title_at(s) {
                Held::Move(m, p, self.map(p).back(s) - self.patch.mods[m].pos)
            } else {
                Held::Pan
            },
        );
    }
    fn drag(&mut self, s: Pos2) {
        let was = std::mem::replace(&mut self.ptr, s);
        if self.held.is_none() || !self.moved && s.distance(self.press) <= SLOP {
            return;
        }
        // The travel spent on telling a drag from a click is not lost.
        let was = if self.moved { was } else { self.press };
        self.moved = true;
        match self.held {
            Some(Held::Pan) => self.pan(was, s),
            Some(Held::Knob(m, k)) => {
                let v = &mut self.patch.mods[m].knobs[k].v;
                *v = (*v + (s.x - was.x - s.y + was.y) / 180.0).clamp(0.0, 1.0);
            }
            Some(Held::Move(m, p, grab)) => {
                let e = self.patch.extent;
                let mut at = self.map(p).back(s) - grab;
                let x = &mut self.patch.mods[m];
                if x.home != Some(Picture) {
                    let rows = ((e.height() / PITCH) as usize - 1) as f32;
                    at.x = (at.x / 5.0).round() * 5.0;
                    at.y = ROW0 + ((at.y - ROW0) / PITCH).round().clamp(0.0, rows) * PITCH;
                }
                x.pos = at.clamp(e.min, (e.max - x.size).max(e.min));
            }
            _ => {}
        }
    }
    fn up(&mut self, s: Pos2) {
        self.drag(s);
        match self.held.take() {
            Some(Held::Wire(from)) if self.moved => {
                let to = self.target(from);
                if let Some(w) = to.and_then(|to| self.patch.fits(from, to)) {
                    if !self.patch.wires.contains(&w) {
                        self.patch.wires.push(w);
                    }
                }
            }
            Some(Held::Move(m, ..)) if !self.moved => (self.lit, self.sel) = (None, Some(m)),
            Some(_) if !self.moved => {
                self.lit = self.wire_at(s);
                let module = || {
                    [Picture, Sound]
                        .into_iter()
                        .find_map(|p| self.module_at(p, s))
                };
                self.sel = if self.lit.is_none() { module() } else { None };
            }
            _ => {}
        }
    }
    fn key(&mut self, k: Key) {
        // A wire that was only just picked up is in the hand once the view changes under it.
        let views = [Key::V, Key::B, Key::Num1, Key::Num2, Key::Num3, Key::Num4];
        if views.contains(&k) || k == Key::Num5 {
            self.moved = true;
        }
        let mid = self.canvas.center();
        match k {
            Key::V if self.one_plane() => self.front = self.front.other(),
            Key::V => {
                self.front = self.plane_at(self.ptr).unwrap_or(self.front);
                self.set_view(View::Front);
            }
            Key::Num1 | Key::Num2 => {
                self.front = if k == Key::Num1 { Sound } else { Picture };
                self.set_view(View::Front);
            }
            Key::Num3 => self.set_view(View::Tilted),
            Key::Num4 => self.set_view(View::Split),
            Key::Num5 => self.set_view(View::Peek),
            Key::B => self.set_view(self.both),
            Key::P => self.load(1 - self.which),
            Key::R => self.load(self.which),
            Key::H => self.help = !self.help,
            Key::F => self.zoom_to_fit(),
            Key::Num0 => {
                let by = 1.0 / self.scale();
                self.zoom_at(mid, by);
                if self.view == View::Split {
                    // At full size a pane holds one rack row: start on the first, with the
                    // eyelets under it.
                    self.pane_y = [ROW0 + (EYELET + 10.0) / 2.0 - self.centre.y; 2];
                }
            }
            Key::Plus | Key::Equals => self.zoom_at(mid, 1.15),
            Key::Minus => self.zoom_at(mid, 1.0 / 1.15),
            Key::OpenBracket => self.behind = (self.behind - 0.1).max(0.0),
            Key::CloseBracket => self.behind = (self.behind + 0.1).min(1.0),
            Key::C => {
                self.see = match self.see {
                    See::All => See::Connected,
                    See::Connected => See::Off,
                    See::Off => See::All,
                }
            }
            Key::Escape => (self.held, self.lit, self.sel) = (None, None, None),
            Key::Delete | Key::Backspace => {
                if let Some(w) = self.lit.take() {
                    self.patch.wires.remove(w);
                }
            }
            _ => {}
        }
    }

    fn input(&mut self, ctx: &egui::Context) {
        let (events, scroll, zoom) =
            ctx.input(|i| (i.events.clone(), i.smooth_scroll_delta, i.zoom_delta()));
        for e in events {
            match e {
                Event::PointerMoved(s) => self.drag(s),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    ..
                } => {
                    if pressed {
                        self.down(pos);
                    } else {
                        self.up(pos);
                    }
                }
                Event::Key {
                    key: Key::Space,
                    pressed,
                    ..
                } => {
                    self.peek = pressed && self.view == View::Peek;
                    self.moved |= pressed;
                }
                Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } if !modifiers.command && (!repeat || matches!(key, Key::Plus | Key::Minus)) => {
                    self.key(key);
                }
                _ => {}
            }
        }
        if self.canvas.contains(self.ptr) {
            if zoom != 1.0 {
                self.zoom_at(self.ptr, zoom);
            } else if scroll != Vec2::ZERO {
                let p = self.plane_at(self.ptr).unwrap_or(Sound);
                let map = self.map(p);
                self.shift(p, map.back(self.ptr - scroll) - map.back(self.ptr));
            }
        }
        // The keyboard belongs to the space: Space must never press a button of the bar.
        ctx.memory_mut(|m| m.stop_text_input());
        if let Some(id) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
    }

    // ------------------------------------------------------------ painting

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let full = ctx.content_rect();
        self.canvas = Rect::from_min_max(
            pos2(full.min.x, full.min.y + BAR),
            pos2(full.max.x, full.max.y - FOOT),
        );
        if self.fitted {
            self.zoom_to_fit();
        }
        let now = ctx.input(|i| i.time);
        self.now = now;
        // A still must not depend on where the pointer happens to be.
        if self.capture.is_none() {
            self.input(&ctx);
        }

        let to = self.shown();
        if self.turn.2 != to {
            self.turn = (self.mix, now, to);
        }
        let took = if self.view == View::Peek {
            GLANCE
        } else {
            FLIP
        };
        let step = ((now - self.turn.1) / took) as f32;
        self.mix = match to {
            Sound => (self.turn.0 - step).max(0.0),
            Picture => (self.turn.0 + step).min(1.0),
        };
        self.mix = self.freeze.unwrap_or(self.mix);
        if !self.settled() {
            ctx.request_repaint();
        }

        self.paths.clear();
        self.titles.clear();
        self.labels.clear();
        self.marks.clear();
        self.drawn.clear();
        self.spots.clear();
        self.names.clear();
        self.spare.clear();
        self.tags.clear();
        self.corners.clear();
        ui.painter().rect_filled(full, 0.0, RACK);
        let painter = ui.painter().with_clip_rect(self.canvas);
        match self.view {
            View::Tilted => self.paint_tilted(&painter),
            View::Split => self.paint_split(&painter),
            _ => self.paint_front(&painter),
        }
        // Placed together, so that the tag of a riser leaves room for the ends of the lit wire.
        let mut tags = self.paint_lit(&painter);
        if self.view == View::Tilted {
            tags.extend(self.risers());
        }
        self.paint_tags(&painter, tags);
        self.paint_held(&painter);
        self.paint_hint(&painter);
        self.paint_bars(ui, full);
        if !self.canvas.contains(self.ptr) {
            return;
        }
        ctx.set_cursor_icon(match self.held {
            Some(Held::Pan) if self.moved => CursorIcon::Grabbing,
            Some(Held::Move(..)) => CursorIcon::Grabbing,
            Some(Held::Knob(..)) => CursorIcon::ResizeVertical,
            Some(Held::Wire(_)) => CursorIcon::Crosshair,
            _ if self
                .socket_at(self.ptr, self.grab_reach(), |_| true)
                .is_some() =>
            {
                CursorIcon::Crosshair
            }
            _ if self.knob_at(self.ptr).is_some() => CursorIcon::ResizeVertical,
            _ if self.title_at(self.ptr).is_some() => CursorIcon::Grab,
            _ if self.wire_at(self.ptr).is_some() => CursorIcon::PointingHand,
            _ => CursorIcon::Default,
        });
    }

    /// A wire is lit and `m` is not one of its two modules.
    fn faded(&self, m: usize) -> bool {
        let lit = self.lit.map(|w| self.patch.wires[w]);
        lit.is_some_and(|(a, b)| a.0 != m && b.0 != m)
    }
    /// The painter for module `m`. A faded module gets a dark ground first, so that it is dim but
    /// nothing shows through it.
    fn dim(&self, p: &Painter, m: usize, plane: Plane) -> Painter {
        let mut p = p.clone();
        if self.faded(m) {
            let x = &self.patch.mods[m];
            let round = match x.home {
                None => 4.0,
                Some(Sound) => 2.0,
                Some(Picture) => 9.0,
            };
            let r = Rect::from_min_size(Pos2::ZERO, x.size);
            let map = self.module_map(m, plane);
            Pen { p: &p, map }.rect(r, round, RACK, 0.0, RACK);
            p.multiply_opacity(0.45);
        }
        p
    }

    fn paint_ground(&self, p: &Painter, plane: Plane) {
        let pen = Pen {
            p,
            map: self.tipped(plane),
        };
        let e = self.patch.extent;
        if plane == Sound {
            for row in 0..(e.height() / PITCH) as usize {
                for y in [row_y(row) - 13.0, row_y(row) + PH + 1.0] {
                    let r = Rect::from_min_size(pos2(e.min.x, y), vec2(e.width(), 12.0));
                    pen.rect(r, 0.0, RAIL, 0.0, RAIL);
                    pen.line(&[r.left_top(), r.right_top()], 1.0, LINE);
                }
            }
        } else {
            for i in 1..(e.width() / 80.0) as i32 {
                for j in 1..(e.height() / 80.0) as i32 {
                    let at = e.min + vec2(i as f32, j as f32) * 80.0;
                    pen.circle(at, 1.6, rgb(0x34363B), 0.0, RAIL);
                }
            }
        }
    }

    /// Returns where on screen the socket is drawn.
    fn paint_socket(&self, pen: &Pen, k: Sock) -> Pos2 {
        let s = self.patch.sock(k);
        let (at, c) = (s.off.to_pos2(), kind_color(s.kind));
        let used = self.patch.wires.iter().any(|w| w.0 == k || w.1 == k);
        if let Some(Held::Wire(from)) = self.held {
            let fits = self.patch.fits(from, k).is_some();
            if self.moved && fits && self.live(s.plane) {
                pen.circle(at, 15.0, c.gamma_multiply(0.28), 1.6, c);
            }
        }
        if s.plane == Sound {
            pen.circle(at, 11.0, rgb(0x232528), 0.8, LINE);
        }
        let fill = if used { c } else { INSET };
        match s.kind {
            'p' => {
                let r = Rect::from_center_size(at, Vec2::splat(12.0));
                pen.rect(r, 1.0, fill, 2.0, c);
            }
            'h' if s.plane == Picture => {
                let d = [
                    vec2(0.0, -8.0),
                    vec2(8.0, 0.0),
                    vec2(0.0, 8.0),
                    vec2(-8.0, 0.0),
                ];
                pen.poly(d.map(|v| pen.map.at(at + v)).to_vec(), fill, 2.0, c);
            }
            _ => pen.circle(at, 6.5, fill, 2.0, c),
        }
        pen.map.at(at)
    }

    fn paint_knobs(&self, pen: &Pen, m: usize, side: Option<Plane>) {
        let hot = match self.held {
            Some(Held::Knob(m, k)) => Some((m, k)),
            None => self.knob_at(self.ptr),
            _ => None,
        };
        let knobs = self.patch.mods[m].knobs.iter().enumerate();
        for (i, k) in knobs.filter(|(_, k)| k.plane == side) {
            let hot = hot == Some((m, i));
            let at = k.off.to_pos2();
            let value = format!("{:.0} %", k.v * 100.0);
            if k.bar > 0.0 {
                let r = k.bar_rect();
                pen.rect(r, 4.0, INSET, 1.0, if hot { TX } else { rgb(0x2A2C31) });
                let mut on = r.shrink(1.0);
                on.max.x = on.min.x + on.width() * k.v;
                pen.rect(on, 3.0, rgb(0x343841), 0.0, RAIL);
                pen.text(
                    r.left_center() + vec2(7.0, 0.0),
                    Align2::LEFT_CENTER,
                    k.name,
                    11.5,
                    TX,
                    sans(),
                );
                pen.text(
                    r.right_center() - vec2(7.0, 0.0),
                    Align2::RIGHT_CENTER,
                    &value,
                    10.5,
                    TX2,
                    mono(),
                );
                continue;
            }
            let turn = |v: f32| 0.375 + 0.75 * v;
            let edge = if hot { TX } else { rgb(0x3A3D43) };
            pen.p.line(
                pen.arc(at, k.r, turn(0.0), turn(1.0), 20),
                pen.stroke(2.4, rgb(0x3A3D43)),
            );
            pen.p.line(
                pen.arc(at, k.r, turn(0.0), turn(k.v), 20),
                pen.stroke(2.6, AMBER),
            );
            pen.circle(at, k.r - 4.0, rgb(0x24262A), 1.2, edge);
            let dir = Vec2::angled(turn(k.v) * std::f32::consts::TAU);
            pen.line(&[at + dir * (k.r * 0.2), at + dir * (k.r - 5.5)], 2.4, TX);
            let name = at - vec2(0.0, k.r + 9.0);
            pen.text(name, Align2::CENTER_CENTER, k.name, 11.0, TX, sans());
            let val = at + vec2(0.0, k.r + 9.0);
            pen.text(val, Align2::CENTER_CENTER, &value, 10.0, TX2, mono());
        }
    }

    fn paint_labels(&self, pen: &Pen, m: usize, plane: Plane) {
        for s in self.patch.mods[m].socks.iter().filter(|s| s.plane == plane) {
            let at = s.off.to_pos2();
            let (at, align) = match (plane, s.out) {
                (Sound, _) => (at - vec2(0.0, 19.0), Align2::CENTER_CENTER),
                (_, true) => (at - vec2(15.0, 0.0), Align2::RIGHT_CENTER),
                (_, false) if s.kind == 'l' => continue,
                (_, false) => (at + vec2(15.0, 0.0), Align2::LEFT_CENTER),
            };
            pen.text(at, align, s.name, 11.0, TX, sans());
        }
    }

    /// The part of a pillar that is the same on both planes.
    fn paint_pillar_frame(&mut self, p: &Painter, m: usize, plane: Plane) {
        let x = &self.patch.mods[m];
        let pen = Pen {
            p,
            map: self.module_map(m, plane),
        };
        let r = Rect::from_min_size(Pos2::ZERO, x.size);
        pen.rect(r, 4.0, rgb(0x15171A), 3.4, STEEL);
        let mut cap = r;
        cap.max.y = CAP;
        pen.rect(cap, 3.0, STEEL, 1.0, STEEL);
        let name = pos2(12.0, CAP / 2.0);
        let name = pen.title(name, x.size.x - 18.0, x.name, CAP_INK, mono());
        self.names.extend(name);
        if x.size.x >= 240.0 {
            let image = Rect::from_min_size(pos2(12.0, 41.0), vec2(134.0, 140.0));
            pen.image(image, x);
        }
        self.paint_knobs(&pen, m, None);
        let at = pen.map.at(Pos2::ZERO);
        self.marks.push((x.name.to_owned(), plane, at));
    }

    /// What a pillar shows only on one plane.
    fn paint_pillar_side(&self, p: &Painter, m: usize, plane: Plane) {
        let x = &self.patch.mods[m];
        let pen = Pen {
            p,
            map: self.module_map(m, plane),
        };
        let w = x.size.x;
        let body = Rect::from_min_max(pos2(2.0, 192.0), pos2(w - 2.0, PH - 2.0));
        pen.rect(body, 2.0, rgb(0x15171A), 0.0, RAIL);
        let band = Rect::from_min_size(body.min, vec2(body.width(), 20.0));
        let c = plane.color();
        pen.rect(band, 0.0, RACK.lerp_to_gamma(c, 0.16), 0.0, RAIL);
        let side = format!("{} SIDE", plane.name());
        let at = band.left_center() + vec2(10.0, 0.0);
        pen.text(at, Align2::LEFT_CENTER, &side, 11.0, c, cond());
        self.paint_knobs(&pen, m, Some(plane));
        self.paint_labels(&pen, m, plane);
    }

    fn paint_sockets(&mut self, p: &Painter, m: usize, plane: Plane) {
        let pen = Pen {
            p,
            map: self.module_map(m, plane),
        };
        for s in 0..self.patch.mods[m].socks.len() {
            let k = Sock(m, s);
            if self.patch.sock(k).plane == plane {
                let at = self.paint_socket(&pen, k);
                if self.live(plane) {
                    self.spots.push((k, at));
                }
            }
        }
    }

    fn paint_plain(&mut self, p: &Painter, m: usize, plane: Plane) {
        if p.opacity() == 0.0 {
            return;
        }
        self.drawn.push((m, plane));
        let x = &self.patch.mods[m];
        let pen = Pen {
            p,
            map: self.module_map(m, plane),
        };
        let (r, w) = (Rect::from_min_size(Pos2::ZERO, x.size), x.size.x);
        let name;
        if plane == Sound {
            pen.rect(r, 2.0, PANEL, 1.0, LINE);
            name = pen.title(pos2(12.0, 25.0), w - 16.0, x.name, x.hue, mono());
            let scope = Rect::from_min_size(pos2(12.0, 50.0), vec2(w - 24.0, 60.0));
            pen.rect(scope, 2.0, INSET, 1.0, rgb(0x2A2C31));
            let seed = x.name.len() as f32;
            let wave: Vec<Pos2> = (0..=28)
                .map(|i| {
                    let t = i as f32 / 28.0;
                    let v = (t * (5.0 + seed)).sin() * (1.0 - t * 0.6);
                    scope.left_center() + vec2(6.0 + t * (scope.width() - 12.0), v * 22.0)
                })
                .collect();
            pen.line(&wave, 1.6, AMBER);
            pen.line(&[pos2(8.0, 266.0), pos2(w - 8.0, 266.0)], 1.0, RAIL);
        } else {
            pen.rect(r, 9.0, SURF, 1.0, LINE);
            name = pen.title(pos2(12.0, 15.0), w - 18.0, x.name, TX, sans());
            let image = Rect::from_min_size(pos2(1.0, 30.0), vec2(w - 2.0, w * 9.0 / 16.0));
            pen.image(image, x);
        }
        self.paint_knobs(&pen, m, Some(plane));
        self.paint_labels(&pen, m, plane);
        if self.live(plane) {
            self.names.extend(name);
        }
        self.paint_sockets(p, m, plane);
    }

    fn note_title(&mut self, m: usize, plane: Plane) {
        let map = self.module_map(m, plane);
        let x = &self.patch.mods[m];
        let h = if x.home == Some(Sound) { 44.0 } else { CAP };
        let size = vec2(x.size.x * map.x.x, (h * map.y.y).max(18.0));
        let r = Rect::from_min_size(map.at(Pos2::ZERO), size);
        self.titles.push((m, plane, r.intersect(self.pane(plane))));
        let on = |r: Rect| Rect::from_two_pos(map.at(r.left_top()), map.at(r.right_bottom()));
        for k in x.knobs.iter().filter(|k| k.plane != Some(plane.other())) {
            let round = Rect::from_center_size(k.off.to_pos2(), vec2(40.0, 2.0 * k.r + 30.0));
            self.spare
                .push(on(if k.bar > 0.0 { k.bar_rect() } else { round }));
        }
        for s in x.socks.iter().filter(|s| s.plane == plane) {
            let (by, size) = match (plane, s.out) {
                (Sound, _) => (vec2(0.0, -19.0), vec2(38.0, 13.0)),
                (_, true) => (vec2(-37.0, 0.0), vec2(48.0, 13.0)),
                (_, false) => (vec2(37.0, 0.0), vec2(48.0, 13.0)),
            };
            self.spare
                .push(on(Rect::from_center_size((s.off + by).to_pos2(), size)));
        }
    }

    /// The strokes a wire is drawn with, from its output to its input: the plane each one lies
    /// on, or none for the stretch between the planes.
    fn strokes(&self, a: Sock, b: Sock) -> Vec<(Option<Plane>, Vec<Pos2>)> {
        let plane = |k| self.patch.sock(k).plane;
        let curve = |p: Plane, s0: Pos2, v0: Vec2, s1: Pos2, v1: Vec2| {
            let map = self.tipped(p);
            let (c0, c1) = (s0 + map.dir(v0), s1 + map.dir(v1));
            let at = |i: i32| {
                let t = i as f32 / 28.0;
                let u = 1.0 - t;
                (s0.to_vec2() * (u * u * u)
                    + c0.to_vec2() * (3.0 * u * u * t)
                    + c1.to_vec2() * (3.0 * u * t * t)
                    + s1.to_vec2() * (t * t * t))
                    .to_pos2()
            };
            (Some(p), (0..=28).map(at).collect::<Vec<_>>())
        };
        let (sa, sb) = (self.sock_at(a), self.sock_at(b));
        let across = (sb.x - sa.x).abs() / self.map(Sound).x.x;
        // Picture wires run sideways out of a node, as in a graph.
        let side = |k: Sock, far: f32| {
            let d = (far * 0.5).clamp(26.0, 150.0);
            vec2(if self.patch.sock(k).out { d } else { -d }, 0.0)
        };
        if plane(a) == plane(b) {
            let p = plane(a);
            if p == Sound {
                // The lowest point hangs three quarters of the sag below the sockets, and it
                // stays on the plane: below the last row there is only the edge of the window.
                let low = |k: Sock| self.patch.mods[k.0].pos.y + self.patch.sock(k).off.y;
                let room = (self.patch.extent.max.y - low(a).max(low(b)) - 6.0) / 0.75;
                let sag = (24.0 + across * 0.14).min(120.0).min(room.max(0.0));
                return vec![curve(p, sa, vec2(0.0, sag), sb, vec2(0.0, sag))];
            }
            return vec![curve(p, sa, side(a, across), sb, side(b, across))];
        }
        let (s, t) = if plane(a) == Sound { (a, b) } else { (b, a) };
        let hole = self.eyelet(s);
        let (low, high) = (self.map(Sound).at(hole), self.map(Picture).at(hole));
        let end = self.sock_at(t);
        let far = (end.x - high.x).abs() / self.map(Picture).x.x;
        let rise = vec2(
            0.0,
            -((end.y - high.y).abs() / self.map(Picture).y.y * 0.4).min(120.0),
        );
        let mut out = vec![(Some(Sound), vec![self.sock_at(s), low])];
        if !self.one_plane() || self.tilt() > 0.0 {
            out.push((None, vec![low, high]));
        }
        out.push(curve(Picture, high, rise, end, side(t, far)));
        if plane(a) == Picture {
            out.reverse();
            out.iter_mut().for_each(|(_, pts)| pts.reverse());
        }
        out
    }

    /// Picture to sound comes a video frame late, so it is drawn as beads, never as a solid line.
    fn paint_stroke(&self, p: &Painter, pts: &[Pos2], (a, b): (Sock, Sock), strong: bool) {
        let (s, t) = (self.patch.sock(a), self.patch.sock(b));
        let w = (3.4 * self.scale()).clamp(1.6, 4.0) + if strong { 1.6 } else { 0.0 };
        let c = kind_color(s.kind);
        if s.plane == Picture && t.plane == Sound {
            p.extend(Shape::dotted_line(pts, c, w * 2.3, w * 0.72));
            return;
        }
        p.line(
            pts.to_vec(),
            Stroke::new(w + 2.0, INSET.gamma_multiply(0.7)),
        );
        let c = if strong { c } else { c.gamma_multiply(0.88) };
        p.line(pts.to_vec(), Stroke::new(w, c));
    }

    /// Where wire `w` passes the plane `p`, if it is a through-wire.
    fn hole(&self, w: usize, p: Plane) -> Option<Pos2> {
        let (a, b) = self.patch.wires[w];
        let s = if self.patch.sock(a).plane == Sound {
            a
        } else {
            b
        };
        self.patch
            .crosses((a, b))
            .then(|| self.map(p).at(self.eyelet(s)))
    }

    fn paint_wires(&mut self, p: &Painter, on: Option<Plane>, only: impl Fn(&App, usize) -> bool) {
        let mut p = p.clone();
        if p.opacity() < 0.05 {
            return;
        }
        if self.lit.is_some() {
            p.multiply_opacity(0.3);
        }
        for (i, &(a, b)) in self.patch.wires.iter().enumerate() {
            if !only(self, i) {
                continue;
            }
            for (plane, pts) in self.strokes(a, b) {
                if plane == on {
                    self.paint_stroke(&p, &pts, (a, b), false);
                    self.paths.push((i, plane, pts));
                }
            }
        }
    }

    /// The eyelets of plane `plane`, each with a tag that names the far end.
    fn paint_eyelets(&mut self, p: &Painter, plane: Plane, tags: bool) {
        let mut holes: Vec<(usize, Sock, Sock, bool)> = Vec::new();
        for (i, &w) in self
            .patch
            .wires
            .iter()
            .enumerate()
            .filter(|w| self.patch.crosses(*w.1))
        {
            let late = self.patch.sock(w.0).plane == Picture;
            let (s, t) = if late { (w.1, w.0) } else { w };
            holes.push((i, s, t, late));
        }
        let pen = Pen {
            p,
            map: self.map(plane),
        };
        for &(_, s, _, _) in &holes {
            let hole = self.eyelet(s);
            let at = pen.map.at(hole);
            let r = 9.0 * (5.5 / (9.0 * pen.s())).max(1.0);
            pen.circle(hole, r, INSET, r * 0.38, STEEL);
            let c = kind_color(self.patch.sock(s).kind);
            pen.circle(hole, r * 0.45, c, 0.0, c);
            self.labels
                .push(Rect::from_center_size(at, Vec2::splat(r * 2.2 * pen.s())));
            self.marks.push((self.patch.label(s), plane, at));
        }
        let mut want = Vec::new();
        for (wire, s, t, late) in holes.into_iter().filter(|_| tags) {
            let at = pen.map.at(self.eyelet(s));
            let far = self.patch.label(if plane == Sound { t } else { s });
            let text = if late { format!("{far}  +64 ms") } else { far };
            want.push(Tag {
                wire,
                plane,
                at,
                top: at.y,
                text,
                c: plane.other().color(),
            });
        }
        self.paint_tags(p, want);
    }

    /// Tags for a set of wires. A tag touches its own wire, stands nearer to its own eyelet than to
    /// any other, and no other through-wire runs into it; it covers no name and no socket. Where
    /// there is no such place, as when the hand has zoomed or panned, there is no tag.
    fn paint_tags(&mut self, p: &Painter, want: Vec<Tag>) {
        let socket = Vec2::splat((22.0 * self.scale()).max(9.0));
        let mut keep: Vec<Rect> = self.labels.iter().chain(&self.names).copied().collect();
        keep.extend(&self.corners);
        keep.extend(
            self.spots
                .iter()
                .map(|s| Rect::from_center_size(s.1, socket)),
        );
        let mut open = Vec::new();
        for t in want {
            // An eyelet scrolled out of view would put its tag beside something else.
            let room = p.clip_rect().intersect(self.pane(t.plane));
            if t.at.x < room.min.x || t.at.x > room.max.x || t.at.y > room.max.y {
                continue;
            }
            let top = t.top.max(room.min.y);
            if t.at.y < top {
                continue;
            }
            let (through, plain): (Vec<_>, Vec<_>) = self
                .paths
                .iter()
                .filter(|x| x.0 != t.wire && x.1.is_none_or(|on| on == t.plane || self.one_plane()))
                .partition(|x| {
                    x.1.is_none_or(|on| on == t.plane) && self.patch.crosses(self.patch.wires[x.0])
                });
            let holes: Vec<Pos2> = (0..self.patch.wires.len())
                .filter(|&w| w != t.wire)
                .filter_map(|w| self.hole(w, t.plane))
                .collect();
            let mut spots = Vec::new();
            let set = |s: &str| p.layout_no_wrap(s.to_owned(), FontId::new(11.0, sans()), TX);
            let mut texts = vec![t.text.clone()];
            // On one line, or broken between words to fit a narrower place.
            for wide in [70.0, 48.0, 36.0, 0.0] {
                let mut lines: Vec<String> = Vec::new();
                for w in t.text.split_whitespace() {
                    match lines.last_mut() {
                        Some(l) if set(&format!("{l} {w}")).size().x <= wide => {
                            *l += &format!(" {w}")
                        }
                        _ => lines.push(w.to_owned()),
                    }
                }
                texts.push(lines.join("\n"));
            }
            texts.dedup();
            for text in texts {
                let g = set(&text);
                let size = g.size() + vec2(10.0, 2.0);
                // Clear of the eyelet's ring, or close to the bare upright stretch.
                let ring = 3.0 + 9.9 * self.scale().max(5.5 / 9.0);
                let mut at = Vec::new();
                let up = (t.at.y - top + 12.0) as i32;
                for i in (-12..=12).step_by(2).chain((18..=up).step_by(6)) {
                    let (far, y) = ((i as f32).abs(), t.at.y - i as f32 - size.y / 2.0);
                    let off = if y + size.y < t.at.y - ring {
                        4.0
                    } else {
                        ring
                    };
                    at.push((pos2(t.at.x + off, y), far));
                    at.push((pos2(t.at.x - off - size.x, y), far + 1.0));
                }
                for i in -8..=8 {
                    let x = t.at.x + (i as f32 / 16.0 - 0.5) * size.x;
                    let far = 10.0 + (i as f32).abs();
                    at.push((pos2(x, t.at.y + ring), far));
                    if t.top == t.at.y {
                        at.push((pos2(x, t.at.y - ring - size.y), far + 2.0));
                    }
                }
                for (min, far) in at {
                    let r = Rect::from_min_size(min, size);
                    let near = r.distance_to_pos(t.at);
                    if !room.contains_rect(r)
                        || (t.top < t.at.y && r.min.y < top)
                        || keep.iter().any(|k| k.intersects(r))
                        || holes.iter().any(|h| r.distance_to_pos(*h) <= near + 2.0)
                        || through.iter().any(|x| runs_through(&x.2, r.expand(2.0)))
                    {
                        continue;
                    }
                    let lines = 40.0 * (g.rows.len() as f32 - 1.0).powi(2);
                    let busy = self.spare.iter().any(|k| k.intersects(r)) as i32 as f32;
                    let wired = plain.iter().any(|x| runs_through(&x.2, r)) as i32 as f32;
                    spots.push((far + lines + 60.0 * busy + 100.0 * wired, r, g.clone()));
                }
            }
            spots.sort_by(|a, b| a.0.total_cmp(&b.0));
            open.push((t, spots));
        }
        // The tag with the fewest places goes first, and takes the best one that leaves every
        // other tag a place.
        while !open.is_empty() {
            open.sort_by_key(|o| std::cmp::Reverse(o.1.len()));
            let (t, spots) = open.pop().unwrap();
            let leaves = |r: Rect| {
                let free = |o: &(Tag, Vec<(f32, Rect, _)>)| {
                    o.1.is_empty() || o.1.iter().any(|s| !s.1.intersects(r))
                };
                open.iter().all(free)
            };
            let best = spots.iter().find(|s| leaves(s.1)).or(spots.first());
            let Some((_, r, g)) = best.cloned() else {
                continue;
            };
            for o in &mut open {
                o.1.retain(|s| !s.1.intersects(r));
            }
            let st = Stroke::new(1.0, t.c.gamma_multiply(0.7));
            p.rect(
                r,
                4.0,
                RACK.lerp_to_gamma(t.c, 0.13),
                st,
                StrokeKind::Inside,
            );
            p.galley(r.min + vec2(5.0, 1.0), g, TX);
            self.labels.push(r);
            self.tags.push((t.wire, t.plane, t.at, r));
        }
    }

    /// A name drawn upright on a small plate; it stays the same size at every zoom.
    fn plate(&mut self, p: &Painter, at: Pos2, text: &str, c: Color32, fill: Color32) {
        let g = p.layout_no_wrap(text.to_owned(), FontId::new(11.0, cond()), c);
        let r = Rect::from_min_size(at, g.size() + vec2(10.0, 4.0));
        if p.clip_rect().contains_rect(r) && !self.labels.iter().any(|l| l.intersects(r)) {
            self.labels.push(r);
            p.rect_filled(r, 3.0, fill);
            p.galley(r.min + vec2(5.0, 2.0), g, c);
        }
    }

    /// The name of a plane, at `at` or as far to the left of it as it takes to cover no module
    /// name and no tag.
    fn plane_name(&mut self, p: &Painter, at: Pos2, align: Align2, plane: Plane) {
        let f = FontId::new(16.0, cond());
        let g = p.layout_no_wrap(plane.name().to_owned(), f, plane.color());
        let taken: Vec<Rect> = self.names.iter().chain(&self.labels).copied().collect();
        let r = (0..80)
            .map(|i| align.anchor_size(at - vec2(12.0 * i as f32, 0.0), g.size()))
            .map(|r| r.expand2(vec2(5.0, 1.0)))
            .find(|r| !taken.iter().any(|t| t.intersects(*r)));
        let Some(r) = r else {
            return;
        };
        p.rect_filled(r, 3.0, RACK);
        p.galley(r.min + vec2(5.0, 1.0), g, plane.color());
        self.corners.push(r);
    }

    fn paint_front(&mut self, p: &Painter) {
        let top = if self.mix < 0.5 { Sound } else { Picture };
        let count = self.patch.mods.len();
        let tilt = self.tilt();
        for plane in [top.other(), top] {
            let mut p = p.clone();
            p.set_opacity(self.opacity(plane));
            let fade = p.opacity();
            if self.lean() > 0.0 {
                p.set_opacity(fade * self.lean());
                self.paint_slab(&p, plane);
                p.set_opacity(fade);
            }
            self.paint_ground(&p, plane);
            for m in 0..count {
                if self.patch.mods[m].home == Some(plane) {
                    self.paint_plain(&self.dim(&p, m, plane), m, plane);
                }
            }
            // On the plane in front wires lie over the pillars. In a flip they sink under them, as
            // the plane tips away and the pillars stand.
            let over = if plane == top {
                1.0 - self.turning()
            } else {
                0.0
            };
            if over < 1.0 {
                self.paint_wires(&p, Some(plane), |_, _| true);
            }
            // The frame and core of a pillar are painted once, at full strength: only the lower
            // half changes from one side to the other. While the Tilted pose closes, a pillar
            // still has two ends, and the far one fades as it comes in under the near one.
            let far = tilt.max((2.0 * self.turned(plane)).min(1.0));
            for m in 0..count {
                if self.patch.mods[m].home.is_some() || plane != top && tilt == 0.0 {
                    continue;
                }
                p.set_opacity(if plane == top { 1.0 } else { far });
                let mut q = self.dim(&p, m, plane);
                self.paint_pillar_frame(&q, m, plane);
                // One side is gone before the other comes: two at once cannot be read.
                q.multiply_opacity(tilt.max(2.0 * self.turned(plane) - 1.0));
                if q.opacity() > 0.0 {
                    self.paint_pillar_side(&q, m, plane);
                    self.paint_sockets(&q, m, plane);
                }
                if plane == top {
                    self.note_title(m, self.shown());
                } else {
                    p.set_opacity(tilt);
                    self.paint_column(&p, m);
                }
            }
            if plane == top {
                p.set_opacity(fade * over);
                self.paint_wires(&p, Some(plane), |_, _| true);
            } else if tilt > 0.0 {
                self.paint_eyelets(&p, plane, false);
                self.paint_wires(&p, None, |_, _| true);
            }
        }
        for m in 0..count {
            if self.patch.mods[m].home == Some(self.shown()) {
                self.note_title(m, self.shown());
            }
        }
        self.titles.sort_by_key(|t| t.0);
        if self.see == See::Connected {
            self.paint_connected(p, top.other());
        }
        let far = self.scale() < FAR;
        if far && self.lean() == 0.0 {
            self.paint_plates(p, top);
        }
        self.paint_eyelets(p, top, !far && tilt == 0.0);
        if self.peek {
            let c = self.shown().color();
            let r = self.canvas.shrink(1.5);
            p.rect_stroke(r, 0.0, Stroke::new(3.0, c), StrokeKind::Inside);
        }
    }

    /// What the selection is wired to on the plane behind, as ghosts over the panels.
    fn paint_connected(&mut self, p: &Painter, plane: Plane) {
        let mut p = p.clone();
        p.set_opacity(self.behind * (1.0 - self.weight(plane)));
        for m in 0..self.patch.mods.len() {
            if self.patch.mods[m].home != Some(plane) || !self.linked(m) {
                continue;
            }
            self.paint_plain(&p, m, plane);
            let map = self.module_map(m, plane);
            let r = Rect::from_min_size(Pos2::ZERO, self.patch.mods[m].size);
            let c = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            let st = Stroke::new(1.5, plane.color());
            let mut q = p.clone();
            q.set_opacity(1.0 - self.weight(plane));
            q.extend(Shape::dashed_line(&c.map(|v| map.at(v)), st, 6.0, 5.0));
            // The name and the wire stay readable however faint the panel is.
            let (at, name) = (map.at(Pos2::ZERO) + vec2(6.0, 4.0), self.patch.mods[m].name);
            self.plate(&q, at, name, CAP_INK, plane.color());
        }
        p.set_opacity(1.0 - self.weight(plane));
        self.paint_wires(&p, Some(plane), |a, w| a.touches(w));
    }

    fn paint_plane(&mut self, p: &Painter, plane: Plane) {
        for m in 0..self.patch.mods.len() {
            if !self.patch.mods[m].on(plane) {
                continue;
            }
            let q = self.dim(p, m, plane);
            if self.patch.mods[m].home.is_none() {
                self.paint_pillar_frame(&q, m, plane);
                self.paint_pillar_side(&q, m, plane);
                self.paint_sockets(&q, m, plane);
            } else {
                self.paint_plain(&q, m, plane);
            }
            self.note_title(m, plane);
        }
        self.paint_wires(p, Some(plane), |_, _| true);
    }

    fn paint_split(&mut self, p: &Painter) {
        for plane in [Sound, Picture] {
            let q = p.with_clip_rect(self.pane(plane));
            self.paint_ground(&q, plane);
            self.paint_plane(&q, plane);
            let far = self.scale() < FAR;
            if far {
                self.paint_plates(&q, plane);
            }
            self.paint_eyelets(&q, plane, !far);
        }
        let (top, low) = (self.pane(Picture).max.y, self.pane(Sound).min.y);
        let band = |x0: f32, x1: f32| Rect::from_min_max(pos2(x0, top), pos2(x1, low));
        let map = self.map(Sound);
        p.rect_filled(band(self.canvas.min.x, self.canvas.max.x), 0.0, RAIL);
        // The pillars and wires go through the divider, so the eye can follow a column.
        let mut names = Vec::new();
        for m in self.patch.mods.iter().filter(|m| m.home.is_none()) {
            let r = band(map.at(m.pos).x, map.at(m.rect().max).x);
            p.rect_filled(r, 0.0, STEEL.gamma_multiply(0.55));
            names.push((r.left_center() + vec2(3.0, -8.0), m.name));
        }
        for (at, name) in names {
            self.plate(p, at, name, CAP_INK, STEEL);
        }
        for &(a, b) in self.patch.wires.iter().filter(|w| self.patch.crosses(**w)) {
            let s = if self.patch.sock(a).plane == Sound {
                a
            } else {
                b
            };
            let x = map.at(self.eyelet(s)).x;
            self.paint_stroke(p, &[pos2(x, top), pos2(x, low)], (a, b), false);
        }
        for (y, plane) in [(top, Picture), (low, Sound)] {
            p.hline(self.canvas.x_range(), y, Stroke::new(2.0, plane.color()));
            let at = self.pane(plane).right_top() + vec2(-14.0, 6.0);
            self.plane_name(p, at, Align2::RIGHT_TOP, plane);
        }
    }

    fn paint_tilted(&mut self, p: &Painter) {
        self.paint_slab(p, Sound);
        self.paint_ground(p, Sound);
        self.paint_plane(p, Sound);
        self.paint_eyelets(p, Sound, false);
        self.paint_plates(p, Sound);

        // What stands between the planes, back to front.
        let mut standing: Vec<usize> = (0..self.patch.mods.len())
            .filter(|&m| self.patch.mods[m].home.is_none())
            .collect();
        standing.sort_by(|&a, &b| {
            let y = |m: usize| self.patch.mods[m].pos.y;
            y(a).total_cmp(&y(b))
        });
        for &m in &standing {
            self.paint_column(p, m);
        }
        for &m in &standing {
            self.paint_handle(p, m);
        }
        self.paint_wires(p, None, |_, _| true);
        for (a, b) in self.patch.wires.clone() {
            if let Some((_, pts)) = self.strokes(a, b).iter().find(|s| s.0.is_none()) {
                let mid = pts[0].lerp(pts[1], 0.5);
                let up = if pts[1].y < pts[0].y { -1.0 } else { 1.0 };
                let d = [vec2(-6.0, -4.0), vec2(6.0, -4.0), vec2(0.0, 6.0)];
                let d = d.map(|v| mid + vec2(v.x, v.y * up)).to_vec();
                let c = kind_color(self.patch.sock(a).kind);
                p.add(Shape::convex_polygon(d, RACK, Stroke::new(1.4, c)));
                self.labels
                    .push(Rect::from_center_size(mid, Vec2::splat(12.0)));
            }
        }

        self.paint_slab(p, Picture);
        self.paint_ground(p, Picture);
        self.paint_plane(p, Picture);
        self.paint_eyelets(p, Picture, false);
        self.paint_plates(p, Picture);
        for plane in [Sound, Picture] {
            // Beside the front edge, where no module can stand.
            let at = self.map(plane).at(self.patch.extent.right_bottom()) + vec2(18.0, 6.0);
            self.plane_name(p, at, Align2::LEFT_BOTTOM, plane);
        }
    }

    /// The tags of the upright stretches in Tilted. They stay below the picture plane.
    fn risers(&self) -> Vec<Tag> {
        let top = self.map(Picture).at(self.patch.extent.left_bottom()).y + 11.0;
        let wires = self.patch.wires.iter().enumerate();
        wires
            .filter(|w| self.patch.crosses(*w.1))
            .map(|(wire, &(a, _))| Tag {
                wire,
                plane: Sound,
                at: self.hole(wire, Sound).unwrap(),
                top,
                text: self.patch.label(a),
                c: STEEL,
            })
            .collect()
    }

    fn paint_slab(&self, p: &Painter, plane: Plane) {
        let map = self.tipped(plane);
        let e = self.patch.extent;
        let c = [
            e.left_top(),
            e.right_top(),
            e.right_bottom(),
            e.left_bottom(),
        ];
        let c = c.map(|v| map.at(v));
        let edge = plane.color().gamma_multiply(0.7);
        let t = vec2(0.0, 7.0);
        let front = vec![c[3], c[2], c[2] + t, c[3] + t];
        p.add(Shape::convex_polygon(front, edge, Stroke::NONE));
        let fill = match plane {
            Sound => rgb(0x121110),
            Picture => rgb(0x17131A).gamma_multiply(0.8),
        };
        p.add(Shape::convex_polygon(
            c.to_vec(),
            fill,
            Stroke::new(1.5, edge),
        ));
    }

    /// A pillar between the planes. Its body is thin over the sound plane, so that what stands
    /// behind it can still be seen, and solid in the gap.
    fn paint_column(&self, p: &Painter, m: usize) {
        let mut p = p.clone();
        if self.faded(m) {
            p.multiply_opacity(0.45);
        }
        let x = &self.patch.mods[m];
        let (lo, hi) = (self.map(Sound), self.map(Picture));
        let foot = x.rect();
        let (a, b) = (lo.at(foot.left_bottom()), lo.at(foot.right_bottom()));
        let (c, d) = (hi.at(foot.right_bottom()), hi.at(foot.left_bottom()));
        let (e, f) = (lo.at(foot.right_top()), hi.at(foot.right_top()));
        let steel = |a: f32| STEEL.gamma_multiply(a);
        let side = vec![b, e, f, c];
        p.add(Shape::convex_polygon(
            side,
            steel(0.07),
            Stroke::new(1.0, steel(0.35)),
        ));
        let front = Rect::from_min_max(d, b);
        p.rect_filled(front, 0.0, steel(0.08));
        p.rect_filled(self.gap(m), 0.0, steel(0.32));
        for (s, t) in [(a, d), (b, c)] {
            p.line_segment([s, t], Stroke::new(2.0, STEEL));
        }
    }

    /// The part of a pillar's front that stands between the two planes.
    fn gap(&self, m: usize) -> Rect {
        let (lo, hi) = (self.map(Sound), self.map(Picture));
        let (x, ext) = (self.patch.mods[m].rect(), self.patch.extent);
        let top = hi.at(ext.left_bottom()).y + 7.0;
        Rect::from_min_max(
            pos2(lo.at(x.left_bottom()).x, top),
            // There is no gap left once the planes overlap.
            pos2(lo.at(x.right_bottom()).x, lo.at(ext.left_top()).y.max(top)),
        )
    }

    /// The steel plate that names a pillar in the gap and moves it.
    fn paint_handle(&mut self, p: &Painter, m: usize) {
        let gap = self.gap(m);
        let x = &self.patch.mods[m];
        let (name, hue, row) = (x.name, x.hue, ((x.pos.y - ROW0) / PITCH).round());
        // Each rack row has its own height in the gap, so that the handles do not cover each
        // other when pillars of two rows share a column.
        let y = gap.min.y + 6.0 + 24.0 * row;
        let cap = Rect::from_min_size(pos2(gap.min.x + 3.0, y), vec2(gap.width() - 6.0, 20.0));
        if cap.max.y < gap.max.y {
            p.rect(
                cap,
                3.0,
                STEEL,
                Stroke::new(1.0, CAP_INK),
                StrokeKind::Inside,
            );
            let pen = Pen {
                p,
                map: Map {
                    o: Pos2::ZERO,
                    x: vec2(1.0, 0.0),
                    y: vec2(0.0, 1.0),
                },
            };
            let at = cap.left_center() + vec2(7.0, 0.0);
            pen.title(at, cap.width() - 10.0, name, CAP_INK, mono());
            let core =
                Rect::from_min_max(cap.left_bottom() + vec2(0.0, 3.0), gap.max - vec2(3.0, 5.0));
            if core.height() > 60.0 && self.patch.mods.len() < 20 {
                let shown = Module::new(name, hue, None, Pos2::ZERO, Vec2::ZERO);
                pen.image(core, &shown);
            }
            self.labels.push(cap);
            self.titles.push((m, Sound, cap));
        }
    }

    /// Names stand upright on a tilted plane.
    fn paint_plates(&mut self, p: &Painter, plane: Plane) {
        // Pillars first: where two names fight for the room, the pillar's stays.
        let mut order: Vec<usize> = (0..self.patch.mods.len()).collect();
        order.sort_by_key(|&m| self.patch.mods[m].home.is_some());
        for m in order {
            let x = &self.patch.mods[m];
            if x.on(plane) {
                let at = self.map(plane).at(x.pos) + vec2(2.0, -2.0);
                let (c, fill) = match x.home {
                    None => (CAP_INK, STEEL),
                    Some(Sound) => (x.hue, RACK),
                    Some(Picture) => (TX, RACK),
                };
                self.plate(p, at, x.name, c, fill);
            }
        }
    }

    /// The clicked wire from end to end, over everything, with the module at each end.
    /// Returns the tags of its two ends.
    fn paint_lit(&mut self, p: &Painter) -> Vec<Tag> {
        if let Some(m) = self.sel {
            for plane in [Sound, Picture] {
                if self.patch.mods[m].on(plane) && self.live(plane) {
                    let q = p.with_clip_rect(self.pane(plane));
                    let pen = Pen {
                        p: &q,
                        map: self.module_map(m, plane),
                    };
                    let r = Rect::from_min_size(Pos2::ZERO, self.patch.mods[m].size);
                    pen.rect(r.expand(3.0), 6.0, Color32::TRANSPARENT, 2.4, TX);
                }
            }
        }
        let Some((a, b)) = self.lit.map(|w| self.patch.wires[w]) else {
            return Vec::new();
        };
        let clip = |p: &Painter, plane: Option<Plane>| match plane {
            Some(x) => p.with_clip_rect(self.pane(x)),
            None => p.clone(),
        };
        for (plane, pts) in self.strokes(a, b) {
            self.paint_stroke(&clip(p, plane), &pts, (a, b), true);
        }
        let c = kind_color(self.patch.sock(a).kind);
        for k in [a, b] {
            let plane = self.patch.sock(k).plane;
            let q = clip(p, Some(plane));
            let pen = Pen {
                p: &q,
                map: self.module_map(k.0, plane),
            };
            let r = Rect::from_min_size(Pos2::ZERO, self.patch.mods[k.0].size);
            pen.rect(r.expand(3.0), 6.0, Color32::TRANSPARENT, 2.4, c);
            self.paint_socket(&pen, k);
        }
        let ends = [a, b].map(|k| {
            let at = self.sock_at(k);
            Tag {
                wire: self.lit.unwrap(),
                plane: self.patch.sock(k).plane,
                at,
                top: at.y,
                text: self.patch.label(k),
                c,
            }
        });
        ends.into()
    }

    fn paint_held(&mut self, p: &Painter) {
        let (Some(Held::Wire(from)), true) = (&self.held, self.moved) else {
            return;
        };
        let from = *from;
        let s = self.patch.sock(from);
        let c = kind_color(s.kind);
        if let Some(w) = self.target(from).and_then(|t| self.patch.fits(from, t)) {
            for (_, pts) in self.strokes(w.0, w.1) {
                self.paint_stroke(p, &pts, w, true);
            }
            let to = if w.0 == from { w.1 } else { w.0 };
            p.circle_stroke(self.sock_at(to), 13.0, Stroke::new(2.5, TX));
            return;
        }
        // Through the rail and on to the pointer, or straight to it.
        let mut pts = vec![self.sock_at(from)];
        if s.plane == Sound && self.plane_at(self.ptr) == Some(Picture) {
            let hole = self.eyelet(from);
            let mut holes = vec![self.map(Sound).at(hole)];
            if !self.one_plane() || self.tilt() > 0.0 {
                holes.push(self.map(Picture).at(hole));
            }
            for &h in &holes {
                p.circle(h, 9.0, INSET, Stroke::new(3.0, STEEL));
            }
            pts.extend(holes);
        }
        pts.push(self.ptr);
        p.line(pts.clone(), Stroke::new(6.0, INSET));
        p.line(pts, Stroke::new(4.0, c));
        p.circle(self.ptr, 6.0, c, Stroke::new(2.0, TX));
    }

    /// One line at the pointer: what is under it, or what letting go would do.
    fn hint(&self) -> Option<(String, Color32)> {
        let knob = |(m, k): (usize, usize)| {
            let k = &self.patch.mods[m].knobs[k];
            (format!("{}  {:.0} %", k.name, k.v * 100.0), TX)
        };
        match self.held {
            Some(Held::Knob(m, k)) => return Some(knob((m, k))),
            Some(Held::Wire(from)) if self.moved => {
                if let Some((a, b)) = self.target(from).and_then(|t| self.patch.fits(from, t)) {
                    let s = format!("{} \u{2192} {}", self.patch.label(a), self.patch.label(b));
                    return Some((s, TX));
                }
                let k = self.socket_at(self.ptr, self.grab_reach(), |k| k != from)?;
                let (a, b) = (self.patch.sock(from), self.patch.sock(k));
                let s = if from.0 == k.0 {
                    format!("both ends are on {}", self.patch.mods[k.0].name)
                } else if a.out == b.out {
                    format!("both are {}s", if a.out { "output" } else { "input" })
                } else {
                    format!("{} does not fit {}", kind_name(a.kind), kind_name(b.kind))
                };
                return Some((s, rgb(0xF06A5F)));
            }
            Some(_) => return None,
            None => {}
        }
        if let Some(k) = self.socket_at(self.ptr, self.grab_reach(), |_| true) {
            let s = self.patch.sock(k);
            let way = if s.out { "out" } else { "in" };
            let s = format!("{}  {} {way}", self.patch.label(k), kind_name(s.kind));
            return Some((s, TX));
        }
        if let Some(k) = self.knob_at(self.ptr) {
            return Some(knob(k));
        }
        let (m, _) = self.title_at(self.ptr)?;
        Some((self.patch.mods[m].name.to_owned(), TX))
    }

    fn paint_hint(&self, p: &Painter) {
        if !self.canvas.contains(self.ptr) {
            return;
        }
        if let Some((s, c)) = self.hint() {
            let g = p.layout_no_wrap(s, FontId::new(12.5, sans()), c);
            let size = g.size() + vec2(16.0, 8.0);
            let mut at = self.ptr + vec2(14.0, 18.0);
            at.x = at.x.min(self.canvas.max.x - size.x - 4.0);
            at.y = at.y.min(self.canvas.max.y - size.y - 4.0);
            let r = Rect::from_min_size(at, size);
            p.rect(r, 5.0, INSET, Stroke::new(1.0, LINE), StrokeKind::Inside);
            p.galley(at + vec2(8.0, 4.0), g, c);
        }
    }

    fn paint_bars(&mut self, ui: &mut egui::Ui, full: Rect) {
        let bar = Rect::from_min_size(full.min, vec2(full.width(), BAR));
        ui.painter().rect_filled(bar, 0.0, rgb(0x17181B));
        let area = egui::UiBuilder::new().max_rect(bar.shrink2(vec2(12.0, 6.0)));
        ui.scope_builder(area, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let title = format!("{}  (P)", self.patch.title);
                if ui.button(title).clicked() {
                    self.key(Key::P);
                }
                ui.add_space(18.0);
                let front = |a: &App, p| a.view == View::Front && a.front == p;
                let tabs = [
                    ("1  Sound", front(self, Sound), Key::Num1),
                    ("2  Picture", front(self, Picture), Key::Num2),
                    ("3  Tilted", self.view == View::Tilted, Key::Num3),
                    ("4  Split", self.view == View::Split, Key::Num4),
                    ("5  Peek", self.view == View::Peek, Key::Num5),
                ];
                for (i, (name, on, key)) in tabs.into_iter().enumerate() {
                    if i == 2 {
                        ui.add_space(18.0);
                        ui.colored_label(TX2, "Both:");
                    }
                    if ui.selectable_label(on, name).clicked() {
                        self.key(key);
                    }
                }
                ui.add_space(18.0);
                ui.add_enabled_ui(self.one_plane(), |ui| {
                    ui.colored_label(TX2, "Behind");
                    for see in [See::All, See::Connected, See::Off] {
                        ui.selectable_value(&mut self.see, see, format!("{see:?}"));
                    }
                    ui.spacing_mut().slider_width = 70.0;
                    ui.add(egui::Slider::new(&mut self.behind, 0.0..=1.0).fixed_decimals(2));
                });
                ui.add_space(18.0);
                ui.colored_label(TX2, format!("{:.0} %", self.scale() * 100.0));
            });
        });
        if self.peek {
            // In the bar: over the plane it would cover a pillar or a wire.
            let p = ui.painter();
            let s = "Peeking: let go of Space to go back".to_owned();
            let g = p.layout_no_wrap(s, FontId::new(13.0, cond()), CAP_INK);
            let r =
                Align2::RIGHT_CENTER.anchor_size(bar.right_center() - vec2(24.0, 0.0), g.size());
            p.rect_filled(r.expand2(vec2(10.0, 3.0)), 3.0, self.shown().color());
            p.galley(r.min, g, CAP_INK);
        }
        let foot = Rect::from_min_max(pos2(full.min.x, full.max.y - FOOT), full.max);
        ui.painter().rect_filled(foot, 0.0, rgb(0x17181B));
        if self.one_plane() {
            let at = foot.right_center() - vec2(14.0, 0.0);
            self.plane_name(ui.painter(), at, Align2::RIGHT_CENTER, self.shown());
        }
        if !self.help {
            return;
        }
        let keys = "V flip   1-5 views   B last Both   P other patch   Wheel or empty drag pan   \
                    Ctrl+wheel zoom   F fit   0 full size   C all, connected, off   [ ] behind   Esc let go   \
                    Del remove lit wire   R reset   H hide this";
        let note = match self.view {
            View::Front => {
                "Drag a title, a knob or a socket. Click a wire to light it, a module to select it. \
                 V with a wire in the hand takes it to the other plane."
            }
            View::Tilted => {
                "Tilted: a knob cannot be read here, so its value shows at the pointer. \
                 A pillar also moves by its plate between the planes. V lands on the plane under the pointer."
            }
            View::Split => {
                "Split: both panes share the sideways pan and the zoom; each scrolls up and down on its own. \
                 0 shows one rack row at full size. V opens the plane under the pointer."
            }
            View::Peek => {
                "Peek: hold Space to have the other plane in front, also with a wire in the hand; \
                 let go and you are back. The two planes are never side by side here."
            }
        };
        for (y, s, c) in [(9.0, keys, TX2), (23.0, note, TX)] {
            let at = foot.min + vec2(12.0, y);
            let f = FontId::proportional(11.0);
            ui.painter().text(at, Align2::LEFT_CENTER, s, f, c);
        }
    }
}

// ---------------------------------------------------------------- captures

struct Shot {
    name: String,
    size: Vec2,
    which: usize,
    set: Pose,
}

/// Puts a fresh app in the state to photograph.
type Pose = fn(&mut App);

struct Capture {
    dir: PathBuf,
    shots: Vec<Shot>,
    at: usize,
    frame: u32,
}

fn shots() -> Vec<Shot> {
    let views: [(&str, Pose); 5] = [
        ("1-sound", |a| a.key(Key::Num1)),
        ("2-picture", |a| a.key(Key::Num2)),
        ("3-tilted", |a| a.key(Key::Num3)),
        ("4-split", |a| a.key(Key::Num4)),
        ("5-peek-held", |a| {
            a.front = Sound;
            a.key(Key::Num5);
            a.peek = true;
        }),
    ];
    let mut out = Vec::new();
    for (patch, which, size) in [
        ("small", 0, vec2(1440.0, 900.0)),
        ("stress", 1, vec2(1440.0, 900.0)),
        ("small", 0, vec2(1280.0, 800.0)),
    ] {
        for (view, set) in views {
            let name = format!("{patch}__{view}__{}x{}", size.x, size.y);
            out.push(Shot {
                name,
                size,
                which,
                set,
            });
        }
    }
    // Moments a still of the plain view does not show.
    let extra: [(&str, usize, Pose); 13] = [
        ("small__11-flip-quarter", 0, |a| {
            a.key(Key::V);
            a.freeze = Some(0.25);
        }),
        ("small__12-flip-half", 0, |a| {
            a.key(Key::V);
            a.freeze = Some(0.5);
        }),
        ("stress__8-flip-half", 1, |a| {
            a.key(Key::V);
            a.freeze = Some(0.5);
        }),
        ("small__13-behind-connected", 0, |a| {
            a.key(Key::C);
            a.sel = Some(a.patch.find("ADSR ENVELOPE/Out").0);
        }),
        ("stress__9-behind-connected", 1, |a| {
            a.key(Key::C);
            a.sel = Some(a.patch.find("SVF B/In").0);
        }),
        ("stress__10-behind-off", 1, |a| {
            a.key(Key::C);
            a.key(Key::C);
        }),
        ("small__6-wire-in-hand", 0, |a| {
            a.key(Key::Num2);
            hold(a, "ADSR ENVELOPE/Out", "Ring~Size");
        }),
        ("small__7-tilted-wire-in-hand", 0, |a| {
            a.key(Key::Num3);
            hold(a, "ADSR ENVELOPE/Out", "Composite~Mix");
        }),
        ("small__8-tilted-lit", 0, |a| {
            a.key(Key::Num3);
            a.lit = Some(a.patch.wires.len() - 1);
        }),
        ("small__9-split-full-size", 0, |a| {
            a.key(Key::Num4);
            a.key(Key::Num0);
        }),
        ("small__10-sound-lit", 0, |a| {
            a.key(Key::Num1);
            a.lit = Some(a.patch.wires.len() - 1);
        }),
        ("stress__6-split-full-size", 1, |a| {
            a.key(Key::Num4);
            a.key(Key::Num0);
        }),
        ("stress__7-tilted-lit", 1, |a| {
            a.key(Key::Num3);
            a.lit = Some(a.patch.wires.len() - 4);
        }),
    ];
    for (name, which, set) in extra {
        out.push(Shot {
            name: format!("{name}__1440x900"),
            size: vec2(1440.0, 900.0),
            which,
            set,
        });
    }
    out
}

fn hold(a: &mut App, from: &str, to: &str) {
    a.zoom_to_fit();
    a.mix = a.front as usize as f32;
    a.held = Some(Held::Wire(a.patch.find(from)));
    a.moved = true;
    a.ptr = a.sock_at(a.patch.find(to));
}

impl App {
    fn capture(&mut self, ctx: &egui::Context) {
        let Some(mut cap) = self.capture.take() else {
            return;
        };
        for e in ctx.input(|i| i.raw.events.clone()) {
            if let Event::Screenshot { image, .. } = e {
                let [w, h] = image.size;
                let raw = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                let img = image::RgbaImage::from_raw(w as u32, h as u32, raw).unwrap();
                let file = cap.dir.join(format!("{}.png", cap.shots[cap.at].name));
                img.save(&file).unwrap();
                println!("{}", file.display());
                (cap.at, cap.frame) = (cap.at + 1, 0);
            }
        }
        ctx.request_repaint();
        let Some(shot) = cap.shots.get(cap.at) else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        };
        if cap.frame == 0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(shot.size));
            *self = App::new(shot.which);
        }
        if cap.frame > 2 && ctx.content_rect().size() != shot.size {
            cap.frame = 2;
        }
        if cap.frame == 5 {
            self.canvas =
                Rect::from_min_max(pos2(0.0, BAR), (shot.size - vec2(0.0, FOOT)).to_pos2());
            self.zoom_to_fit();
            (shot.set)(self);
        }
        // The still waits for the settled view, however fast the frames come.
        if cap.frame == 40 && !self.settled() && self.freeze.is_none() {
            cap.frame -= 1;
        }
        if cap.frame == 40 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        cap.frame += 1;
        self.capture = Some(cap);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.capture(&ui.ctx().clone());
        App::ui(self, ui);
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let capture = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => None,
        ["--capture", dir] => Some(Capture {
            dir: dir.into(),
            shots: shots(),
            at: 0,
            frame: 0,
        }),
        _ => {
            eprintln!("usage: planes_proof [--capture DIR]");
            std::process::exit(2);
        }
    };
    if let Some(c) = &capture {
        std::fs::create_dir_all(&c.dir).expect("the capture directory");
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1440.0, 900.0]),
        ..Default::default()
    };
    eframe::run_native(
        "kabl planes proof",
        options,
        Box::new(move |cc| {
            setup(&cc.egui_ctx);
            if capture.is_some() {
                cc.egui_ctx.set_pixels_per_point(1.0);
            }
            let mut app = App::new(0);
            app.capture = capture;
            Ok(Box::new(app))
        }),
    )
}

fn setup(ctx: &egui::Context) {
    kabl_ui::theme::install_fonts(ctx);
    ctx.set_visuals(egui::Visuals::dark());
    // Ctrl with plus and minus must not resize the interface under the space.
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app without a window: it gets the events a window would send.
    struct Rig {
        ctx: egui::Context,
        app: App,
        time: f64,
    }

    impl Rig {
        fn new(which: usize) -> Rig {
            let ctx = egui::Context::default();
            setup(&ctx);
            let mut rig = Rig {
                ctx,
                app: App::new(which),
                time: 1.0,
            };
            rig.frame(0.1, vec![]);
            rig
        }
        /// One frame, `later` seconds after the last. Returns what it drew.
        fn frame(&mut self, later: f64, events: Vec<Event>) -> Vec<egui::epaint::ClippedShape> {
            self.time += later;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
                time: Some(self.time),
                focused: true,
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            self.ctx.run_ui(input, |ui| app.ui(ui)).shapes
        }
        fn key(&mut self, key: Key, pressed: bool) {
            let e = Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Default::default(),
            };
            self.frame(0.016, vec![e]);
        }
        fn tap(&mut self, key: Key) {
            self.key(key, true);
            self.key(key, false);
        }
        fn button(&mut self, pos: Pos2, pressed: bool) {
            let e = Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            self.frame(0.016, vec![Event::PointerMoved(pos), e]);
        }
        fn go(&mut self, to: Pos2) {
            let from = self.app.ptr;
            for i in 1..=5 {
                let at = from.lerp(to, i as f32 / 5.0);
                self.frame(0.016, vec![Event::PointerMoved(at)]);
            }
        }
        /// Waits until a flip has ended.
        fn rest(&mut self) {
            self.frame(1.0, vec![]);
        }
    }

    fn marks(app: &App) -> Vec<(String, Pos2)> {
        let of = |m: &(String, Plane, Pos2)| (m.0.clone(), m.2);
        app.marks.iter().map(of).collect()
    }

    #[test]
    fn pillars_stand_still() {
        for which in [0, 1] {
            let mut rig = Rig::new(which);
            let start = marks(&rig.app);
            let p = &rig.app.patch;
            let want = p.mods.iter().filter(|m| m.home.is_none()).count()
                + p.wires.iter().filter(|w| p.crosses(**w)).count();
            assert_eq!(start.len(), want);
            rig.tap(Key::V);
            // Every frame of the flip at 60 a second. The brief allows a pillar to travel while
            // the planes tip, but here it stands still from the first frame to the last.
            let (mut frames, mut tipped) = (0, false);
            while rig.app.mix < 1.0 {
                rig.frame(1.0 / 60.0, vec![]);
                frames += 1;
                let app = &rig.app;
                tipped |= app.tipped(Sound).y.y < 0.4 * app.map(Sound).y.y;
                let now = marks(app);
                assert_eq!(now.len(), start.len());
                for (a, b) in start.iter().zip(&now) {
                    assert_eq!(a.0, b.0);
                    assert!(a.1.distance(b.1) <= 0.5, "{} moved: {} {}", a.0, a.1, b.1);
                }
            }
            assert!(frames > 15, "the flip took {frames} frames");
            assert!(tipped, "the planes did not pass through the tilted view");
            assert_eq!(rig.app.lean(), 0.0);
        }
    }

    #[test]
    fn tilted_hits_what_it_shows() {
        for which in [0, 1] {
            let mut rig = Rig::new(which);
            rig.tap(Key::Num3);
            let app = &rig.app;
            // Where the frame drew each socket, not where pointing expects it.
            assert_eq!(app.spots.len(), app.patch.all_socks().count());
            for &(k, painted) in &app.spots {
                let hit = app.socket_at(painted, app.grab_reach(), |_| true);
                assert_eq!(hit, Some(k), "{}", app.patch.label(k));
            }
        }
    }

    /// The first output of `plane` with a free input of the same kind on the other plane.
    fn free_pair(p: &Patch, plane: Plane) -> (Sock, Sock) {
        let free = |k: &Sock| !p.wires.iter().any(|w| w.0 == *k || w.1 == *k);
        let from = |k: &Sock| p.sock(*k).out && p.sock(*k).plane == plane;
        p.all_socks()
            .filter(from)
            .find_map(|a| {
                let to = |b: &Sock| p.sock(*b).plane != plane && free(b) && p.fits(a, *b).is_some();
                Some((a, p.all_socks().find(to)?))
            })
            .unwrap()
    }

    #[test]
    fn a_wire_crosses_in_every_view() {
        for which in [0, 1] {
            for from in [Sound, Picture] {
                for view in [Key::Num1, Key::Num3, Key::Num4, Key::Num5] {
                    let mut rig = Rig::new(which);
                    if from == Picture {
                        rig.tap(Key::V);
                    }
                    if view != Key::Num1 {
                        rig.tap(view);
                    }
                    rig.rest();
                    let (a, b) = free_pair(&rig.app.patch, from);
                    let before = rig.app.patch.wires.len();
                    rig.button(rig.app.sock_at(a), true);
                    rig.go(rig.app.canvas.center());
                    match view {
                        Key::Num1 => {
                            // Three presses in a row: the second and third during a flip.
                            for _ in 0..3 {
                                rig.tap(Key::V);
                            }
                        }
                        Key::Num5 => rig.key(Key::Space, true),
                        _ => {}
                    }
                    rig.frame(0.02, vec![]);
                    let held = matches!(rig.app.held, Some(Held::Wire(k)) if k == a);
                    assert!(held, "the wire fell out of the hand");
                    rig.go(rig.app.sock_at(b));
                    rig.rest();
                    rig.button(rig.app.sock_at(b), false);
                    rig.key(Key::Space, false);
                    let p = &rig.app.patch;
                    assert_eq!(p.wires.len(), before + 1, "{view:?} from {from:?}");
                    assert_eq!(p.wires[before], (a, b));
                    assert!(p.crosses(p.wires[before]));
                    if view == Key::Num5 {
                        assert_eq!(rig.app.shown(), from, "peeking leaves you where you were");
                    }
                }
            }
        }
    }

    #[test]
    fn a_wire_dropped_wrong_makes_nothing() {
        let mut rig = Rig::new(0);
        let p = &rig.app.patch;
        let (out, wrong) = (p.find("ADSR ENVELOPE/Out"), p.find("VCA/In"));
        let before = p.wires.len();
        let nothing = pos2(1300.0, 200.0);
        for to in [rig.app.sock_at(wrong), nothing] {
            rig.button(rig.app.sock_at(out), true);
            rig.go(to);
            rig.button(to, false);
            assert!(rig.app.held.is_none());
            assert_eq!(rig.app.patch.wires.len(), before);
        }
    }

    #[test]
    fn a_pillar_moves_as_one() {
        for which in [0, 1] {
            for view in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5] {
                let mut rig = Rig::new(which);
                rig.tap(view);
                rig.rest();
                let at = |a: &App| a.patch.mods.iter().map(|m| m.pos).collect::<Vec<_>>();
                let before = at(&rig.app);
                let m = rig.app.patch.find("SHAPE/Out").0;
                let title = rig.app.titles.iter().find(|t| t.0 == m).unwrap().2;
                let grab = title.left_center() + vec2(20.0, 0.0);
                rig.button(grab, true);
                rig.go(grab + vec2(60.0, 0.0));
                rig.button(rig.app.ptr, false);
                let after = at(&rig.app);
                let by = after[m] - before[m];
                assert!(by.x > 40.0, "{view:?}: moved by {by:?}");
                for i in (0..before.len()).filter(|&i| i != m) {
                    assert_eq!(before[i], after[i], "{}", rig.app.patch.mods[i].name);
                }
                // The frame each plane draws stands on that one position.
                for key in [Key::Num1, Key::Num2, Key::Num4] {
                    rig.tap(key);
                    rig.rest();
                    let app = &rig.app;
                    let seen: Vec<_> = app.marks.iter().filter(|k| k.0 == "SHAPE").collect();
                    assert_eq!(seen.len(), if key == Key::Num4 { 2 } else { 1 });
                    for (_, plane, s) in seen {
                        assert!(app.map(*plane).at(after[m]).distance(*s) < 0.5);
                    }
                }
            }
        }
    }

    #[test]
    fn a_click_lights_a_wire_and_a_drag_turns_a_knob() {
        for view in [Key::Num1, Key::Num3, Key::Num4, Key::Num5] {
            let mut rig = Rig::new(0);
            rig.tap(view);
            rig.rest();
            let w = rig.app.patch.wires.len() - 1;
            let hole = rig.app.eyelet(rig.app.patch.wires[w].1);
            let at = rig.app.map(Sound).at(hole) - vec2(0.0, 12.0);
            rig.button(at, true);
            rig.button(at, false);
            assert_eq!(rig.app.lit, Some(w), "{view:?}");

            let m = rig.app.patch.find("VCA/In").0;
            let off = rig.app.patch.mods[m].knobs[0].off;
            let at = rig.app.module_map(m, Sound).at(off.to_pos2());
            let was = rig.app.patch.mods[m].knobs[0].v;
            rig.button(at, true);
            rig.go(at - vec2(0.0, 30.0));
            rig.button(rig.app.ptr, false);
            let v = rig.app.patch.mods[m].knobs[0].v;
            assert!((v - was - 30.0 / 180.0).abs() < 0.01, "{view:?}: {was} {v}");
        }
    }

    #[test]
    fn behind_shows_what_is_connected() {
        for which in [0, 1] {
            for front in [Sound, Picture] {
                let mut rig = Rig::new(which);
                rig.tap(if front == Sound { Key::Num1 } else { Key::Num2 });
                rig.rest();
                let back = front.other();
                let steel = marks(&rig.app).len();
                let drawn = |a: &App| -> Vec<usize> {
                    assert_eq!(a.marks.len(), steel, "a pillar or an eyelet is missing");
                    let mut d: Vec<_> = a.drawn.iter().filter(|d| d.1 == back).collect();
                    d.sort_by_key(|d| d.0);
                    d.iter().map(|d| d.0).collect()
                };
                let mods = &rig.app.patch.mods;
                let all: Vec<usize> = (0..mods.len())
                    .filter(|&m| mods[m].home == Some(back))
                    .collect();
                assert_eq!((rig.app.see, drawn(&rig.app)), (See::All, all.clone()));

                rig.tap(Key::C);
                assert_eq!((rig.app.see, drawn(&rig.app)), (See::Connected, vec![]));
                let mut some = 0;
                for m in 0..rig.app.patch.mods.len() {
                    if !rig.app.patch.mods[m].on(front) {
                        continue;
                    }
                    // A click on the title, as by hand.
                    let title = rig.app.titles.iter().find(|t| t.0 == m).unwrap().2;
                    rig.button(title.center(), true);
                    rig.button(title.center(), false);
                    assert_eq!(rig.app.sel, Some(m));
                    let p = &rig.app.patch;
                    let wired = |&x: &usize| {
                        let ends = |w: &(Sock, Sock)| [(w.0 .0, w.1 .0), (w.1 .0, w.0 .0)];
                        p.wires.iter().flat_map(ends).any(|e| e == (m, x))
                    };
                    let want: Vec<usize> = all.iter().copied().filter(wired).collect();
                    some += want.len();
                    assert_eq!(drawn(&rig.app), want, "{}", p.mods[m].name);
                }
                assert!(some > 0);

                rig.tap(Key::C);
                assert_eq!((rig.app.see, drawn(&rig.app)), (See::Off, vec![]));
            }
        }
    }

    #[test]
    fn the_patches_start_tidy() {
        for (p, sound, picture, pillars, across) in
            [(small(), 6, 4, 3, 3), (stress(), 27, 12, 10, 12)]
        {
            let count = |h| p.mods.iter().filter(|m| m.home == h).count();
            assert_eq!(count(Some(Sound)), sound);
            assert_eq!(count(Some(Picture)), picture);
            assert_eq!(count(None), pillars);
            assert_eq!(p.wires.iter().filter(|w| p.crosses(**w)).count(), across);
            for (i, a) in p.mods.iter().enumerate() {
                assert!(p.extent.contains_rect(a.rect()), "{}", a.name);
                for k in a.knobs.iter().filter(|k| k.plane.is_none()) {
                    // The strip that names a pillar's side starts at 192.
                    let low = k.off.y + k.r + 14.0;
                    assert!(low < 192.0, "{} {} is under the strip", a.name, k.name);
                }
                for b in &p.mods[i + 1..] {
                    let share = [Sound, Picture].iter().any(|&x| a.on(x) && b.on(x));
                    let over = a.rect().shrink(1.0).intersects(b.rect().shrink(1.0));
                    assert!(!(share && over), "{} is on {}", a.name, b.name);
                }
            }
        }
    }

    #[test]
    fn the_nearest_knob_turns() {
        for which in [0, 1] {
            for view in [Key::Num1, Key::Num2, Key::Num3, Key::Num4] {
                let mut rig = Rig::new(which);
                rig.tap(view);
                rig.rest();
                let app = &rig.app;
                for p in [Sound, Picture].into_iter().filter(|&p| app.live(p)) {
                    for (m, x) in app.patch.mods.iter().enumerate().filter(|m| m.1.on(p)) {
                        for (i, k) in x.knobs.iter().enumerate() {
                            if k.plane.is_some_and(|side| side != p) {
                                continue;
                            }
                            let mid = if k.bar > 0.0 {
                                k.bar_rect().center()
                            } else {
                                k.off.to_pos2()
                            };
                            let hit = app.knob_at(app.module_map(m, p).at(mid));
                            assert_eq!(hit, Some((m, i)), "{view:?}: {} {}", x.name, k.name);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn v_from_tilted_lands_without_a_jump() {
        for which in [0, 1] {
            for (onto, again) in [(Sound, 0), (Picture, 0), (Sound, 5), (Picture, 5)] {
                let mut rig = Rig::new(which);
                rig.tap(Key::Num3);
                rig.rest();
                let over = rig.app.map(onto).at(rig.app.patch.extent.center());
                rig.go(over);
                let seen =
                    |a: &App| -> Vec<Pos2> { a.patch.all_socks().map(|k| a.sock_at(k)).collect() };
                let mut was = seen(&rig.app);
                for i in 0..60 {
                    // The second press comes while the first is still landing.
                    rig.key(Key::V, i == 0 || i == again);
                    let now = seen(&rig.app);
                    for (k, (a, b)) in rig.app.patch.all_socks().zip(was.iter().zip(&now)) {
                        let d = a.distance(*b);
                        let name = rig.app.patch.label(k);
                        // At its fastest a landing sweeps the far corner of the big patch 28.5 px
                        // a frame. Pillars never move faster. A flip tips the planes there and
                        // back in the time of one landing, so what lies on them moves up to
                        // twice as fast: 55.6 px. The old jump was 300.
                        let pillar = rig.app.patch.mods[k.0].home.is_none();
                        let most = if pillar || again == 0 { 29.0 } else { 57.0 };
                        assert!(d <= most, "onto {onto:?}, frame {i}: {name} jumped {d}");
                    }
                    was = now;
                }
                let end = if again == 0 { onto } else { onto.other() };
                assert_eq!((rig.app.view, rig.app.front), (View::Front, end));
                assert_eq!((rig.app.mix, rig.app.lean()), (end as usize as f32, 0.0));
            }
        }
    }

    #[test]
    fn pillars_stand_over_wires_in_a_flip() {
        for which in [0, 1] {
            let mut rig = Rig::new(which);
            let mut order = |mix: Option<f32>| {
                rig.app.freeze = mix;
                let drawn = rig.frame(0.0, vec![]);
                let wire = |s: &Shape| matches!(s, Shape::Path(p) if p.points.len() == 29);
                let pillar = |s: &Shape| matches!(s, Shape::Rect(r) if r.fill == rgb(0x15171A));
                let last = |f: &dyn Fn(&Shape) -> bool| drawn.iter().rposition(|s| f(&s.shape));
                (last(&wire).unwrap(), last(&pillar).unwrap())
            };
            let (wire, pillar) = order(None);
            assert!(wire > pillar, "at rest a wire hangs in front of a pillar");
            for mix in [0.5, 0.501] {
                let (wire, pillar) = order(Some(mix));
                assert!(wire < pillar, "patch {which} at {mix}");
            }
        }
    }

    #[test]
    fn a_covered_socket_is_not_hit() {
        let mut rig = Rig::new(0);
        let under = rig.app.patch.find("ADSR ENVELOPE/Out");
        let shape = rig.app.patch.find("SHAPE/Out").0;
        let at = rig.app.sock_at(under);
        let hit = |a: &App| a.socket_at(at, a.grab_reach(), |_| true);
        assert_eq!(hit(&rig.app), Some(under));
        let title = rig.app.titles.iter().find(|t| t.0 == shape).unwrap().2;
        rig.button(title.center(), true);
        rig.go(title.center() - vec2(200.0, 0.0));
        rig.button(rig.app.ptr, false);
        assert_eq!(rig.app.module_at(Sound, at), Some(shape));
        assert_eq!(hit(&rig.app), None);
        rig.button(at, true);
        assert!(!matches!(rig.app.held, Some(Held::Wire(_))));
    }

    #[test]
    fn a_refused_drop_names_the_real_reason() {
        for (key, from, to, want) in [
            (
                Key::Num2,
                "Field~Light",
                "Field~Drift",
                "both ends are on Field",
            ),
            // Wrong in two ways: the module is the one a user understands first.
            (
                Key::Num2,
                "Field~Picture",
                "Field~Drift",
                "both ends are on Field",
            ),
            (Key::Num1, "VCA/Out", "SVF FILTER/LP", "both are outputs"),
            (
                Key::Num1,
                "ADSR ENVELOPE/Out",
                "VCA/In",
                "level does not fit sound",
            ),
        ] {
            let mut rig = Rig::new(0);
            rig.tap(key);
            rig.rest();
            let (a, b) = (rig.app.patch.find(from), rig.app.patch.find(to));
            rig.button(rig.app.sock_at(a), true);
            rig.go(rig.app.sock_at(b));
            assert_eq!(rig.app.hint().map(|h| h.0).as_deref(), Some(want));
        }
    }

    /// The app at the moment capture mode takes the still, at `rate` frames a second.
    fn still(shot: Shot, rate: f64) -> App {
        let (ctx, size, name) = (egui::Context::default(), shot.size, shot.name.clone());
        setup(&ctx);
        let mut app = App::new(0);
        app.capture = Some(Capture {
            dir: PathBuf::new(),
            shots: vec![shot],
            at: 0,
            frame: 0,
        });
        for i in 0..2000 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(1.0 + i as f64 / rate),
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                app.capture(&ui.ctx().clone());
                app.ui(ui);
            });
            let shoots =
                |c: &egui::ViewportCommand| matches!(c, egui::ViewportCommand::Screenshot(_));
            if out
                .viewport_output
                .values()
                .any(|v| v.commands.iter().any(shoots))
            {
                return app;
            }
        }
        panic!("{name} was never taken");
    }

    #[test]
    fn stills_wait_for_the_flip() {
        // At 200 frames a second a count of frames is over long before the flip is.
        for shot in shots() {
            let name = shot.name.clone();
            let app = still(shot, 200.0);
            let end = app.shown() as usize as f32;
            assert_eq!(
                app.mix == end && app.lean() == 0.0,
                !name.contains("flip-"),
                "{name}"
            );
        }
    }

    /// What is wrong with the tags of the last frame.
    fn bad_tags(app: &App) -> Vec<String> {
        let p = &app.patch;
        let name = |w: usize| format!("{} to {}", p.label(p.wires[w].0), p.label(p.wires[w].1));
        let mut bad = Vec::new();
        for (i, &(w, plane, own, t)) in app.tags.iter().enumerate() {
            let mine = [p.wires[w].0, p.wires[w].1].map(|k| (p.sock(k).plane, app.sock_at(k)));
            assert!(app.hole(w, plane) == Some(own) || mine.contains(&(plane, own)));
            let near = t.distance_to_pos(own);
            let paths = |w: usize| app.paths.iter().filter(move |x| x.0 == w);
            if !(near <= 16.0
                || paths(w).any(|x| x.1.is_none() && runs_through(&x.2, t.expand(6.0))))
            {
                bad.push(format!("the tag of {} stands away from it", name(w)));
            }
            for other in (0..p.wires.len()).filter(|&o| o != w) {
                if !p.crosses(p.wires[other]) {
                    continue;
                }
                let hole = app.hole(other, plane).unwrap();
                if t.distance_to_pos(hole) <= near {
                    bad.push(format!(
                        "the tag of {} is nearer to {}",
                        name(w),
                        name(other)
                    ));
                }
                let here =
                    |x: &&(usize, Option<Plane>, Vec<Pos2>)| x.1.is_none_or(|on| on == plane);
                if paths(other).filter(here).any(|x| runs_through(&x.2, t)) {
                    bad.push(format!(
                        "{} runs through the tag of {}",
                        name(other),
                        name(w)
                    ));
                }
            }
            for (o, _, _, u) in &app.tags[..i] {
                if t.intersects(*u) {
                    bad.push(format!("the tags of {} and {} overlap", name(w), name(*o)));
                }
            }
        }
        bad
    }

    #[test]
    fn a_tag_belongs_to_one_wire() {
        let mut bad = Vec::new();
        let mut look = |what: &str, app: &App| {
            bad.extend(bad_tags(app).iter().map(|b| format!("{what}: {b}")));
        };
        for shot in shots() {
            let name = shot.name.clone();
            look(&name, &still(shot, 60.0));
        }
        for which in [0, 1] {
            for view in [Key::Num1, Key::Num2, Key::Num3, Key::Num4] {
                // As fitted, at about half size and at full size.
                for zoom in [0.0, 0.48, 1.0] {
                    let mut rig = Rig::new(which);
                    rig.tap(view);
                    rig.rest();
                    if zoom > 0.0 {
                        rig.app.fitted = false;
                        rig.app.zoom *= zoom / rig.app.scale();
                        rig.rest();
                    }
                    for lit in std::iter::once(None).chain((0..rig.app.patch.wires.len()).map(Some))
                    {
                        rig.app.lit = lit;
                        rig.rest();
                        look(
                            &format!("{which} {view:?} at {zoom}, lit {lit:?}"),
                            &rig.app,
                        );
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{} faults:\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn stills_are_tidy() {
        for shot in shots() {
            let name = shot.name.clone();
            let app = still(shot, 60.0);
            for (_, _, _, t) in &app.tags {
                let hidden = app.names.iter().any(|n| n.intersects(*t));
                assert!(!hidden, "{name}: a tag covers a module name");
                for &(k, at) in &app.spots {
                    let k = app.patch.label(k);
                    assert!(t.distance_to_pos(at) > 3.0, "{name}: a tag covers {k}");
                }
            }
            // One in the bar for a front view, else one on each plane.
            let planes = if app.one_plane() { 1 } else { 2 };
            assert_eq!(app.corners.len(), planes, "{name}");
            for c in &app.corners {
                let tags = app.tags.iter().map(|t| &t.3);
                let over = app.names.iter().chain(tags).any(|n| n.intersects(*c));
                assert!(!over, "{name}: the name of a plane covers another");
            }
            let across = app.patch.wires.iter().filter(|w| app.patch.crosses(**w));
            let across = across.count();
            let want = match app.view {
                // Panned, or too small for tags.
                View::Split if !app.fitted || app.scale() < FAR => 0,
                View::Split => 2 * across,
                // And the sound end of a lit wire, whose module may have no room for its name.
                View::Tilted if app.lit.is_some() => across + 1,
                _ => across,
            };
            assert!(app.tags.len() >= want, "{name}: a tag is missing");
            if name.contains("full-size") {
                continue;
            }
            for (w, plane, pts) in &app.paths {
                let room = plane.map_or(app.canvas, |p| app.pane(p));
                let out = pts.iter().any(|&v| !room.contains(v));
                let (a, b) = app.patch.wires[*w];
                let (a, b) = (app.patch.label(a), app.patch.label(b));
                assert!(!out, "{name}: {a} to {b} leaves the canvas");
            }
        }
    }
}
