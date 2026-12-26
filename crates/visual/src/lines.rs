//! The lines of the Shape voices: which are shown, where each one stands and how bright it is.
//! The points are the engine's; only places and light move here.
//!
//! The picture shows the playing: one line for each held note, and with every key up only the
//! note let go last, until it is silent. The other voices ring on unseen.

use kabl_telemetry::{Line, LineReader, Record, LINE_POINTS};

/// Lines in the buffer; `gpu.rs` writes the same number into the shader.
pub const LINES: usize = 64;

/// A sounding voice sends a line every few milliseconds. After this many seconds without one,
/// its piece or its engine is gone.
const SILENT: f32 = 0.15;
/// After this many seconds without any line the picture starts again. It is less than `SILENT`:
/// the voices are forgotten all at once or not at all.
const STALL: f32 = 0.1;
/// Samples between two lines of a sounding voice. The voices take turns, so what happens on one
/// sample is told over this many.
const TURNS: u64 = 256;
/// Seconds that a key counts as down after it was let go: a gap of 0.05 s changes nothing. Keys
/// let go within this time of each other leave together.
const HOLD: f32 = 0.055;
/// Fingers of one chord come down within this many seconds. A note that begins just after a key
/// was let go keeps that key down for so long, or until `CHANGE`: the key may be struck again.
const SPREAD: f32 = 0.04;
const CHANGE: f32 = 0.085;
/// Light per second of a line that comes back or leaves: one frame of a slow picture.
const FADE: f32 = 31.0;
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

/// The last note of a voice. It stays while the voice sounds, shown or not.
#[derive(Clone)]
struct Strand {
    module: u64,
    line: Line,
    /// The pitch of the line before, or this one's for a new note.
    was: f32,
    /// The sample of the first line of its note.
    begun: u64,
    /// The pitch of a note that began and has no place yet.
    struck: Option<f32>,
    /// A new note has its light at once.
    new: bool,
    /// The voice plays another note, or its engine is gone: this is only what was seen of it.
    taken: bool,
    /// The sample at which its key was let go before the last strike, or 0 for a new note.
    left: u64,
    /// The sample of the last line with the key down.
    up: u64,
    /// Seconds since then, or infinite when the key was never seen down. 0 in the first frame of
    /// a note, which is seen however short it was.
    let_go: f32,
    /// The key counts as down until `let_go` is this.
    stay: f32,
    /// It was shown when a key was last down, or it is the one that stays since.
    last: bool,
    /// The highest loudness since `up`.
    peak: u8,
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

/// Whether two notes of one Shape are the same.
fn same(a: f32, b: f32) -> bool {
    (a - b).abs() <= SAME
}

pub struct Lines {
    reader: LineReader,
    /// From the bottom of the picture to the top.
    strands: Vec<Strand>,
    /// The sample of the newest line.
    pos: u64,
    /// Seconds since then.
    age: f32,
    /// The sample of the first line of all.
    start: Option<u64>,
    /// Samples per second.
    pub rate: f32,
    /// Light of the mark that is shown while no line is.
    quiet: f32,
}

impl Lines {
    pub fn new() -> Self {
        Lines {
            reader: LineReader::new(),
            strands: Vec::new(),
            pos: 0,
            age: 0.0,
            start: None,
            rate: 48000.0,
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
        if line.pos < self.pos || self.age > STALL {
            // The engine started over, or the sound stood still. What sounds now was struck
            // before, nobody knows in which order.
            for s in &mut self.strands {
                (s.taken, s.line.held, s.struck, s.last) = (true, false, None, false);
                (s.age, s.let_go) = (f32::INFINITY, f32::INFINITY);
            }
            self.start = None;
        }
        (self.pos, self.age) = (line.pos, 0.0);
        let start = *self.start.get_or_insert(line.pos);
        let known = |s: &Strand| !s.taken && (s.module, s.line.voice) == (module, line.voice);
        let Some(at) = self.strands.iter().position(known) else {
            if line.sounding && self.strands.len() == LINES {
                let taken = self.strands.iter().position(|s| s.taken);
                taken.map(|at| self.strands.remove(at));
            }
            if line.sounding && self.strands.len() < LINES {
                // What sounds when the picture starts was struck before.
                let rings = !line.held && line.pos < start.saturating_add(TURNS);
                self.strands.push(Strand {
                    module,
                    line,
                    was: line.pitch,
                    begun: line.pos,
                    struck: Some(line.pitch),
                    new: false,
                    taken: false,
                    left: 0,
                    up: line.pos,
                    let_go: if rings { f32::INFINITY } else { 0.0 },
                    stay: HOLD,
                    last: rings,
                    peak: line.loudness,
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
        // Another note takes the voice: the line of the one before it leaves as if let go.
        let other = struck && s.light > 0.0 && !same(s.line.pitch, line.pitch);
        let before = other.then(|| s.clone());
        if other {
            s.light = 0.0;
        }
        if struck {
            s.left = if s.light > 0.0 { s.up } else { 0 };
            (s.struck, s.begun) = (Some(line.pitch), line.pos);
        }
        if struck || line.held {
            (s.up, s.let_go, s.stay) = (line.pos, 0.0, HOLD);
            s.peak = line.loudness;
        }
        s.peak = s.peak.max(line.loudness);
        s.was = s.line.pitch;
        s.age = 0.0;
        s.undrawn = made;
        s.line = line;
        if let Some(mut s) = before.filter(|_| self.strands.len() < LINES) {
            (s.taken, s.line.held, s.struck, s.undrawn) = (true, false, None, None);
            self.strands.insert(at, s);
        }
    }

    /// A key that is down in the last line of another voice may have come up before this note
    /// began. The next line of that voice tells.
    fn waits(&self, s: &Strand) -> bool {
        let older = |o: &Strand| o.line.held && o.sounds() && o.line.pos < s.begun;
        s.struck.is_some()
            && self.pos < s.begun.saturating_add(TURNS)
            && self.strands.iter().any(older)
    }

    /// Keeps the lines of the keys just let go while the next chord comes in. When a single note
    /// follows a single one, the old line leaves at once.
    fn keep(&mut self, at: usize) {
        let (begun, rate) = (self.strands[at].begun, self.rate);
        let since = |pos: u64| begun.saturating_sub(pos) as f32 / rate;
        let left = |s: &Strand| s.let_go.is_finite() && !s.line.held && since(s.up) < s.stay;
        let chord = |s: &Strand| s.line.held && since(s.begun) < CHANGE;
        let others = self.strands.iter().enumerate().filter(|(o, _)| *o != at);
        let mut near = others.filter(|(_, s)| left(s) || chord(s));
        let single = near.next().is_some() && near.next().is_none();
        for s in self.strands.iter_mut().filter(|s| left(s)) {
            s.stay = if single {
                // The same note may have begun too, on a voice that tells later.
                since(s.up) + TURNS as f32 / rate
            } else {
                s.stay.max(since(s.up) + SPREAD).min(CHANGE)
            };
        }
    }

    /// Gives the note that began the line of the same note before it, or its own place by pitch.
    fn strike(&mut self, at: usize, pitch: f32) {
        self.keep(at);
        let s = &mut self.strands[at];
        (s.struck, s.was, s.stay) = (None, s.line.pitch, HOLD);
        if s.let_go.is_finite() {
            s.let_go = 0.0;
        }
        let module = s.module;
        if s.light > 0.0 {
            s.light = 1.0;
            return;
        }
        let again = |o: &Strand| {
            o.module == module && !o.line.held && o.light > 0.0 && same(o.line.pitch, pitch)
        };
        if let Some(place) = self.strands.iter().position(again) {
            self.strands.swap(at, place);
            let old = &mut self.strands[at];
            (old.light, old.let_go) = (0.0, f32::INFINITY);
            let (middle, height, up) = (old.middle, old.height, old.up);
            let s = &mut self.strands[place];
            (s.middle, s.height, s.left, s.light) = (middle, height, up, 1.0);
            return;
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

    /// With every key up: the note let go last. Of those let go together it is the one that began
    /// last, and of those that began together the highest. When it is silent, no other follows.
    fn last(&mut self) -> Option<usize> {
        let of = &self.strands;
        let mut last: Vec<usize> = (0..of.len()).filter(|&at| of[at].last).collect();
        let latest = last.iter().map(|&at| of[at].let_go);
        let latest = latest.fold(f32::INFINITY, f32::min);
        last.retain(|&at| of[at].let_go <= latest + HOLD);
        let begun = last.iter().map(|&at| of[at].begun).max()?;
        last.retain(|&at| begun - of[at].begun < TURNS);
        let pitch = |at: &usize| of[*at].line.pitch;
        let last = last
            .into_iter()
            .max_by(|a, b| pitch(a).total_cmp(&pitch(b)))?;
        for (at, s) in self.strands.iter_mut().enumerate() {
            s.last = at == last;
        }
        let s = &self.strands[last];
        (!s.taken && s.sounds() && s.line.loudness > 0).then_some(last)
    }

    /// Per strand whether its key counts as down.
    fn down(&self) -> Vec<bool> {
        let sounding = self.strands.iter().filter(|s| s.sounds());
        let latest = sounding.map(|s| s.let_go).fold(f32::INFINITY, f32::min);
        let down = |s: &Strand| {
            let together = s.stay >= HOLD && latest < HOLD && s.let_go < latest + HOLD;
            let down = s.let_go < s.stay || together;
            down && s.sounds() && (s.light > 0.0 || !self.waits(s))
        };
        self.strands.iter().map(down).collect()
    }

    /// Per strand whether it has a lane of its own. A key that was let go has it until another
    /// note begins that can stand there, one that was not down together with it: the picture does
    /// not make room for both.
    fn lanes(&self, down: &[bool]) -> Vec<bool> {
        let mut lanes = down.to_vec();
        let mut new: Vec<_> = self.strands.iter().zip(down).filter(|s| *s.1).collect();
        // The first to begin has the fewest keys to choose from.
        new.sort_by_key(|(n, _)| n.begun);
        for (n, _) in new {
            let left = |&at: &usize| {
                let s = &self.strands[at];
                let apart = s.up < n.begun && s.begun >= n.left;
                lanes[at] && !s.line.held && s.light > 0.0 && apart
            };
            let off = |at: &usize| (self.strands[*at].line.pitch - n.line.pitch).abs();
            let near = |a: &usize, b: &usize| off(a).total_cmp(&off(b));
            if let Some(at) = (0..lanes.len()).filter(left).min_by(near) {
                lanes[at] = false;
            }
        }
        lanes
    }

    /// Gives every line that is shown its lane, low notes low, and moves places and light on by
    /// `dt` seconds.
    pub fn arrange(&mut self, dt: f32) {
        self.age += dt.min(SILENT / 3.0);
        for s in &mut self.strands {
            // After a frame that took long, the lines that came during it are not old.
            s.age += dt.min(SILENT / 3.0);
            if !s.sounds() {
                s.was = s.line.pitch;
            }
            if !s.line.held && s.let_go.is_finite() {
                s.let_go = self.pos.saturating_sub(s.up) as f32 / self.rate;
            }
        }
        let first = |l: &Lines| {
            let strands = l.strands.iter().enumerate();
            let ready = strands.filter(|(_, s)| !l.waits(s));
            let struck = ready.filter_map(|(at, s)| Some((s.begun, at, s.struck?)));
            struck.min_by_key(|s| (s.0, s.1))
        };
        while let Some((_, at, pitch)) = first(self) {
            self.strike(at, pitch);
        }
        for i in 1..self.strands.len() {
            let mut at = i;
            while at > 0 && self.strands[at].passed(&self.strands[at - 1]) {
                self.strands.swap(at, at - 1);
                at -= 1;
            }
        }

        let down = self.down();
        let mut lanes = self.lanes(&down);
        let held = lanes.iter().filter(|&&l| l).count();
        let last = if down.contains(&true) {
            for (s, &down) in self.strands.iter_mut().zip(&down) {
                s.last = down;
            }
            None
        } else {
            self.last()
        };
        if let Some(at) = last {
            lanes[at] = true;
        }
        let height = 1.0 / held.max(1) as f32;
        let mut from = 0.0;
        for (at, (s, down)) in self.strands.iter_mut().zip(down).enumerate() {
            let shown = down || last == Some(at);
            // A line that leaves fades where it is.
            if lanes[at] {
                (s.middle.to, s.height.to) = (from + height / 2.0, height);
                from += height;
                if s.light == 0.0 {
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
        // What it played before leaves as the lowest line.
        let new = now.last().unwrap();
        assert_eq!((new.points[0], new.light), (0.0, 1.0));
        assert!((new.middle - 5.0 / 6.0).abs() < 1e-3);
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
        /// The samples of the last strike and the last release.
        on: u64,
        up: u64,
        sounding: bool,
    }

    /// Sends lines as `LineTap` does: every fourth block, the voices in turn.
    struct Engine {
        scene: Scene,
        pos: u64,
        voices: Vec<Voice>,
        /// Time constant of the decay to 0 while the key is down, in seconds.
        decay: f32,
        /// Time constant of the release in seconds.
        release: f32,
        /// `base_hz`, in semitones.
        base: f32,
        /// Frames per second.
        fps: u64,
        /// The sample and the lines of each frame.
        seen: Vec<(u64, Vec<Given>)>,
    }

    /// Frames per second of a slow, a usual and a fast picture.
    const RATES: [u64; 3] = [30, 60, 144];

    fn engine(voices: usize, release: f32) -> Engine {
        let mut scene = Scene::new();
        table(&mut scene);
        Engine {
            scene,
            pos: 0,
            voices: vec![Voice::default(); voices],
            decay: f32::INFINITY,
            release,
            base: 0.0,
            fps: 60,
            seen: Vec::new(),
        }
    }

    impl Engine {
        fn on(&mut self, voice: usize, pitch: f32) {
            let v = &mut self.voices[voice];
            (v.pitch, v.held, v.sounding) = (pitch, true, true);
            v.on = self.pos;
            v.strikes = (v.strikes + 1) % 4;
        }

        fn off(&mut self, voice: usize) {
            (self.voices[voice].held, self.voices[voice].up) = (false, self.pos);
        }

        /// The envelope of a voice, 0 once it is under a ten-thousandth.
        fn envelope(&self, voice: usize) -> f32 {
            let v = self.voices[voice];
            let up = if v.held { self.pos } else { v.up };
            let secs = |from: u64, to: u64| to.saturating_sub(from) as f32 / SR;
            let decay = secs(v.on, up) / self.decay;
            let e = (-decay - secs(up, self.pos) / self.release).exp();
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
                    let mut points = [n as f32 / 16.0; LINE_POINTS];
                    points[1] = v.pitch / 32.0;
                    let line = Line {
                        pos: self.pos,
                        points,
                        pitch: v.pitch + self.base,
                        strikes: v.strikes,
                        loudness: (7.0 * (1.0 + e.log10() / 4.0)).ceil() as u8,
                        sounding: v.sounding,
                        ..line(SHAPES[v.shape].0, n as u8, v.held)
                    };
                    send(&mut self.scene, &line);
                }
                let frame = |pos: u64| pos * self.fps / SR as u64;
                if frame(self.pos) != frame(self.pos - BLOCK) {
                    self.scene.lines.arrange(1.0 / self.fps as f32);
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

    /// The notes as they were struck, from the bottom.
    fn pitches(now: &[Given]) -> Vec<f32> {
        now.iter().map(|g| (g.points[1] * 32.0).round()).collect()
    }

    /// Item 1: every strike takes the next voice, or the same one.
    #[test]
    fn mashing_a_key_shows_one_line() {
        for (voices, fps) in [1, 8].into_iter().flat_map(|v| RATES.map(|f| (v, f))) {
            for (hold, gap) in [(0.05, 0.05), (0.002, 0.098), (0.09, 0.01), (0.03, 0.12)] {
                let mut e = engine(voices, 0.7);
                e.fps = fps;
                for k in 0..20 {
                    e.on(k % voices, 3.0);
                    e.play(hold);
                    e.off(k % voices);
                    e.play(gap);
                }
                e.play(8.0);
                let what = format!("{voices} voices, {hold} s and {gap} s, {fps}");
                assert!(e.seen.iter().all(|(_, now)| now.len() <= 1), "{what}");
                for now in e.after(0, 0.02).take(2 * fps as usize - 1) {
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
        for (n, fps) in (1..=16).flat_map(|n| RATES.map(|f| (n, f))) {
            let mut e = engine(16, 0.7);
            e.fps = fps;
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
        let every = |order| {
            let apart = [0.1, 0.0].into_iter();
            apart.flat_map(move |a| RATES.map(|fps| (order, a, fps)))
        };
        for (order, apart, fps) in [[0, 1, 2, 3], [3, 1, 0, 2]].into_iter().flat_map(every) {
            for between in [0.12, 0.07, 0.045, 0.004, 0.0] {
                for release in [0.7, 0.05] {
                    let mut e = engine(4, release);
                    e.fps = fps;
                    for (v, pitch) in pitches.into_iter().enumerate() {
                        e.on(v, pitch);
                        e.play(apart);
                    }
                    e.play(0.1);
                    for v in order {
                        e.off(v);
                        e.play(between);
                    }
                    let up = e.voices[order[3]].up;
                    // Let go within 0.05 s of the last: the one that began last, or the highest.
                    let together = (0..4).filter(|&v| e.voices[v].up + 2400 >= up);
                    let last = if apart > 0.0 {
                        together.max().unwrap()
                    } else {
                        let pitch = |a: &usize, b: &usize| pitches[*a].total_cmp(&pitches[*b]);
                        together.max_by(pitch).unwrap()
                    };
                    let silent = e.voices[last].up + (release * 10_000f32.ln() * SR) as u64;
                    let what = format!("{order:?}, {apart}, {between}, {release}, {fps}");
                    e.play(10.0 * release + 0.5);
                    for v in (0..4).filter(|&v| v != last) {
                        let mut after = e.after(e.voices[v].up, 0.15);
                        assert!(after.all(|now| !number(now).contains(&v)), "{what}: {v}");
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

    /// A bass note is held under a melody and let go after it: no note of the melody comes back.
    #[test]
    fn a_held_note_let_go_last_stays_alone() {
        for (fps, wait) in RATES.into_iter().flat_map(|f| [(f, 0.07), (f, 0.4)]) {
            let mut e = engine(8, 0.7);
            e.fps = fps;
            e.on(0, 0.0);
            e.play(0.2);
            for (v, pitch) in [(1, 4.0), (2, 7.0), (3, 4.0)] {
                e.on(v, pitch);
                e.play(0.1);
                e.off(v);
                e.play(0.02);
            }
            e.play(wait);
            e.off(0);
            let up = e.pos;
            e.play(6.0);
            assert!(e.envelope(0) > 0.0 && e.envelope(3) > 0.0, "both ring");
            for now in e.after(up, 0.08) {
                assert_eq!(number(now), [0], "{fps}, {wait}");
            }
            for now in e.after(up, 0.3) {
                assert!((now[0].height - 1.0).abs() < 0.005, "{fps}, {wait}");
            }
            e.play(0.7);
            assert!(e.lit().is_empty(), "the bass is silent");
        }
    }

    /// The rig's 0.045 s are 0.18 s for an engine at a quarter of the sample rate.
    #[test]
    fn the_time_of_a_key_follows_the_sample_rate() {
        for (rate, want) in [(SR, &[0, 1][..]), (SR / 4.0, &[0])] {
            let mut e = engine(2, 0.7);
            e.fps = 30;
            let clock = Record {
                value: rate,
                ..rec(Kind::Clock, Role::None, 0)
            };
            e.scene.apply(&clock.to_bytes());
            (0..2).for_each(|v| e.on(v, v as f32));
            e.play(0.1);
            e.off(1);
            e.play(0.045);
            assert_eq!(e.lit(), want);
        }
    }

    /// Two notes come and go while the picture stands still: the next frame shows the last one.
    #[test]
    fn a_slow_frame_does_not_miss_the_last_note() {
        for (order, last) in [([1, 2], 2), ([2, 1], 1)] {
            let mut e = engine(4, 0.7);
            e.on(0, 0.0);
            e.play(0.1);
            e.off(0);
            e.fps = 2;
            e.on(1, 4.0);
            e.on(2, 7.0);
            for v in order {
                e.play(0.08);
                e.off(v);
            }
            e.play(0.3);
            e.fps = 60;
            let start = e.pos;
            e.play(0.3);
            assert!(e.after(start, 0.15).all(|now| number(now) == [last]));
        }
    }

    /// The last note is silent before its key comes up, and an older one still rings.
    #[test]
    fn no_older_note_follows_a_silent_one() {
        for (rested, others) in [(false, 1), (true, 1), (false, 3), (true, 3)] {
            let mut e = engine(8, 0.4);
            e.decay = 0.04;
            for v in 0..others {
                e.on(v, 12.0 + v as f32);
            }
            e.play(0.05);
            (0..others).for_each(|v| e.off(v));
            e.play(0.01);
            e.on(5, 0.0);
            let start = e.pos;
            // A lower note on the same sample, let go long before.
            e.on(6, -3.0);
            e.play(0.02);
            e.off(6);
            e.play(1.5);
            assert_eq!((e.envelope(5), e.envelope(6) > 0.0), (0.0, true));
            assert!(e.after(start, 0.15).all(|now| number(now) == [5]));
            if rested {
                e.voices[5].sounding = false;
                e.play(0.1);
            }
            e.off(5);
            let up = e.pos;
            e.play(0.4);
            assert!(e.envelope(0) > 1e-3, "the older one rings");
            for now in e.after(up, 0.0) {
                assert!(number(now).iter().all(|&n| n == 5), "{:?}", number(now));
            }
            assert!(e.after(up, 0.15).all(Vec::is_empty));
            assert!(e.scene.lines.quiet > 0.9);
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
        for (voices, fps) in [1, 4].into_iter().flat_map(|v| RATES.map(|f| (v, f))) {
            for gap in [0.0, 0.004, 0.02, 0.049] {
                for release in [0.7, 0.002] {
                    for notes in [[3.0; 4], [0.0, 7.0, 3.0, 12.0]] {
                        let mut e = engine(voices, release);
                        e.fps = fps;
                        for k in 0..24 {
                            let voice = k % voices;
                            e.on(voice, notes[k % 4]);
                            let start = e.pos;
                            e.play(0.12);
                            e.off(voice);
                            e.play(gap);
                            // The first line of a note comes within 256 samples.
                            for now in e.after(start, 0.006) {
                                let struck = pitches(now);
                                let mut at = (0..now.len()).filter(|&n| struck[n] == notes[k % 4]);
                                let at = at.next().filter(|_| at.next().is_none());
                                let light = at.map_or(0.0, |at| now[at].light);
                                let what = format!("{voices} voices, {gap} s, {release} s, {fps}");
                                assert!(light >= 0.9, "{what}, note {k}: {light}");
                                assert_eq!(now[at.unwrap()].height, 1.0, "{what}");
                            }
                        }
                    }
                }
            }
        }
    }

    /// A key is up again before a frame, and the next one is down: the first line has a place too.
    #[test]
    fn a_tap_before_another_note_has_its_place() {
        for at in 0..13 {
            let mut e = engine(8, 0.7);
            e.play(at as f32 * BLOCK as f32 / SR);
            e.on(0, 5.0);
            e.play(0.006);
            e.off(0);
            e.on(1, 9.0);
            e.play(0.05);
            for g in e.seen.iter().flat_map(|(_, now)| now) {
                assert!(g.height >= 0.5, "block {at}: {g:?}");
            }
        }
    }

    /// A chord let go and the next one struck, `spread` seconds from its first key to its last.
    fn change(fps: u64, to: [f32; 3], voices: [usize; 3], times: (f32, f32, f32)) {
        let from = [0.0, 4.0, 7.0];
        let (before, gap, spread) = times;
        let what = format!("{to:?} on {voices:?}, {times:?}, {fps}");
        let mut e = engine(8, 0.7);
        e.fps = fps;
        (0..3).for_each(|v| e.on(v, from[v]));
        e.play(before);
        (0..3).for_each(|v| e.off(v));
        e.play(gap);
        let start = e.pos;
        for k in 0..3 {
            e.on(voices[k], to[k]);
            e.play(if k < 2 { spread / 2.0 } else { 0.4 });
        }
        let mut chord = to;
        chord.sort_by(f32::total_cmp);
        let mut last: Vec<Option<f32>> = vec![None; 3];
        for now in e.after(start, 0.0) {
            let struck = pitches(now);
            for (k, pitch) in chord.into_iter().enumerate() {
                let mine: Vec<_> = (0..now.len()).filter(|&n| struck[n] == pitch).collect();
                assert!(mine.len() <= 1, "{what}: {pitch} twice");
                let kept = from.iter().position(|&p| p == pitch);
                let Some(&at) = mine.first() else {
                    assert!(
                        kept.is_none() && last[k].is_none(),
                        "{what}: {pitch} is gone"
                    );
                    continue;
                };
                let g = &now[at];
                assert!(g.light >= 0.9, "{what}: {pitch} has light {}", g.light);
                assert!(g.height < 0.34, "{what}: {pitch} is {} high", g.height);
                if let Some(was) = last[k] {
                    let moved = (g.middle - was).abs();
                    assert!(moved < 0.2, "{what}: {pitch} jumps by {moved}");
                }
                if kept == Some(k) {
                    let off = (g.middle - (k as f32 + 0.5) / 3.0).abs();
                    assert!(off < 1e-3, "{what}: {pitch} moves by {off}");
                }
                last[k] = Some(g.middle);
            }
        }
        for now in e.after(start, spread + 0.15) {
            assert_eq!(pitches(now), chord, "{what}");
        }
        for (k, g) in given(&e.scene).iter().enumerate() {
            assert!((g.middle - (k as f32 + 0.5) / 3.0).abs() < 0.005, "{what}");
        }
    }

    /// Item 4 for chords: one, two or all of the notes are struck again.
    #[test]
    fn a_change_of_chord_keeps_the_common_notes() {
        let chords = [
            [0.0, 5.0, 9.0],
            [0.0, 2.0, 9.0],
            [-1.0, 4.0, 9.0],
            [-1.0, 2.0, 7.0],
            [-3.0, 0.0, 5.0],
            [0.0, 4.0, 9.0],
            [0.0, 3.0, 7.0],
            [0.0, 4.0, 7.0],
        ];
        let orders = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        for chord in chords {
            for order in orders {
                // On free voices, and on the ones that ring.
                for voices in orders {
                    for first in [3, 0] {
                        for gap in [0.0, 0.02, 0.04] {
                            for spread in [0.0, 0.01, 0.03] {
                                let to = order.map(|k| chord[k]);
                                let voices = voices.map(|v| v + first);
                                let before = 0.25 + 0.0013 * (voices[0] + order[0] * 4) as f32;
                                for fps in RATES {
                                    change(fps, to, voices, (before, gap, spread));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// A single note that was let go before a chord with the same note, and a chord of four notes
    /// in which a new one comes before the last one that was kept.
    #[test]
    fn a_chord_after_a_note_and_a_bigger_chord_keep_their_common_notes() {
        for (fps, at) in RATES
            .into_iter()
            .flat_map(|f| (0..13).map(move |at| (f, at)))
        {
            for gap in [0.0, 0.02, 0.04] {
                for (from, to, spread) in [
                    (&[4.0][..], &[7.0, 0.0, 4.0][..], 0.0),
                    (&[0.0, 4.0, 7.0], &[0.0, 4.0, 9.0, 7.0], 0.01),
                    (&[0.0, 4.0, 7.0], &[9.0, 7.0, 4.0, 0.0], 0.01),
                ] {
                    let mut e = engine(8, 0.7);
                    e.fps = fps;
                    from.iter().enumerate().for_each(|(v, &p)| e.on(v, p));
                    e.play(0.1 + at as f32 * BLOCK as f32 / SR);
                    (0..from.len()).for_each(|v| e.off(v));
                    e.play(gap);
                    let start = e.pos;
                    for (k, &pitch) in to.iter().enumerate() {
                        e.on(7 - k, pitch);
                        e.play(spread);
                    }
                    e.play(0.3);
                    for now in e.after(start, 0.0) {
                        let struck = pitches(now);
                        for kept in from {
                            let at = struck.iter().position(|p| p == kept);
                            let light = now[at.expect("the kept note")].light;
                            assert!(light >= 0.9, "{to:?}, {gap}, {fps}: {kept}, {light}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn two_keys_in_turn_and_a_trill() {
        // Alone, and over a held note.
        for (fps, bass) in RATES.into_iter().flat_map(|f| [(f, false), (f, true)]) {
            for (hold, gap) in [(0.1, 0.02), (0.06, 0.0), (0.05, 0.02), (0.11, 0.0)] {
                let mut e = engine(8, 0.7);
                e.fps = fps;
                if bass {
                    e.on(7, -12.0);
                    e.play(0.1);
                }
                let place = if bass { (0.75, 0.5) } else { (0.5, 1.0) };
                let mut alone = 0;
                for k in 0..30 {
                    let voice = k % 7;
                    e.on(voice, (k % 2) as f32 * 2.0);
                    let start = e.pos;
                    e.play(hold);
                    e.off(voice);
                    e.play(gap);
                    // A new note waits for the next line of the held one, which moved aside for
                    // the first ones.
                    let from = if bass && k < 5 { 1.0 } else { 0.011 };
                    for now in e.after(start, from) {
                        let new = now.iter().find(|g| g.points[0] == voice as f32 / 16.0);
                        let new = new.expect("the new note");
                        let off = (new.middle - place.0).abs() + (new.height - place.1).abs();
                        assert!(
                            new.light == 1.0 && off < 0.002,
                            "{hold}, {gap}, {fps}: {off}"
                        );
                        if bass {
                            assert_eq!((number(now)[0], now[0].light), (7, 1.0));
                            assert!((now[0].middle - 0.25).abs() < 0.002);
                        }
                    }
                    // The line of the other key is gone while this one is still down.
                    for now in e.after(start, 0.05) {
                        assert_eq!(now.len(), 1 + bass as usize, "{hold}, {gap}, {fps}");
                        alone += 1;
                    }
                }
                assert!(alone >= 10, "{hold}, {gap}, {fps}: {alone} frames");
            }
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
        let now = given(&e.scene);
        assert_eq!((now[16].points[0], now[16].light), (0.0, 1.0));
        // Its old line leaves as if the key was let go.
        e.play(0.12);
        let all: Vec<usize> = (1..16).chain([0]).collect();
        assert_eq!(e.lit(), all);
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

    /// The sound stands still for longer than a line lives, as when its device is opened again.
    #[test]
    fn a_stall_does_not_show_the_ringing_notes() {
        for held in [0, 2] {
            for frames in [5, 7, 8, 9, 10, 11, 12, 15, 60] {
                let mut e = engine(8, 0.7);
                for (v, pitch) in [7.0, 0.0, 4.0, 12.0, 2.0].into_iter().enumerate() {
                    e.on(v, pitch);
                    e.play(0.05);
                }
                (held..5).for_each(|v| e.off(v));
                e.play(0.3);
                for _ in 0..frames {
                    e.scene.lines.arrange(FRAME);
                }
                let start = e.pos;
                e.play(0.5);
                // Nobody knows any more that voice 4 began last: the highest is there.
                let highest = if frames < 7 { 4 } else { 3 };
                let want: &[usize] = if held > 0 { &[1, 0] } else { &[highest] };
                for now in e.after(start, 0.0) {
                    let known = |n: &usize| want.contains(n) || held == 0 && *n == 4;
                    assert!(number(now).iter().all(known), "{frames}: {:?}", number(now));
                }
                for now in e.after(start, 0.1) {
                    assert_eq!(number(now), want, "{frames}");
                }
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

    /// A note that still has no place when the engine starts over is not struck afterwards.
    #[test]
    fn a_waiting_note_does_not_outlast_its_engine() {
        let mut e = engine(4, 0.7);
        e.play(0.1);
        e.on(0, 0.0);
        e.on(1, 5.0);
        e.play(0.1);
        e.off(1);
        // The line of voice 1 fades, and its note begins again on voice 2.
        while given(&e.scene).last().unwrap().light == 1.0 {
            e.play(BLOCK as f32 / SR);
        }
        let fading = given(&e.scene)[1].light;
        assert!(fading > 0.0);
        for (voice, pitch, pos) in [(2, 5.0, e.pos + 1), (3, 20.0, 64)] {
            let line = Line {
                pos,
                pitch,
                strikes: 1,
                sounding: true,
                ..line(SHAPES[0].0, voice, voice == 2)
            };
            send(&mut e.scene, &line);
        }
        e.scene.lines.arrange(0.001);
        let mut old = e.scene.lines.strands.iter().filter(|s| s.line.pitch == 5.0);
        assert!(old.all(|s| s.light < fading));
        // The one that rings now stays, not one of before.
        let new = e.scene.lines.strands.iter().find(|s| s.line.voice == 3);
        assert_eq!(new.unwrap().light, 1.0);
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
        for (v, pitch) in [(1, 7.0), (2, 0.0)] {
            e.on(v, pitch);
            e.play(0.1);
        }
        e.off(2);
        e.play(0.1);
        e.off(1);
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
