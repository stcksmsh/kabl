//! The lines of the Shape voices: which are shown, where each one stands and how bright it is.
//! The points are the engine's; only places and light move here.

use kabl_telemetry::{Line, LineReader, Record, LINE_POINTS};

/// Lines in the buffer; `gpu.rs` writes the same number into the shader.
pub const LINES: usize = 64;

/// A sounding voice sends a line every few milliseconds. After this many seconds without one,
/// its piece or its engine is gone.
const SILENT: f32 = 0.15;
/// Rate of the light per second: a line that leaves has 3 % left 0.35 s later.
const DIM: f32 = 10.0;
/// A line this dark is removed.
const DARK: f32 = 0.004;
/// Light of a voice that rings on after its note, and its part of the height.
const RINGING_LIGHT: f32 = 0.2;
const RINGING_SHARE: f32 = 0.3;
/// Rate of the critically damped move to a new place: within 0.1 % after 0.3 s.
const MOVE: f32 = 32.0;

/// Part of the trail that is left after 1/60 s: about half a second is seen. The trail of a piece
/// that is gone goes with its lines.
const KEEP: f32 = 0.955;
const KEEP_GONE: f32 = 0.8;

/// Semitones between two lines of a held voice. A new note leaps further, a glide or a bend less.
const LEAP: f32 = 2.0;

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

struct Strand {
    module: u64,
    line: Line,
    /// The pitch of the line before, or this one's for a new note.
    was: f32,
    /// A new note stands at its place at once; only lines that stay glide.
    new: bool,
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
    /// Light of the mark that is shown while no voice sounds.
    quiet: f32,
}

impl Lines {
    pub fn new() -> Self {
        Lines {
            reader: LineReader::new(),
            strands: Vec::new(),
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
        let known = |s: &Strand| (s.module, s.line.voice) == (module, line.voice);
        let (at, new) = match self.strands.iter().position(known) {
            Some(at) => {
                let s = &self.strands[at];
                if !s.line.sounding && !line.sounding {
                    return;
                }
                let moved = (line.pitch - s.line.pitch).abs();
                let struck = line.held && (!s.line.held || moved > LEAP);
                (at, moved > 0.0 && (struck || !s.sounds()))
            }
            None if !line.sounding || self.strands.len() == LINES => return,
            None => {
                self.strands.push(Strand {
                    module,
                    line,
                    was: line.pitch,
                    new: true,
                    age: 0.0,
                    light: RINGING_LIGHT,
                    middle: Glide::default(),
                    height: Glide::default(),
                    undrawn: None,
                });
                (self.strands.len() - 1, true)
            }
        };
        let s = &mut self.strands[at];
        if line.held {
            s.light = 1.0;
        }
        s.was = if new { line.pitch } else { s.line.pitch };
        s.new |= new;
        s.age = 0.0;
        s.undrawn = made;
        s.line = line;
        if new {
            let s = self.strands.remove(at);
            let order = |a: &Strand, b: &Strand| {
                let voice = |s: &Strand| (s.module, s.line.voice);
                let pitch = a.line.pitch.total_cmp(&b.line.pitch);
                pitch.then(voice(a).cmp(&voice(b)))
            };
            let above = self.strands.iter().position(|o| order(o, &s).is_gt());
            self.strands.insert(above.unwrap_or(self.strands.len()), s);
        }
    }

    /// Gives every line its lane, low notes low, and moves places and light on by `dt` seconds.
    pub fn arrange(&mut self, dt: f32) {
        for s in &mut self.strands {
            // After a frame that took long, the lines that came during it are not old.
            s.age += dt.min(SILENT / 3.0);
            if !s.sounds() {
                s.was = s.line.pitch;
            }
            let light = match (s.sounds(), s.line.held) {
                (false, _) => 0.0,
                (true, true) => 1.0,
                (true, false) => RINGING_LIGHT,
            };
            s.light = light + (s.light - light) * (-DIM * dt).exp();
        }
        self.strands.retain(|s| s.sounds() || s.light > DARK);
        for i in 1..self.strands.len() {
            let mut at = i;
            while at > 0 && self.strands[at].passed(&self.strands[at - 1]) {
                self.strands.swap(at, at - 1);
                at -= 1;
            }
        }

        let share = |s: &Strand| if s.line.held { 1.0 } else { RINGING_SHARE };
        let sounding = self.strands.iter().filter(|s| s.sounds());
        let whole: f32 = sounding.map(share).sum();
        let mut from = 0.0;
        for s in &mut self.strands {
            // A line that leaves fades where it is.
            if s.sounds() {
                let height = share(s) / whole;
                (s.middle.to, s.height.to) = (from + height / 2.0, height);
                from += height;
            }
            if std::mem::take(&mut s.new) {
                s.middle.jump();
                s.height.jump();
            }
            s.middle.advance(dt);
            s.height.advance(dt);
        }

        let quiet = if self.strands.is_empty() { 1.0 } else { 0.0 };
        self.quiet = quiet + (self.quiet - quiet) * (-DIM * dt).exp();
    }

    /// The times of the lines that this frame showed first.
    pub fn take_undrawn(&mut self) -> impl Iterator<Item = f64> + '_ {
        self.strands.iter_mut().filter_map(|s| s.undrawn.take())
    }

    /// The storage buffer of the shader: `struct Lines` in `lines.wgsl`.
    pub fn input(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(3 + LINES * (4 + LINE_POINTS));
        let gone = self.strands.iter().any(|s| s.age > SILENT);
        let keep = if gone { KEEP_GONE } else { KEEP };
        v.extend([self.strands.len() as f32, self.quiet, keep]);
        for s in &self.strands {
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
        pitch: [f32; 8],
        sounding: [bool; 8],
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
            pitch: [0.0; 8],
            sounding: [false; 8],
        }
    }

    fn note(s: &mut Play, voice: u8, pitch: f32) {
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
        for &(voice, held) in voices {
            let points = [voice as f32 / 8.0; LINE_POINTS];
            s.sounding[voice as usize] |= held;
            let line = Line {
                points,
                sounding: s.sounding[voice as usize],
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
                resting: true,
                sounding: false,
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
            assert_eq!(given(&s).len(), 3);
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
            assert!(of(&now, 0).light >= RINGING_LIGHT, "frame {k}");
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
        let now = frame(&mut s, &[(3, false), (0, true), (2, false), (1, true)]);
        assert_eq!(now.len(), 3, "voice 3 is silent");
        let whole = 2.0 + RINGING_SHARE;
        for (voice, middle) in [(1, 0.5), (2, 1.0 + RINGING_SHARE / 2.0), (0, whole - 0.5)] {
            let off = of(&now, voice).middle - middle / whole;
            assert!(off.abs() < 1e-6, "voice {voice} is off by {off}");
        }
        assert!((of(&now, 2).light - RINGING_LIGHT).abs() < 1e-6);
        assert_eq!(of(&now, 0).light, 1.0);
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
        // A new note without a gap stands at its place at once.
        assert!((slide(-1.0, 9.0, 1)[1] - lanes[2]).abs() < 1e-6);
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
}
