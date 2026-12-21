//! The pilot factory presets (docs/presets/BRIEF.md): builds eight patches from the existing
//! modules, writes them under `patches/presets/`, and renders one clip per preset by playing a
//! short MIDI phrase through the real engine.
//!
//! ```sh
//! cargo run -p kabl-tools --example presets_pilot -- write patches
//! cargo run --release -p kabl-tools --example presets_pilot -- clips patches docs/presets/clips
//! ```
//!
//! Every preset names its own macros after what they do for that sound (four in the pilot, on
//! CC 20-23). Effect mixes are 0 on the module and driven by the space macro (m3), so that
//! macro at 0 is dry and the stored macro value is the baked-in wet amount.

use std::path::Path;

use basedrop::Collector;
use kabl_core::{ModuleId, PortRef, Vec2};
use kabl_engine::graph::BLOCK;
use kabl_engine::keyboard::KeyEvent;
use kabl_engine::patch_engine::{Command, PatchEngine, Timing};
use kabl_modules::builtins::Transport;
use kabl_ui::library::Meta;
use kabl_ui::perform::{BTN_PREFIX, CC_PREFIX, CUE_PADS, PIN_PREFIX, TRANSPORT};
use kabl_ui::{cues, PatchEditor};

const SR_DEFAULT: f32 = 48000.0;

/// The render rate: 48 kHz, or `PP_SR` for an A/B at another rate.
fn sr() -> f32 {
    std::env::var("PP_SR")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(SR_DEFAULT)
}

fn jack(id: ModuleId, port: &str) -> PortRef {
    PortRef::Module {
        id,
        port: port.into(),
    }
}

/// A rack under construction: modules laid out left to right, wrapping to a new row.
struct Rack {
    e: PatchEditor,
    col: f32,
    row: f32,
}

impl Rack {
    fn new() -> Self {
        Rack {
            e: PatchEditor::new(),
            col: 24.0,
            row: 20.0,
        }
    }
    fn next_row(&mut self) {
        self.row += 300.0;
        self.col = 24.0;
    }
    fn add(&mut self, kind: &str, params: &[(&str, f32)]) -> ModuleId {
        let id = self.e.add_module(
            kind,
            Vec2 {
                x: self.col,
                y: self.row,
            },
        );
        self.col += 190.0;
        for &(name, v) in params {
            self.e.set_param(id, name, v);
        }
        id
    }
    fn wire(&mut self, a: ModuleId, ap: &str, b: ModuleId, bp: &str) {
        self.e.connect(jack(a, ap), jack(b, bp));
    }
    /// Left and right inputs of a stereo module from one mono source.
    fn wire_both(&mut self, a: ModuleId, ap: &str, b: ModuleId) {
        self.wire(a, ap, b, "in");
    }
    /// A `split` of the stereo output of `a`: its `left` and `right` are the two sides.
    fn split(&mut self, a: ModuleId) -> ModuleId {
        let s = self.add("split", &[]);
        self.wire(a, "out", s, "in");
        s
    }
    /// A `join` of two mono sources into one stereo signal (its `out`).
    fn join(&mut self, l: ModuleId, r: ModuleId) -> ModuleId {
        let j = self.add("join", &[]);
        self.wire(l, "out", j, "left");
        self.wire(r, "out", j, "right");
        j
    }
    fn stereo(&mut self, a: ModuleId, b: ModuleId) {
        self.wire(a, "out", b, "in");
    }
    /// A modulation route into a knob; `amount` is the fraction of the knob's travel the
    /// source sweeps.
    fn route(&mut self, a: ModuleId, ap: &str, b: ModuleId, param: &str, amount: f32) {
        let cable = self.e.connect_route(jack(a, ap), b, param);
        self.e.set_route_amount(cable, amount, true);
    }
    /// The last stage: the output. No limiter; headroom comes from the patch gain.
    fn out_stereo(&mut self, from: ModuleId) {
        let out = self.add("out", &[]);
        self.wire(from, "out", out, "in");
    }
}

fn adsr(a: f32, d: f32, s: f32, r: f32) -> [(&'static str, f32); 4] {
    [
        ("attack_ms", a),
        ("decay_ms", d),
        ("sustain", s),
        ("release_ms", r),
    ]
}

/// A preset's four macros: the names it gives them and their stored values, on CC 20-23.
fn macros(r: &mut Rack, names: [&str; 4], values: [f32; 4]) -> ModuleId {
    let knob = r.add("macro", &[]);
    for (i, name) in names.iter().enumerate() {
        let key = format!("m{}", i + 1);
        r.e.set_label(knob, &format!("name.{key}"), Some((*name).into()));
        r.e.set_param(knob, &key, values[i]);
    }
    knob
}

/// Pins (Perform panel order) and CC numbers: transport first when the patch has a clock, the
/// cue pads next, then the four macros.
fn perform(r: &mut Rack, knob: ModuleId, clock: Option<ModuleId>, cue: Option<(ModuleId, usize)>) {
    let mut pins = Vec::new();
    if let Some(c) = clock {
        pins.push((c, TRANSPORT.to_string()));
    }
    if let Some((c, _)) = cue {
        pins.push((c, CUE_PADS.to_string()));
    }
    pins.extend((1..=4).map(|k| (knob, format!("m{k}"))));
    let mut changes = Vec::new();
    for (i, (id, key)) in pins.iter().enumerate() {
        changes.push((*id, format!("{PIN_PREFIX}{key}"), Some(i as f32)));
        if let Some(k) = key.strip_prefix('m') {
            changes.push((
                *id,
                format!("{CC_PREFIX}{key}"),
                Some(19.0 + k.parse::<f32>().unwrap()),
            ));
        }
    }
    if let Some((c, n)) = cue {
        for (i, cc) in (1..=n).zip(40..) {
            changes.push((c, format!("{BTN_PREFIX}cue.{i}"), Some(cc as f32)));
        }
    }
    r.e.set_presentation(&changes);
}

// ---- macro helpers ---------------------------------------------------------------------------

/// A range check; with `PP_LAX` set it only prints, so one run lists every spot to fix.
fn check(ok: bool, msg: String) {
    if !ok {
        if std::env::var("PP_LAX").is_ok() {
            eprintln!("RANGE {msg}");
        } else {
            panic!("{msg}");
        }
    }
}

fn param_of(kind: &str, param: &str) -> kabl_modules::ParamInfo {
    *kabl_modules::registry::info_for(kind)
        .and_then(|i| i.params.iter().find(|p| p.name == param))
        .unwrap_or_else(|| panic!("{kind}.{param}"))
}

/// Macro `m` (1-based) takes `param` from `lo` at 0 to `d` at its stored position, and on in the
/// same line to 1. The stored sound is exactly `d`; panics when the line leaves the param's range.
#[allow(clippy::too_many_arguments)]
fn span(
    r: &mut Rack,
    knob: ModuleId,
    m: usize,
    stored: f32,
    id: ModuleId,
    kind: &str,
    param: &str,
    lo: f32,
    d: f32,
) {
    let i = param_of(kind, param);
    let (n0, nd) = (i.to_norm(lo), i.to_norm(d));
    let amount = (nd - n0) / stored;
    check(
        n0 + amount <= 1.0 + 1e-3 && n0 + amount >= -1e-3,
        format!(
            "{kind}.{param}: macro {m} runs out of range ({})",
            n0 + amount
        ),
    );
    r.e.set_param(id, param, lo);
    r.route(knob, &format!("m{m}"), id, param, amount);
}

/// As `span`, with the value `hi` at macro 1 given and the value at 0 derived.
#[allow(clippy::too_many_arguments)]
fn span_hi(
    r: &mut Rack,
    knob: ModuleId,
    m: usize,
    stored: f32,
    id: ModuleId,
    kind: &str,
    param: &str,
    d: f32,
    hi: f32,
) {
    let i = param_of(kind, param);
    let (nd, n1) = (i.to_norm(d), i.to_norm(hi));
    let n0 = (nd - stored * n1) / (1.0 - stored);
    check(
        (-1e-3..=1.0 + 1e-3).contains(&n0),
        format!("{kind}.{param}: macro {m} starts out of range ({n0})"),
    );
    span(
        r,
        knob,
        m,
        stored,
        id,
        kind,
        param,
        i.from_norm(n0.clamp(0.0, 1.0)),
        d,
    );
}

/// `span` with the three values given: `lo` at macro 0, `d` at the stored position, `hi` at 1.
/// Stores the macro at the position that fits and returns it.
#[allow(clippy::too_many_arguments)]
fn span_lh(
    r: &mut Rack,
    knob: ModuleId,
    m: usize,
    id: ModuleId,
    kind: &str,
    param: &str,
    lo: f32,
    d: f32,
    hi: f32,
) -> f32 {
    let i = param_of(kind, param);
    let (n0, nd, n1) = (i.to_norm(lo), i.to_norm(d), i.to_norm(hi));
    let s = (nd - n0) / (n1 - n0);
    check(
        s > 0.02 && s < 0.98,
        format!("{kind}.{param}: stored position {s}"),
    );
    span(r, knob, m, s, id, kind, param, lo, d);
    r.e.set_param(knob, &format!("m{m}"), s);
    s
}

/// Macro `m` at 0 leaves `param` at `d`; at 1 it is `hi`.
#[allow(clippy::too_many_arguments)]
fn rise(
    r: &mut Rack,
    knob: ModuleId,
    m: usize,
    id: ModuleId,
    kind: &str,
    param: &str,
    d: f32,
    hi: f32,
) {
    let i = param_of(kind, param);
    r.e.set_param(id, param, d);
    r.route(
        knob,
        &format!("m{m}"),
        id,
        param,
        i.to_norm(hi) - i.to_norm(d),
    );
}

/// What an old route of `amount` from a macro at `stored` leaves on a param with base `base`.
fn routed(kind: &str, param: &str, base: f32, amount: f32, stored: f32) -> f32 {
    let i = param_of(kind, param);
    i.from_norm((i.to_norm(base) + stored * amount).clamp(0.0, 1.0))
}

/// A route that sits at 0 until macro `mac` of `knob` opens it, up to `depth` of the knob's
/// travel: an LFO or envelope whose depth is a macro.
#[allow(clippy::too_many_arguments)]
fn depth_route(
    r: &mut Rack,
    a: ModuleId,
    ap: &str,
    b: ModuleId,
    param: &str,
    knob: ModuleId,
    mac: &str,
    depth: f32,
) {
    let cable = r.e.connect_route(jack(a, ap), b, param);
    r.e.set_route_amount(cable, 0.0, true);
    let d =
        r.e.connect_cable_route(jack(knob, mac), cable, "amount")
            .expect("a route has a depth");
    r.e.set_route_amount(d, depth, true);
}

/// Macro `m` (stored at `stored`) takes the gain stage `id` down by `slope_db` over its whole
/// travel, keeping the stored sound: level compensation for a macro that adds or removes level.
fn trim_by(r: &mut Rack, knob: ModuleId, m: usize, id: ModuleId, stored: f32, slope_db: f32) {
    let base = r.e.state().modules[&id].params["gain_db"];
    r.e.set_param(id, "gain_db", base + slope_db * stored);
    r.route(knob, &format!("m{m}"), id, "gain_db", -slope_db / 84.0);
}

// ---- shared stages ---------------------------------------------------------------------------

/// Where the echo and the room get their mix: a macro (`m3` at the old stored value, so its
/// sound is the old one) or a fixed fraction of the old maximum.
enum Space {
    Macro(ModuleId, &'static str),
    Fixed(f32),
}

/// The tail every preset shares: a short mono-in echo (a slapback, or a tempo-synced echo when
/// `clock` is given) and a tight room, both at mix 0 until the Space macro opens them. `src` is
/// a stereo module (`left`/`right`); returns the room, whose outputs go on to the output.
#[allow(clippy::too_many_arguments)]
fn space_tail(
    r: &mut Rack,
    space: Space,
    src: ModuleId,
    echo: &[(&str, f32)],
    clock: Option<ModuleId>,
    echo_max: f32,
    room_decay_s: f32,
    room_max: f32,
) -> ModuleId {
    let delay = r.add("delay", echo);
    let verb = r.add(
        "reverb",
        &[
            ("decay_s", room_decay_s),
            ("damp_hz", 3500.0),
            ("mix", 0.0),
            ("predelay_ms", 0.0),
            ("width", 60.0),
        ],
    );
    let split = r.split(src);
    r.wire(split, "left", delay, "in");
    if let Some(c) = clock {
        r.wire(c, "gate", delay, "clock");
    }
    r.stereo(src, verb);
    r.wire(delay, "out", verb, "in");
    match space {
        Space::Macro(knob, mac) => {
            r.route(knob, mac, delay, "mix", echo_max);
            r.route(knob, mac, verb, "mix", room_max);
        }
        Space::Fixed(p) => {
            r.e.set_param(delay, "mix", 100.0 * echo_max * p);
            r.e.set_param(verb, "mix", 100.0 * room_max * p);
        }
    }
    verb
}

// ---- 1. Cinder Block: blunt, compressed mono bass --------------------------------------------

fn cinder_block() -> Rack {
    let mut r = Rack::new();
    let knob = macros(
        &mut r,
        ["Bark", "Hold", "Clamp", "Crumble"],
        [0.45, 0.50, 0.50, 0.0],
    );
    let m = r.add("midi.in", &[("mode", 1.0), ("bend", 2.0)]);
    let saw = r.add(
        "osc.va",
        &[("waveform", 2.0), ("unison", 2.0), ("detune", 9.0)],
    );
    let sub = r.add("osc.va", &[("base_hz", 130.81), ("waveform", 3.0)]);
    r.next_row();
    let mix = r.add("mixer", &[("level1", 0.6), ("level2", 0.5)]);
    // The drive saturates already (the old Grit did nothing you could hear): fixed at the old
    // stored value, 18 dB + 0.35 x 0.6 of its 36 dB travel.
    let drive = r.add(
        "drive",
        &[
            ("drive_db", routed("drive", "drive_db", 18.0, 0.35, 0.6)),
            ("trim_db", -9.0),
        ],
    );
    let lad = r.add(
        "filter.ladder",
        &[("cutoff_hz", 260.0), ("resonance", 0.3), ("drive_db", 8.0)],
    );
    // Attacks of 5 and 6 ms: the old 1 ms clicked at every note start.
    let fenv = r.add("env.adsr", &adsr(6.0, 150.0, 0.1, 80.0));
    let aenv = r.add("env.adsr", &adsr(5.0, 200.0, 0.75, 50.0));
    r.next_row();
    let vca = r.add("vca", &[("gain", 0.0)]);
    let trim = r.add("gain", &[("gain_db", 11.5)]);
    let crush = r.add(
        "bitcrusher",
        &[("bits", 9.0), ("downsample", 2.0), ("mix", 0.0)],
    );
    let comp = r.add(
        "compressor",
        &[
            ("threshold_db", -26.0),
            ("ratio", 8.0),
            ("attack_ms", 2.0),
            ("release_ms", 90.0),
            ("knee_db", 3.0),
            ("makeup_db", 9.0),
        ],
    );

    r.wire(m, "pitch", saw, "pitch");
    r.wire(m, "pitch", sub, "pitch");
    r.wire(saw, "out", mix, "in1");
    r.wire(sub, "out", mix, "in2");
    r.wire(mix, "out", drive, "in");
    r.wire(drive, "out", lad, "in");
    r.wire(m, "gate", fenv, "gate");
    r.wire(m, "gate", aenv, "gate");
    r.wire(lad, "out", vca, "in");
    r.wire(aenv, "out", vca, "cv");
    r.wire(vca, "out", trim, "in");
    r.wire_both(trim, "out", crush);
    r.stereo(crush, comp);
    // The slapback and the tight room stay at the old stored level (0.25 of 22 % and 18 %).
    let tail = space_tail(
        &mut r,
        Space::Fixed(0.25),
        comp,
        &[
            ("time_ms", 95.0),
            ("feedback", 18.0),
            ("mix", 0.0),
            ("tone_hz", 3500.0),
        ],
        None,
        0.22,
        0.45,
        0.18,
    );
    r.out_stereo(tail);

    r.route(m, "wheel", lad, "cutoff_hz", 0.25);
    // Bark: the filter opens from a dull thud to a bark and the snap of each note digs in
    // (envelope depth 0 to 0.2 at the stored position and on).
    let old = routed("filter.ladder", "cutoff_hz", 260.0, 0.5, 0.4);
    let s1 = span_lh(
        &mut r,
        knob,
        1,
        lad,
        "filter.ladder",
        "cutoff_hz",
        150.0,
        old,
        6000.0,
    );
    depth_route(&mut r, fenv, "out", lad, "cutoff_hz", knob, "m1", 0.2 / s1);
    // Hold: how long each note lasts: a short thud (60 ms decay, a low sustain) to a held,
    // sustained boom.
    span(
        &mut r, knob, 2, 0.5, aenv, "env.adsr", "decay_ms", 60.0, 200.0,
    );
    span_hi(&mut r, knob, 2, 0.5, aenv, "env.adsr", "sustain", 0.75, 1.0);
    span(
        &mut r,
        knob,
        2,
        0.5,
        aenv,
        "env.adsr",
        "release_ms",
        20.0,
        50.0,
    );
    // Clamp: a slow, punchy squeeze to a fast, flat clamp (a density macro: the level follows).
    span(
        &mut r,
        knob,
        3,
        0.5,
        comp,
        "compressor",
        "threshold_db",
        -8.0,
        -26.0,
    );
    span(&mut r, knob, 3, 0.5, comp, "compressor", "ratio", 2.0, 8.0);
    span(
        &mut r,
        knob,
        3,
        0.5,
        comp,
        "compressor",
        "attack_ms",
        12.0,
        2.0,
    );
    span(
        &mut r,
        knob,
        3,
        0.5,
        comp,
        "compressor",
        "makeup_db",
        3.0,
        9.0,
    );
    trim_by(&mut r, knob, 3, trim, 0.5, -11.0);
    // Crumble: clean at 0; a coarse digital break-up mixes in.
    rise(&mut r, knob, 4, crush, "bitcrusher", "mix", 0.0, 70.0);
    rise(&mut r, knob, 4, crush, "bitcrusher", "bits", 10.0, 6.0);
    rise(&mut r, knob, 4, crush, "bitcrusher", "downsample", 1.5, 5.0);
    perform(&mut r, knob, None, None);
    r
}

// ---- 3. Parquet Loop: a held chord as a filtered disco loop ---------------------------------

fn parquet_loop() -> Rack {
    let mut r = Rack::new();
    let knob = macros(
        &mut r,
        ["Loop", "Phase", "Squelch", "Glide"],
        [0.25, 0.50, 0.50, 0.80],
    );
    let tempo = r.add("tempo", &[]);
    // Poly with glide on: each new note slides from the nearest tone of the chord before it, so
    // a chord change moves the chord tones into each other. The Glide macro sets the time; at 0
    // it is 5 ms.
    let m = r.add(
        "midi.in",
        &[("glide", 1.0), ("glide_ms", 5.0), ("bend", 2.0)],
    );
    let a = r.add(
        "osc.va",
        &[("waveform", 2.0), ("unison", 2.0), ("detune", 8.0)],
    );
    let b = r.add("osc.va", &[("waveform", 3.0), ("fine", -7.0)]);
    r.next_row();
    let mix = r.add("mixer", &[("level1", 0.55), ("level2", 0.35)]);
    // The crunch is fixed at the old stored value (12 dB + 0.4 x 0.45 of its travel).
    let drive = r.add(
        "drive",
        &[
            ("drive_db", routed("drive", "drive_db", 12.0, 0.4, 0.45)),
            ("trim_db", -5.0),
        ],
    );
    // The filter's base (the old Cutoff) stays at its old stored value.
    let lad = r.add(
        "filter.ladder",
        &[
            (
                "cutoff_hz",
                routed("filter.ladder", "cutoff_hz", 650.0, 0.5, 0.5),
            ),
            ("resonance", 0.55),
        ],
    );
    let fenv = r.add("env.adsr", &adsr(1.0, 200.0, 0.3, 90.0));
    let aenv = r.add("env.adsr", &adsr(1.0, 400.0, 0.65, 90.0));
    let vca = r.add("vca", &[("gain", 0.0)]);
    r.next_row();
    // The filter loop: a saw LFO on the host tempo's beat closes the filter once a beat.
    let chop = r.add("lfo", &[("waveform", 2.0), ("sync", 3.0), ("rate_hz", 2.0)]);
    let trim = r.add("gain", &[("gain_db", 5.0)]);
    let phaser = r.add(
        "phaser",
        &[
            ("stages", 4.0),
            ("rate_hz", 0.5),
            ("depth", 85.0),
            ("feedback", 60.0),
            ("mix", 45.0),
        ],
    );
    let comp = r.add(
        "compressor",
        &[
            ("threshold_db", -24.0),
            ("ratio", 4.0),
            ("attack_ms", 8.0),
            ("release_ms", 100.0),
            ("makeup_db", 6.0),
        ],
    );

    r.wire(tempo, "beat", chop, "beat");
    r.wire(m, "pitch", a, "pitch");
    r.wire(m, "pitch", b, "pitch");
    r.wire(a, "out", mix, "in1");
    r.wire(b, "out", mix, "in2");
    r.wire(mix, "out", drive, "in");
    r.wire(drive, "out", lad, "in");
    r.wire(m, "gate", fenv, "gate");
    r.wire(m, "gate", aenv, "gate");
    r.wire(lad, "out", vca, "in");
    r.wire(aenv, "out", vca, "cv");
    r.wire(vca, "out", trim, "in");
    r.wire_both(trim, "out", phaser);
    r.stereo(phaser, comp);
    let tail = space_tail(
        &mut r,
        Space::Fixed(0.25),
        comp,
        // FREE: on the old swung clock the 16ths never agreed within the delay's lock window,
        // so the echo always played this time.
        &[
            ("sync", 0.0),
            ("time_ms", 370.0),
            ("feedback", 30.0),
            ("mix", 0.0),
            ("tone_hz", 4000.0),
        ],
        None,
        0.2,
        0.6,
        0.15,
    );
    r.out_stereo(tail);

    r.route(fenv, "out", lad, "cutoff_hz", 0.3);
    r.route(m, "velocity", lad, "cutoff_hz", 0.15);
    // Loop: how hard the beat-locked saw closes the filter: flat at 0, a deep pump at 1
    // (0.3 of the travel at the stored position, as before).
    depth_route(
        &mut r,
        chop,
        "out",
        lad,
        "cutoff_hz",
        knob,
        "m1",
        0.3 / 0.25,
    );
    // Phase: a plain chord, a slow shallow phaser, a fast deep ringing one.
    span(&mut r, knob, 2, 0.5, phaser, "phaser", "mix", 0.0, 45.0);
    span(&mut r, knob, 2, 0.5, phaser, "phaser", "rate_hz", 0.15, 0.5);
    span_hi(&mut r, knob, 2, 0.5, phaser, "phaser", "depth", 85.0, 100.0);
    span_hi(
        &mut r, knob, 2, 0.5, phaser, "phaser", "feedback", 60.0, 80.0,
    );
    // Squelch: the resonance of the filter, from a plain, round close to a ringing, vocal one.
    let s3 = span_lh(
        &mut r,
        knob,
        3,
        lad,
        "filter.ladder",
        "resonance",
        0.08,
        0.55,
        0.85,
    );
    trim_by(&mut r, knob, 3, trim, s3, 2.0);
    // Glide: how long a chord change takes to slide (5 ms to a slow 1.5 s).
    let old = routed("midi.in", "glide_ms", 5.0, 0.8, 0.9);
    span_lh(&mut r, knob, 4, m, "midi.in", "glide_ms", 5.0, old, 1500.0);
    perform(&mut r, knob, None, None);
    r
}

/// A sequencer lane for the drums: gates on the given 1-based steps of its 8 (two beats).
fn drum_lane(r: &mut Rack, on: &[usize]) -> ModuleId {
    let seq = r.add("seq", &[]);
    for k in 1..=8 {
        r.e.set_param(seq, &format!("g{k}"), f32::from(u8::from(on.contains(&k))));
        r.e.set_param(seq, &format!("v{k}"), 0.9);
    }
    seq
}

// ---- 7. Loading Dock: filter-house piece with cues ------------------------------------------

/// (name, [Sweep, Drive, Wash, Pump] targets, morph in beats, launch time in the clip, s)
const DROP_CUES: [(&str, [f32; 4], f32, f32); 5] = [
    ("Intro", [0.12, 0.61, 0.00, 0.70], 0.0, 0.0),
    ("Build", [0.90, 0.88, 0.65, 0.85], 12.0, 4.0),
    // The pre-drop suck: filter shut, the wash still ringing, the pump at full.
    ("Gap", [0.08, 0.00, 0.85, 1.00], 0.0, 10.0),
    ("Drop", [0.78, 0.85, 0.10, 1.00], 0.0, 12.0),
    ("Break", [0.20, 0.50, 0.60, 0.50], 4.0, 20.0),
];

/// The trim after the filter at Sweep 0 and Pump 0, and how it follows Sweep (down) and Pump (up).
const LEVEL: f32 = 14.0;
const SWEEP_COMP: f32 = 12.0;
const PUMP_COMP: f32 = 16.0;

fn loading_dock() -> Rack {
    let mut r = Rack::new();
    let knob = macros(&mut r, ["Sweep", "Stabs", "Wash", "Pump"], DROP_CUES[0].1);
    let cue = r.add("cues", &[]);
    let clock = r.add("clock", &[("bpm", 124.0), ("swing", 28.0)]);
    let bass_seq = r.add("seq", &[("length", 8.0), ("gate_len", 45.0)]);
    let stab_seq = r.add("seq", &[("length", 8.0), ("gate_len", 30.0)]);
    r.next_row();
    // Bass line: syncopated, E root with the octave and the fifth (semitones from the saw's C2).
    for (k, p) in [4.0, 4.0, 16.0, 4.0, 11.0, 4.0, 2.0, 9.0]
        .into_iter()
        .enumerate()
    {
        r.e.set_param(bass_seq, &format!("p{}", k + 1), p - 24.0);
        r.e.set_param(
            bass_seq,
            &format!("g{}", k + 1),
            [1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0][k],
        );
    }
    // Stabs on the off-beats.
    for (k, p) in [16.0, 16.0, 19.0, 16.0, 23.0, 19.0, 16.0, 14.0]
        .into_iter()
        .enumerate()
    {
        r.e.set_param(stab_seq, &format!("p{}", k + 1), p);
        r.e.set_param(
            stab_seq,
            &format!("g{}", k + 1),
            [0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0][k],
        );
    }
    let bass = r.add(
        "osc.va",
        &[("waveform", 2.0), ("unison", 2.0), ("detune", 12.0)],
    );
    let bass_env = r.add("env.adsr", &adsr(1.0, 200.0, 0.35, 60.0));
    let bass_vca = r.add("vca", &[("gain", 0.0)]);
    let stab = r.add(
        "osc.va",
        &[
            ("waveform", 3.0),
            ("pw", 35.0),
            ("unison", 2.0),
            ("detune", 10.0),
        ],
    );
    let stab_env = r.add("env.adsr", &adsr(1.0, 120.0, 0.0, 60.0));
    let stab_vca = r.add("vca", &[("gain", 0.0)]);
    r.next_row();
    let m = r.add("midi.in", &[("mode", 1.0), ("bend", 2.0)]);
    let play = r.add(
        "osc.va",
        &[("waveform", 2.0), ("unison", 2.0), ("detune", 8.0)],
    );
    let play_env = r.add("env.adsr", &adsr(2.0, 200.0, 0.6, 90.0));
    let play_vca = r.add("vca", &[("gain", 0.0)]);
    let mix = r.add(
        "mixer",
        &[("level1", 0.55), ("level2", 0.0), ("level3", 0.15)],
    );
    // The stab line has its own drive and joins after the filter, so a closed Sweep does not
    // mask it (Kosta: Stabs were not obvious at the Intro's dark filter).
    let stab_drive = r.add("drive", &[("drive_db", 14.0), ("trim_db", 3.0)]);
    let stab_gain = r.add("gain", &[("gain_db", -18.0)]);
    let after = r.add("mixer", &[("level1", 1.0), ("level2", 1.0)]);
    // The riser: pink noise the Wash macro lets in, joining after the drive (the drive turned
    // it into a loud, steady hiss even at a low Wash) and before the filter, which the Sweep
    // macro opens over it.
    let noise = r.add("noise", &[("color", 1.0)]);
    let riser = r.add("vca", &[("gain", 0.0)]);
    let post = r.add("mixer", &[("level1", 1.0), ("level2", 0.5)]);
    r.next_row();
    // Real drums (drum.kick and friends): a four-on-the-floor kick, a clap on the 2 and 4 and
    // open hats on the off-beats, each on a 2-beat sequencer lane. The kick also feeds the
    // sidechain of the compressor that ducks the music: the Pump macro is that ratio.
    let kick_seq = drum_lane(&mut r, &[1, 5]);
    let clap_seq = drum_lane(&mut r, &[5]);
    let hat_seq = drum_lane(&mut r, &[3, 7]);
    let kick = r.add(
        "drum.kick",
        &[("level_db", -3.0), ("decay_ms", 300.0), ("drive_db", 10.0)],
    );
    let clap = r.add("drum.clap", &[("level_db", -9.0)]);
    let hat = r.add("drum.hat", &[("level_db", -10.0)]);
    // The drums sit 5 dB higher than before (the whole piece was the quietest of the bank).
    let drums = r.add(
        "mixer",
        &[("level1", 0.7), ("level2", 0.31), ("level3", 0.24)],
    );
    let duck = r.add(
        "compressor",
        &[
            ("threshold_db", -34.0),
            ("ratio", 20.0),
            ("attack_ms", 1.0),
            ("release_ms", 260.0),
            ("knee_db", 3.0),
        ],
    );
    let mix_l = r.add("mixer", &[("level1", 1.0), ("level2", 1.0)]);
    let mix_r = r.add("mixer", &[("level1", 1.0), ("level2", 1.0)]);
    r.next_row();
    // The drive saturates whatever Grind does: fixed at what the old Drive left at Intro.
    let drive = r.add(
        "drive",
        &[
            ("drive_db", routed("drive", "drive_db", 20.0, 0.6, 0.30)),
            ("trim_db", -9.0),
        ],
    );
    let lad = r.add(
        "filter.ladder",
        &[("cutoff_hz", 170.0), ("resonance", 0.6), ("drive_db", 5.0)],
    );
    let trim = r.add("gain", &[("gain_db", 9.0)]);
    let comp = r.add(
        "compressor",
        &[
            ("threshold_db", -26.0),
            ("ratio", 8.0),
            ("attack_ms", 3.0),
            ("release_ms", 100.0),
            ("makeup_db", 6.0),
        ],
    );

    r.wire(clock, "gate", bass_seq, "clock");
    r.wire(clock, "reset", bass_seq, "reset");
    r.wire(clock, "gate", stab_seq, "clock");
    r.wire(clock, "reset", stab_seq, "reset");
    r.wire(bass_seq, "pitch", bass, "pitch");
    r.wire(bass_seq, "gate", bass_env, "gate");
    r.wire(bass, "out", bass_vca, "in");
    r.wire(bass_env, "out", bass_vca, "cv");
    r.wire(stab_seq, "pitch", stab, "pitch");
    r.wire(stab_seq, "gate", stab_env, "gate");
    r.wire(stab, "out", stab_vca, "in");
    r.wire(stab_env, "out", stab_vca, "cv");
    r.wire(m, "pitch", play, "pitch");
    r.wire(m, "gate", play_env, "gate");
    r.wire(play, "out", play_vca, "in");
    r.wire(play_env, "out", play_vca, "cv");
    r.wire(bass_vca, "out", mix, "in1");
    r.wire(stab_vca, "out", stab_drive, "in");
    r.wire(stab_drive, "out", stab_gain, "in");
    r.wire(stab_gain, "out", after, "in2");
    r.wire(play_vca, "out", mix, "in3");
    r.wire(mix, "out", drive, "in");
    r.wire(drive, "out", post, "in1");
    r.wire(post, "out", lad, "in");
    r.wire(lad, "out", after, "in1");
    r.wire(after, "out", trim, "in");
    r.wire_both(trim, "out", comp);
    r.wire(comp, "out", duck, "in");
    r.wire(kick, "out", duck, "sc");
    for (seq, voice, gate) in [
        (kick_seq, kick, "gate"),
        (clap_seq, clap, "gate"),
        (hat_seq, hat, "open"),
    ] {
        r.wire(clock, "gate", seq, "clock");
        r.wire(clock, "reset", seq, "reset");
        r.wire(seq, "gate", voice, gate);
        r.wire(seq, "velocity", voice, "velocity");
    }
    r.wire(kick, "out", drums, "in1");
    r.wire(clap, "out", drums, "in2");
    r.wire(hat, "out", drums, "in3");
    let tail = space_tail(
        &mut r,
        Space::Macro(knob, "m3"),
        duck,
        &[
            // A straight quarter note (was a dotted eighth: the repeats landed between the stabs,
            // on other notes of the line, and clashed), darker and with fewer repeats.
            ("sync", 4.0),
            ("time_ms", 360.0),
            ("feedback", 30.0),
            ("mix", 0.0),
            ("tone_hz", 2200.0),
        ],
        Some(clock),
        0.3,
        1.2,
        0.3,
    );
    r.e.set_param(tail, "damp_hz", 2200.0);
    // The drums join after the echo and the room, then the output.
    let split = r.split(tail);
    r.wire(split, "left", mix_l, "in1");
    r.wire(split, "right", mix_r, "in1");
    r.wire(drums, "out", mix_l, "in2");
    r.wire(drums, "out", mix_r, "in2");
    let master = r.join(mix_l, mix_r);
    let out = r.add("out", &[]);
    r.wire(master, "out", out, "in");

    // Pump: the duck threshold falls from 0 (nothing) to -57 dB at a fixed 10:1, so the first
    // step already ducks (the old ratio did 80 % of the work in the first notch).
    let pump0 = DROP_CUES[0].1[3];
    span(
        &mut r,
        knob,
        4,
        pump0,
        duck,
        "compressor",
        "threshold_db",
        0.0,
        -42.0,
    );
    // Headroom: the first beat of a run peaks above 0 dBFS with the filter open or with no duck
    // (Pump 0). The trim after the filter follows: SWEEP_COMP dB per unit of Sweep from its
    // stored value, PUMP_COMP dB per unit of Pump, so the stored (Intro) macros are unchanged.
    // PP_SWEEP0 stores another Sweep position (a masking experiment, never used for the bank).
    let sweep0 = std::env::var("PP_SWEEP0")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DROP_CUES[0].1[0]);
    r.e.set_param(knob, "m1", sweep0);
    // PP_STABS0 stores another Stabs position (for the Stabs-at-1 clip of the Wash sweep).
    if let Some(v) = std::env::var("PP_STABS0")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
    {
        r.e.set_param(knob, "m2", v);
    }
    r.e.set_param(
        trim,
        "gain_db",
        LEVEL + SWEEP_COMP * sweep0 - PUMP_COMP * pump0,
    );
    // The music compressor flattens what the trim does, so the level lives in its makeup, which
    // follows Pump: 7 dB at 0 (no duck, the loudest peaks), 13.5 dB at the stored position.
    span(
        &mut r,
        knob,
        4,
        pump0,
        comp,
        "compressor",
        "makeup_db",
        7.0,
        13.5,
    );
    // ... and falls as Sweep opens (the open filter is where the peaks are): 5 dB over the travel.
    r.e.set_param(comp, "makeup_db", 7.0 + 5.0 * DROP_CUES[0].1[0]);
    r.route(knob, "m1", comp, "makeup_db", -5.0 / 24.0);
    r.route(knob, "m1", trim, "gain_db", -SWEEP_COMP / 84.0);
    r.route(knob, "m4", trim, "gain_db", PUMP_COMP / 84.0);
    r.wire(noise, "out", riser, "in");
    r.wire(riser, "out", post, "in2");
    r.route(knob, "m3", riser, "gain", 0.9);
    r.route(knob, "m1", lad, "cutoff_hz", 0.65);
    // Stabs: the off-beat stab line sits low in the mix at the stored position (-18 dB) and the
    // macro brings it forward: the gain is a straight line in dB from -40 dB (out) at 0 to 0 dB at 1
    // (even steps, no onset), and the decay lengthens along an exponential line from 20 ms to ~280 ms.
    let stabs0 = DROP_CUES[0].1[1];
    let s2 = span_lh(
        &mut r, knob, 2, stab_gain, "gain", "gain_db", -40.0, -18.0, -4.0,
    );
    assert!((s2 - stabs0).abs() < 0.01, "Intro stabs must be {s2}");
    span(
        &mut r, knob, 2, stabs0, stab_env, "env.adsr", "decay_ms", 20.0, 100.0,
    );

    for (name, targets, beats, _) in DROP_CUES {
        let n = cues::add(&mut r.e, cue, &|_| 0).expect("cue");
        cues::rename(&mut r.e, cue, n, name);
        // The cues move macros only: both sequencers keep playing through every section.
        cues::set_target(&mut r.e, cue, n, bass_seq, None);
        cues::set_target(&mut r.e, cue, n, stab_seq, None);
        for (k, v) in targets.into_iter().enumerate() {
            cues::set_macro(&mut r.e, cue, n, knob, k as u8, Some(v));
        }
        cues::set_morph(&mut r.e, cue, n, beats);
    }
    perform(&mut r, knob, Some(clock), Some((cue, DROP_CUES.len())));
    r
}

// ---- 2. Neon Highway: legato lead ----------------------------------------------------------

fn neon_highway() -> Rack {
    let mut r = Rack::new();
    let knob = macros(
        &mut r,
        ["Open", "Pulse", "Vibrato", "Space"],
        [0.90, 0.30, 0.35, 0.60],
    );
    let m = r.add(
        "midi.in",
        &[
            ("mode", 2.0),
            ("glide", 2.0),
            ("glide_ms", 70.0),
            ("bend", 2.0),
        ],
    );
    let a = r.add(
        "osc.va",
        &[("waveform", 2.0), ("unison", 3.0), ("detune", 16.0)],
    );
    let b = r.add("osc.va", &[("waveform", 3.0), ("pw", 40.0), ("fine", 7.0)]);
    r.next_row();
    let mix = r.add("mixer", &[("level1", 0.5), ("level2", 0.35)]);
    // The old Bite (drive) stays at its old stored value.
    let drive = r.add(
        "drive",
        &[
            ("drive_db", routed("drive", "drive_db", 6.0, 0.45, 0.4)),
            ("trim_db", -3.0),
        ],
    );
    let lad = r.add(
        "filter.ladder",
        &[("cutoff_hz", 1500.0), ("resonance", 0.3), ("drive_db", 3.0)],
    );
    let env = r.add("env.adsr", &adsr(6.0, 400.0, 0.7, 280.0));
    let vca = r.add("vca", &[("gain", 0.0)]);
    r.next_row();
    let trim = r.add("gain", &[("gain_db", 9.0)]);
    let delay = r.add(
        "delay",
        &[
            ("time_ms", 375.0),
            ("feedback", 40.0),
            ("mix", 0.0),
            ("tone_hz", 4500.0),
        ],
    );
    let chorus = r.add(
        "chorus",
        &[("rate_hz", 0.6), ("depth", 40.0), ("mix", 35.0)],
    );
    let verb = r.add(
        "reverb",
        &[("decay_s", 2.2), ("damp_hz", 5000.0), ("mix", 0.0)],
    );
    let wave = r.add("lfo", &[("rate_hz", 5.2)]);
    let vibrato = r.add("vca", &[("gain", 0.0)]);
    r.wire(wave, "out", vibrato, "in");
    r.route(knob, "m3", vibrato, "gain", 1.0);

    r.wire(m, "pitch", a, "pitch");
    r.wire(m, "pitch", b, "pitch");
    r.wire(a, "out", mix, "in1");
    r.wire(b, "out", mix, "in2");
    r.wire(mix, "out", drive, "in");
    r.wire(drive, "out", lad, "in");
    r.wire(lad, "out", vca, "in");
    r.wire(m, "gate", env, "gate");
    r.wire(env, "out", vca, "cv");
    r.wire(vca, "out", trim, "in");
    r.wire(trim, "out", delay, "in");
    r.stereo(delay, chorus);
    r.stereo(chorus, verb);
    r.out_stereo(verb);

    r.route(knob, "m4", delay, "mix", 0.3);
    r.route(knob, "m4", verb, "mix", 0.3);
    r.route(m, "velocity", lad, "cutoff_hz", 0.12);
    // Open: from a dark, muffled lead (the velocity still brightens it) to a fully open one.
    span_lh(
        &mut r,
        knob,
        1,
        lad,
        "filter.ladder",
        "cutoff_hz",
        350.0,
        14000.0,
        20000.0,
    );
    // Pulse: the square pulse under the saws comes forward and thins from a round, full
    // square to a narrow, nasal pulse.
    span_hi(&mut r, knob, 2, 0.3, mix, "mixer", "level2", 0.35, 0.8);
    span(&mut r, knob, 2, 0.3, b, "osc.va", "pw", 50.0, 40.0);
    trim_by(&mut r, knob, 2, trim, 0.3, 1.0);
    // Vibrato: the depth stays at the old stored 7 ct at the stored position and reaches only
    // 20 ct at 1 (a warm lead, no seasick wobble); the rate climbs from 4.5 to 6.8 Hz.
    r.route(vibrato, "out", a, "fine", 0.10);
    r.route(vibrato, "out", b, "fine", 0.10);
    span(&mut r, knob, 3, 0.35, wave, "lfo", "rate_hz", 4.5, 5.2);
    perform(&mut r, knob, None, None);
    r
}

// ---- 5. Glass Elevator: FM keys ------------------------------------------------------------

fn glass_elevator() -> Rack {
    let mut r = Rack::new();
    let knob = macros(
        &mut r,
        ["Tine", "Ring", "Tremolo", "Space"],
        [0.60, 0.50, 0.00, 0.60],
    );
    let m = r.add("midi.in", &[("bend", 2.0)]);
    // Algorithm 1 (2 into 1, 4 into 3, 6 into 5): a mellow body pair, a bright tine pair that
    // is gone in a tenth of a second, and a soft detuned shimmer.
    let voice = r.add("osc.fm6", &[("algorithm", 1.0), ("index", 0.4)]);
    // ratio, fine, level, attack, decay, sustain, release, velocity
    let ops: [[f32; 8]; 6] = [
        [1.0, 0.0, 1.0, 1.0, 2400.0, 0.1, 260.0, 0.35],
        [1.0, 0.0, 0.9, 1.0, 650.0, 0.06, 200.0, 0.8],
        [1.0, 6.0, 0.7, 1.0, 2800.0, 0.1, 260.0, 0.35],
        [14.0, 0.0, 0.5, 0.5, 90.0, 0.0, 60.0, 0.9],
        [1.0, -5.0, 0.4, 1.0, 3200.0, 0.1, 260.0, 0.3],
        [2.0, 0.0, 0.5, 1.0, 1400.0, 0.05, 200.0, 0.6],
    ];
    for (k, op) in ops.iter().enumerate() {
        let names = [
            "ratio", "fine", "level", "attack", "decay", "sustain", "release", "vel",
        ];
        for (name, &v) in names.iter().zip(op) {
            r.e.set_param(voice, &format!("{name}{}", k + 1), v);
        }
    }
    r.next_row();
    // The old Grit and Tine filter stay where the old stored macros left them.
    let drive = r.add(
        "drive",
        &[
            ("drive_db", routed("drive", "drive_db", 0.0, 0.35, 0.25)),
            ("trim_db", -1.0),
        ],
    );
    let lad = r.add(
        "filter.ladder",
        &[
            (
                "cutoff_hz",
                routed("filter.ladder", "cutoff_hz", 5000.0, 0.3, 0.6),
            ),
            ("resonance", 0.05),
        ],
    );
    let trim = r.add("gain", &[("gain_db", LEVEL_GE)]);
    let chorus = r.add(
        "chorus",
        &[
            ("rate_hz", routed("chorus", "rate_hz", 0.7, 0.15, 0.5)),
            ("depth", 35.0),
            ("mix", 30.0),
        ],
    );
    let trem = r.add("lfo", &[("rate_hz", 4.0)]);
    let delay = r.add(
        "delay",
        &[
            ("time_ms", 375.0),
            ("feedback", 35.0),
            ("mix", 0.0),
            ("tone_hz", 6000.0),
            ("mode", 1.0),
        ],
    );
    let verb = r.add(
        "reverb",
        &[("decay_s", 3.5), ("damp_hz", 7000.0), ("mix", 0.0)],
    );

    r.wire(m, "pitch", voice, "pitch");
    r.wire(m, "gate", voice, "gate");
    r.wire(m, "velocity", voice, "velocity");
    r.wire(voice, "out", drive, "in");
    r.wire(drive, "out", lad, "in");
    r.wire(lad, "out", trim, "in");
    r.wire_both(trim, "out", chorus);
    let split = r.split(chorus);
    r.wire(split, "left", delay, "in");
    r.stereo(chorus, verb);
    r.wire(delay, "out", verb, "in");
    r.out_stereo(verb);

    r.route(knob, "m4", delay, "mix", 0.25);
    r.route(knob, "m4", verb, "mix", 0.35);
    // Tine: the bright pair of operators (a tenth of a second long) comes forward and rings.
    span(&mut r, knob, 1, 0.6, voice, "osc.fm6", "index", 0.4, 1.0);
    span(&mut r, knob, 1, 0.6, voice, "osc.fm6", "level4", 0.0, 0.5);
    span(&mut r, knob, 1, 0.6, voice, "osc.fm6", "decay4", 25.0, 90.0);
    // Ring: the body rings on like a held pedal: every decay 2.5 times longer at 1.
    for (op, d) in [
        (1, 2400.0),
        (2, 650.0),
        (3, 2800.0),
        (5, 3200.0),
        (6, 1400.0),
    ] {
        span(
            &mut r,
            knob,
            2,
            0.5,
            voice,
            "osc.fm6",
            &format!("decay{op}"),
            d * 0.4,
            d,
        );
    }
    for (op, d) in [(1, 260.0), (3, 260.0), (5, 260.0)] {
        span(
            &mut r,
            knob,
            2,
            0.5,
            voice,
            "osc.fm6",
            &format!("release{op}"),
            d * 0.4,
            d,
        );
    }
    // Tremolo: off at 0; a suitcase-piano tremolo fades in and speeds up. The gain stage rides
    // down as its depth grows, since the swing is symmetric around it.
    depth_route(
        &mut r,
        trem,
        "out",
        trim,
        "gain_db",
        knob,
        "m3",
        TREM_DEPTH / 84.0,
    );
    rise(&mut r, knob, 3, trem, "lfo", "rate_hz", 3.5, 6.5);
    trim_by(&mut r, knob, 3, trim, 0.0, TREM_DEPTH * 0.7);
    perform(&mut r, knob, None, None);
    r
}

/// The Glass Elevator gain stage, and the swing of its tremolo in dB (peak, one way).
const LEVEL_GE: f32 = 9.5;
const TREM_DEPTH: f32 = 5.0;

// ---- the bank entries and their clips -------------------------------------------------------

/// One thing that happens in a clip: a key goes down (velocity) or up.
struct Hit(f32, u8, Option<u8>);

fn on(t: f32, n: u8) -> Hit {
    Hit(t, n, Some(100))
}
fn off(t: f32, n: u8) -> Hit {
    Hit(t, n, None)
}
fn chord(t: f32, len: f32, notes: &[u8]) -> Vec<Hit> {
    notes
        .iter()
        .flat_map(|&n| [on(t, n), off(t + len, n)])
        .collect()
}

/// Seconds of one 16th at 124 BPM: the grid the keyboard phrases play on.
const S16: f32 = 60.0 / 124.0 / 4.0;

/// Notes on the 16th grid: (step, note, length in steps).
fn steps(pattern: &[(u32, u8, f32)]) -> Vec<Hit> {
    pattern
        .iter()
        .flat_map(|&(s, n, len)| {
            let t = s as f32 * S16;
            [on(t, n), off(t + len * S16 * 0.9, n)]
        })
        .collect()
}

struct Preset {
    slug: &'static str,
    name: &'static str,
    category: &'static str,
    tags: &'static [&'static str],
    description: &'static str,
    /// What to listen for in the clip.
    listen: &'static str,
    build: fn() -> Rack,
    phrase: fn() -> Vec<Hit>,
    /// Seconds of the clip.
    secs: f32,
}

fn bass_phrase() -> Vec<Hit> {
    let bar = [
        (0, 40, 1.0),
        (3, 40, 1.0),
        (6, 52, 1.0),
        (8, 40, 1.0),
        (10, 47, 1.0),
        (12, 40, 1.0),
        (14, 38, 1.0),
        (15, 40, 1.0),
    ];
    let mut p: Vec<(u32, u8, f32)> = bar.to_vec();
    p.extend(
        bar.iter()
            .map(|&(s, n, l)| (s + 16, if n == 47 { 43 } else { n }, l)),
    );
    p.extend(bar.iter().map(|&(s, n, l)| (s + 32, n, l)));
    p.extend(
        bar.iter()
            .map(|&(s, n, l)| (s + 48, if n == 52 { 55 } else { n }, l)),
    );
    steps(&p)
}

fn loop_phrase() -> Vec<Hit> {
    // Em9, then A7 an octave up, then Gmaj7 low, then Em9 again: the loop is the filter, and the
    // voicings leap far enough (up to an octave) that the glide shows on every change.
    let bar = 16.0 * S16;
    let mut v = chord(0.0, 2.0 * bar - 0.1, &[40, 47, 50, 54, 59]);
    v.extend(chord(2.0 * bar, 2.0 * bar - 0.1, &[57, 61, 64, 67, 73]));
    v.extend(chord(4.0 * bar, 2.0 * bar - 0.1, &[43, 50, 54, 59, 62]));
    v.extend(chord(6.0 * bar, 1.5 * bar, &[52, 59, 62, 66, 71]));
    v
}

fn drop_phrase() -> Vec<Hit> {
    // A hand-played line over the Drop and the Break.
    steps(&[
        (100, 76, 2.0),
        (104, 79, 2.0),
        (108, 83, 2.0),
        (112, 81, 3.0),
        (118, 79, 2.0),
        (122, 76, 4.0),
        (164, 71, 2.0),
        (168, 74, 6.0),
    ])
}

fn neon_phrase() -> Vec<Hit> {
    let mut v = Vec::new();
    for (i, &n) in [64u8, 67, 71, 69, 67, 64, 66, 71, 76, 74, 71, 67]
        .iter()
        .enumerate()
    {
        let t = i as f32 * 0.5;
        v.push(on(t, n));
        v.push(off(t + 0.58, n));
    }
    v
}

fn glass_phrase() -> Vec<Hit> {
    let mut v = Vec::new();
    for (i, &n) in [64u8, 71, 76, 74, 71, 67, 69, 71].iter().enumerate() {
        v.push(on(i as f32 * 0.45, n));
        v.push(off(i as f32 * 0.45 + 0.4, n));
    }
    v.extend(chord(3.8, 2.5, &[52, 59, 64, 67, 71]));
    v.extend(chord(6.5, 3.0, &[53, 57, 64, 69, 72]));
    v
}

// ---- Undertow: reese sub bass for hip-hop and drum and bass ----------------------------------

fn undertow() -> Rack {
    let mut r = Rack::new();
    let knob = macros(
        &mut r,
        ["Open", "Beat", "Slide", "Wobble"],
        [0.45, 0.40, 0.45, 0.40],
    );
    let m = r.add(
        "midi.in",
        &[
            ("mode", 2.0),
            ("glide", 2.0),
            ("glide_ms", 40.0),
            ("bend", 2.0),
        ],
    );
    // Two saws a few cents apart beat slowly against each other; a sine an octave down holds the weight.
    let a = r.add("osc.va", &[("waveform", 2.0), ("fine", 12.0)]);
    let b = r.add("osc.va", &[("waveform", 2.0), ("fine", -12.0)]);
    let sub = r.add("osc.va", &[("base_hz", 130.81), ("waveform", 0.0)]);
    r.next_row();
    let mix = r.add(
        "mixer",
        &[("level1", 0.45), ("level2", 0.45), ("level3", 0.5)],
    );
    // The drive (the old Weight) is fixed at its old stored value.
    let drive = r.add(
        "drive",
        &[
            ("drive_db", routed("drive", "drive_db", 8.0, 0.4, 0.35)),
            ("trim_db", -4.0),
        ],
    );
    let lad = r.add(
        "filter.ladder",
        &[("cutoff_hz", 420.0), ("resonance", 0.25)],
    );
    let fenv = r.add("env.adsr", &adsr(5.0, 600.0, 0.5, 200.0));
    let aenv = r.add("env.adsr", &adsr(5.0, 800.0, 0.9, 150.0));
    let vca = r.add("vca", &[("gain", 0.0)]);
    r.next_row();
    let trim = r.add("gain", &[("gain_db", 14.8)]);
    let comp = r.add(
        "compressor",
        &[
            ("threshold_db", -22.0),
            ("ratio", 4.0),
            ("attack_ms", 10.0),
            ("release_ms", 150.0),
            ("makeup_db", 3.0),
        ],
    );
    let verb = r.add(
        "reverb",
        &[
            ("decay_s", 0.7),
            ("damp_hz", 2500.0),
            // The room stays at the old stored mix (0.25 of travel x 0.3).
            ("mix", 7.5),
            ("predelay_ms", 0.0),
            ("width", 50.0),
        ],
    );
    let wob = r.add("lfo", &[("rate_hz", 0.4)]);
    let sweep = r.add("vca", &[("gain", 0.0)]);
    r.wire(wob, "out", sweep, "in");
    r.route(knob, "m4", sweep, "gain", 1.0);

    for o in [a, b, sub] {
        r.wire(m, "pitch", o, "pitch");
    }
    r.wire(a, "out", mix, "in1");
    r.wire(b, "out", mix, "in2");
    r.wire(sub, "out", mix, "in3");
    r.wire(mix, "out", drive, "in");
    r.wire(drive, "out", lad, "in");
    r.wire(m, "gate", fenv, "gate");
    r.wire(m, "gate", aenv, "gate");
    r.wire(lad, "out", vca, "in");
    r.wire(aenv, "out", vca, "cv");
    r.wire(vca, "out", trim, "in");
    r.wire_both(trim, "out", comp);
    r.stereo(comp, verb);
    r.out_stereo(verb);

    r.route(fenv, "out", lad, "cutoff_hz", 0.25);
    r.route(m, "wheel", lad, "cutoff_hz", 0.25);
    // Open: the filter from a closed rumble to a bright snarl.
    let old = routed("filter.ladder", "cutoff_hz", 420.0, 0.5, 0.45);
    span_lh(
        &mut r,
        knob,
        1,
        lad,
        "filter.ladder",
        "cutoff_hz",
        130.0,
        old,
        2300.0,
    );
    // Beat: the two saws pull apart, so the beating goes from a slow throb to a fast shimmer.
    span(&mut r, knob, 2, 0.40, a, "osc.va", "fine", 5.0, 18.4);
    span(&mut r, knob, 2, 0.40, b, "osc.va", "fine", -5.0, -18.4);
    // Slide: how long the bass takes to glide between overlapped notes: a quick step at 0 to a
    // long swoop at 1.
    span_lh(&mut r, knob, 3, m, "midi.in", "glide_ms", 5.0, 40.0, 900.0);
    // Wobble: a slow filter sweep (0.3 of the travel at the stored position, as before: 0.12) deepens
    // to 0.4 of the travel and speeds up from a slow roll to a wub.
    r.route(sweep, "out", lad, "cutoff_hz", 0.3);
    span(&mut r, knob, 4, 0.40, wob, "lfo", "rate_hz", 0.2, 0.4);
    perform(&mut r, knob, None, None);
    r
}

// ---- Salt Flat: slow ambient pad ------------------------------------------------------------

fn salt_flat() -> Rack {
    let mut r = Rack::new();
    let knob = macros(
        &mut r,
        ["Bloom", "Depth", "Glare", "Space"],
        [0.65, 0.0, 0.0, 0.65],
    );
    let m = r.add("midi.in", &[("bend", 2.0)]);
    let a = r.add(
        "osc.va",
        &[("waveform", 1.0), ("unison", 4.0), ("detune", 4.0)],
    );
    let b = r.add(
        "osc.va",
        &[("base_hz", 130.81), ("waveform", 1.0), ("fine", 5.0)],
    );
    r.next_row();
    let mix = r.add("mixer", &[("level1", 0.45), ("level2", 0.0)]);
    // The old Saturation and Bloom filter stay where the old stored macros left them.
    let drive = r.add(
        "drive",
        &[
            ("drive_db", routed("drive", "drive_db", 0.0, 0.4, 0.2)),
            ("trim_db", 0.0),
        ],
    );
    let lad = r.add(
        "filter.ladder",
        &[("cutoff_hz", 1400.0), ("resonance", 0.1)],
    );
    let fenv = r.add("env.adsr", &adsr(2500.0, 3000.0, 0.7, 3000.0));
    let aenv = r.add("env.adsr", &adsr(2200.0, 2000.0, 0.9, 5000.0));
    let vca = r.add("vca", &[("gain", 0.0)]);
    r.next_row();
    let trim = r.add("gain", &[("gain_db", 8.0)]);
    let chorus = r.add(
        "chorus",
        &[("rate_hz", 0.15), ("depth", 55.0), ("mix", 18.0)],
    );
    let delay = r.add(
        "delay",
        &[
            ("time_ms", 700.0),
            ("feedback", 50.0),
            ("mix", 0.0),
            ("tone_hz", 3000.0),
        ],
    );
    let verb = r.add(
        "reverb",
        &[
            ("decay_s", 9.0),
            ("damp_hz", 4500.0),
            ("mix", 0.0),
            ("predelay_ms", 40.0),
        ],
    );
    // Slow filter drift at a fixed depth.
    let drift = r.add("lfo", &[("rate_hz", 0.08)]);

    for o in [a, b] {
        r.wire(m, "pitch", o, "pitch");
    }
    r.wire(a, "out", mix, "in1");
    r.wire(b, "out", mix, "in2");
    r.wire(mix, "out", drive, "in");
    r.wire(drive, "out", lad, "in");
    r.wire(m, "gate", fenv, "gate");
    r.wire(m, "gate", aenv, "gate");
    r.wire(lad, "out", vca, "in");
    r.wire(aenv, "out", vca, "cv");
    r.wire(vca, "out", trim, "in");
    r.wire_both(trim, "out", chorus);
    let split = r.split(chorus);
    r.wire(split, "left", delay, "in");
    r.stereo(chorus, verb);
    r.wire(delay, "out", verb, "in");
    r.out_stereo(verb);

    r.route(fenv, "out", lad, "cutoff_hz", 0.25);
    r.route(drift, "out", lad, "cutoff_hz", 0.15);
    r.route(knob, "m4", delay, "mix", 0.3);
    r.route(knob, "m4", verb, "mix", 0.6);
    // Space adds tail energy: the trim rides down 2 dB over the travel (it is not a level macro).
    trim_by(&mut r, knob, 4, trim, 0.65, 2.0);
    // Bloom: each chord leans in over a fraction of a second at 0 to a slow 6 s bloom at 1, and
    // the tail lengthens with it (the filter envelope follows the amp).
    let s1 = span_lh(
        &mut r,
        knob,
        1,
        aenv,
        "env.adsr",
        "attack_ms",
        300.0,
        2200.0,
        6500.0,
    );
    span(
        &mut r,
        knob,
        1,
        s1,
        fenv,
        "env.adsr",
        "attack_ms",
        350.0,
        2500.0,
    );
    span(
        &mut r,
        knob,
        1,
        s1,
        aenv,
        "env.adsr",
        "release_ms",
        1500.0,
        5000.0,
    );
    // Depth: clean at 0; a triangle an octave down fills in the floor under the chord.
    rise(&mut r, knob, 2, mix, "mixer", "level2", 0.0, 0.6);
    trim_by(&mut r, knob, 2, trim, 0.0, 8.0);
    // Glare: the filter from a dark, close haze to the stored bright open sound (7.9 kHz) and
    // on to a glassy 16 kHz.
    let old = routed("filter.ladder", "cutoff_hz", 1400.0, 0.5, 0.5);
    span_lh(
        &mut r,
        knob,
        3,
        lad,
        "filter.ladder",
        "cutoff_hz",
        300.0,
        old,
        16000.0,
    );
    perform(&mut r, knob, None, None);
    r
}

// ---- Boxwood: FM mallet pluck ---------------------------------------------------------------

fn boxwood() -> Rack {
    let mut r = Rack::new();
    let knob = macros(
        &mut r,
        ["Mallet", "Ring", "Metal", "Space"],
        [0.50, 0.50, 0.00, 0.45],
    );
    let m = r.add("midi.in", &[("bend", 2.0)]);
    // The old Brightness (FM index and filter), Warmth (drive) and Chorus stay where the old
    // stored macros left them.
    let voice = r.add(
        "osc.fm6",
        &[
            ("algorithm", 1.0),
            ("index", routed("osc.fm6", "index", 0.6, 0.5, 0.6)),
        ],
    );
    // ratio, fine, level, attack, decay, sustain, release, velocity: a wooden bar, a bright
    // overtone that is gone at once, and a click.
    let ops: [[f32; 8]; 6] = [
        [1.0, 0.0, 1.0, 0.5, 700.0, 0.0, 150.0, 0.3],
        [4.0, 0.0, 0.6, 0.5, 90.0, 0.0, 50.0, 0.8],
        [1.0, 3.0, 0.5, 0.5, 520.0, 0.0, 130.0, 0.3],
        [10.0, 0.0, 0.4, 0.5, 30.0, 0.0, 20.0, 0.9],
        [2.0, 0.0, 0.3, 0.5, 320.0, 0.0, 100.0, 0.3],
        [1.0, 0.0, 0.3, 0.5, 260.0, 0.0, 100.0, 0.4],
    ];
    for (k, op) in ops.iter().enumerate() {
        let names = [
            "ratio", "fine", "level", "attack", "decay", "sustain", "release", "vel",
        ];
        for (name, &v) in names.iter().zip(op) {
            r.e.set_param(voice, &format!("{name}{}", k + 1), v);
        }
    }
    r.next_row();
    let drive = r.add(
        "drive",
        &[
            ("drive_db", routed("drive", "drive_db", 0.0, 0.35, 0.2)),
            ("trim_db", 0.0),
        ],
    );
    let lad = r.add(
        "filter.ladder",
        &[
            (
                "cutoff_hz",
                routed("filter.ladder", "cutoff_hz", 5000.0, 0.3, 0.6),
            ),
            ("resonance", 0.05),
        ],
    );
    let trim = r.add("gain", &[("gain_db", 8.0)]);
    let chorus = r.add(
        "chorus",
        &[
            ("rate_hz", routed("chorus", "rate_hz", 0.5, 0.15, 0.4)),
            ("depth", 30.0),
            ("mix", 24.0),
        ],
    );
    let delay = r.add(
        "delay",
        &[
            ("time_ms", 280.0),
            ("feedback", 30.0),
            ("mix", 0.0),
            ("tone_hz", 5000.0),
        ],
    );
    let verb = r.add(
        "reverb",
        &[("decay_s", 1.8), ("damp_hz", 6000.0), ("mix", 0.0)],
    );

    r.wire(m, "pitch", voice, "pitch");
    r.wire(m, "gate", voice, "gate");
    r.wire(m, "velocity", voice, "velocity");
    r.wire(voice, "out", drive, "in");
    r.wire(drive, "out", lad, "in");
    r.wire(lad, "out", trim, "in");
    r.wire_both(trim, "out", chorus);
    let split = r.split(chorus);
    r.wire(split, "left", delay, "in");
    r.stereo(chorus, verb);
    r.wire(delay, "out", verb, "in");
    r.out_stereo(verb);

    r.route(knob, "m4", delay, "mix", 0.2);
    r.route(knob, "m4", verb, "mix", 0.35);
    // Mallet: a soft felt mallet (a dull knock) to a hard wooden one (a bright, long overtone
    // and a sharp click).
    span(&mut r, knob, 1, 0.5, voice, "osc.fm6", "level2", 0.2, 0.6);
    span(&mut r, knob, 1, 0.5, voice, "osc.fm6", "decay2", 30.0, 90.0);
    span_hi(&mut r, knob, 1, 0.5, voice, "osc.fm6", "attack2", 0.5, 0.1);
    span(&mut r, knob, 1, 0.5, voice, "osc.fm6", "level4", 0.0, 0.4);
    span(&mut r, knob, 1, 0.5, voice, "osc.fm6", "decay4", 12.0, 30.0);
    trim_by(&mut r, knob, 1, trim, 0.5, -2.0);
    // Ring: the bar rings on, from a dry knock to a vibraphone: every body decay 2.9 times longer.
    for (op, d, rel) in [
        (1, 700.0, 150.0),
        (3, 520.0, 130.0),
        (5, 320.0, 100.0),
        (6, 260.0, 100.0),
    ] {
        span(
            &mut r,
            knob,
            2,
            0.5,
            voice,
            "osc.fm6",
            &format!("decay{op}"),
            d * 0.35,
            d,
        );
        span(
            &mut r,
            knob,
            2,
            0.5,
            voice,
            "osc.fm6",
            &format!("release{op}"),
            rel * 0.35,
            rel,
        );
    }
    // Metal: clean at 0; the overtones slide off the harmonics (a wooden bar to a struck
    // metal one) without moving the note itself.
    rise(&mut r, knob, 3, voice, "osc.fm6", "fine2", 0.0, 600.0);
    rise(&mut r, knob, 3, voice, "osc.fm6", "fine4", 0.0, 600.0);
    rise(&mut r, knob, 3, voice, "osc.fm6", "fine5", 0.0, 600.0);
    perform(&mut r, knob, None, None);
    r
}

fn undertow_phrase() -> Vec<Hit> {
    // Half-time: long low notes, two overlapped so the glide slides.
    vec![
        on(0.0, 28),
        off(2.0, 28),
        on(1.9, 31),
        off(3.6, 31),
        on(4.0, 26),
        off(5.6, 26),
        on(5.5, 33),
        off(7.5, 33),
        on(8.0, 28),
        off(10.0, 28),
    ]
}

fn salt_phrase() -> Vec<Hit> {
    let mut v = chord(0.0, 5.0, &[50, 57, 62, 65, 69]);
    v.extend(chord(5.0, 5.0, &[46, 53, 58, 62, 65]));
    v.extend(chord(10.0, 6.0, &[48, 55, 60, 64, 67]));
    v
}

fn boxwood_phrase() -> Vec<Hit> {
    let mut v = Vec::new();
    let line = [
        60u8, 64, 67, 72, 71, 67, 64, 62, 60, 64, 67, 71, 69, 65, 62, 60,
    ];
    for (i, &n) in line.iter().enumerate() {
        let t = i as f32 * 0.25;
        v.push(on(t, n));
        v.push(off(t + 0.2, n));
    }
    v.extend(chord(4.2, 1.5, &[48, 55, 64]));
    v.extend(chord(5.8, 2.0, &[50, 57, 65]));
    v
}

fn presets() -> Vec<Preset> {
    vec![
        Preset {
            slug: "cinder-block",
            name: "Cinder Block",
            category: "Bass",
            tags: &["mono", "distorted", "compressed", "french touch", "signature"],
            description: "A blunt mono bass: two saws over a square sub, hit with 18 dB of drive, a filter that closes on every note and a compressor squeezing it flat. No wobble, just dirt. Play short, off-beat notes. Bark opens the filter from a dull thud to a bark (the mod wheel does too), Hold sets how long each note lasts, Clamp squeezes the compressor from a punchy squeeze to a flat clamp, Crumble breaks the note up into coarse digital grit.",
            listen: "The blunt, flattened attack and the dry, steady dirt: nothing moves on its own; Clamp and Crumble make it nastier.",
            build: cinder_block,
            phrase: bass_phrase,
            secs: 9.0,
        },
        Preset {
            slug: "parquet-loop",
            name: "Parquet Loop",
            category: "Keys",
            tags: &["poly", "filtered", "phased", "disco", "122bpm", "signature"],
            description: "Hold a chord and it becomes a filtered disco loop: saws and pulse into crunch, a resonant filter that closes on every beat in time with the host, a four-stage phaser and a compressor. Notes slide into each other: change chords and the voices glide. Loop sets how hard the beat closes the filter (flat at 0), Phase brings in the phaser from nothing to a fast, deep, ringing one, Squelch sets how hard the filter rings (its resonance), Glide sets how long the slide takes (all the way down, notes just step).",
            listen: "The filter closing on the beat under a held chord, and the chord tones sliding into the next chord; Glide down removes the slide.",
            build: parquet_loop,
            phrase: loop_phrase,
            secs: 15.0,
        },
        Preset {
            slug: "loading-dock",
            name: "Loading Dock",
            category: "Groove",
            tags: &["sequenced", "cues", "drums", "drop", "124bpm", "filter house", "signature"],
            description: "A self-playing filter-house piece at 124 BPM with swing: a four-on-the-floor kick with a clap and open hats, a bass and a stab line that duck hard to the kick through the compressor sidechain, a resonant filter, a noise riser and a hand-played voice on top. Five cues: Intro (filter shut, dry, silent until Run), Build (the filter opens over three bars as the riser and the wash rise), Gap (everything shut but the wash), Drop (drive and pump at full), Break (back down, wet). Press Run, then launch the cues with the pads or CC 40-44; turn a macro to take over. Sweep opens the filter, Stabs brings the off-beat stab line in and lets it ring, Wash brings in the riser, the echo and the room, Pump sets how deep the kick ducks the bass and stabs.",
            listen: "The filter and riser rising through the Build, the gap, the Drop landing with the pump at full, and the Break pulling back to a dark loop.",
            build: loading_dock,
            phrase: drop_phrase,
            secs: 30.0,
        },
        Preset {
            slug: "glass-elevator",
            name: "Glass Elevator",
            category: "Keys",
            tags: &["poly", "fm", "electric piano", "bell", "pop"],
            description: "A six-operator FM electric piano with a glassy tine that fades in a tenth of a second, over a mellow body. Velocity brightens it. Tine brings the glassy tine forward and lets it ring, Ring lets the body ring on, Tremolo fades in a suitcase-piano tremolo, Space adds ping-pong echo and room.",
            listen: "The tine on the attack against the mellow tail, and Tremolo fading in on held chords.",
            build: glass_elevator,
            phrase: glass_phrase,
            secs: 11.0,
        },
        Preset {
            slug: "undertow",
            name: "Undertow",
            category: "Bass",
            tags: &["mono", "reese", "sub", "glide", "drum and bass", "hip-hop"],
            description: "A reese sub bass: two saws a few cents apart beating slowly against each other over a sine an octave down, through a gentle drive and a low-pass filter, with a short glide between overlapped notes. Play long low notes. Open opens the filter, Beat pulls the two saws apart so the beating speeds up, Slide sets how long the bass glides between overlapped notes, Wobble fades in a slow filter sweep that speeds up to a wub.",
            listen: "The slow beating and the weight of the sub; raise Slide for long swoops, raise Beat and it speeds up, raise Wobble and the filter starts to wub.",
            build: undertow,
            phrase: undertow_phrase,
            secs: 11.0,
        },
        Preset {
            slug: "salt-flat",
            name: "Salt Flat",
            category: "Pad",
            tags: &["poly", "ambient", "cinematic", "slow", "evolving"],
            description: "A slow, wide ambient pad: soft triangle stacks with a slow filter bloom, a light chorus, a long echo and a long room. Hold open chords and let them breathe. It starts clean. Bloom stretches each chord's swell from a quick lean to a slow 6 s bloom, Depth brings in a triangle an octave below, Glare opens the pad from a dark, close haze to a glassy shine, Space is the echo and the room.",
            listen: "The slow bloom of each chord and the long tail that carries into the next; then pull Glare down for a dark, close haze.",
            build: salt_flat,
            phrase: salt_phrase,
            secs: 18.0,
        },
        Preset {
            slug: "boxwood",
            name: "Boxwood",
            category: "Pluck",
            tags: &["poly", "mallet", "fm", "wooden", "velocity"],
            description: "An FM mallet, like a wooden bar: a round body with a bright overtone that vanishes at once and a small click. Velocity brings out the overtone. Mallet goes from a soft felt mallet to a hard wooden one, Ring lets the bar ring on like a vibraphone, Metal slides the overtones off the harmonics into a struck metal bar, Space adds an echo and a medium room.",
            listen: "The click and the wooden ring of each note; then Metal for a struck bar and Ring for a long vibraphone tail.",
            build: boxwood,
            phrase: boxwood_phrase,
            secs: 9.0,
        },
        Preset {
            slug: "neon-highway",
            name: "Neon Highway",
            category: "Lead",
            tags: &["mono", "legato", "glide", "bright", "synthwave", "80s"],
            description: "A wide mono lead for late-night driving: a detuned saw stack and a pulse, a light drive, a ladder filter that opens with velocity, chorus, a dotted echo and a room. Legato notes glide. Open brightens it from muffled to fully open, Pulse brings the nasal square pulse forward under the saws, Vibrato fades in a vibrato that speeds up as it deepens, Space adds echo and room.",
            listen: "The glide between overlapped notes and the echo trailing each phrase; Pulse for the nasal square under the saws.",
            build: neon_highway,
            phrase: neon_phrase,
            secs: 9.0,
        },
    ]
}

impl Rack {
    /// Adds `db` to every gain stage's `gain_db`.
    fn trim(&mut self, db: f32) {
        let gains: Vec<_> = self
            .e
            .state()
            .modules
            .iter()
            .filter(|(_, m)| m.kind == "gain")
            .map(|(&id, m)| (id, m.params.get("gain_db").copied().unwrap_or(0.0)))
            .collect();
        for (id, g) in gains {
            self.e.set_param(id, "gain_db", g + db);
        }
    }
}

include!("preset_trims.inc");

fn write_wav(path: &Path, left: &[f32], right: &[f32]) {
    // `PP_F32` writes 32-bit float, for measuring without the 16-bit step.
    let float = std::env::var("PP_F32").is_ok();
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: sr() as u32,
        bits_per_sample: if float { 32 } else { 16 },
        sample_format: if float {
            hound::SampleFormat::Float
        } else {
            hound::SampleFormat::Int
        },
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for (l, r) in left.iter().zip(right) {
        for s in [l, r] {
            if float {
                w.write_sample(*s).unwrap();
            } else {
                w.write_sample((s.clamp(-1.0, 1.0) * 32767.0) as i16)
                    .unwrap();
            }
        }
    }
    w.finalize().unwrap();
}

/// Plays `hits` through the engine for `secs` seconds. A clocked patch is run at 0.5 s; the
/// piece also launches its cues at their times.
fn render(
    state: &kabl_core::PatchState,
    hits: &[Hit],
    secs: f32,
    piece: bool,
) -> (Vec<f32>, Vec<f32>) {
    let collector = Collector::new();
    // `PP_SET="kind.param=value,..."` overrides a param on every module of that kind (A/B).
    let mut state = state.clone();
    for item in std::env::var("PP_SET").unwrap_or_default().split(',') {
        if let Some((target, v)) = item.split_once('=') {
            let (kind, param) = target.rsplit_once('.').expect("kind.param");
            for m in state.modules.values_mut().filter(|m| m.kind == kind) {
                m.params.insert(param.into(), v.parse().expect("number"));
            }
        }
    }
    let state = &state;
    // `PP_HITS="t:note:velocity;..."` (velocity 0 = key up) replaces the phrase.
    let custom: Vec<Hit> = std::env::var("PP_HITS")
        .unwrap_or_default()
        .split(';')
        .filter_map(|h| {
            let mut f = h.split(':');
            let (t, n, v): (f32, u8, u8) = (
                f.next()?.parse().ok()?,
                f.next()?.parse().ok()?,
                f.next()?.parse().ok()?,
            );
            Some(Hit(t, n, (v > 0).then_some(v)))
        })
        .collect();
    let hits = if custom.is_empty() { hits } else { &custom[..] };
    let rate = sr();
    let mut engine = PatchEngine::new(&collector.handle(), state, rate, 8).expect("compiles");
    let clocks: Vec<ModuleId> = state
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "clock")
        .map(|(&id, _)| id)
        .collect();
    let cue_id = state
        .modules
        .iter()
        .find(|(_, m)| m.kind == "cues")
        .map(|(&id, _)| id);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let (mut l, mut r) = ([0.0; BLOCK], [0.0; BLOCK]);
    let blocks = (secs * rate) as usize / BLOCK;
    let mut next_cue = 0;
    for b in 0..blocks {
        let t0 = (b * BLOCK) as f32 / rate;
        let t1 = t0 + BLOCK as f32 / rate;
        if b == 0 {
            for &c in &clocks {
                engine.transport(c, Transport::Stop);
            }
        }
        if t0 <= 0.5 && 0.5 < t1 {
            for &c in &clocks {
                engine.transport(c, Transport::Run);
            }
        }
        if piece {
            if let (Some(id), Some(&(_, _, _, at))) = (cue_id, DROP_CUES.get(next_cue)) {
                // Launch half a bar early so the cue lands on its bar line (a bar is 2 s).
                if t1 > at + 0.5 - 1.0 {
                    let mut cmds = Vec::new();
                    cues::launch_stored(&mut cmds, state, id, next_cue + 1).expect("launch");
                    for mut c in cmds {
                        if let Command::Launch(l) = &mut c {
                            if next_cue == 0 {
                                l.timing = Timing::Now;
                            }
                        }
                        engine.command(&c);
                    }
                    next_cue += 1;
                }
            }
        }
        for h in hits {
            if h.0 >= t0 && h.0 < t1 {
                engine.key(match h.2 {
                    Some(velocity) => KeyEvent::On {
                        note: h.1,
                        velocity,
                    },
                    None => KeyEvent::Off { note: h.1 },
                });
            }
        }
        engine.process_block(&mut l, &mut r);
        left.extend_from_slice(&l);
        right.extend_from_slice(&r);
    }
    (left, right)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("write") => {
            for p in presets() {
                let mut rack = (p.build)();
                rack.trim(level_trim(p.slug));
                let dir = Path::new(&args[2]).join("presets").join(p.slug);
                let _ = std::fs::remove_dir_all(&dir);
                kabl_core::save(&dir, rack.e.log()).expect("save");
                let (keys, sequence) = Meta::play_of(rack.e.state());
                let meta = Meta {
                    name: p.name.into(),
                    category: p.category.into(),
                    tags: p.tags.iter().map(|t| t.to_string()).collect(),
                    description: p.description.into(),
                    keys,
                    sequence,
                };
                std::fs::write(
                    dir.join("sound.toml"),
                    toml::to_string_pretty(&meta).unwrap(),
                )
                .expect("sound.toml");
                println!("wrote {}", dir.display());
            }
        }
        Some("clips") => {
            let out = Path::new(&args[3]);
            std::fs::create_dir_all(out).unwrap();
            for p in presets() {
                let log = kabl_core::load(&Path::new(&args[2]).join("presets").join(p.slug))
                    .expect("load patch");
                let (l, r) = render(log.state(), &(p.phrase)(), p.secs, p.slug == "loading-dock");
                let (l2, _) = render(log.state(), &(p.phrase)(), p.secs, p.slug == "loading-dock");
                assert_eq!(l, l2, "{}: render is deterministic", p.slug);
                write_wav(&out.join(format!("{}.wav", p.slug)), &l, &r);
                let peak = l.iter().chain(&r).fold(0.0f32, |m, s| m.max(s.abs()));
                println!("{:18} peak {peak:.3}  | {}", p.slug, p.listen);
            }
        }
        Some("phrases") => {
            // For docs/presets/scripts/host.py: {slug: {secs, hits: [[t, note, velocity|0]], cues: [[cc, t]]}}.
            let entries: Vec<String> = presets()
                .iter()
                .map(|p| {
                    let hits: Vec<String> = (p.phrase)()
                        .iter()
                        .map(|h| format!("[{:.3},{},{}]", h.0, h.1, h.2.unwrap_or(0)))
                        .collect();
                    let cues: Vec<String> = if p.slug == "loading-dock" {
                        DROP_CUES
                            .iter()
                            .zip(40..)
                            .map(|((_, _, _, at), cc)| format!("[{cc},{:.1}]", at + 1.0))
                            .collect()
                    } else {
                        Vec::new()
                    };
                    format!(
                        "\"{}\":{{\"secs\":{},\"hits\":[{}],\"cues\":[{}]}}",
                        p.slug,
                        p.secs,
                        hits.join(","),
                        cues.join(",")
                    )
                })
                .collect();
            std::fs::write(&args[2], format!("{{{}}}\n", entries.join(","))).unwrap();
        }
        Some("macros") => {
            // Peak and loudness (dBFS) with every macro at 0, at 1, as stored, and (Loading Dock)
            // at each cue's targets.
            let db = |v: f32| 20.0 * v.max(1e-9).log10();
            for p in presets() {
                // No cues launched: the macros stay where this loop puts them.
                let piece = false;
                let mut line = format!("{:16}", p.slug);
                let mut cases: Vec<(String, [Option<f32>; 4])> = vec![
                    ("all 0".into(), [Some(0.0); 4]),
                    ("all 1".into(), [Some(1.0); 4]),
                    ("stored".into(), [None; 4]),
                ];
                if p.slug == "loading-dock" {
                    for (name, t, _, _) in DROP_CUES {
                        cases.push((name.into(), t.map(Some)));
                    }
                }
                for (label, set) in cases {
                    let mut rack = (p.build)();
                    let knob = *rack
                        .e
                        .state()
                        .modules
                        .iter()
                        .find(|(_, m)| m.kind == "macro")
                        .unwrap()
                        .0;
                    for (k, v) in set.iter().enumerate() {
                        if let Some(v) = v {
                            rack.e.set_param(knob, &format!("m{}", k + 1), *v);
                        }
                    }
                    let (l, r) = render(rack.e.state(), &(p.phrase)(), p.secs, piece);
                    let peak = l.iter().chain(&r).fold(0.0f32, |m, s| m.max(s.abs()));
                    let ms = l.iter().chain(&r).map(|s| s * s).sum::<f32>() / (2 * l.len()) as f32;
                    assert!(peak.is_finite(), "{}: finite", p.slug);
                    line += &format!(
                        "  {label}: peak {:6.1} rms {:6.1} |",
                        db(peak),
                        db(ms.sqrt())
                    );
                }
                println!("{line}");
            }
        }
        _ => eprintln!("usage: presets_pilot write|clips <patches dir> [out dir] | macros"),
    }
}
