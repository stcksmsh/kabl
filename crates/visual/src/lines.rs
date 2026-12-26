//! The lines of the Shape voices: which are shown, where each one stands and how bright it is.
//! The points are the engine's; only places and light move here.
//!
//! The picture shows the playing: one line for each held note, and with every key up only the
//! note that began last, until it is silent. The other voices ring on unseen.

use kabl_telemetry::{Line, LineReader, Record, LINE_POINTS};

/// Lines in the buffer; `gpu.rs` writes the same number into the shader.
pub const LINES: usize = 64;

/// A sounding voice sends a line every few milliseconds. After this many seconds without one,
/// its piece or its engine is gone.
const SILENT: f32 = 0.15;
/// Samples between two lines of a sounding voice. The voices take turns, so what happens on one
/// sample is told over this many.
const TURNS: u64 = 256;
/// Seconds that a key counts as down after it was let go, unless another note begins: a gap of
/// 0.05 s changes nothing.
const HOLD: f32 = 0.055;
/// Keys let go within this many seconds of each other leave together.
const TOGETHER: f32 = 0.02;
/// Light per second of a line that comes back or leaves.
const FADE: f32 = 15.0;
/// Rate per second at which a ringing note's light follows its loudness, slow enough that the
/// steps of the loudness are not seen.
const FOLLOW: f32 = 3.5;
/// Light that is left at each step of loudness below the one the key was let go at.
const STEP: f32 = 0.5;
/// Rate of the light of the mark per second.
const DIM: f32 = 10.0;
/// Rate of the critically damped move to a new place: within 0.2 % after 0.2 s.
const MOVE: f32 = 45.0;
/// Notes of one Shape are the same up to this many semitones apart.
const SAME: f32 = 0.5;

/// Part of the trail that is left after 1/60 s: about half a second is seen. The trail of a piece
/// that is gone goes with its lines.
const KEEP: f32 = 0.955;
const KEEP_GONE: f32 = 0.8;

#[derive(Clone, Copy, Default)]
struct Glide {
    at: f32,
    speed: f32,
    to: f32,
}

impl Glide {
    fn advance(&mut self, dt: f32) {
        let off = self.at - self.to;
        let pull = self.speed + MOVE * off;
        let left = (-MOVE * dt).exp();
        self.at = self.to + (off + pull * dt) * left;
        self.speed = (self.speed - MOVE * pull * dt) * left;
    }

    fn jump(&mut self) {
        (self.at, self.speed) = (self.to, 0.0);
    }
}

/// A note that began and has no place yet.
#[derive(Clone, Copy)]
struct Strike {
    /// What the voice played before, unless another note began since.
    before: Option<f32>,
    pitch: f32,
}

/// The last note of a voice. It stays while the voice sounds, shown or not.
struct Strand {
    module: u64,
    line: Line,
    /// The pitch of the line before, or this one's for a new note.
    was: f32,
    /// The sample of the first line of its note.
    begun: u64,
    struck: Option<Strike>,
    /// A new note has its light at once.
    new: bool,
    /// Seconds since the key was last down, or infinite when another note began after that.
    let_go: f32,
    /// The highest loudness since then.
    peak: u8,
    /// With every key up, another note was the last, or this one until it was silent.
    over: bool,
    /// Seconds since the last line.
    age: f32,
    light: f32,
    /// Middle and height of its lane, in picture heights from the bottom.
    middle: Glide,
    height: Glide,
    /// Time of the engine's callback that made the line, until a finished frame shows it.
    undrawn: Option<f64>,
}

impl Strand {
    fn sounds(&self) -> bool {
        self.line.sounding && self.age <= SILENT
    }

    /// Went below `other`, which is under it. The lines of two voices are not of the same moment,
    /// so voices that glide side by side pass only when both lines of one are below the other's.
    fn passed(&self, other: &Strand) -> bool {
        self.line.pitch.max(self.was) < other.line.pitch.min(other.was)
    }
}

pub struct Lines {
    reader: LineReader,
    /// From the bottom of the picture to the top.
    strands: Vec<Strand>,
    /// The sample of the newest line.
    pos: u64,
    /// The sample of the first line of all.
    start: Option<u64>,
    /// Light of the mark that is shown while no line is.
    quiet: f32,
}

impl Lines {
    pub fn new() -> Self {
        Lines {
            reader: LineReader::new(),
            strands: Vec::new(),
            pos: 0,
            start: None,
            quiet: 1.0,
        }
    }

    /// Takes every record of the stream. Returns a complete line.
    pub fn read(&mut self, rec: &Record) -> Option<Line> {
        self.reader.read(rec).copied()
    }

    /// The newest line of a voice; `made` is the time of the callback it comes from.
    ///
    /// Only a voice that sounds comes in.
    pub fn show(&mut self, module: u64, line: Line, made: Option<f64>) {
        if line.pos < self.pos {
            // The engine started over: nothing sounds from before.
            for s in &mut self.strands {
                (s.begun, s.age) = (0, f32::INFINITY);
            }
            self.start = None;
        }
        self.pos = line.pos;
        let start = *self.start.get_or_insert(line.pos);
        let known = |s: &Strand| (s.module, s.line.voice) == (module, line.voice);
        let Some(at) = self.strands.iter().position(known) else {
            if line.sounding && self.strands.len() < LINES {
                // What sounds when the picture starts was struck before.
                let rings = !line.held && line.pos < start.saturating_add(TURNS);
                self.strands.push(Strand {
                    module,
                    line,
                    was: line.pitch,
                    begun: line.pos,
                    struck: Some(Strike {
                        before: None,
                        pitch: line.pitch,
                    }),
                    new: false,
                    let_go: if rings { f32::INFINITY } else { 0.0 },
                    peak: line.loudness,
                    over: false,
                    age: 0.0,
                    light: 0.0,
                    middle: Glide::default(),
                    height: Glide::default(),
                    undrawn: made,
                });
            }
            return;
        };
        let s = &mut self.strands[at];
        if !s.line.sounding && !line.sounding {
            return;
        }
        // The count alone is not enough: it starts over with a module that comes back.
        let rose = line.held && !s.line.held || !s.line.sounding;
        let struck = line.strikes != s.line.strikes || rose;
        if struck {
            let last = s.let_go.is_finite().then_some(s.line.pitch);
            let before = s.struck.map_or(last, |first| first.before);
            let pitch = line.pitch;
            s.struck = Some(Strike { before, pitch });
            (s.begun, s.over) = (line.pos, false);
        }
        if struck || line.held {
            (s.let_go, s.peak) = (0.0, line.loudness);
        }
        s.peak = s.peak.max(line.loudness);
        s.was = s.line.pitch;
        s.age = 0.0;
        s.undrawn = made;
        s.line = line;
    }

    /// A key that is down in the last line of another voice may have come up before this note
    /// began. The next line of that voice tells.
    fn waits(&self, s: &Strand) -> bool {
        let older = |o: &Strand| o.line.held && o.sounds() && o.line.pos < s.begun;
        s.struck.is_some()
            && self.pos < s.begun.saturating_add(TURNS)
            && self.strands.iter().any(older)
    }

    /// Gives the note that began the line of the same note before it, or its own place by pitch.
    fn strike(&mut self, at: usize, Strike { before, pitch }: Strike) {
        let same = |a: f32| (a - pitch).abs() <= SAME;
        let s = &mut self.strands[at];
        (s.struck, s.was) = (None, s.line.pitch);
        if s.light > 0.0 && before.is_some_and(same) {
            s.light = 1.0;
            return;
        }
        s.light = 0.0;
        let (module, begun) = (s.module, s.begun);
        let again =
            |o: &Strand| o.module == module && !o.line.held && o.light > 0.0 && same(o.line.pitch);
        let stays = |o: &Strand| again(o) && o.let_go.is_finite();
        let place = self.strands.iter().position(stays);
        for o in self.strands.iter_mut().filter(|o| again(o)) {
            (o.light, o.let_go) = (0.0, f32::INFINITY);
        }
        if let Some(place) = place {
            self.strands.swap(at, place);
            let Strand { middle, height, .. } = self.strands[at];
            let s = &mut self.strands[place];
            (s.middle, s.height, s.light) = (middle, height, 1.0);
            return;
        }
        let up = |o: &&mut Strand| !o.line.held && o.begun.saturating_add(TURNS) <= begun;
        for o in self.strands.iter_mut().filter(up) {
            o.let_go = f32::INFINITY;
        }
        let mut s = self.strands.remove(at);
        s.new = true;
        let order = |a: &Strand, b: &Strand| {
            let voice = |s: &Strand| (s.module, s.line.voice);
            let pitch = a.line.pitch.total_cmp(&b.line.pitch);
            pitch.then(voice(a).cmp(&voice(b)))
        };
        let above = self.strands.iter().position(|o| order(o, &s).is_gt());
        self.strands.insert(above.unwrap_or(self.strands.len()), s);
    }

    /// With every key up: the note that began last, of several the highest. The others do not
    /// come back when it is silent.
    fn last(&mut self) -> Option<usize> {
        let rings = |s: &&Strand| !s.over && s.sounds() && s.line.loudness > 0;
        let ringing = self.strands.iter().filter(rings);
        let newest = ringing.map(|s| s.begun).max()?;
        let last = |s: &&Strand| rings(s) && s.begun.saturating_add(TURNS) > newest;
        let ringing = self.strands.iter().enumerate();
        let last = ringing
            .filter(|(_, s)| last(s))
            .max_by(|(_, a), (_, b)| a.line.pitch.total_cmp(&b.line.pitch))
            .map(|(at, _)| at);
        for (at, s) in self.strands.iter_mut().enumerate() {
            s.over |= Some(at) != last;
        }
        last
    }

    /// Per strand whether its key counts as down.
    fn down(&self) -> Vec<bool> {
        let sounding = self.strands.iter().filter(|s| s.sounds());
        let latest = sounding.map(|s| s.let_go).fold(f32::INFINITY, f32::min);
        let down = |s: &Strand| {
            let down = s.let_go < HOLD || latest < HOLD && s.let_go < latest + TOGETHER;
            down && s.sounds() && (s.light > 0.0 || !self.waits(s))
        };
        self.strands.iter().map(down).collect()
    }

    /// Gives every line that is shown its lane, low notes low, and moves places and light on by
    /// `dt` seconds.
    pub fn arrange(&mut self, dt: f32) {
        for s in &mut self.strands {
            // After a frame that took long, the lines that came during it are not old.
            s.age += dt.min(SILENT / 3.0);
            if !s.sounds() {
                s.was = s.line.pitch;
            }
        }
        let first = |l: &Lines| {
            let strands = l.strands.iter().enumerate();
            let ready = strands.filter(|(_, s)| !l.waits(s));
            let struck = ready.filter_map(|(at, s)| Some((s.begun, at, s.struck?)));
            struck.min_by_key(|s| (s.0, s.1))
        };
        while let Some((_, at, strike)) = first(self) {
            self.strike(at, strike);
        }
        for i in 1..self.strands.len() {
            let mut at = i;
            while at > 0 && self.strands[at].passed(&self.strands[at - 1]) {
                self.strands.swap(at, at - 1);
                at -= 1;
            }
        }

        let down = self.down();
        let held = down.iter().filter(|&&d| d).count();
        let last = if held == 0 { self.last() } else { None };
        let height = 1.0 / held.max(1) as f32;
        let mut from = 0.0;
        for (at, (s, down)) in self.strands.iter_mut().zip(down).enumerate() {
            let shown = down || last == Some(at);
            // A line that leaves fades where it is.
            if shown {
                (s.middle.to, s.height.to) = (from + height / 2.0, height);
                from += height;
                if s.light == 0.0 || s.new {
                    s.middle.jump();
                    s.height.jump();
                }
            }
            s.middle.advance(dt);
            s.height.advance(dt);

            if std::mem::take(&mut s.new) && shown {
                s.light = 1.0;
            }
            let quieter = i32::from(s.peak - s.line.loudness);
            let (light, less) = match (shown, down) {
                (true, true) => (1.0, 0.0),
                (true, false) => {
                    let light = STEP.powi(quieter);
                    (light, (s.light - light) * (1.0 - (-FOLLOW * dt).exp()))
                }
                // Together with `HOLD` within 0.1 s of the silence.
                (false, _) if s.line.loudness == 0 => (0.0, 2.0 * FADE * dt),
                (false, _) => (0.0, FADE * dt),
            };
            s.light = if s.light < light {
                light.min(s.light + FADE * dt)
            } else {
                light.max(s.light - less)
            };
            if !s.line.held {
                s.let_go += dt;
            }
        }
        self.strands.retain(|s| s.sounds() || s.light > 0.0);

        let quiet = if self.lit().next().is_none() {
            1.0
        } else {
            0.0
        };
        self.quiet = quiet + (self.quiet - quiet) * (-DIM * dt).exp();
    }

    /// The lines in the picture.
    fn lit(&self) -> impl Iterator<Item = &Strand> {
        self.strands.iter().filter(|s| s.light > 0.0)
    }

    /// The times of the lines that this frame showed first.
    pub fn take_undrawn(&mut self) -> impl Iterator<Item = f64> + '_ {
        let taken = |s: &mut Strand| s.undrawn.take().filter(|_| s.light > 0.0);
        self.strands.iter_mut().filter_map(taken)
    }

    /// The storage buffer of the shader: `struct Lines` in `lines.wgsl`.
    pub fn input(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(3 + LINES * (4 + LINE_POINTS));
        let gone = self.strands.iter().any(|s| s.age > SILENT);
        let keep = if gone { KEEP_GONE } else { KEEP };
        v.extend([self.lit().count() as f32, self.quiet, keep]);
        for s in self.lit() {
            v.extend([s.middle.at, s.height.at, s.light, s.line.held as u8 as f32]);
            v.extend(s.line.points);
        }
        v.resize(3 + LINES * (4 + LINE_POINTS), 0.0);
        v.into_iter().flat_map(f32::to_le_bytes).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::Look;
    use crate::scene::Scene;
    use kabl_telemetry::{Kind, Role};
    use std::ops::{Deref, DerefMut};

    const FRAME: f32 = 1.0 / 60.0;
    /// Samples in a second, between two frames and in a block of the engine.
    const SR: f32 = 48000.0;
    const FRAME_POS: u64 = 800;
    const BLOCK: u64 = 64;
    /// Slot and module id of the Shapes; slot 0 is the source of notes.
    const SHAPES: [(u16, u64); 2] = [(1, 20), (2, 30)];

    fn rec(kind: Kind, role: Role, source: u16) -> Record {
        Record {
            pos: 0,
            data: 0,
            value: 8.0,
            aux: 0.0,
            source,
            index: 0,
            kind,
            role,
            voice: 0,
            held: 1,
        }
    }

    fn table(scene: &mut Scene) {
        let head = Record {
            index: 3,
            ..rec(Kind::Table, Role::None, 0)
        };
        let keys = rec(Kind::Source, Role::Key, 0);
        scene.apply(&head.to_bytes());
        scene.apply(&keys.to_bytes());
        for (slot, module) in SHAPES {
            let shape = Record {
                data: module,
                ..rec(Kind::Source, Role::Line, slot)
            };
            scene.apply(&shape.to_bytes());
        }
    }

    /// The picture and what the engine knows of each voice.
    struct Play {
        scene: Scene,
        pos: u64,
        pitch: [f32; 8],
        sounding: [bool; 8],
        strikes: [u8; 8],
    }

    impl Deref for Play {
        type Target = Scene;
        fn deref(&self) -> &Scene {
            &self.scene
        }
    }

    impl DerefMut for Play {
        fn deref_mut(&mut self) -> &mut Scene {
            &mut self.scene
        }
    }

    fn scene() -> Play {
        let mut scene = Scene::new();
        table(&mut scene);
        Play {
            scene,
            pos: 0,
            pitch: [0.0; 8],
            sounding: [false; 8],
            strikes: [0; 8],
        }
    }

    fn note(s: &mut Play, voice: u8, pitch: f32) {
        s.strikes[voice as usize] = (s.strikes[voice as usize] + 1) % 4;
        s.pitch[voice as usize] = pitch;
        s.sounding[voice as usize] = true;
    }

    fn line(source: u16, voice: u8, held: bool) -> Line {
        Line {
            pos: 0,
            source,
            voice,
            held,
            resting: false,
            sounding: true,
            strikes: 0,
            loudness: 7,
            pitch: 0.0,
            points: [0.25; LINE_POINTS],
        }
    }

    fn send(scene: &mut Scene, line: &Line) {
        for r in line.records() {
            scene.apply(&r.to_bytes());
        }
    }

    /// What the shader is given for one line.
    #[derive(Debug)]
    struct Given {
        middle: f32,
        height: f32,
        light: f32,
        points: Vec<f32>,
    }

    fn given(scene: &Scene) -> Vec<Given> {
        let bytes = scene.lines.input();
        let (floats, rest) = bytes.as_chunks::<4>();
        assert!(rest.is_empty());
        let floats: Vec<f32> = floats.iter().map(|b| f32::from_le_bytes(*b)).collect();
        let lines = floats[3..].chunks(4 + LINE_POINTS);
        assert_eq!(lines.len(), LINES);
        lines
            .take(floats[0] as usize)
            .map(|l| Given {
                middle: l[0],
                height: l[1],
                light: l[2],
                points: l[4..].to_vec(),
            })
            .collect()
    }

    #[test]
    fn points_are_the_engines() {
        let mut s = scene();
        let wave = |n: usize| {
            let mut points: [f32; LINE_POINTS] =
                std::array::from_fn(|i| ((i * (n + 1)) as f32 * 0.05).sin());
            // The ends of the range that a record can carry.
            (points[n], points[n + 40]) = (2.0, -2.0);
            points
        };
        let voices: Vec<_> = (SHAPES.iter().enumerate())
            .flat_map(|(k, &(slot, _))| (0..8).map(move |v| (8 * k + v, slot, v as u8)))
            .collect();
        for v in 0..8 {
            note(&mut s, v, v as f32);
        }
        // Two rounds before the frame: only the second one is shown.
        for round in [100, 0] {
            for &(n, slot, voice) in &voices {
                let points = if round > 0 {
                    [0.7; LINE_POINTS]
                } else {
                    wave(n)
                };
                let line = Line {
                    points,
                    pitch: s.pitch[voice as usize],
                    ..line(slot, voice, true)
                };
                send(&mut s, &line);
            }
        }
        s.lines.arrange(FRAME);
        let given = given(&s);
        assert_eq!(given.len(), voices.len());
        for (n, ..) in voices {
            let same = |g: &&Given| {
                let mut pairs = g.points.iter().zip(wave(n));
                pairs.all(|(a, b)| (a - b).abs() <= 1e-4)
            };
            assert_eq!(given.iter().filter(same).count(), 1, "voice {n}");
        }
    }

    /// Sends one line of each voice (number, held) and draws a frame.
    fn frame(s: &mut Play, voices: &[(u8, bool)]) -> Vec<Given> {
        s.pos += FRAME_POS;
        for &(voice, held) in voices {
            let points = [voice as f32 / 8.0; LINE_POINTS];
            s.sounding[voice as usize] |= held;
            let line = Line {
                pos: s.pos,
                points,
                sounding: s.sounding[voice as usize],
                strikes: s.strikes[voice as usize],
                pitch: s.pitch[voice as usize],
                ..line(1, voice, held)
            };
            send(s, &line);
        }
        s.advance(FRAME);
        s.lines.arrange(FRAME);
        given(s)
    }

    fn of(given: &[Given], voice: u8) -> &Given {
        let mine = |g: &&Given| (g.points[0] - voice as f32 / 8.0).abs() < 1e-3;
        given.iter().find(mine).expect("the voice is shown")
    }

    #[test]
    fn voices_keep_their_place() {
        let mut s = scene();
        note(&mut s, 0, 12.0);
        note(&mut s, 1, 0.0);
        let first = frame(&mut s, &[(0, true), (1, true)]);
        // Low notes low, each with half of the height, there from the first frame.
        assert_eq!((of(&first, 1).middle, of(&first, 1).height), (0.25, 0.5));
        assert_eq!((of(&first, 0).middle, of(&first, 0).height), (0.75, 0.5));

        // A voice starts between the two, takes another note, is let go and ends.
        note(&mut s, 2, 5.0);
        let steps: [&[(u8, bool)]; 4] = [
            &[(0, true), (1, true), (2, true)],
            &[(0, true), (1, true), (2, true)],
            &[(0, true), (1, true), (2, false)],
            &[(0, true), (1, true)],
        ];
        let mut last = first;
        for (n, voices) in steps.into_iter().enumerate() {
            if n == 1 {
                note(&mut s, 2, 7.0);
            }
            let mut settled = None;
            for k in 0..60 {
                let now = frame(&mut s, voices);
                assert!(of(&now, 1).middle < of(&now, 0).middle);
                for v in [0, 1] {
                    let (a, b) = (of(&last, v), of(&now, v));
                    let moved = (a.middle - b.middle).abs();
                    assert!(moved < 0.05, "step {n}: a jump of {moved}");
                    assert_eq!(b.light, 1.0);
                }
                // In the last step the voice counts as sounding for another 0.15 s.
                let start = if n == 3 { 9 } else { 0 };
                if k == start + 18 {
                    settled = Some([0, 1].map(|v| of(&now, v).middle));
                }
                if let Some(places) = settled {
                    for (v, place) in places.into_iter().enumerate() {
                        let off = (of(&now, v as u8).middle - place).abs();
                        assert!(off < 0.001, "step {n}: still moves by {off}");
                    }
                }
                last = now;
            }
        }
        assert_eq!(last.len(), 2);
        assert!((of(&last, 1).middle - 0.25).abs() < 0.001);
    }

    #[test]
    fn a_new_note_stands_at_its_place() {
        let mut s = scene();
        for (voice, pitch) in [(0, 0.0), (1, 5.0), (2, 12.0)] {
            note(&mut s, voice, pitch);
        }
        frame(&mut s, &[(0, true), (1, true), (2, true)]);
        // The highest note takes the lowest voice: its line does not cross the others.
        note(&mut s, 0, 24.0);
        let now = frame(&mut s, &[(0, true), (1, true), (2, true)]);
        assert!((of(&now, 0).middle - 5.0 / 6.0).abs() < 1e-3);
    }

    #[test]
    fn nothing_is_left_over() {
        let chord = [(0, true), (1, true), (2, false)];
        let rest = |s: &mut Play, voice| {
            s.sounding[voice as usize] = false;
            let rest = Line {
                pos: s.pos,
                resting: true,
                sounding: false,
                loudness: 0,
                ..line(1, voice, false)
            };
            send(s, &rest);
        };
        type End<'a> = &'a dyn Fn(&mut Play);
        let ends: [(&str, End); 3] = [
            ("the stream ends", &|_| {}),
            ("a new table", &|s| table(s)),
            ("the voices rest", &|s| (0..3).for_each(|v| rest(s, v))),
        ];
        for (name, end) in ends {
            let mut s = scene();
            note(&mut s, 2, 0.0);
            for _ in 0..30 {
                frame(&mut s, &chord);
            }
            assert_eq!(given(&s).len(), 2, "voice 2 rings under held keys");
            assert_eq!(s.lines.take_undrawn().count(), 0, "there was no Clock");
            end(&mut s);
            for _ in 0..30 {
                frame(&mut s, &[]);
            }
            for g in given(&s) {
                assert!(g.light < 0.05, "{name}: light {}", g.light);
            }
            for _ in 0..30 {
                frame(&mut s, &[]);
            }
            assert!(given(&s).is_empty(), "{name}");
            // Not black: the mark is back.
            assert!(s.lines.quiet > 0.9, "{name}");
        }

        // Seven of eight voices have rung out, long ago or just now. After an edit the engine
        // sends their lines again for a second.
        let voices: [(u8, bool); 8] = std::array::from_fn(|v| (v as u8, v == 0));
        for wait in [60, 1] {
            let mut s = scene();
            (0..8).for_each(|v| note(&mut s, v, v as f32));
            for _ in 0..30 {
                frame(&mut s, &voices.map(|(v, _)| (v, true)));
            }
            (1..8).for_each(|v| rest(&mut s, v));
            for _ in 0..wait {
                frame(&mut s, &voices[..1]);
            }
            table(&mut s);
            for k in wait..120 {
                let now = frame(&mut s, &voices);
                if k >= 60 {
                    assert_eq!(now.len(), 1, "frame {k}, edit after {wait}");
                    assert!((now[0].height - 1.0).abs() < 1e-3);
                }
            }
            // A note brings its voice back, even one that ends between two lines.
            note(&mut s, 3, 3.0);
            assert_eq!(frame(&mut s, &voices).len(), 2);
        }
    }

    #[test]
    fn a_ringing_note_stays_after_an_edit() {
        let mut s = scene();
        note(&mut s, 0, 0.0);
        frame(&mut s, &[(0, true)]);
        for k in 0..120 {
            if k == 60 {
                table(&mut s);
            }
            let now = frame(&mut s, &[(0, false)]);
            assert_eq!(of(&now, 0).light, 1.0, "frame {k}");
        }
    }

    #[test]
    fn gates_do_not_move_a_line() {
        let mut s = scene();
        note(&mut s, 0, 12.0);
        note(&mut s, 1, 5.0);
        let before = frame(&mut s, &[(0, true), (1, true)]);
        for role in [Role::Key, Role::Step] {
            table(&mut s);
            s.apply(&rec(Kind::Source, role, 0).to_bytes());
            for (voice, aux) in [(0, -24.0), (1, 24.0)] {
                let on = Record {
                    voice,
                    aux,
                    ..rec(Kind::GateOn, role, 0)
                };
                s.apply(&on.to_bytes());
            }
            let now = frame(&mut s, &[(0, true), (1, true)]);
            for v in [0, 1] {
                assert_eq!(of(&now, v).middle, of(&before, v).middle);
            }
        }
    }

    /// Two sources, a Shape each, strike the same voice number on one sample.
    #[test]
    fn two_shapes_stand_by_their_own_notes() {
        for pitches in [[-12.0, 24.0], [24.0, -12.0]] {
            for first in [0, 1] {
                let mut s = scene();
                for k in [first, 1 - first] {
                    let line = Line {
                        points: [k as f32 / 8.0; LINE_POINTS],
                        pitch: pitches[k],
                        ..line(SHAPES[k].0, 0, true)
                    };
                    send(&mut s, &line);
                }
                s.lines.arrange(FRAME);
                let now = given(&s);
                let middles = [0, 1].map(|k| of(&now, k).middle);
                let want = pitches.map(|p| if p < 0.0 { 0.25 } else { 0.75 });
                assert_eq!(middles, want, "Shape {first} first");
            }
        }
    }

    /// Two Shapes on one keyboard: every pair stands the same way round.
    #[test]
    fn shapes_of_one_pitch_stand_by_their_module() {
        for first in [0, 1] {
            let mut s = scene();
            for k in [first, 1 - first] {
                let points = [k as f32 / 8.0; LINE_POINTS];
                let line = Line {
                    points,
                    ..line(SHAPES[k].0, 0, true)
                };
                send(&mut s, &line);
            }
            s.lines.arrange(FRAME);
            let now = given(&s);
            assert_eq!([0, 1].map(|k| of(&now, k).middle), [0.25, 0.75]);
        }
    }

    /// The picture is started while a chord is held and rings, or a note was shorter than the
    /// time between two lines: no gate was ever seen.
    #[test]
    fn a_sounding_voice_comes_in_at_its_first_line() {
        let mut s = scene();
        for (voice, pitch) in [(0, 12.0), (1, 0.0), (2, 5.0)] {
            note(&mut s, voice, pitch);
        }
        s.pitch[3] = -5.0;
        let voices = [(3, false), (0, true), (2, false), (1, true)];
        let now = frame(&mut s, &voices);
        assert_eq!(
            now.len(),
            2,
            "voice 3 is silent, voice 2 rings under held keys"
        );
        for (voice, middle) in [(1, 0.25), (0, 0.75)] {
            assert_eq!(
                (of(&now, voice).middle, of(&now, voice).light),
                (middle, 1.0)
            );
        }

        // With every key up the highest is there, from the first frame.
        s.scene = Scene::new();
        table(&mut s);
        let now = frame(&mut s, &voices.map(|(v, _)| (v, false)));
        assert_eq!(now.len(), 1);
        let g = of(&now, 0);
        assert_eq!((g.middle, g.height, g.light), (0.5, 1.0, 1.0));
    }

    /// A voice that is held moves from `from` to `to` over `frames`, between 0 and 7, and then
    /// stays. Returns its places.
    fn slide(from: f32, to: f32, frames: usize) -> Vec<f32> {
        let mut s = scene();
        for (voice, pitch) in [(0, from), (1, 0.0), (2, 7.0)] {
            note(&mut s, voice, pitch);
        }
        let all = [(0, true), (1, true), (2, true)];
        let mut places = vec![of(&frame(&mut s, &all), 0).middle];
        for k in 1..=frames + 20 {
            let part = k.min(frames) as f32 / frames as f32;
            s.pitch[0] = from + (to - from) * part;
            let now = frame(&mut s, &all);
            assert!(of(&now, 1).middle < of(&now, 2).middle);
            places.push(of(&now, 0).middle);
        }
        places
    }

    #[test]
    fn a_glide_moves_a_line_past_its_neighbours() {
        let lanes = [1.0 / 6.0, 0.5, 5.0 / 6.0];
        // Over more than an octave, from under both to over both.
        let up = slide(-3.0, 10.0, 60);
        for w in up.windows(2) {
            assert!((-1e-6..0.1).contains(&(w[1] - w[0])), "{w:?}");
        }
        // At 0 a quarter of the way, at 7 three quarters.
        for (frame, lane) in [(0, 0), (13, 0), (40, 1), (80, 2)] {
            let off = up[frame] - lanes[lane];
            assert!(off.abs() < 0.005, "frame {frame}: off by {off}");
        }
        // A bend of 2 semitones across the neighbour and back.
        let bend = slide(-1.0, 1.0, 10);
        assert!((bend[0] - lanes[0]).abs() < 1e-6);
        assert!((bend[30] - lanes[1]).abs() < 0.005);
        let back = slide(1.0, -1.0, 10);
        assert!((back[30] - lanes[0]).abs() < 0.005);
        // Without a neighbour in the way it does not move.
        let free = slide(1.0, 3.0, 10);
        assert!(free.iter().all(|m| (m - lanes[1]).abs() < 1e-6));
        // A step of any size is a bend too, as long as nothing is struck.
        let leap = slide(-1.0, 9.0, 1);
        for w in leap.windows(2) {
            assert!((-1e-6..0.25).contains(&(w[1] - w[0])), "{w:?}");
        }
        assert!(leap[1] < 0.5 && (leap[21] - lanes[2]).abs() < 0.005);
    }

    #[test]
    fn voices_of_one_pitch_keep_their_order() {
        let mut s = scene();
        let all = [(0, true), (1, true)];
        note(&mut s, 0, 3.0);
        note(&mut s, 1, 2.0);
        frame(&mut s, &all);
        // Voice 1 joins voice 0 from below, and both rise and fall, each a line ahead of the
        // other in turn, as `base_hz` moves them.
        s.pitch[1] = 3.0;
        for k in 0..80 {
            let to = 3.0 + (k as f32 * 0.2).sin() * 6.0;
            let first = k / 10 % 2;
            for voice in [first, 1 - first] {
                s.pitch[voice] = to;
                let now = frame(&mut s, &[(voice as u8, true)]);
                assert!(of(&now, 1).middle < of(&now, 0).middle, "line {k}");
            }
        }
        // The same note again: nothing moves.
        for k in 0..60 {
            frame(&mut s, &all.map(|(v, _)| (v, k % 20 > 2)));
        }
        let now = frame(&mut s, &all);
        for (voice, middle) in [(1, 0.25), (0, 0.75)] {
            assert!((of(&now, voice).middle - middle).abs() < 0.005);
        }
    }

    #[test]
    fn a_long_frame_does_not_dim_the_lines() {
        let mut s = scene();
        note(&mut s, 0, 0.0);
        for dt in [FRAME, 1.4, FRAME] {
            send(&mut s, &line(1, 0, true));
            s.lines.arrange(dt);
            assert_eq!(given(&s)[0].light, 1.0, "after {dt} s");
        }
    }

    #[test]
    fn an_edit_does_not_touch_a_held_voice() {
        let mut s = scene();
        note(&mut s, 0, 12.0);
        note(&mut s, 1, 0.0);
        let before = frame(&mut s, &[(0, true), (1, true)]);
        table(&mut s);
        for _ in 0..3 {
            let now = frame(&mut s, &[(0, true), (1, true)]);
            for v in [0, 1] {
                assert_eq!(of(&now, v).middle, of(&before, v).middle);
                assert_eq!(of(&now, v).light, 1.0);
            }
        }
    }

    #[test]
    fn broken_input_is_harmless() {
        let mut s = scene();
        let mut seed = 1u64;
        let mut random = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            seed >> 32
        };
        let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, 0.0];
        for frame in 0..200 {
            for (slot, _) in SHAPES {
                for voice in 0..8 {
                    let whole = Line {
                        pitch: odd[random() as usize % odd.len()],
                        ..line(slot, voice, true)
                    };
                    // Some lines are cut in the middle.
                    let pieces = if random() % 3 == 0 { 7 } else { usize::MAX };
                    for r in whole.records().take(pieces) {
                        s.apply(&r.to_bytes());
                    }
                }
            }
            let flood = if frame % 50 == 0 { 20_000 } else { 20 };
            for _ in 0..flood {
                let noise = Record {
                    pos: random(),
                    data: random() << 32 | random(),
                    value: odd[random() as usize % odd.len()],
                    aux: odd[random() as usize % odd.len()],
                    source: random() as u16 % 6,
                    index: random() as u16 % 20,
                    // No new table, so that the lines stay.
                    kind: Kind::ALL[1 + random() as usize % (Kind::ALL.len() - 1)],
                    role: Role::ALL[random() as usize % Role::ALL.len()],
                    voice: random() as u8,
                    held: random() as u8,
                };
                s.apply(&noise.to_bytes());
            }
            s.advance(FRAME);
            s.lines.arrange(FRAME);
            for bytes in [s.input((640, 400)), s.lines.input()] {
                for b in bytes.as_chunks::<4>().0 {
                    assert!(f32::from_le_bytes(*b).is_finite());
                }
            }
        }
        // The stream goes on as if nothing had happened.
        for (slot, _) in SHAPES {
            for voice in 0..8 {
                send(&mut s, &line(slot, voice, true));
            }
        }
        s.lines.arrange(FRAME);
        assert_eq!(given(&s).len(), 16);
    }

    #[test]
    fn voices_of_random_sources_do_not_pile_up() {
        let mut s = scene();
        for voice in 0..=255 {
            for (slot, _) in SHAPES {
                send(&mut s, &line(slot, voice, true));
            }
        }
        s.lines.arrange(FRAME);
        assert_eq!(given(&s).len(), LINES);
    }

    #[test]
    fn a_piece_without_a_shape_has_the_lattice() {
        let mut s = Scene::new();
        assert_eq!(s.look(), Look::Lines);
        let head = |index| Record {
            index,
            ..rec(Kind::Table, Role::None, 0)
        };
        s.apply(&head(1).to_bytes());
        assert_eq!(s.look(), Look::Lines, "the table is not complete");
        s.apply(&rec(Kind::Source, Role::Key, 0).to_bytes());
        assert_eq!(s.look(), Look::Lattice);
        table(&mut s);
        assert_eq!(s.look(), Look::Lines);
    }

    /// A voice of the engine: its keyboard, its envelope and its Shape.
    #[derive(Clone, Copy, Default)]
    struct Voice {
        shape: usize,
        pitch: f32,
        held: bool,
        strikes: u8,
        /// The sample of the last release.
        up: u64,
        sounding: bool,
    }

    /// Sends lines as `LineTap` does: every fourth block, the voices in turn.
    struct Engine {
        scene: Scene,
        pos: u64,
        voices: Vec<Voice>,
        /// Time constant of the release in seconds.
        release: f32,
        /// `base_hz`, in semitones.
        base: f32,
        /// The sample and the lines of each frame.
        seen: Vec<(u64, Vec<Given>)>,
    }

    fn engine(voices: usize, release: f32) -> Engine {
        let mut scene = Scene::new();
        table(&mut scene);
        Engine {
            scene,
            pos: 0,
            voices: vec![Voice::default(); voices],
            release,
            base: 0.0,
            seen: Vec::new(),
        }
    }

    impl Engine {
        fn on(&mut self, voice: usize, pitch: f32) {
            let v = &mut self.voices[voice];
            (v.pitch, v.held, v.sounding) = (pitch, true, true);
            v.strikes = (v.strikes + 1) % 4;
        }

        fn off(&mut self, voice: usize) {
            (self.voices[voice].held, self.voices[voice].up) = (false, self.pos);
        }

        /// The envelope of a voice, 0 once it is under a ten-thousandth.
        fn envelope(&self, voice: usize) -> f32 {
            let v = self.voices[voice];
            let since = (self.pos - v.up) as f32 / SR;
            let e = if v.held {
                1.0
            } else {
                (-since / self.release).exp()
            };
            if v.sounding && e > 1e-4 {
                e
            } else {
                0.0
            }
        }

        /// Lets `secs` seconds pass. Every frame is drawn, checked and kept.
        fn play(&mut self, secs: f32) {
            let end = self.pos + (secs * SR) as u64;
            while self.pos < end {
                self.pos += BLOCK;
                for n in 0..self.voices.len() {
                    let v = self.voices[n];
                    let turn = v.shape as u64 + n as u64;
                    if v.strikes == 0 && !v.sounding || !(self.pos / BLOCK + turn).is_multiple_of(4)
                    {
                        continue;
                    }
                    let e = self.envelope(n);
                    let line = Line {
                        pos: self.pos,
                        points: [n as f32 / 16.0; LINE_POINTS],
                        pitch: v.pitch + self.base,
                        strikes: v.strikes,
                        loudness: (7.0 * (1.0 + e.log10() / 4.0)).ceil() as u8,
                        sounding: v.sounding,
                        ..line(SHAPES[v.shape].0, n as u8, v.held)
                    };
                    send(&mut self.scene, &line);
                }
                if self.pos / FRAME_POS != (self.pos - BLOCK) / FRAME_POS {
                    self.scene.lines.arrange(FRAME);
                    let now = given(&self.scene);
                    self.seen.push((self.pos, now));
                }
            }
        }

        /// The frames from `secs` seconds after sample `pos` on.
        fn after(&self, pos: u64, secs: f32) -> impl Iterator<Item = &Vec<Given>> {
            let from = pos + (secs * SR) as u64;
            let frames = self.seen.iter().filter(move |f| f.0 >= from);
            frames.map(|f| &f.1)
        }

        /// The voices that have light now, from the bottom.
        fn lit(&self) -> Vec<usize> {
            number(&given(&self.scene))
        }
    }

    fn number(now: &[Given]) -> Vec<usize> {
        let voice = |g: &Given| (g.points[0] * 16.0).round() as usize;
        now.iter().map(voice).collect()
    }

    /// Item 1: every strike takes the next voice, or the same one.
    #[test]
    fn mashing_a_key_shows_one_line() {
        for voices in [1, 8] {
            for (hold, gap) in [(0.05, 0.05), (0.002, 0.098), (0.09, 0.01), (0.03, 0.12)] {
                let mut e = engine(voices, 0.7);
                for k in 0..20 {
                    e.on(k % voices, 3.0);
                    e.play(hold);
                    e.off(k % voices);
                    e.play(gap);
                }
                e.play(8.0);
                let what = format!("{voices} voices, {hold} s and {gap} s");
                assert!(e.seen.iter().all(|(_, now)| now.len() <= 1), "{what}");
                for now in e.after(0, 0.02).take(119) {
                    assert_eq!(now.len(), 1, "{what}");
                    assert_eq!((now[0].middle, now[0].height), (0.5, 1.0), "{what}");
                    assert!(now[0].light > 0.4, "{what}: {}", now[0].light);
                }
                assert!(e.lit().is_empty(), "{what}");
            }
        }
    }

    /// Item 2.
    #[test]
    fn a_chord_shows_the_held_notes() {
        for n in 1..=16 {
            let mut e = engine(16, 0.7);
            // Other notes were let go just before, on the voices from the top down.
            for k in 0..3 {
                e.on(15 - k, 40.0 + k as f32);
                e.play(0.06);
                e.off(15 - k);
            }
            let up = e.pos;
            for v in 0..n {
                e.on(v, v as f32);
            }
            e.play(0.4);
            let mut held: Vec<usize> = (0..n).collect();
            for now in e.after(up, 0.15) {
                assert_eq!(number(now), held);
            }
            // One key after another comes up.
            while held.len() > 1 {
                let voice = held.remove(held.len() / 2);
                e.off(voice);
                let up = e.pos;
                e.play(0.4);
                for now in e.after(up, 0.15) {
                    assert_eq!(number(now), held, "voice {voice} was let go");
                    assert!(now.iter().all(|g| g.light == 1.0));
                }
                for now in e.after(up, 0.3) {
                    for (k, g) in now.iter().enumerate() {
                        let height = 1.0 / held.len() as f32;
                        let middle = (k as f32 + 0.5) * height;
                        let off = (g.height - height).abs().max((g.middle - middle).abs());
                        assert!(off < 0.005, "off by {off}");
                    }
                }
            }
        }
    }

    /// Item 3: the notes begin 0.1 s after each other, or on one sample, and are let go one after
    /// another or at once.
    #[test]
    fn the_last_note_stays_until_it_is_silent() {
        let pitches = [4.0, 0.0, 9.0, 2.0];
        for order in [[0, 1, 2, 3], [3, 1, 0, 2]] {
            for apart in [0.1, 0.0] {
                for between in [0.12, 0.004, 0.0] {
                    for release in [0.7, 0.05] {
                        let mut e = engine(4, release);
                        for (v, pitch) in pitches.into_iter().enumerate() {
                            e.on(v, pitch);
                            e.play(apart);
                        }
                        e.play(0.1);
                        for v in order {
                            e.off(v);
                            e.play(between);
                        }
                        let up = e.voices.iter().map(|v| v.up).max().unwrap();
                        let last = if apart > 0.0 { 3 } else { 2 };
                        let silent = e.voices[last].up + (release * 10_000f32.ln() * SR) as u64;
                        let what = format!("{order:?}, {apart}, {between}, {release}");
                        e.play(10.0 * release + 0.5);
                        // The last begun may ring out while other keys are held.
                        if silent <= up + SR as u64 / 4 {
                            assert!(e.after(silent.max(up), 0.1).all(Vec::is_empty), "{what}");
                            continue;
                        }
                        let mut light = f32::INFINITY;
                        for (pos, now) in e.seen.iter().filter(|f| f.0 >= up + 7200) {
                            if *pos < silent {
                                assert_eq!(number(now), [last], "{what}");
                                if *pos >= up + 14400 {
                                    let off = (now[0].height - 1.0).abs();
                                    assert!(off < 0.005, "{what}: off by {off}");
                                    assert!(now[0].light <= light, "{what}");
                                    light = now[0].light;
                                }
                            } else if *pos >= silent + 4800 {
                                assert!(now.is_empty(), "{what}");
                            }
                        }
                        assert!(light < 0.5, "{what}: {light}");
                        assert!(e.scene.lines.quiet > 0.9, "{what}");
                    }
                }
            }
        }
    }

    /// The voices tell of one release in turn, a frame can fall in between, and the first of them
    /// can be the one that stays.
    #[test]
    fn a_chord_let_go_at_once_does_not_flicker() {
        for last in 0..4 {
            for at in 0..13 {
                let mut e = engine(4, 0.7);
                for v in 0..4 {
                    e.on(v, if v == last { 9.0 } else { v as f32 });
                }
                e.play(0.1 + at as f32 * BLOCK as f32 / SR);
                (0..4).for_each(|v| e.off(v));
                e.play(0.3);
                for now in e.after(0, 0.02) {
                    let g = now.iter().find(|g| g.points[0] == last as f32 / 16.0);
                    assert!(g.is_some_and(|g| g.light > 0.9), "voice {last}, block {at}");
                }
            }
        }
    }

    /// Item 4: gaps of a sequence, on one voice or on the next, with a release that ends in the
    /// gap or not.
    #[test]
    fn short_gaps_do_not_dim_the_note() {
        for voices in [1, 4] {
            for gap in [0.0, 0.004, 0.02, 0.049] {
                for release in [0.7, 0.002] {
                    for pitches in [[3.0; 4], [0.0, 7.0, 3.0, 12.0]] {
                        let mut e = engine(voices, release);
                        for k in 0..24 {
                            let voice = k % voices;
                            e.on(voice, pitches[k % 4]);
                            let start = e.pos;
                            e.play(0.12);
                            e.off(voice);
                            e.play(gap);
                            // The first line of a note comes within 256 samples.
                            for now in e.after(start, 0.006) {
                                let at = number(now).iter().position(|&n| n == voice);
                                let light = at.map_or(0.0, |at| now[at].light);
                                let what = format!("{voices} voices, {gap} s, {release} s");
                                assert!(light >= 0.9, "{what}, note {k}: {light}");
                                assert_eq!(now[at.unwrap()].height, 1.0, "{what}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn two_keys_in_turn_and_a_trill() {
        for (hold, gap) in [(0.1, 0.02), (0.06, 0.0)] {
            let mut e = engine(8, 0.7);
            for k in 0..30 {
                let voice = k % 8;
                e.on(voice, (k % 2) as f32 * 2.0);
                let start = e.pos;
                e.play(hold);
                e.off(voice);
                e.play(gap);
                for now in e.after(start, 0.006) {
                    let new = now.iter().find(|g| g.points[0] == voice as f32 / 16.0);
                    let new = new.expect("the new note");
                    assert_eq!((new.light, new.middle, new.height), (1.0, 0.5, 1.0));
                    // What is left of the other key only fades.
                    assert!(now.len() <= 2 && now.iter().filter(|g| g.light == 1.0).count() == 1);
                }
            }
        }
        // A trill over a held note.
        let mut e = engine(8, 0.7);
        e.on(7, -12.0);
        for k in 0..20 {
            e.on(k % 7, (k % 2) as f32);
            e.play(0.1);
            e.off(k % 7);
        }
        for now in e.after(0, 0.02) {
            let full = now.iter().filter(|g| g.light == 1.0);
            assert_eq!(full.count(), 2);
            assert_eq!(number(now)[0], 7);
        }
    }

    /// A held chord with its highest or its middle note struck again and again.
    #[test]
    fn a_note_of_a_held_chord_struck_again_keeps_its_line() {
        for again in [5.0, 9.0] {
            let mut e = engine(8, 0.7);
            for (v, pitch) in [(0, 0.0), (1, 14.0 - again)] {
                e.on(v, pitch);
            }
            for k in 0..20 {
                e.on(2 + k % 6, again);
                e.play(0.07);
                e.off(2 + k % 6);
                e.play(0.03);
            }
            for now in e.after(0, 0.02) {
                assert_eq!(now.len(), 3);
                for (k, g) in now.iter().enumerate() {
                    assert!((g.middle - (k as f32 + 0.5) / 3.0).abs() < 1e-6);
                    assert_eq!(g.light, 1.0);
                }
            }
        }
    }

    #[test]
    fn a_voice_taken_by_another_note_moves() {
        let mut e = engine(16, 0.7);
        for v in 0..16 {
            e.on(v, v as f32);
        }
        e.play(0.1);
        assert_eq!(e.lit(), (0..16).collect::<Vec<_>>());
        e.on(0, 30.0);
        e.play(0.03);
        let all: Vec<usize> = (1..16).chain([0]).collect();
        assert_eq!(e.lit(), all);
        assert_eq!(given(&e.scene).last().unwrap().light, 1.0);
        // A voice that rings, unseen, is taken too.
        e.off(3);
        e.play(0.3);
        e.on(3, -5.0);
        e.play(0.03);
        assert_eq!(e.lit()[0], 3);
    }

    /// An edit and a load: the table comes again, and the strikes go on.
    #[test]
    fn edits_and_new_pieces_keep_to_the_rule() {
        for held in [true, false] {
            let mut e = engine(4, 0.7);
            for v in 0..3 {
                e.on(v, 5.0 * v as f32);
                e.play(0.1);
            }
            for v in 0..3 {
                if !held {
                    e.off(v);
                }
            }
            e.play(0.4);
            let want = if held { vec![0, 1, 2] } else { vec![2] };
            assert_eq!(e.lit(), want);
            let edit = e.pos;
            table(&mut e.scene);
            e.play(0.3);
            assert!(e.after(edit, 0.0).all(|now| number(now) == want));

            // A piece with one Shape, another module, in the slot of the first.
            let head = Record {
                index: 1,
                ..rec(Kind::Table, Role::None, 0)
            };
            let shape = Record {
                data: 77,
                ..rec(Kind::Source, Role::Line, 0)
            };
            for r in [head, shape] {
                e.scene.apply(&r.to_bytes());
            }
            let old = std::mem::replace(&mut e.voices, vec![Voice::default(); 4]);
            e.play(0.5);
            assert!(e.lit().is_empty());
            assert!(e.scene.lines.quiet > 0.9);
            // Back to the first one, where nothing sounds any more. The count goes on.
            table(&mut e.scene);
            e.voices = old;
            for v in &mut e.voices {
                (v.held, v.sounding) = (false, false);
            }
            e.play(0.2);
            assert!(e.lit().is_empty());
            e.on(1, 3.0);
            e.play(0.05);
            assert_eq!(e.lit(), [1]);
        }
    }

    #[test]
    fn a_restarted_picture_shows_what_is_played() {
        for held in [2, 0] {
            let mut e = engine(4, 0.7);
            for (v, pitch) in [7.0, 0.0, 4.0, 12.0].into_iter().enumerate() {
                e.on(v, pitch);
                e.play(0.05);
            }
            (held..4).for_each(|v| e.off(v));
            e.play(0.1);
            e.scene = Scene::new();
            table(&mut e.scene);
            let start = e.pos;
            e.play(0.5);
            let want: &[usize] = if held > 0 { &[1, 0] } else { &[3] };
            for now in e.after(start, 0.006) {
                assert_eq!(number(now), want);
                assert_eq!(now[0].height, 1.0 / want.len() as f32);
            }
        }
    }

    /// The position starts over, and all voices are silent.
    #[test]
    fn an_engine_that_starts_over_leaves_no_line() {
        let mut e = engine(4, 0.7);
        (0..3).for_each(|v| e.on(v, v as f32));
        e.play(0.5);
        e.pos = 0;
        e.seen.clear();
        for v in &mut e.voices {
            (v.held, v.sounding, v.up) = (false, false, 0);
        }
        e.on(3, 1.0);
        e.play(0.3);
        assert!(e.after(0, 0.15).all(|now| number(now) == [3]));
        e.on(1, 5.0);
        e.play(0.03);
        assert_eq!(e.lit(), [3, 1]);
    }

    #[test]
    fn two_shapes_are_one_picture() {
        let mut e = engine(4, 0.7);
        (e.voices[2].shape, e.voices[3].shape) = (1, 1);
        // Both play one note: two Shapes, two lines.
        e.on(0, 0.0);
        e.on(2, 0.0);
        e.play(0.1);
        assert_eq!(e.lit(), [0, 2]);
        e.off(0);
        let up = e.pos;
        e.play(0.3);
        assert!(e.after(up, 0.15).all(|now| number(now) == [2]));
        e.on(1, 7.0);
        e.play(0.1);
        assert_eq!(e.lit(), [2, 1]);
        // Nothing is held in either: the last of all, not one of each.
        e.off(1);
        e.off(2);
        let up = e.pos;
        e.play(0.5);
        assert!(e.after(up, 0.15).all(|now| number(now) == [1]));
        // The note of one Shape is not struck again by the other.
        e.on(3, 7.0);
        e.play(0.02);
        assert_eq!(e.lit(), [1, 3]);
    }

    /// `base_hz` goes up and down by an octave under a held chord.
    #[test]
    fn an_octave_step_moves_nothing() {
        let mut e = engine(8, 0.7);
        let pitches = [0.0, 16.0, 7.0, 24.0, 12.0];
        for (v, pitch) in pitches.into_iter().enumerate() {
            e.on(v, pitch);
        }
        e.play(0.1);
        let start = e.pos;
        for k in 0..40 {
            e.base = [12.0, 0.0, -24.0, 3.0][k % 4];
            // The step falls at every place between two frames.
            e.play(0.031);
        }
        for now in e.after(start, 0.0) {
            assert_eq!(number(now), [0, 2, 4, 1, 3]);
            for (k, g) in now.iter().enumerate() {
                assert!((g.middle - (k as f32 + 0.5) / 5.0).abs() < 1e-6);
            }
        }
    }

    /// A push while nothing is held bends the note that rings, and no silent Shape comes in.
    #[test]
    fn a_push_is_no_note() {
        let mut e = engine(4, 0.7);
        e.on(1, 0.0);
        e.on(2, 9.0);
        e.play(0.1);
        e.off(1);
        e.off(2);
        e.play(0.4);
        let start = e.pos;
        for bend in [3.0, 15.0, -10.0] {
            e.voices[2].pitch = 9.0 + bend;
            e.play(0.1);
        }
        assert!(e.after(start, 0.0).all(|now| number(now) == [2]));
        let mut silent = scene();
        assert!(frame(&mut silent, &[(0, false)]).is_empty());
    }
}
