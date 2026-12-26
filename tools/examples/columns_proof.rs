//! Throwaway prototype of shared columns: a patch on two planes, Sound (a rack with rows) and
//! Picture (a free graph), whose pillars keep one column on both. Dummy modules, no sound, no real
//! picture: it exists so that a patch can be grown by hand while the tool counts how often a
//! column had to be dragged. The rules in the first half are pure functions, meant to be kept.
//!
//! Interactive: `cargo run -p kabl-tools --example columns_proof -- [--log FILE]`
//! Captures: `xvfb-run -a -s "-screen 0 1440x900x24" cargo run -p kabl-tools --example columns_proof -- --capture DIR`
use eframe::egui;
use egui::{
    pos2, vec2, Align2, Color32, CursorIcon, Event, FontFamily, FontId, Key, Painter,
    PointerButton, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
};
use std::path::PathBuf;
use Plane::{Picture, Sound};

// ================================================================ the patch: plain values

/// The rack's grid, panel height and row distance, as in `crates/ui/src/rack`. Left to right is
/// counted in grid units on both planes; up and down in pixels on Picture, in rows on Sound.
const UNIT: f32 = 30.0;
const PANEL_H: i32 = 340;
const PITCH: i32 = 370;
/// Free height left between a node and what it stepped away from.
const AIR: i32 = 20;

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
}

struct Kind {
    name: &'static str,
    /// `None`: a pillar, which stands on both planes.
    home: Option<Plane>,
    w: i32,
    /// Sockets as `Name:kind`, inputs before `>`. Kinds are letters: `a` sound, `l` level,
    /// `h` hit, `n` note, `p` picture.
    sound: &'static str,
    picture: &'static str,
}

const fn module(name: &'static str, w: i32, sound: &'static str) -> Kind {
    Kind {
        name,
        home: Some(Sound),
        w,
        sound,
        picture: ">",
    }
}
const fn node(name: &'static str, picture: &'static str) -> Kind {
    Kind {
        name,
        home: Some(Picture),
        w: 8,
        sound: ">",
        picture,
    }
}
const fn pillar(name: &'static str, w: i32, sound: &'static str, picture: &'static str) -> Kind {
    Kind {
        name,
        home: None,
        w,
        sound,
        picture,
    }
}

const KINDS: &[Kind] = &[
    module("Clock", 5, "> Gate:h"),
    module("Kick", 5, "Gate:h > Out:a Hit:h"),
    module("Snare", 5, "Gate:h > Out:a Hit:h"),
    module("VCA", 5, "In:a CV:l > Out:a"),
    module("Osc", 7, "Pitch:n FM:l > Out:a"),
    module("Wavetable", 7, "Pitch:n FM:l > Out:a"),
    module("Mixer", 7, "1:a 2:a 3:a > Out:a"),
    module("Filter", 7, "In:a CV:l > Out:a"),
    module("ADSR", 7, "Gate:h > Out:l"),
    module("LFO", 7, "Rate:l > Out:l"),
    module("Drive", 7, "In:a > Out:a"),
    module("Chorus", 7, "In:a Depth:l > Out:a"),
    module("Delay", 7, "In:a Time:l > Out:a"),
    module("Reverb", 7, "In:a Size:l > Out:a"),
    module("Seq", 15, "Clock:h > Pitch:n Gate:h Step:h"),
    module("Drum grid", 15, "Clock:h > Kick:h Snare:h Hit:h"),
    node("Field", "Scale:l Drift:l > Picture:p Light:l"),
    node("Ring", "Spawn:h Size:l > Picture:p"),
    node("Clip", "Restart:h Speed:l > Picture:p"),
    node("Gradient", "Step:h Angle:l > Picture:p"),
    node("Warp", "Picture:p By:p Amount:l > Picture:p"),
    node("Mirror", "Picture:p Flip:h > Picture:p"),
    node("Mask", "Picture:p Matte:p > Picture:p Area:l"),
    node("Composite", "A:p B:p C:p > Picture:p"),
    node("Tint", "Picture:p Map:p Hue:l Mix:l > Picture:p"),
    node("Blur", "Picture:p Amount:l > Picture:p"),
    node("Layers", "A:p B:p C:p D:p > Picture:p"),
    node("Feedback", "Picture:p Amount:l Zoom:l > Picture:p Light:l"),
    pillar("Macros", 5, "> M1:l M2:l", "> M1:l M2:l"),
    pillar(
        "Shape",
        9,
        "Pitch:n > Out:a",
        "Push:l Size:l Hue:l > Picture:p",
    ),
    pillar(
        "Path",
        8,
        "Gate:h > Note:n Hit:h",
        "Picture:p Speed:l > Picture:p",
    ),
    pillar("Canyon", 8, "In:a > Out:a", "Walls:l Light:l > Picture:p"),
    pillar("Output", 12, "In:a >", "Picture:p Dim:l >"),
];

#[derive(Clone, Copy)]
struct Socket {
    plane: Plane,
    out: bool,
    name: &'static str,
    kind: char,
    /// Its place among the inputs or the outputs of its plane.
    nth: usize,
}

impl Kind {
    fn sockets(&self) -> Vec<Socket> {
        let mut all = vec![];
        for (plane, spec) in [(Sound, self.sound), (Picture, self.picture)] {
            let (ins, outs) = spec.split_once('>').unwrap();
            for (out, side) in [(false, ins), (true, outs)] {
                for (nth, s) in side.split_whitespace().enumerate() {
                    let (name, kind) = s.split_once(':').unwrap();
                    all.push(Socket {
                        plane,
                        out,
                        name,
                        kind: kind.chars().next().unwrap(),
                        nth,
                    });
                }
            }
        }
        all
    }
    fn on(&self, plane: Plane) -> bool {
        self.home.is_none_or(|h| h == plane)
    }
    /// The rows under a picture node's thumbnail: its inputs, then every output but the picture.
    fn rows(&self) -> i32 {
        let of = |s: &&Socket| s.plane == Picture && s.kind != 'p' || !s.out;
        let on = |s: &&Socket| s.plane == Picture;
        self.sockets().iter().filter(on).filter(of).count() as i32
    }
    fn height(&self, plane: Plane) -> i32 {
        if plane == Picture && self.home.is_some() {
            150 + 30 * self.rows()
        } else {
            PANEL_H
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Thing {
    id: u32,
    kind: usize,
    name: String,
    /// The column: one value, so both planes share it.
    x: i32,
    /// On Sound.
    row: i32,
    /// On Picture.
    y: i32,
}

/// What a thing covers on one plane: grid units across, pixels down.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
}

impl Area {
    fn across(&self, o: &Area) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1
    }
    fn hits(&self, o: &Area) -> bool {
        self.across(o) && self.y0 < o.y1 && o.y0 < self.y1
    }
}

impl Thing {
    fn is(&self) -> &'static Kind {
        &KINDS[self.kind]
    }
    fn pillar(&self) -> bool {
        self.is().home.is_none()
    }
    fn output(&self) -> bool {
        self.is().name == "Output"
    }
    fn right(&self) -> i32 {
        self.x + self.is().w
    }
    /// Twice the middle, to stay in whole numbers.
    fn mid2(&self) -> i32 {
        self.x + self.right()
    }
    fn area(&self, plane: Plane) -> Area {
        let y0 = match plane {
            Sound => self.row * PITCH,
            Picture => self.y,
        };
        Area {
            x0: self.x,
            x1: self.right(),
            y0,
            y1: y0 + self.is().height(plane),
        }
    }
}

/// A socket: the thing's id and the index in `Kind::sockets`.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Sock(u32, usize);

#[derive(Clone, Debug, PartialEq)]
struct Patch {
    things: Vec<Thing>,
    /// From an output to an input.
    wires: Vec<(Sock, Sock)>,
    /// Output still moves by its rule: nobody has dragged its column.
    follows: bool,
    next: u32,
}

impl Patch {
    fn get(&self, id: u32) -> Option<&Thing> {
        self.things.iter().find(|t| t.id == id)
    }
    fn named(&self, name: &str) -> Option<&Thing> {
        self.things.iter().find(|t| t.name == name)
    }
    fn on(&self, plane: Plane) -> impl Iterator<Item = &Thing> {
        self.things.iter().filter(move |t| t.is().on(plane))
    }
    /// Where the last thing but Output ends, on either plane.
    fn end(&self) -> i32 {
        let all = self.things.iter().filter(|t| !t.output());
        all.map(Thing::right).max().unwrap_or(0)
    }
    /// Output, while it moves by its rule, gives way to everything.
    fn yields(&self, t: &Thing) -> bool {
        self.follows && t.output()
    }
    fn rows(&self) -> i32 {
        self.on(Sound).map(|t| t.row + 1).max().unwrap_or(0)
    }
    /// What stands in a row, from left to right.
    fn row(&self, row: i32) -> Vec<&Thing> {
        let here = self.on(Sound);
        let mut all: Vec<_> = here.filter(|t| t.row == row && !self.yields(t)).collect();
        all.sort_by_key(|t| t.x);
        all
    }
    fn pillars(&self) -> usize {
        self.things.iter().filter(|t| t.pillar()).count()
    }
    /// The plain name, or the next free number.
    fn free_name(&self, base: &str) -> String {
        let mut name = base.to_owned();
        let mut n = 2;
        while self.named(&name).is_some() {
            name = format!("{base} {n}");
            n += 1;
        }
        name
    }
    fn fresh(&mut self, kind: usize, x: i32, row: i32, y: i32) -> Thing {
        self.next += 1;
        Thing {
            id: self.next,
            kind,
            name: self.free_name(KINDS[kind].name),
            x: x.max(0),
            row: row.max(0),
            y: y.max(0),
        }
    }
    fn socket(&self, s: Sock) -> Option<(&Thing, Socket)> {
        let t = self.get(s.0)?;
        Some((t, *t.is().sockets().get(s.1)?))
    }
    fn label(&self, s: Sock) -> String {
        let of = self.socket(s);
        of.map_or(String::new(), |(t, k)| format!("{} {}", t.name, k.name))
    }
    fn crosses(&self, (a, b): (Sock, Sock)) -> bool {
        let plane = |s| self.socket(s).map(|(_, k)| k.plane);
        plane(a) != plane(b)
    }
}

// ================================================================ the layout rules: pure functions

/// What an operation gives: the new patch, and how much make room widened it.
#[derive(Clone, Debug, PartialEq)]
struct Done {
    patch: Patch,
    room: i32,
    /// The first pillar that had a full row in front of it.
    at: Option<String>,
}

/// The new patch, or why it is refused.
type Step = Result<Done, String>;

/// A new thing. `plane` is the one in front and `to` the row (Sound) or height (Picture) there; a
/// pillar gets its place on the other plane by rule.
fn add(p: &Patch, kind: usize, x: i32, plane: Plane, to: i32) -> Step {
    let k = &KINDS[kind];
    if k.name == "Output" && p.things.iter().any(Thing::output) {
        return Err("A patch has one Output".into());
    }
    if !k.on(plane) {
        return Err(format!("{} does not stand on this side", k.name));
    }
    let mut n = p.clone();
    let mut t = n.fresh(kind, x, to, to);
    let (id, at) = (t.id, n.things.len());
    let mut room = Room::default();
    match (k.home, plane) {
        (Some(Sound), _) => {
            let i = nearer_side(&n, &t);
            room = insert(&mut n, at, t, i);
        }
        (Some(Picture), _) => drop_node(&mut n, at, t),
        (None, Sound) => {
            let i;
            (t.x, i) = land(&n, &t, false);
            // The turn moves it least when both heights are alike.
            let want = t.row * PITCH;
            room = insert(&mut n, at, t, i);
            let mut t = n.things.remove(at);
            t.y = want;
            t.y = free_height(&n, &t, |_| true);
            n.things.insert(at, t);
        }
        (None, Picture) => {
            // On Sound a row with room is found for it, so only Picture can be in the way.
            t.row = i32::MAX / PITCH - 1;
            t.x = land(&n, &t, true).0;
            let span = |t: &Thing, row| Thing { row, ..t.clone() }.area(Sound);
            let free = |row: &i32| {
                !n.row(*row)
                    .iter()
                    .any(|o| o.area(Sound).hits(&span(&t, *row)))
            };
            t.row = (0..).find(free).unwrap();
            n.things.insert(at, t);
            step_aside(&mut n, id);
        }
    }
    Ok(finish(p, n, room))
}

/// Moves a pillar's column, on both planes. Its row and height stay.
fn move_column(p: &Patch, id: u32, x: i32) -> Step {
    move_pillar(p, id, Some(x), None)
}

/// Moves a pillar up or down, on one plane.
fn move_height(p: &Patch, id: u32, plane: Plane, to: i32) -> Step {
    move_pillar(p, id, None, Some((plane, to)))
}

/// Both at once.
fn move_both(p: &Patch, id: u32, x: i32, plane: Plane, to: i32) -> Step {
    move_pillar(p, id, Some(x), Some((plane, to)))
}

fn move_pillar(p: &Patch, id: u32, x: Option<i32>, height: Option<(Plane, i32)>) -> Step {
    let mut n = p.clone();
    let (at, mut t) = lift(&mut n, id)?;
    let old = t.x;
    let i;
    match height {
        Some((Sound, row)) => t.row = row.max(0),
        Some((Picture, y)) => t.y = y.max(0),
        None => {}
    }
    if let Some(x) = x {
        t.x = x.max(0);
        (t.x, i) = land(&n, &t, true);
        if t.output() && t.x != old {
            n.follows = false;
        }
    } else {
        // The column is not the hand's to change here, so there is no free side to land on.
        let there = |o: &&&Thing| o.pillar() && o.area(Sound).hits(&t.area(Sound));
        if let Some(o) = n.row(t.row).iter().find(there) {
            return Err(format!(
                "{} already stands in this column in row {}",
                o.name,
                t.row + 1
            ));
        }
        t.y = free_height(&n, &t, Thing::pillar);
        // By its edge, so that no order changes.
        i = n.row(t.row).partition_point(|o| o.x < t.x);
    }
    let room = insert(&mut n, at, t, i);
    step_aside(&mut n, id);
    Ok(finish(p, n, room))
}

/// Moves a sound module (`to` is a row) or a picture node (`to` is a height).
fn move_plain(p: &Patch, id: u32, x: i32, to: i32) -> Step {
    let mut n = p.clone();
    let (at, mut t) = lift(&mut n, id)?;
    (t.x, t.row, t.y) = (x.max(0), to.max(0), to.max(0));
    let mut room = Room::default();
    if t.is().home == Some(Picture) {
        drop_node(&mut n, at, t);
    } else {
        let i = nearer_side(&n, &t);
        room = insert(&mut n, at, t, i);
    }
    Ok(finish(p, n, room))
}

/// Leaves the gap: nothing else moves, not even Output.
fn remove(p: &Patch, id: u32) -> Step {
    let mut n = p.clone();
    let (_, t) = lift(&mut n, id)?;
    if t.output() {
        return Err("Output stays: sound and picture end there".into());
    }
    n.wires.retain(|(a, b)| a.0 != id && b.0 != id);
    Ok(plain(n))
}

/// An input takes one wire, so a new one replaces the old. Pictures go to pictures; everything
/// else is a voltage and goes anywhere else.
fn connect(p: &Patch, a: Sock, b: Sock) -> Step {
    let (Some((_, from)), Some((_, to))) = (p.socket(a), p.socket(b)) else {
        return Err("No such socket".into());
    };
    if !from.out || to.out {
        return Err("A wire goes from an output to an input".into());
    }
    if (from.kind == 'p') != (to.kind == 'p') {
        let what = if from.kind == 'p' { "" } else { "not " };
        return Err(format!("{} is {what}a picture", p.label(a)));
    }
    let mut n = p.clone();
    n.wires.retain(|w| w.1 != b);
    n.wires.push((a, b));
    Ok(plain(n))
}

/// Everything that starts at column `col` or further right, on both planes, moves right by `by`.
fn make_room(p: &Patch, col: i32, by: i32) -> Patch {
    let mut n = p.clone();
    for t in &mut n.things {
        if t.x >= col {
            t.x += by;
        }
    }
    n
}

/// Takes out the strips that are empty on both planes.
fn close_gaps(p: &Patch) -> Step {
    let width = p.things.iter().map(Thing::right).max().unwrap_or(0);
    let covered = |u: i32| p.things.iter().any(|t| t.x <= u && u < t.right());
    let mut n = p.clone();
    for t in &mut n.things {
        t.x -= (0..t.x).filter(|&u| !covered(u)).count() as i32;
    }
    if (0..width).all(covered) {
        return Err("No strip is empty on both sides".into());
    }
    Ok(plain(n))
}

/// Output's rule: just past the last thing on either plane, until it is dragged. It follows when
/// the patch grows or its last thing is moved; a gap left by a deletion stays until `Close gaps`.
fn follow(before: &Patch, n: &mut Patch) {
    if !n.follows {
        return;
    }
    let snug = before
        .things
        .iter()
        .any(|t| t.output() && t.x == before.end());
    let end = n.end();
    if let Some(o) = n.things.iter_mut().find(|t| t.output()) {
        o.x = if snug { end } else { o.x.max(end) };
    }
}

#[derive(Default)]
struct Room {
    by: i32,
    at: Option<String>,
}

fn plain(patch: Patch) -> Done {
    Done {
        patch,
        room: 0,
        at: None,
    }
}

fn finish(before: &Patch, mut n: Patch, room: Room) -> Done {
    follow(before, &mut n);
    Done {
        patch: n,
        room: room.by,
        at: room.at,
    }
}

fn lift(n: &mut Patch, id: u32) -> Result<(usize, Thing), String> {
    let at = n.things.iter().position(|t| t.id == id);
    let at = at.ok_or("It is gone")?;
    Ok((at, n.things.remove(at)))
}

/// How many things of its row stand left of `t`: it takes the nearer side of what it covers.
fn nearer_side(n: &Patch, t: &Thing) -> usize {
    n.row(t.row).partition_point(|o| o.mid2() <= t.mid2())
}

/// The column nearest to `t.x` where a pillar touches no other pillar in its row, nor on Picture
/// if that counts, and where the modules left of it still fit in front of it. With it comes the
/// pillar's place in the row.
fn land(n: &Patch, t: &Thing, picture: bool) -> (i32, usize) {
    let w = t.is().w;
    let others = || n.things.iter().filter(|o| o.pillar() && !n.yields(o));
    let clear = |x: i32, plane: Plane| {
        let me = Thing { x, ..t.clone() }.area(plane);
        !others().any(|o| o.area(plane).hits(&me))
    };
    let mut sides: Vec<i32> = others().flat_map(|o| [o.x - w, o.right()]).collect();
    sides.push(t.x);
    sides.sort_by_key(|x| (x - t.x).abs());
    for x in sides {
        if x < 0 || !clear(x, Sound) {
            continue;
        }
        // The hand's own place decides which modules it stands between, so that a wide pillar can
        // still be dropped between a pillar and a narrow module.
        let row = n.row(t.row);
        let lo = row.iter().rposition(|o| o.pillar() && o.x < x);
        let hi = row.iter().position(|o| o.pillar() && o.x > x);
        let i = nearer_side(n, t).clamp(lo.map_or(0, |i| i + 1), hi.unwrap_or(row.len()));
        let left = row.into_iter().take(i);
        let packed = left.fold(
            0,
            |lo, o| if o.pillar() { o.right() } else { lo + o.is().w },
        );
        // Where this fills the row in front of the next pillar, that one gets room.
        let x = x.max(packed);
        if !picture || clear(x, Picture) {
            return (x, i);
        }
    }
    unreachable!("right of the last pillar is always clear")
}

/// Puts `t` in its row on Sound, right of the first `i` things there, and lets the row settle.
fn insert(n: &mut Patch, at: usize, t: Thing, i: usize) -> Room {
    let mut order: Vec<u32> = n.row(t.row).iter().map(|o| o.id).collect();
    order.insert(i, t.id);
    n.things.insert(at, t);
    settle(n, &order)
}

/// Lays a row out in the given order. Pillars hold their columns and modules slide between them;
/// where a row is full in front of a pillar, make room.
fn settle(n: &mut Patch, order: &[u32]) -> Room {
    let mut room = Room::default();
    let mut lo = 0;
    let mut front: Option<usize> = None;
    let mut slide: Vec<usize> = vec![];
    let find = |n: &Patch, id| n.things.iter().position(|t| t.id == id).unwrap();
    for id in order.iter().map(Some).chain([None]) {
        let stop = id.map(|&id| find(n, id));
        if let Some(i) = stop.filter(|&i| !n.things[i].pillar()) {
            slide.push(i);
            continue;
        }
        let mut hi = i32::MAX;
        if let Some(i) = stop {
            hi = n.things[i].x;
            let need: i32 = slide.iter().map(|&s| n.things[s].is().w).sum();
            let missing = need - (hi - lo);
            if missing > 0 {
                // The pillar before this one may be new here and stand on this very column: the
                // room is made for it, so it does not move along.
                let stays = front.map(|f| (f, n.things[f].x));
                *n = make_room(n, hi, missing);
                if let Some((f, x)) = stays {
                    n.things[f].x = x;
                }
                room.by += missing;
                room.at.get_or_insert(n.things[i].name.clone());
                hi += missing;
            }
        }
        let mut at = lo;
        for &s in &slide {
            n.things[s].x = n.things[s].x.max(at);
            at = n.things[s].right();
        }
        for &s in slide.iter().rev() {
            n.things[s].x = n.things[s].x.min(hi - n.things[s].is().w);
            hi = n.things[s].x;
        }
        slide.clear();
        front = stop;
        lo = stop.map_or(0, |i| n.things[i].right());
    }
    room
}

/// The height on Picture nearest to `t.y` where it touches nothing of what `counts`.
fn free_height(n: &Patch, t: &Thing, counts: impl Fn(&Thing) -> bool) -> i32 {
    let me = t.area(Picture);
    let high = me.y1 - me.y0;
    let near = |o: &&Thing| o.id != t.id && counts(o) && !n.yields(o);
    let near = n.on(Picture).filter(near).map(|o| o.area(Picture));
    let near: Vec<Area> = near.filter(|o| o.across(&me)).collect();
    let mut at: Vec<i32> = near
        .iter()
        .flat_map(|o| [o.y1 + AIR, o.y0 - AIR - high])
        .collect();
    at.push(t.y);
    at.sort_by_key(|y| (y - t.y).abs());
    let clear = |y: &i32| {
        let me = Area {
            y0: *y,
            y1: *y + high,
            ..me
        };
        *y >= 0 && !near.iter().any(|o| o.hits(&me))
    };
    at.into_iter().find(clear).expect("below all is clear")
}

/// The nodes that `id` now covers on Picture step up or down, the nearest first.
fn step_aside(n: &mut Patch, id: u32) {
    let me = n.get(id).unwrap().area(Picture);
    let under = |t: &&Thing| t.id != id && !t.pillar() && t.area(Picture).hits(&me);
    let mut hit: Vec<(i32, u32)> = n
        .on(Picture)
        .filter(under)
        .map(|t| ((t.y - me.y0).abs(), t.id))
        .collect();
    hit.sort();
    for i in 0..hit.len() {
        let later: Vec<u32> = hit[i + 1..].iter().map(|h| h.1).collect();
        let t = n.get(hit[i].1).unwrap();
        let y = free_height(n, t, |o| !later.contains(&o.id));
        n.things.iter_mut().find(|t| t.id == hit[i].1).unwrap().y = y;
    }
}

/// A node dropped on something steps up or down itself: only a pillar pushes others away.
fn drop_node(n: &mut Patch, at: usize, mut t: Thing) {
    t.y = free_height(n, &t, |_| true);
    n.things.insert(at, t);
}

/// Whether the order of two things from left to right is one that can be seen: they stand in one
/// row, or both on Picture (which every two pillars do).
fn side_by_side(a: &Thing, b: &Thing) -> bool {
    let on = |p| a.is().on(p) && b.is().on(p);
    on(Picture) || on(Sound) && a.row == b.row
}

fn list(names: &[&str], one: &str, many: &str) -> String {
    match names {
        [a] => format!("{a}{one}"),
        [a, b] => format!("{a} and {b}{many}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more{many}", rest.len()),
        [] => String::new(),
    }
}

/// The preview line: make room, what the thing in the hand passes, and what the outlines on the
/// plane in front cannot show.
fn tell(before: &Patch, done: &Done, id: Option<u32>, front: Plane) -> String {
    let after = &done.patch;
    let mut says = vec![];
    if let Some(at) = &done.at {
        says.push(format!(
            "Make room: {at} and all right of it move {} right, on both sides",
            done.room
        ));
    }
    let now = id.and_then(|id| after.get(id));
    if let Some((a, b)) = id.and_then(|id| before.get(id)).zip(now) {
        let passed = |side: i32| {
            let of = |o: &&Thing| {
                let was = before.get(o.id).filter(|_| o.id != b.id);
                side_by_side(o, b)
                    && !after.yields(o)
                    && (b.x - o.x).signum() == side
                    && was.is_some_and(|w| (a.x - w.x).signum() != side)
            };
            let all = after.things.iter().filter(of);
            all.map(|o| o.name.as_str()).collect::<Vec<_>>()
        };
        for (side, word) in [
            (1, "right of "),
            (-1, "left of "),
            (0, "in one column with "),
        ] {
            let names = passed(side);
            if !names.is_empty() {
                says.push(format!("now {word}{}", list(&names, "", "")));
            }
        }
    }
    let there = front.other();
    let mut moves = vec![];
    if let Some(t) = now.filter(|t| t.pillar() && before.get(t.id).is_none()) {
        moves.push(match there {
            Sound => format!("{} goes to row {}", t.name, t.row + 1),
            Picture => format!("{} takes the nearest free height", t.name),
        });
    }
    let shift = |o: &Thing| {
        let was = before
            .get(o.id)
            .filter(|_| o.is().on(there) && !after.yields(o))?;
        match there {
            Picture => Some(o.y - was.y),
            Sound if Some(o.id) == id || o.x - was.x == done.room => None,
            Sound => Some(o.x - was.x),
        }
    };
    let words = match there {
        Picture => [
            (1, " steps down", " step down"),
            (-1, " steps up", " step up"),
        ],
        Sound => [
            (1, " slides right", " slide right"),
            (-1, " slides left", " slide left"),
        ],
    };
    for (way, one, many) in words {
        let all = after.things.iter();
        let all = all.filter(|o| shift(o).is_some_and(|d| d.signum() == way));
        let names: Vec<&str> = all.map(|o| o.name.as_str()).collect();
        if !names.is_empty() {
            moves.push(list(&names, one, many));
        }
    }
    if moves.is_empty() {
        let word = if done.room > 0 { "else " } else { "" };
        moves.push(format!("nothing {word}moves"));
    }
    says.push(format!("{there:?}: {}", moves.join(", ")));
    says.join("  |  ")
}

// ================================================================ the built-in patches

/// Name, column, and the row or height; a pillar has both. Wires name their sockets.
type Plan = (
    &'static [(&'static str, i32, i32, i32)],
    &'static [(&'static str, &'static str)],
    bool,
);

const START: Plan = (
    &[
        ("Clock", 0, 0, 0),
        ("Seq", 5, 0, 0),
        ("ADSR", 20, 0, 0),
        ("LFO", 27, 0, 0),
        ("Osc", 0, 1, 0),
        ("Shape", 7, 1, 330),
        ("Mixer", 16, 1, 0),
        ("Filter", 23, 1, 0),
        ("VCA", 30, 1, 0),
        ("Reverb", 35, 1, 0),
        ("Output", 42, 1, 110),
        ("Field", 1, 0, 30),
        ("Tint", 18, 0, 100),
        ("Blur", 29, 0, 160),
    ],
    &[
        ("Clock Gate", "Seq Clock"),
        ("Seq Pitch", "Osc Pitch"),
        ("Seq Pitch", "Shape Pitch"),
        ("Seq Gate", "ADSR Gate"),
        ("Osc Out", "Mixer 1"),
        ("Shape Out", "Mixer 2"),
        ("Mixer Out", "Filter In"),
        ("Filter Out", "VCA In"),
        ("ADSR Out", "VCA CV"),
        ("VCA Out", "Reverb In"),
        ("Reverb Out", "Output In"),
        ("Field Picture", "Tint Picture"),
        ("Shape Picture", "Tint Map"),
        ("Tint Picture", "Blur Picture"),
        ("Blur Picture", "Output Picture"),
    ],
    true,
);

/// The dense patch of the position study, with this prototype's three widths and the pillars of
/// the second concept. Output shares its column with Path 2, so somebody has dragged it.
const STRESS: Plan = (
    &[
        ("Macros", 0, 0, 0),
        ("Macros 2", 5, 0, 0),
        ("Clock", 10, 0, 0),
        ("Seq", 15, 0, 0),
        ("Seq 2", 30, 0, 0),
        ("Drum grid", 45, 0, 0),
        ("LFO", 60, 0, 0),
        ("LFO 2", 67, 0, 0),
        ("LFO 3", 74, 0, 0),
        ("Osc", 0, 1, 0),
        ("Osc 2", 7, 1, 0),
        ("Shape", 14, 1, 390),
        ("Mixer", 23, 1, 0),
        ("Filter", 30, 1, 0),
        ("ADSR", 37, 1, 0),
        ("VCA", 44, 1, 0),
        ("Drive", 49, 1, 0),
        ("Canyon", 0, 2, 780),
        ("Osc 3", 8, 2, 0),
        ("Wavetable", 15, 2, 0),
        ("Filter 2", 22, 2, 0),
        ("ADSR 2", 29, 2, 0),
        ("Canyon 2", 43, 2, 760),
        ("VCA 2", 51, 2, 0),
        ("Chorus", 56, 2, 0),
        ("Reverb", 63, 2, 0),
        ("Path 2", 82, 2, 540),
        ("Kick", 0, 3, 0),
        ("Snare", 5, 3, 0),
        ("Path", 11, 3, 1190),
        ("ADSR 3", 19, 3, 0),
        ("Shape 2", 33, 3, 1190),
        ("Filter 3", 42, 3, 0),
        ("Delay", 49, 3, 0),
        ("Shape 3", 57, 3, 1190),
        ("Mixer 2", 66, 3, 0),
        ("Output", 82, 3, 1100),
        ("Field", 2, 0, 410),
        ("Warp", 16, 0, 0),
        ("Ring", 9, 0, 820),
        ("Mirror", 20, 0, 820),
        ("Clip", 0, 0, 1210),
        ("Mask", 22, 0, 1200),
        ("Gradient", 31, 0, 20),
        ("Composite", 31, 0, 460),
        ("Tint", 43, 0, 340),
        ("Blur", 45, 0, 1210),
        ("Layers", 57, 0, 600),
        ("Feedback", 69, 0, 600),
    ],
    &[
        ("Clock Gate", "Seq Clock"),
        ("Clock Gate", "Seq 2 Clock"),
        ("Clock Gate", "Drum grid Clock"),
        ("Seq Pitch", "Osc Pitch"),
        ("Seq Gate", "ADSR Gate"),
        ("Seq 2 Pitch", "Osc 2 Pitch"),
        ("Seq 2 Pitch", "Shape Pitch"),
        ("Seq 2 Gate", "ADSR 2 Gate"),
        ("Drum grid Kick", "Kick Gate"),
        ("Drum grid Snare", "Snare Gate"),
        ("Osc Out", "Mixer 1"),
        ("Osc 2 Out", "Mixer 2"),
        ("Shape Out", "Mixer 3"),
        ("Mixer Out", "Filter In"),
        ("Filter Out", "VCA In"),
        ("ADSR Out", "VCA CV"),
        ("Macros M1", "Filter CV"),
        ("VCA Out", "Drive In"),
        ("Wavetable Out", "Filter 2 In"),
        ("LFO 2 Out", "Filter 2 CV"),
        ("Filter 2 Out", "VCA 2 In"),
        ("ADSR 2 Out", "VCA 2 CV"),
        ("VCA 2 Out", "Chorus In"),
        ("Chorus Out", "Reverb In"),
        ("Macros 2 M1", "Reverb Size"),
        ("Path Note", "Osc 3 Pitch"),
        ("Osc 3 Out", "Canyon 2 In"),
        ("Snare Out", "Canyon In"),
        ("Shape 2 Out", "Filter 3 In"),
        ("LFO Out", "Filter 3 CV"),
        ("Filter 3 Out", "Delay In"),
        ("Drive Out", "Mixer 2 1"),
        ("Reverb Out", "Mixer 2 2"),
        ("Delay Out", "Mixer 2 3"),
        ("Kick Hit", "ADSR 3 Gate"),
        ("Path 2 Note", "Shape 3 Pitch"),
        ("Mixer 2 Out", "Output In"),
        ("Field Picture", "Warp Picture"),
        ("Canyon Picture", "Warp By"),
        ("Ring Picture", "Mirror Picture"),
        ("Clip Picture", "Path Picture"),
        ("Path Picture", "Mask Picture"),
        ("Shape Picture", "Mask Matte"),
        ("Warp Picture", "Composite A"),
        ("Mirror Picture", "Composite B"),
        ("Mask Picture", "Composite C"),
        ("Composite Picture", "Tint Picture"),
        ("Gradient Picture", "Tint Map"),
        ("Shape 2 Picture", "Blur Picture"),
        ("Tint Picture", "Layers A"),
        ("Canyon 2 Picture", "Layers B"),
        ("Blur Picture", "Layers C"),
        ("Shape 3 Picture", "Layers D"),
        ("Layers Picture", "Feedback Picture"),
        ("Feedback Picture", "Path 2 Picture"),
        ("Path 2 Picture", "Output Picture"),
        ("Macros M1", "Field Scale"),
        ("Macros 2 M1", "Tint Mix"),
        ("Field Light", "Shape Push"),
        ("LFO 2 Out", "Field Drift"),
        ("Seq Step", "Ring Spawn"),
        ("Drum grid Hit", "Clip Restart"),
        ("Seq 2 Step", "Gradient Step"),
        ("ADSR Out", "Warp Amount"),
        ("Kick Hit", "Mirror Flip"),
        ("LFO 3 Out", "Tint Hue"),
        ("ADSR 3 Out", "Blur Amount"),
        ("LFO Out", "Feedback Zoom"),
        ("Mask Area", "Chorus Depth"),
        ("Feedback Light", "Delay Time"),
    ],
    false,
);

fn build((things, wires, follows): Plan) -> Patch {
    let mut p = Patch {
        things: vec![],
        wires: vec![],
        follows,
        next: 0,
    };
    for &(name, x, row, y) in things {
        let kind = KINDS.iter().position(|k| {
            let rest = name.strip_prefix(k.name);
            rest.is_some_and(|r| r.trim().is_empty() || r.trim().parse::<u32>().is_ok())
        });
        let mut t = p.fresh(kind.expect(name), x, row, y);
        t.name = name.into();
        p.things.push(t);
    }
    for (from, to) in wires {
        let (a, b) = p.wire(from, to).unwrap_or_else(|| panic!("{from} to {to}"));
        p.wires.push((a, b));
    }
    p
}

impl Patch {
    /// The sockets called `Shape Out` and `Mixer 2`. An output that stands on both sides of a
    /// pillar is taken on the plane of the input.
    fn wire(&self, from: &str, to: &str) -> Option<(Sock, Sock)> {
        let find = |label: &str, out: bool| {
            let all = self.things.iter().flat_map(|t| {
                let n = t.is().sockets().len();
                (0..n).map(|i| Sock(t.id, i))
            });
            let fits = |s: &Sock| self.socket(*s).unwrap().1.out == out && self.label(*s) == label;
            all.filter(fits).collect::<Vec<_>>()
        };
        let b = *find(to, false).first()?;
        let from = find(from, true);
        let same = from.iter().find(|a| !self.crosses((**a, b)));
        Some((*same.or(from.first())?, b))
    }
}

/// One thing that a step of the list asks for.
#[derive(Clone, Copy, Debug)]
enum Need {
    Has(&'static str),
    /// The first stands left of the second.
    Left(&'static str, &'static str),
    /// Socket to socket, by their full names.
    Wire(&'static str, &'static str),
    /// From a socket to any input of a thing.
    Into(&'static str, &'static str),
}
use Need::{Has, Into, Left, Wire};

impl Need {
    fn met(self, p: &Patch) -> bool {
        match self {
            Has(a) => p.named(a).is_some(),
            Left(a, b) => p.named(a).zip(p.named(b)).is_some_and(|(a, b)| a.x < b.x),
            Wire(a, b) => p
                .wires
                .iter()
                .any(|w| p.label(w.0) == a && p.label(w.1) == b),
            Into(a, b) => p.named(b).is_some_and(|b| {
                let mut all = p.wires.iter();
                all.any(|w| p.label(w.0) == a && w.1 .0 == b.id)
            }),
        }
    }
    fn say(self) -> String {
        match self {
            Has(a) => a.into(),
            Left(a, b) => format!("{a} left of {b}"),
            Wire(a, b) => format!("{a} to {b}"),
            Into(a, b) => format!("{a} into {b}"),
        }
    }
}

/// What a player wants next, never where to click. Steps 21 to 23 go against what already stands
/// there; any layout with the right wires ticks them, so a wire may also run backwards.
const STEPS: &[(&str, &[Need])] = &[
    (
        "Add a second Shape left of Mixer and mix it in",
        &[Left("Shape 2", "Mixer"), Into("Shape 2 Out", "Mixer")],
    ),
    (
        "Wire LFO to the Scale of Field",
        &[Wire("LFO Out", "Field Scale")],
    ),
    (
        "Add Macros left of Osc, for the Filter",
        &[Left("Macros", "Osc"), Wire("Macros M1", "Filter CV")],
    ),
    (
        "Add drums: a Drum grid, a Kick and a Snare",
        &[
            Wire("Drum grid Kick", "Kick Gate"),
            Wire("Drum grid Snare", "Snare Gate"),
        ],
    ),
    (
        "Add a Ring that every hit spawns",
        &[Wire("Drum grid Hit", "Ring Spawn")],
    ),
    (
        "Put a Canyon between VCA and Reverb",
        &[
            Left("VCA", "Canyon"),
            Left("Canyon", "Reverb"),
            Wire("VCA Out", "Canyon In"),
            Wire("Canyon Out", "Reverb In"),
        ],
    ),
    (
        "Mask the Ring with Shape 2",
        &[
            Wire("Ring Picture", "Mask Picture"),
            Wire("Shape 2 Picture", "Mask Matte"),
        ],
    ),
    (
        "Start a second voice: Osc 2 and Osc 3 into Mixer 2",
        &[Into("Osc 2 Out", "Mixer 2"), Into("Osc 3 Out", "Mixer 2")],
    ),
    (
        "Add a Path left of Osc 2 that plays it",
        &[Left("Path", "Osc 2"), Wire("Path Note", "Osc 2 Pitch")],
    ),
    (
        "Add a Clip left of Path, as its picture",
        &[Left("Clip", "Path"), Wire("Clip Picture", "Path Picture")],
    ),
    (
        "Finish the voice: Filter 2 and VCA 2 after Mixer 2",
        &[
            Wire("Mixer 2 Out", "Filter 2 In"),
            Wire("Filter 2 Out", "VCA 2 In"),
        ],
    ),
    (
        "Open VCA 2 with an ADSR 2 and size the Ring with an LFO 2",
        &[
            Wire("ADSR 2 Out", "VCA 2 CV"),
            Wire("LFO 2 Out", "Ring Size"),
        ],
    ),
    (
        "Add Macros 2 left of Filter 2, for its CV",
        &[
            Left("Macros 2", "Filter 2"),
            Wire("Macros 2 M1", "Filter 2 CV"),
        ],
    ),
    (
        "Tint with a Gradient, and send Mask into a Composite",
        &[
            Wire("Gradient Picture", "Tint Map"),
            Into("Mask Picture", "Composite"),
        ],
    ),
    (
        "Put a Chorus between VCA and Canyon, moved by LFO",
        &[
            Wire("VCA Out", "Chorus In"),
            Wire("Chorus Out", "Canyon In"),
            Wire("LFO Out", "Chorus Depth"),
        ],
    ),
    (
        "Add Shape 3 right of VCA 2 and show it in the Composite",
        &[
            Left("VCA 2", "Shape 3"),
            Into("Shape 3 Picture", "Composite"),
        ],
    ),
    (
        "Run Field through a Warp and a Mirror before Tint",
        &[
            Wire("Field Picture", "Warp Picture"),
            Wire("Warp Picture", "Mirror Picture"),
            Wire("Mirror Picture", "Tint Picture"),
        ],
    ),
    (
        "Send Shape 3 straight into a Canyon 2 beside it",
        &[
            Left("Shape 3", "Canyon 2"),
            Wire("Shape 3 Out", "Canyon 2 In"),
        ],
    ),
    (
        "End the picture with Layers and a Feedback",
        &[
            Into("Composite Picture", "Layers"),
            Wire("Layers Picture", "Feedback Picture"),
            Wire("Feedback Picture", "Output Picture"),
        ],
    ),
    (
        "Let a new Path 2 play Osc 3",
        &[Wire("Path 2 Note", "Osc 3 Pitch")],
    ),
    (
        "Shape 3 is too bright: a Filter 3 before it reaches Canyon 2",
        &[
            Wire("Shape 3 Out", "Filter 3 In"),
            Wire("Filter 3 Out", "Canyon 2 In"),
        ],
    ),
    (
        "Feed Canyon from the Reverb instead, and end the sound with it",
        &[
            Wire("Chorus Out", "Reverb In"),
            Wire("Reverb Out", "Canyon In"),
            Wire("Canyon Out", "Output In"),
        ],
    ),
    (
        "Make Path 2 the last thing in the picture; it still plays Osc 3",
        &[
            Wire("Feedback Picture", "Path 2 Picture"),
            Wire("Path 2 Picture", "Output Picture"),
            Wire("Path 2 Note", "Osc 3 Pitch"),
        ],
    ),
    (
        "Add a Delay, a Drive and a Wavetable where they fit",
        &[Has("Delay"), Has("Drive"), Has("Wavetable")],
    ),
    (
        "Add Seq 2, ADSR 3 and LFO 3",
        &[Has("Seq 2"), Has("ADSR 3"), Has("LFO 3")],
    ),
];

// ================================================================ colours and the screen

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
const GROUND: Color32 = rgb(0x0C0D0E);
const RAIL: Color32 = rgb(0x1B1C1F);
const PANEL: Color32 = rgb(0x111213);
const SURF: Color32 = rgb(0x1A1B1E);
const INSET: Color32 = rgb(0x070809);
const LINE: Color32 = rgb(0x45484E);
const TX: Color32 = rgb(0xECEAE6);
const TX2: Color32 = rgb(0xA29F99);
const INK: Color32 = rgb(0x17181B);
const STEEL: Color32 = rgb(0xB4BAC3);
const AMBER: Color32 = rgb(0xF2A33A);
const PINK: Color32 = rgb(0xF472B0);
const TROUBLE: Color32 = rgb(0xF2695E);
const GOOD: Color32 = rgb(0x2FBF8F);
const IVORY: Color32 = rgb(0xD9D6D0);
/// What is selected or held.
const CYAN: Color32 = rgb(0x5CEBFF);

fn signal(kind: char) -> Color32 {
    match kind {
        'a' => AMBER,
        'l' => GOOD,
        'h' => rgb(0x9A6BFF),
        'n' => rgb(0x6FB4FF),
        _ => PINK,
    }
}

impl Plane {
    fn color(self) -> Color32 {
        match self {
            Sound => AMBER,
            Picture => PINK,
        }
    }
}

fn sans() -> FontFamily {
    FontFamily::Name("kabl-sans-medium".into())
}
fn cond() -> FontFamily {
    FontFamily::Name("kabl-cond-semibold".into())
}

const TOP: f32 = 40.0;
/// One of the two lines of the name bar, and the bar.
const PLATE: f32 = 17.0;
const NAMES: f32 = 2.0 * PLATE + 4.0;
const FOOT: f32 = 66.0;
const HELP: f32 = 20.0;
const CAP: f32 = 34.0;
/// Pointer travel, in pixels, that turns a click into a drag and picks its direction.
const SLOP: f32 = 5.0;
const FADE: f64 = 0.15;
/// A `V` held longer than this was a look, not a turn.
const TAP: f64 = 0.3;

const KEYS: &str = "A add   Drag a pillar: up/down this side, left/right its column on both (Shift: both)   V turn (hold: look)   \
Space peek   Del remove   Ctrl+Z undo   G close gaps   M List/Free   F fit   +/- zoom   H help   Undone trials still count";

fn say(p: &Painter, at: Pos2, to: Align2, s: &str, px: f32, c: Color32, f: FontFamily) -> Rect {
    p.text(at, to, s, FontId::new(px, f), c)
}

// ================================================================ the app

#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    Column,
    Height,
    Both,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Held {
    Pan(Pos2),
    /// A thing by the point `grab` of `plane`, in patch pixels. `way` is open until it moves.
    Thing {
        id: u32,
        plane: Plane,
        grab: Vec2,
        way: Option<Way>,
        bar: bool,
    },
    Wire(Sock),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Cmd {
    Side(Plane),
    Menu,
    Gaps,
    Undo,
    Mode,
    Pick(usize),
}

#[derive(Clone, Default, Debug, PartialEq)]
struct Counts {
    columns: u32,
    /// Sideways drags of Output, the one pillar with a rule of its own.
    outputs: u32,
    rooms: u32,
    width: i32,
    gaps: u32,
    /// Pillars deleted: with a new one elsewhere, that moves a column without a drag.
    removed: u32,
    undos: u32,
}

/// One of the two modes, with its own patch and its own numbers.
struct Session {
    patch: Patch,
    /// What undo goes back to: the patch, the ticks, and the name of what came after.
    past: Vec<(Patch, usize, String)>,
    counts: Counts,
    /// The steps of the list that are done. A tick stays when a later step takes its wire away;
    /// only undo takes one back.
    ticked: usize,
}

impl Session {
    fn new(patch: Patch) -> Session {
        Session {
            patch,
            past: vec![],
            counts: Counts::default(),
            ticked: 0,
        }
    }
    fn tick(&mut self) {
        let met = |(_, needs): &(&str, &[Need])| needs.iter().all(|n| n.met(&self.patch));
        self.ticked += STEPS[self.ticked..].iter().take_while(|s| met(s)).count();
    }
    /// The panel's numbers, which are also the log's.
    fn stats(&self) -> [(&'static str, i32); 8] {
        let c = &self.counts;
        [
            ("pillars", self.patch.pillars() as i32),
            ("column drags", c.columns as i32),
            ("output drags", c.outputs as i32),
            ("make room", c.rooms as i32),
            ("width added", c.width),
            ("close gaps", c.gaps as i32),
            ("pillars removed", c.removed as i32),
            ("undos", c.undos as i32),
        ]
    }
}

const MODES: [&str; 2] = ["List", "Free"];

/// A name in the bar. From the third pillar of one column on, one plate stands for several.
struct Plate {
    ids: Vec<u32>,
    label: String,
    rect: Rect,
    room: f32,
}

struct App {
    sessions: [Session; 2],
    mode: usize,
    log: Option<PathBuf>,
    actions: u32,
    front: Plane,
    peek: bool,
    /// When `V` went down.
    v_down: Option<f64>,
    /// The cross-fade: 0 is Sound, 1 is Picture. Then where it started, when, and where to.
    mix: f32,
    turn: (f32, f64, Plane),
    now: f64,
    canvas: Rect,
    zoom: f32,
    cam_x: f32,
    /// The planes scroll up and down each by itself.
    cam_y: [f32; 2],
    fitted: bool,
    help: bool,
    ptr: Pos2,
    shift: bool,
    press: Pos2,
    held: Option<Held>,
    /// A new thing on the pointer.
    ghost: Option<usize>,
    menu: Option<String>,
    sel: Option<u32>,
    note: String,
    buttons: Vec<(Rect, Cmd)>,
    /// What the last frame drew: every pillar's name, post and left edge, by its place on the
    /// screen, and the panel's numbers.
    marks: Vec<(String, f32)>,
    panel: Vec<String>,
    capture: Option<Capture>,
}

impl App {
    /// The two modes, or the dense patch in place of the free one.
    fn new(stress: bool) -> App {
        let start = || Session::new(build(START));
        let other = if stress {
            Session::new(build(STRESS))
        } else {
            start()
        };
        App {
            sessions: [start(), other],
            mode: stress as usize,
            log: None,
            actions: 0,
            front: Sound,
            peek: false,
            v_down: None,
            mix: 0.0,
            turn: (0.0, 0.0, Sound),
            now: 0.0,
            canvas: Rect::ZERO,
            zoom: 0.5,
            cam_x: 0.0,
            cam_y: [0.0; 2],
            fitted: true,
            help: true,
            ptr: Pos2::ZERO,
            shift: false,
            press: Pos2::ZERO,
            held: None,
            ghost: None,
            menu: None,
            sel: None,
            note: String::new(),
            buttons: vec![],
            marks: vec![],
            panel: vec![],
            capture: None,
        }
    }

    fn patch(&self) -> &Patch {
        &self.sessions[self.mode].patch
    }
    fn shown(&self) -> Plane {
        if self.peek {
            self.front.other()
        } else {
            self.front
        }
    }

    // ------------------------------------------------------------ the view

    fn at(&self, plane: Plane, v: Vec2) -> Pos2 {
        let from = vec2(self.cam_x, self.cam_y[plane as usize]);
        self.canvas.min + (v - from) * self.zoom
    }
    fn back(&self, plane: Plane, s: Pos2) -> Vec2 {
        (s - self.canvas.min) / self.zoom + vec2(self.cam_x, self.cam_y[plane as usize])
    }
    fn rect(&self, t: &Thing, plane: Plane) -> Rect {
        let a = t.area(plane);
        Rect::from_min_max(
            self.at(plane, vec2(a.x0 as f32 * UNIT, a.y0 as f32)),
            self.at(plane, vec2(a.x1 as f32 * UNIT, a.y1 as f32)),
        )
    }
    fn fit_view(&mut self) {
        let p = self.patch();
        let right = p.things.iter().map(Thing::right).max().unwrap_or(0);
        let low = |t: &Thing| t.area(Picture).y1;
        let low = p.on(Picture).map(low).max().unwrap_or(0);
        // Room past the last thing, and the top of a new row, to drop things on.
        let wide = (right + 8) as f32 * UNIT;
        let high = (p.rows() * PITCH).max(low) as f32 + 130.0;
        let zoom = (self.canvas.width() / wide).min(self.canvas.height() / high);
        self.zoom = zoom.clamp(0.25, 0.9);
        self.cam_x = -0.8 * UNIT;
        self.cam_y = [-24.0; 2];
        self.fitted = true;
    }
    fn zoom_at(&mut self, s: Pos2, by: f32) {
        let was = self.back(Sound, s);
        let lift = self.cam_y[1] - self.cam_y[0];
        self.zoom = (self.zoom * by).clamp(0.2, 1.5);
        let now = self.back(Sound, s);
        self.cam_x += was.x - now.x;
        self.cam_y[0] += was.y - now.y;
        self.cam_y[1] = self.cam_y[0] + lift;
        self.fitted = false;
    }
    fn pan(&mut self, by: Vec2) {
        self.cam_x -= by.x / self.zoom;
        self.cam_y[self.shown() as usize] -= by.y / self.zoom;
        self.fitted = false;
    }

    fn sock_at(&self, s: Sock) -> Pos2 {
        let Some((t, k)) = self.patch().socket(s) else {
            return Pos2::ZERO;
        };
        self.sock_of(t, k)
    }
    fn sock_of(&self, t: &Thing, k: Socket) -> Pos2 {
        let all = t.is().sockets();
        let of = |out| {
            let here = all.iter().filter(move |s| s.plane == k.plane);
            here.filter(move |s| s.out == out).count()
        };
        let (ins, outs) = (of(false), of(true));
        let w = t.is().w as f32 * UNIT;
        let off = if k.plane == Sound {
            let i = if k.out { ins + k.nth } else { k.nth };
            vec2((i as f32 + 0.5) / (ins + outs) as f32 * w, 314.0)
        } else if k.kind == 'p' && k.out {
            vec2(w, 85.0)
        } else {
            let first = if t.pillar() { 215.0 } else { 160.0 };
            // The outputs under the picture take the rows after the inputs.
            let below = all.iter().filter(|s| s.plane == Picture && s.out);
            let below = below.take(k.nth).filter(|s| s.kind != 'p').count();
            let row = if k.out { ins + below } else { k.nth };
            vec2(if k.out { w } else { 0.0 }, first + 30.0 * row as f32)
        };
        let a = t.area(k.plane);
        self.at(k.plane, vec2(a.x0 as f32 * UNIT, a.y0 as f32) + off)
    }

    fn thing_at(&self, plane: Plane, s: Pos2) -> Option<u32> {
        let mut on = self.patch().on(plane);
        on.find(|t| self.rect(t, plane).contains(s)).map(|t| t.id)
    }
    fn socket_at(&self, plane: Plane, s: Pos2) -> Option<Sock> {
        let reach = (15.0 * self.zoom).max(8.0);
        let mut best = None;
        for t in self.patch().on(plane) {
            for (i, k) in t.is().sockets().into_iter().enumerate() {
                let far = self.sock_of(t, k).distance(s);
                if k.plane == plane && far < best.map_or(reach, |(d, _)| d) {
                    best = Some((far, Sock(t.id, i)));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// The bar: greedy, on two lines, the same for both planes.
    fn plates(&self) -> Vec<Plate> {
        let mut all: Vec<&Thing> = self.patch().things.iter().filter(|t| t.pillar()).collect();
        all.sort_by_key(|t| (t.x, t.id));
        let mut out: Vec<(usize, Plate)> = vec![];
        let mut end = [f32::MIN; 2];
        for t in all {
            let r = self.rect(t, Sound);
            let line = (0..2).find(|&l| r.left() >= end[l] - 0.5);
            let l = line.unwrap_or(1);
            let y = self.canvas.top() - NAMES + 2.0 + l as f32 * PLATE;
            end[l] = end[l].max(r.right());
            if line.is_none() {
                let last = out.iter_mut().rev().find(|(l, _)| *l == 1).unwrap();
                last.1.ids.push(t.id);
                last.1.label = format!("{} more", last.1.ids.len());
                last.1.rect.max.x = end[1];
                continue;
            }
            let rect = Rect::from_min_max(pos2(r.left(), y), pos2(r.right(), y + PLATE - 2.0));
            out.push((
                l,
                Plate {
                    ids: vec![t.id],
                    label: t.name.clone(),
                    rect,
                    room: 0.0,
                },
            ));
        }
        for i in 0..out.len() {
            let (l, me) = (out[i].0, out[i].1.rect.left());
            let next = out[i + 1..].iter().find(|(k, _)| *k == l);
            let next = next.map_or(self.canvas.right(), |(_, p)| p.rect.left());
            out[i].1.room = next - me;
        }
        out.into_iter().map(|(_, p)| p).collect()
    }

    // ------------------------------------------------------------ what the hand does

    /// The operation in the hand, as it would be if let go now.
    fn trial(&self) -> Option<(String, Step)> {
        let p = self.patch();
        if let Some(kind) = self.ghost {
            let k = &KINDS[kind];
            let plane = k.home.unwrap_or(self.shown());
            let v = self.back(plane, self.ptr);
            let x = (v.x / UNIT - k.w as f32 / 2.0).round() as i32;
            let to = match plane {
                Sound => ((v.y / PITCH as f32).floor() as i32).clamp(0, p.rows()),
                Picture => tens(v.y - CAP / 2.0),
            };
            return Some((format!("add {}", k.name), add(p, kind, x, plane, to)));
        }
        let Some(Held::Thing {
            id,
            plane,
            grab,
            way: Some(way),
            bar,
        }) = self.held
        else {
            return None;
        };
        let t = p.get(id)?;
        let by = self.back(plane, self.ptr) - grab;
        let x = (t.x + (by.x / UNIT).round() as i32).max(0);
        let to = match plane {
            Sound => ((t.row as f32 + by.y / PITCH as f32).round() as i32).clamp(0, p.rows()),
            Picture => tens(t.y as f32 + by.y),
        };
        let name = &t.name;
        Some(if !t.pillar() {
            (format!("move {name}"), move_plain(p, id, x, to))
        } else {
            match if self.shift && !bar { Way::Both } else { way } {
                Way::Column => (format!("column of {name}"), move_column(p, id, x)),
                Way::Height => (format!("height of {name}"), move_height(p, id, plane, to)),
                Way::Both => (
                    format!("column and height of {name}"),
                    move_both(p, id, x, plane, to),
                ),
            }
        })
    }

    /// Takes an operation over as one undo step, counts it and logs it. `hand` is the thing whose
    /// column was dragged.
    fn commit(&mut self, what: String, step: Step, hand: Option<u32>) {
        let done = match step {
            Ok(done) if done.patch != *self.patch() => done,
            Ok(_) => return,
            Err(why) => {
                self.note = why;
                return;
            }
        };
        let s = &mut self.sessions[self.mode];
        let x = |p: &Patch| {
            let t = hand.and_then(|id| p.get(id));
            t.filter(|t| t.pillar()).map(|t| t.x)
        };
        if x(&s.patch) != x(&done.patch) {
            if hand
                .and_then(|id| s.patch.get(id))
                .is_some_and(Thing::output)
            {
                s.counts.outputs += 1;
            } else {
                s.counts.columns += 1;
            }
        }
        s.counts.removed += (done.patch.pillars() < s.patch.pillars()) as u32;
        s.counts.rooms += (done.room > 0) as u32;
        s.counts.width += done.room;
        s.past.push((s.patch.clone(), s.ticked, what.clone()));
        s.patch = done.patch;
        s.tick();
        self.note = what.clone();
        self.write(&what);
    }

    /// Takes back the patch and the ticks, but no number: a trial that was undone was still made.
    fn undo(&mut self) {
        let s = &mut self.sessions[self.mode];
        let Some((before, ticked, what)) = s.past.pop() else {
            self.note = "Nothing to undo".into();
            return;
        };
        let seen = |p: &Patch, plane| -> Vec<(u32, Area)> {
            p.on(plane).map(|t| (t.id, t.area(plane))).collect()
        };
        let plane = self.front;
        let same = |plane| seen(&s.patch, plane) == seen(&before, plane);
        self.note = if same(plane) && !same(plane.other()) {
            format!("Undone on {:?}: {what}", plane.other())
        } else {
            format!("Undone: {what}")
        };
        (s.patch, s.ticked) = (before, ticked);
        s.counts.undos += 1;
        self.write(&format!("undo {what}"));
    }

    /// One line per action, with its mode and that mode's numbers. The other mode's stand in its
    /// own last line, also after a restart.
    fn write(&mut self, what: &str) {
        self.actions += 1;
        let s = &self.sessions[self.mode];
        let mut line = format!("{} {}: {what} |", MODES[self.mode], self.actions);
        for (label, n) in s.stats() {
            line += &format!(" {}={n}", label.replace(' ', "_"));
        }
        if self.mode == 0 {
            line += &format!(" steps_done={}/{}", s.ticked, STEPS.len());
        }
        line += "\n";
        let Some(path) = &self.log else { return };
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path);
        if let Err(e) = file.and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes())) {
            self.note = format!("The log cannot be written: {e}");
            eprintln!("{}: {e}", path.display());
        }
    }

    fn run(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Side(plane) => self.front = plane,
            Cmd::Menu => {
                self.ghost = None;
                self.menu = match self.menu {
                    Some(_) => None,
                    None => Some(String::new()),
                }
            }
            Cmd::Gaps => {
                let step = close_gaps(self.patch());
                let closed = step.is_ok();
                self.sessions[self.mode].counts.gaps += closed as u32;
                self.commit("close gaps".into(), step, None);
            }
            Cmd::Undo => self.undo(),
            Cmd::Mode => {
                self.mode = 1 - self.mode;
                (self.sel, self.menu, self.ghost, self.held) = (None, None, None, None);
                self.fitted = true;
                self.note = format!("{} mode", MODES[self.mode]);
            }
            Cmd::Pick(kind) => {
                self.menu = None;
                self.ghost = Some(kind);
                self.front = KINDS[kind].home.unwrap_or(self.front);
            }
        }
    }

    fn down(&mut self, s: Pos2) {
        (self.ptr, self.press) = (s, s);
        let cmd = self.buttons.iter().rev().find(|b| b.0.contains(s));
        if let Some(&(_, cmd)) = cmd {
            self.run(cmd);
            return;
        }
        if self.menu.take().is_some() || self.v_down.is_some() {
            // Holding `V` only looks.
            return;
        }
        let plane = self.shown();
        if self.canvas.contains(s) {
            if self.ghost.is_some() {
                let (what, step) = self.trial().unwrap();
                if step.is_ok() {
                    self.ghost = None;
                }
                self.commit(what, step, None);
                return;
            }
            if let Some(k) = self.socket_at(plane, s) {
                let p = self.patch();
                // A wired input gives its wire back to the hand.
                let from = p.wires.iter().find(|w| w.1 == k).map_or(k, |w| w.0);
                if p.socket(from).unwrap().1.out {
                    self.held = Some(Held::Wire(from));
                    return;
                }
            }
        }
        let bar = Rect::from_min_max(
            pos2(self.canvas.left(), self.canvas.top() - NAMES),
            self.canvas.right_top(),
        );
        let id = if self.canvas.contains(s) {
            self.thing_at(plane, s)
        } else {
            let plates = self.plates();
            let plate = plates.iter().find(|p| p.rect.contains(s));
            plate.filter(|p| p.ids.len() == 1).map(|p| p.ids[0])
        };
        self.sel = id;
        self.held = match id {
            Some(id) => Some(Held::Thing {
                id,
                plane,
                grab: self.back(plane, s),
                way: None,
                bar: bar.contains(s),
            }),
            None => self.canvas.contains(s).then_some(Held::Pan(s)),
        };
    }

    fn drag(&mut self, s: Pos2) {
        self.ptr = s;
        let by = s - self.press;
        match &mut self.held {
            Some(Held::Pan(last)) => {
                let by = s - *last;
                *last = s;
                self.pan(by);
            }
            Some(Held::Thing { way, bar, .. }) if way.is_none() && by.length() >= SLOP => {
                *way = Some(if *bar || by.x.abs() >= by.y.abs() {
                    Way::Column
                } else {
                    Way::Height
                });
            }
            _ => {}
        }
    }

    fn up(&mut self, s: Pos2) {
        self.drag(s);
        match self.held {
            Some(Held::Thing { id, way, .. }) => {
                let trial = self.trial();
                self.held = None;
                if let Some((what, step)) = trial {
                    // Make room can move the column of a pillar that was only lifted.
                    let column = way != Some(Way::Height) || self.shift;
                    self.commit(what, step, column.then_some(id));
                }
            }
            Some(Held::Wire(a)) => {
                self.held = None;
                let p = self.patch();
                if let Some(b) = self.socket_at(self.shown(), s).filter(|b| *b != a) {
                    let what = format!("wire {} to {}", p.label(a), p.label(b));
                    let step = connect(p, a, b);
                    self.commit(what, step, None);
                }
            }
            _ => self.held = None,
        }
    }

    fn key(&mut self, k: Key) {
        match k {
            Key::A => self.run(Cmd::Menu),
            Key::G => self.run(Cmd::Gaps),
            Key::M => self.run(Cmd::Mode),
            Key::Num1 => self.run(Cmd::Side(Sound)),
            Key::Num2 => self.run(Cmd::Side(Picture)),
            Key::H => self.help = !self.help,
            Key::F => self.fit_view(),
            Key::Plus | Key::Equals => self.zoom_at(self.canvas.center(), 1.15),
            Key::Minus => self.zoom_at(self.canvas.center(), 1.0 / 1.15),
            Key::Delete | Key::Backspace => {
                if let Some(t) = self.sel.take().and_then(|id| self.patch().get(id)) {
                    let step = remove(self.patch(), t.id);
                    self.commit(format!("remove {}", t.name), step, None);
                }
            }
            _ => {}
        }
    }

    fn input(&mut self, ctx: &egui::Context) {
        let (events, scroll, zoom) =
            ctx.input(|i| (i.events.clone(), i.smooth_scroll_delta, i.zoom_delta()));
        self.shift = ctx.input(|i| i.modifiers.shift);
        let mut opened = false;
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
                Event::WindowFocused(false) => {
                    (self.peek, self.v_down) = (false, None);
                }
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                } => (self.menu, self.ghost, self.held) = (None, None, None),
                // The key that opened the list also types its letter.
                Event::Text(s) if !opened => {
                    if let Some(typed) = &mut self.menu {
                        *typed += &s;
                    }
                }
                Event::Key {
                    key, pressed: true, ..
                } if self.menu.is_some() => {
                    let typed = self.menu.as_mut().unwrap();
                    match key {
                        Key::Backspace => {
                            typed.pop();
                        }
                        Key::Enter => {
                            if let Some(&k) = found(typed).first() {
                                self.run(Cmd::Pick(k));
                            }
                        }
                        _ => {}
                    }
                }
                Event::Key {
                    key: Key::Space,
                    pressed,
                    ..
                } => self.peek = pressed,
                Event::Key {
                    key: Key::V,
                    pressed,
                    repeat: false,
                    ..
                } => {
                    if pressed {
                        self.front = self.front.other();
                        self.v_down = Some(self.now);
                    } else if self.v_down.take().is_some_and(|t| self.now - t > TAP) {
                        self.front = self.front.other();
                    }
                }
                Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } if self.held.is_none() => {
                    if modifiers.command {
                        if key == Key::Z {
                            self.run(Cmd::Undo);
                        }
                    } else if !repeat || matches!(key, Key::Plus | Key::Equals | Key::Minus) {
                        self.key(key);
                        opened = key == Key::A;
                    }
                }
                _ => {}
            }
        }
        if self.canvas.contains(self.ptr) {
            if zoom != 1.0 {
                self.zoom_at(self.ptr, zoom);
            } else if scroll != Vec2::ZERO {
                self.pan(scroll);
            }
        }
    }

    // ------------------------------------------------------------ painting

    fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let full = ctx.content_rect();
        let foot = FOOT + if self.help { HELP } else { 0.0 };
        self.canvas = Rect::from_min_max(
            pos2(full.min.x, full.min.y + TOP + NAMES),
            pos2(full.max.x, full.max.y - foot),
        );
        // The ground must not move under a hand that holds something.
        if self.fitted && self.held.is_none() && self.ghost.is_none() {
            self.fit_view();
        }
        self.now = ctx.input(|i| i.time);
        // A still must not depend on where the pointer happens to be.
        if self.capture.is_none() {
            self.input(&ctx);
        }
        let to = self.shown();
        if self.turn.2 != to {
            self.turn = (self.mix, self.now, to);
        }
        let went = ((self.now - self.turn.1) / FADE) as f32;
        self.mix = match to {
            Sound => (self.turn.0 - went).max(0.0),
            Picture => (self.turn.0 + went).min(1.0),
        };
        if self.mix != to as usize as f32 {
            ctx.request_repaint();
        }

        self.buttons.clear();
        self.marks.clear();
        self.panel.clear();
        let trial = self.trial();
        let all = ui.painter().clone();
        all.rect_filled(full, 0.0, GROUND);
        let p = all.with_clip_rect(self.canvas);
        self.paint_posts(&p);
        for plane in [Sound, Picture] {
            let share = match plane {
                Sound => 1.0 - self.mix,
                Picture => self.mix,
            };
            if share > 0.0 {
                let mut p = p.clone();
                p.set_opacity(share);
                self.paint_plane(&p, plane);
            }
        }
        if let Some((_, step)) = &trial {
            self.paint_trial(&p, step);
        }
        if let Some(Held::Wire(a)) = self.held {
            let k = self.patch().socket(a).unwrap().1;
            self.paint_wire(&p, self.sock_at(a), self.ptr, k, self.shown());
        }
        self.paint_bars(&all, full);
        if let Some((_, step)) = &trial {
            let id = match self.held {
                Some(Held::Thing { id, .. }) => Some(id),
                _ => None,
            };
            let id = id.or(step.as_ref().ok().map(|d| d.patch.next));
            let (line, c) = match step {
                Ok(done) => (tell(self.patch(), done, id, self.shown()), TX),
                Err(why) => (why.clone(), TROUBLE),
            };
            self.paint_note(&p, self.ptr + vec2(14.0, 26.0), &line, c);
        }
        self.paint_menu(&all);
        ctx.set_cursor_icon(match self.held {
            Some(Held::Thing { way: Some(_), .. } | Held::Pan(_)) => CursorIcon::Grabbing,
            Some(Held::Wire(_)) => CursorIcon::Crosshair,
            _ => CursorIcon::Default,
        });
    }

    fn paint_note(&self, p: &Painter, at: Pos2, line: &str, c: Color32) {
        let g = p.layout_no_wrap(line.to_owned(), FontId::new(13.0, sans()), c);
        let box_ = Rect::from_min_size(at, g.size() + vec2(16.0, 10.0));
        let edge = self.canvas.shrink(6.0);
        let by = vec2(
            (edge.right() - box_.right()).min(0.0),
            (edge.bottom() - box_.bottom()).min(0.0),
        );
        let box_ = box_.translate(by);
        let box_ = box_.translate(vec2((edge.left() - box_.left()).max(0.0), 0.0));
        p.rect(box_, 4.0, SURF, Stroke::new(1.0, c), StrokeKind::Inside);
        p.galley(box_.min + vec2(8.0, 5.0), g, c);
    }

    fn paint_posts(&mut self, p: &Painter) {
        for t in self.sessions[self.mode].patch.things.iter() {
            if !t.pillar() {
                continue;
            }
            let x = self.rect(t, Sound).center().x;
            let post = Rect::from_x_y_ranges(
                x - 7.0 * self.zoom..=x + 7.0 * self.zoom,
                self.canvas.y_range(),
            );
            p.rect_filled(post, 0.0, rgb(0x33373D));
            self.marks.push((format!("post {}", t.name), x));
        }
    }

    fn paint_plane(&mut self, p: &Painter, plane: Plane) {
        let z = self.zoom;
        if plane == Sound {
            for row in 0..=self.patch().rows() {
                for y in [row * PITCH - 12, row * PITCH + PANEL_H + 2] {
                    let y = self.at(Sound, vec2(0.0, y as f32)).y;
                    let rail = Rect::from_x_y_ranges(self.canvas.x_range(), y..=y + 10.0 * z);
                    p.rect_filled(rail, 0.0, RAIL.gamma_multiply(0.8));
                }
            }
        }
        let patch = self.patch().clone();
        for t in patch.on(plane) {
            self.paint_thing(p, t, plane);
            if t.pillar() {
                let edge = self.rect(t, plane).left();
                self.marks.push((format!("edge {}", t.name), edge));
            }
        }
        for &w in &patch.wires {
            let k = patch.socket(w.0).unwrap().1;
            if k.plane == plane && !patch.crosses(w) {
                self.paint_wire(p, self.sock_at(w.0), self.sock_at(w.1), k, plane);
            }
        }
        self.paint_rings(p, &patch, plane);
    }

    fn paint_thing(&self, p: &Painter, t: &Thing, plane: Plane) {
        let (z, r) = (self.zoom, self.rect(t, plane));
        if !self.canvas.intersects(r) {
            return;
        }
        let part = |x0: f32, y0: f32, x1: f32, y1: f32| {
            Rect::from_min_max(r.min + vec2(x0, y0) * z, r.min + vec2(x1, y1) * z)
        };
        let w = t.is().w as f32 * UNIT;
        let clip = p.with_clip_rect(r.intersect(self.canvas));
        let node = plane == Picture && !t.pillar();
        let fill = if node { SURF } else { PANEL };
        p.rect(
            r,
            4.0 * z,
            fill,
            Stroke::new((1.5 * z).max(0.8), LINE),
            StrokeKind::Inside,
        );
        // The name, and for a pillar the steel.
        let (ink, from) = if t.pillar() {
            clip.rect_filled(part(0.0, 0.0, w, CAP), 3.0 * z, STEEL);
            (INK, 0.0)
        } else {
            (if node { TX } else { plane.color() }, 0.0)
        };
        let at = r.min + vec2(12.0, from + CAP / 2.0) * z;
        let px = (20.0 * z).max(9.0);
        say(&clip, at, Align2::LEFT_CENTER, &t.name, px, ink, cond());
        // A flat stand-in for the display.
        let low = if node { 135.0 } else { 118.0 };
        let face = part(10.0, CAP + 6.0, w - 10.0, low);
        clip.rect_filled(face, 2.0 * z, INSET);
        let seed = t.is().name.bytes().map(u32::from).sum::<u32>() + t.id * 7;
        let c = face.center();
        let hand = face.height() * 0.36;
        if plane == Picture {
            let tone = Color32::from_rgb(
                30 + (seed * 37 % 70) as u8,
                40 + (seed * 53 % 60) as u8,
                60 + (seed * 71 % 60) as u8,
            );
            clip.rect_filled(face.shrink(2.0 * z), 1.0, tone);
            clip.circle_filled(c, hand, tone.lerp_to_gamma(TX, 0.45));
        } else if t.pillar() {
            clip.circle_stroke(c, hand, Stroke::new((3.0 * z).max(1.0), TX));
        } else {
            let line: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let u = i as f32 / 24.0;
                    let v = (u * std::f32::consts::TAU * (1 + seed % 3) as f32).sin();
                    pos2(
                        face.left() + (0.05 + 0.9 * u) * face.width(),
                        c.y - v * hand * 0.7,
                    )
                })
                .collect();
            clip.line(line, Stroke::new((2.0 * z).max(0.8), AMBER));
        }
        if !node {
            let knobs = if t.is().w < 7 { 1 } else { 2 };
            for i in 0..knobs {
                let at = r.min + vec2(w * (i as f32 + 0.5) / knobs as f32, 156.0) * z;
                clip.circle(at, 17.0 * z, SURF, Stroke::new((3.0 * z).max(1.0), LINE));
                let turn = 0.75 + 0.3 * ((seed + 3 * i) % 5) as f32 / 5.0;
                let tip = at + Vec2::angled(turn * std::f32::consts::TAU) * 15.0 * z;
                clip.line_segment([at, tip], Stroke::new((3.0 * z).max(1.0), IVORY));
            }
        }
        if t.pillar() {
            let band = part(0.0, 180.0, w, 202.0);
            clip.rect_filled(band, 0.0, plane.color().gamma_multiply(0.18));
            let side = format!("{plane:?}").to_uppercase();
            let at = band.left_center() + vec2(12.0 * z, 0.0);
            let px = (15.0 * z).max(7.0);
            say(
                &clip,
                at,
                Align2::LEFT_CENTER,
                &side,
                px,
                plane.color(),
                cond(),
            );
            let steel = Stroke::new((4.0 * z).max(1.5), STEEL);
            p.rect_stroke(r, 4.0 * z, steel, StrokeKind::Inside);
        }
        if self.sel == Some(t.id) {
            let frame = Stroke::new(2.0, CYAN);
            p.rect_stroke(r.expand(2.0), 4.0 * z, frame, StrokeKind::Outside);
        }
        for k in t.is().sockets() {
            if k.plane != plane {
                continue;
            }
            let at = self.sock_of(t, k);
            let c = signal(k.kind);
            if plane == Sound {
                p.circle(at, 9.0 * z, INSET, Stroke::new((4.0 * z).max(1.5), c));
                let over = at - vec2(0.0, 26.0 * z);
                self.small(&clip, over, Align2::CENTER_CENTER, k.name, TX);
            } else {
                let box_ = Rect::from_center_size(at, Vec2::splat(15.0 * z));
                if k.kind == 'p' {
                    p.rect_filled(box_, 1.0, c);
                } else {
                    p.circle(at, 7.0 * z, INSET, Stroke::new((3.0 * z).max(1.2), c));
                }
                if !(k.out && k.kind == 'p') {
                    let (by, to) = if k.out {
                        (-16.0, Align2::RIGHT_CENTER)
                    } else {
                        (16.0, Align2::LEFT_CENTER)
                    };
                    self.small(&clip, at + vec2(by * z, 0.0), to, k.name, TX);
                }
            }
        }
    }

    /// Text that is left out when it would be too small to read.
    fn small(&self, p: &Painter, at: Pos2, to: Align2, s: &str, c: Color32) -> Rect {
        let px = 16.5 * self.zoom;
        if px < 6.5 {
            return Rect::from_min_size(at, Vec2::ZERO);
        }
        say(p, at, to, s, px, c, sans())
    }

    fn paint_wire(&self, p: &Painter, a: Pos2, b: Pos2, k: Socket, plane: Plane) {
        let z = self.zoom;
        let far = a.distance(b);
        let (u, v) = match plane {
            Sound => {
                let sag = vec2(0.0, (0.25 * far).clamp(20.0 * z, 120.0 * z));
                (a + sag, b + sag)
            }
            Picture => {
                let out = vec2((0.45 * far).clamp(30.0 * z, 260.0 * z), 0.0);
                (a + out, b - out)
            }
        };
        let w = (5.0 * z).clamp(1.5, 4.0);
        for (w, c) in [(w + 2.0, INSET), (w, signal(k.kind).gamma_multiply(0.85))] {
            let line = Stroke::new(w, c);
            let curve = egui::epaint::CubicBezierShape::from_points_stroke(
                [a, u, v, b],
                false,
                Color32::TRANSPARENT,
                line,
            );
            p.add(Shape::CubicBezier(curve));
        }
    }

    /// A steel ring on each end of a wire that crosses, with the name of its far end.
    fn paint_rings(&self, p: &Painter, patch: &Patch, plane: Plane) {
        let z = self.zoom;
        let mut ends: Vec<(Sock, Vec<Sock>, &str)> = vec![];
        for &w in patch.wires.iter().filter(|w| patch.crosses(**w)) {
            for (me, far, word) in [(w.0, w.1, "to"), (w.1, w.0, "from")] {
                if patch.socket(me).unwrap().1.plane != plane {
                    continue;
                }
                match ends.iter_mut().find(|e| e.0 == me) {
                    Some(e) => e.1.push(far),
                    None => ends.push((me, vec![far], word)),
                }
            }
        }
        // On Sound the names stand on the rail; a name that meets another goes on beside it.
        ends.sort_by(|a, b| {
            let (a, b) = (self.sock_at(a.0), self.sock_at(b.0));
            (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap()
        });
        let mut last = Rect::NOTHING;
        for (me, far, word) in ends {
            let at = self.sock_at(me);
            let ring = Stroke::new((4.5 * z).max(1.5), STEEL);
            p.circle_stroke(at, 14.0 * z, ring);
            let name = match far[..] {
                [one] => format!("{word} {}", patch.label(one)),
                _ => format!("{word} {} places", far.len()),
            };
            let (t, k) = patch.socket(me).unwrap();
            if plane == Sound {
                let mut x = at.x - 12.0 * z;
                let y = at.y + 41.0 * z;
                if (last.center().y - y).abs() < 2.0 {
                    x = x.max(last.right() + 8.0 * z);
                }
                last = self.small(p, pos2(x, y), Align2::LEFT_CENTER, &name, PINK);
            } else {
                let r = self.rect(t, plane);
                let clip = p.with_clip_rect(r.intersect(self.canvas));
                let (x, to) = if k.out {
                    (r.left() + 12.0 * z, Align2::LEFT_CENTER)
                } else {
                    (r.right() - 12.0 * z, Align2::RIGHT_CENTER)
                };
                self.small(&clip, pos2(x, at.y), to, &name, AMBER);
            }
        }
    }

    /// Outlines of the new places on the plane in front.
    fn paint_trial(&self, p: &Painter, step: &Step) {
        let plane = self.shown();
        let held = match self.held {
            Some(Held::Thing { id, .. }) => Some(id),
            _ => None,
        };
        let Ok(done) = step else {
            return;
        };
        for t in done.patch.on(plane) {
            let was = self.patch().get(t.id);
            if was.is_some_and(|w| w.area(plane) == t.area(plane)) {
                continue;
            }
            let r = self.rect(t, plane);
            let mine = was.is_none() || held == Some(t.id);
            let c = if mine { CYAN } else { STEEL };
            let line = Stroke::new(if mine { 2.5 } else { 1.5 }, c);
            p.rect(r, 3.0, STEEL.gamma_multiply(0.16), line, StrokeKind::Inside);
            let at = r.min + vec2(8.0, 6.0);
            let clip = p.with_clip_rect(r.intersect(self.canvas));
            let g = say(&clip, at, Align2::LEFT_TOP, &t.name, 12.0, c, cond());
            clip.rect_filled(g.expand(3.0), 2.0, INK);
            say(&clip, at, Align2::LEFT_TOP, &t.name, 12.0, c, cond());
            if mine && t.pillar() {
                let x = r.center().x;
                p.line_segment(
                    [pos2(x, self.canvas.top()), pos2(x, self.canvas.bottom())],
                    Stroke::new(1.0, CYAN),
                );
            }
        }
    }

    fn button(&mut self, p: &Painter, r: Rect, s: &str, lit: Option<Color32>, cmd: Cmd) {
        let c = lit.unwrap_or(LINE);
        p.rect(r, 4.0, SURF, Stroke::new(1.0, c), StrokeKind::Inside);
        let ink = lit.unwrap_or(TX);
        say(p, r.center(), Align2::CENTER_CENTER, s, 13.0, ink, sans());
        self.buttons.push((r, cmd));
    }

    fn paint_bars(&mut self, p: &Painter, full: Rect) {
        let bar = Rect::from_min_size(full.min, vec2(full.width(), TOP + NAMES));
        p.rect_filled(bar, 0.0, rgb(0x141517));
        let under = Stroke::new(1.0, LINE);
        p.hline(full.x_range(), bar.bottom(), under);
        let title = format!("columns proof    {} mode", MODES[self.mode]);
        let y = full.min.y + TOP / 2.0;
        say(
            p,
            pos2(12.0, y),
            Align2::LEFT_CENTER,
            &title,
            14.0,
            TX,
            cond(),
        );
        let mid = full.center().x;
        let slot = |x: f32, w: f32| Rect::from_center_size(pos2(x, y), vec2(w, 26.0));
        for (plane, x) in [(Sound, mid - 46.0), (Picture, mid + 46.0)] {
            let lit = (self.shown() == plane).then_some(plane.color());
            let name = format!("{plane:?}");
            self.button(p, slot(x, 90.0), &name, lit, Cmd::Side(plane));
        }
        let right = full.right();
        let mode = format!("M  {} mode", MODES[1 - self.mode]);
        self.button(p, slot(right - 60.0, 104.0), &mode, None, Cmd::Mode);
        self.button(
            p,
            slot(right - 170.0, 104.0),
            "G  Close gaps",
            None,
            Cmd::Gaps,
        );
        self.button(
            p,
            slot(right - 274.0, 92.0),
            "Ctrl+Z  Undo",
            None,
            Cmd::Undo,
        );
        self.button(p, slot(right - 360.0, 68.0), "A  Add", None, Cmd::Menu);

        // The pillars' names.
        let line = p.with_clip_rect(bar);
        let (mut before, mut after) = (0, 0);
        let mut hover = None;
        for plate in self.plates() {
            for &id in &plate.ids {
                let t = &self.patch().get(id).unwrap().name;
                self.marks.push((format!("name {t}"), plate.rect.left()));
            }
            if plate.rect.right() < full.left() {
                before += plate.ids.len();
            } else if plate.rect.left() > full.right() {
                after += plate.ids.len();
            }
            let sel = self.sel.is_some_and(|s| plate.ids.contains(&s));
            line.rect_filled(plate.rect, 2.0, STEEL);
            // A name that does not fit runs on over free bar and is cut at the next plate.
            let g = line.layout_no_wrap(plate.label.clone(), FontId::new(11.5, cond()), INK);
            let at = plate.rect.min + vec2(4.0, 0.5);
            let mut room = plate.rect;
            room.max.x = plate.rect.left() + plate.room - 1.0;
            let cut = g.size().x + 4.0 > room.width();
            let run = Rect::from_min_size(at, g.size()).intersect(room);
            line.rect_filled(run, 2.0, STEEL);
            line.with_clip_rect(room).galley(at, g, INK);
            if sel {
                let frame = Stroke::new(2.0, CYAN);
                line.rect_stroke(plate.rect, 2.0, frame, StrokeKind::Outside);
            }
            if plate.rect.contains(self.ptr) && (cut || plate.ids.len() > 1) {
                let names = plate
                    .ids
                    .iter()
                    .map(|&id| &*self.patch().get(id).unwrap().name);
                hover = Some(names.collect::<Vec<_>>().join(", "));
            }
        }
        let y = bar.bottom() - PLATE / 2.0;
        for (n, x, to, s) in [
            (
                before,
                full.left() + 4.0,
                Align2::LEFT_CENTER,
                format!("< {before}"),
            ),
            (
                after,
                right - 4.0,
                Align2::RIGHT_CENTER,
                format!("{after} >"),
            ),
        ] {
            if n > 0 {
                say(p, pos2(x, y), to, &s, 12.0, STEEL, cond());
            }
        }
        if let Some(names) = hover {
            self.paint_note(p, self.ptr + vec2(10.0, 18.0), &names, TX);
        }

        // The numbers, the step and the help.
        let foot = Rect::from_min_max(pos2(full.left(), self.canvas.bottom()), full.max);
        p.rect_filled(foot, 0.0, rgb(0x141517));
        p.hline(full.x_range(), foot.top(), under);
        let mut x = right - 14.0;
        for (label, n) in self.sessions[self.mode].stats().iter().rev() {
            let under = pos2(x, foot.top() + 46.0);
            let r = say(p, under, Align2::RIGHT_CENTER, label, 12.0, TX2, sans());
            let at = pos2(r.center().x, foot.top() + 22.0);
            x = r.left() - 18.0;
            let c = if *label == "column drags" { AMBER } else { TX };
            say(
                p,
                at,
                Align2::CENTER_CENTER,
                &n.to_string(),
                22.0,
                c,
                cond(),
            );
            self.panel.insert(0, format!("{label}={n}"));
        }
        let mut at = foot.min + vec2(12.0, 6.0);
        if self.mode == 0 {
            let on = self.sessions[0].ticked;
            let step = STEPS.get(on);
            let head = match step {
                Some(s) => format!("Step {} of {}: {}", on + 1, STEPS.len(), s.0),
                None => "The list is done. Press M for Free mode.".into(),
            };
            say(p, at, Align2::LEFT_TOP, &head, 15.0, TX, sans());
            at.y += 22.0;
            for need in step.map_or(&[][..], |s| s.1) {
                let met = need.met(self.patch());
                let dot = pos2(at.x + 4.0, at.y + 8.0);
                p.circle(
                    dot,
                    3.5,
                    if met { GOOD } else { INSET },
                    Stroke::new(1.0, GOOD),
                );
                let c = if met { GOOD } else { TX2 };
                let to = pos2(at.x + 12.0, at.y);
                at.x = say(p, to, Align2::LEFT_TOP, &need.say(), 12.0, c, sans()).right() + 14.0;
            }
            for i in 0..STEPS.len() {
                let at = foot.min + vec2(12.0 + 13.0 * i as f32, 48.0);
                let r = Rect::from_min_size(at, vec2(10.0, 6.0));
                let edge = if on == i { TX } else { LINE };
                let fill = if i < on { GOOD } else { INSET };
                p.rect(r, 1.0, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
            }
        } else {
            let s = "Free: grow any patch you like, from 2 to about 10 pillars";
            say(p, at, Align2::LEFT_TOP, s, 15.0, TX, sans());
        }
        let last = foot.min + vec2(12.0 + 13.0 * STEPS.len() as f32 + 8.0, 44.0);
        say(p, last, Align2::LEFT_TOP, &self.note, 12.0, STEEL, sans());
        if self.help {
            let at = pos2(full.left() + 12.0, full.bottom() - HELP / 2.0);
            say(p, at, Align2::LEFT_CENTER, KEYS, 12.0, TX2, cond());
        }
    }

    fn paint_menu(&mut self, p: &Painter) {
        let Some(typed) = self.menu.clone() else {
            return;
        };
        let hits = found(&typed);
        let right = self
            .buttons
            .iter()
            .find(|b| b.1 == Cmd::Menu)
            .unwrap()
            .0
            .right();
        let box_ = Rect::from_min_size(pos2(right - 400.0, TOP), vec2(400.0, 460.0));
        p.rect(box_, 6.0, SURF, Stroke::new(1.0, STEEL), StrokeKind::Inside);
        let head = if typed.is_empty() {
            "Type a name and Enter, or click".into()
        } else {
            format!("{typed}_")
        };
        let at = box_.min + vec2(12.0, 8.0);
        say(p, at, Align2::LEFT_TOP, &head, 14.0, TX, sans());
        let heads = [
            (Some(Sound), "Sound", AMBER),
            (Some(Picture), "Picture", PINK),
            (None, "Pillars", STEEL),
        ];
        for (i, (home, name, c)) in heads.into_iter().enumerate() {
            let mut at = box_.min + vec2(12.0 + 130.0 * i as f32, 36.0);
            say(p, at, Align2::LEFT_TOP, name, 14.0, c, cond());
            for (k, kind) in KINDS.iter().enumerate() {
                if kind.home != home || kind.name == "Output" {
                    continue;
                }
                at.y += 24.0;
                let r = Rect::from_min_size(at, vec2(122.0, 22.0));
                let hot = r.contains(self.ptr) || !typed.is_empty() && hits.first() == Some(&k);
                if hot {
                    p.rect_filled(r, 3.0, LINE);
                }
                let c = if hits.contains(&k) { TX } else { LINE };
                let to = r.left_center() + vec2(6.0, 0.0);
                say(p, to, Align2::LEFT_CENTER, kind.name, 13.0, c, sans());
                self.buttons.push((r, Cmd::Pick(k)));
            }
        }
    }
}

/// The kinds that a typed text finds, those that begin with it first.
fn found(typed: &str) -> Vec<usize> {
    let typed = typed.trim().to_lowercase();
    let at = |k: &usize| KINDS[*k].name.to_lowercase().find(&typed);
    let mut all: Vec<usize> = (0..KINDS.len())
        .filter(|k| KINDS[*k].name != "Output" && at(k).is_some())
        .collect();
    all.sort_by_key(|k| at(k) != Some(0));
    all
}

/// Heights on Picture go in steps of ten pixels.
fn tens(y: f32) -> i32 {
    ((y / 10.0).round() as i32 * 10).max(0)
}

// ================================================================ captures

struct Shot {
    name: &'static str,
    size: Vec2,
    stress: bool,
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

impl App {
    /// A Drive on the pointer, over the full row in front of Shape.
    fn hold_a_drive(&mut self) {
        let drive = KINDS.iter().position(|k| k.name == "Drive").unwrap();
        self.run(Cmd::Pick(drive));
        self.ptr = self.at(Sound, vec2(5.0 * UNIT, 1.5 * PITCH as f32));
        // The pair shows one patch at one scale.
        self.fitted = false;
    }
    fn drop_it(&mut self) {
        self.down(self.ptr);
    }
}

fn shots() -> Vec<Shot> {
    let (large, small) = (vec2(1440.0, 900.0), vec2(1280.0, 800.0));
    let sound: Pose = |a| a.front = Sound;
    let picture: Pose = |a| a.front = Picture;
    let all: [(&str, Vec2, bool, Pose); 11] = [
        ("start-sound-1440x900", large, false, sound),
        ("start-picture-1440x900", large, false, picture),
        ("stress-sound-1440x900", large, true, sound),
        ("stress-picture-1440x900", large, true, picture),
        ("start-sound-1280x800", small, false, sound),
        ("start-picture-1280x800", small, false, picture),
        ("column-drag-preview", large, false, |a| {
            let from = a.at(Sound, vec2(11.0 * UNIT, 1.05 * PITCH as f32));
            a.down(from);
            a.drag(from + vec2(12.0 * UNIT * a.zoom, 0.0));
        }),
        ("make-room-before-sound", large, false, |a| a.hold_a_drive()),
        ("make-room-before-picture", large, false, |a| {
            a.hold_a_drive();
            a.front = Picture;
        }),
        ("make-room-after-sound", large, false, |a| {
            a.hold_a_drive();
            a.drop_it();
        }),
        ("make-room-after-picture", large, false, |a| {
            a.hold_a_drive();
            a.drop_it();
            a.front = Picture;
        }),
    ];
    let shot = |(name, size, stress, set)| Shot {
        name,
        size,
        stress,
        set,
    };
    all.into_iter().map(shot).collect()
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
                img.save(&file).expect("a capture");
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
            *self = App::new(shot.stress);
        }
        if cap.frame > 2 && ctx.content_rect().size() != shot.size {
            cap.frame = 2;
        }
        if cap.frame == 5 {
            (shot.set)(self);
        }
        // The still waits for the settled view, however fast the frames come.
        if cap.frame == 40 && self.mix != self.front as usize as f32 {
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
    let (mut log, mut capture) = (None, None);
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        ["--log", file] => log = Some(PathBuf::from(file)),
        ["--capture", dir] => {
            capture = Some(Capture {
                dir: dir.into(),
                shots: shots(),
                at: 0,
                frame: 0,
            })
        }
        _ => {
            eprintln!("usage: columns_proof [--log FILE | --capture DIR]");
            std::process::exit(2);
        }
    };
    if let Some(c) = &capture {
        std::fs::create_dir_all(&c.dir).expect("the capture directory");
    }
    if let Some(f) = &log {
        // Better now than after ten minutes of work.
        let open = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(f);
        open.expect("the log file");
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1440.0, 900.0]),
        ..Default::default()
    };
    eframe::run_native(
        "kabl columns proof",
        options,
        Box::new(move |cc| {
            setup(&cc.egui_ctx);
            if capture.is_some() {
                cc.egui_ctx.set_pixels_per_point(1.0);
            }
            let mut app = App::new(false);
            (app.log, app.capture) = (log, capture);
            Ok(Box::new(app))
        }),
    )
}

fn setup(ctx: &egui::Context) {
    kabl_ui::theme::install_fonts(ctx);
    ctx.set_visuals(egui::Visuals::dark());
    // Ctrl with plus and minus must not resize the interface under the patch.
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
        size: Vec2,
        mods: egui::Modifiers,
    }

    impl Rig {
        fn new(stress: bool) -> Rig {
            let ctx = egui::Context::default();
            setup(&ctx);
            let mut rig = Rig {
                ctx,
                app: App::new(stress),
                time: 1.0,
                size: vec2(1440.0, 900.0),
                mods: Default::default(),
            };
            rig.rest();
            rig
        }
        fn frame(&mut self, later: f64, events: Vec<Event>) {
            self.time += later;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                time: Some(self.time),
                focused: true,
                modifiers: self.mods,
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let _ = self.ctx.run_ui(input, |ui| app.ui(ui));
        }
        fn event(&mut self, key: Key, pressed: bool, text: Option<&str>) {
            let e = Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: self.mods,
            };
            let text = text.map(|t| Event::Text(t.into()));
            self.frame(0.016, [e].into_iter().chain(text).collect());
        }
        fn key(&mut self, key: Key, pressed: bool) {
            self.event(key, pressed, None);
        }
        fn tap(&mut self, key: Key) {
            self.key(key, true);
            self.key(key, false);
        }
        fn undo(&mut self) {
            self.mods = egui::Modifiers::COMMAND;
            self.tap(Key::Z);
            self.mods = Default::default();
            self.rest();
        }
        fn button(&mut self, pos: Pos2, pressed: bool) {
            let e = Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: self.mods,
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
        /// Waits until a turn has ended.
        fn rest(&mut self) {
            self.frame(1.0, vec![]);
        }
        fn turn_to(&mut self, plane: Plane) {
            if self.app.shown() != plane {
                self.tap(Key::V);
                self.rest();
            }
        }
        fn thing(&self, name: &str) -> &Thing {
            self.app.patch().named(name).expect(name)
        }
        /// A point that takes hold of a thing: its name.
        fn grip(&self, name: &str, plane: Plane) -> Pos2 {
            let r = self.app.rect(self.thing(name), plane);
            r.min + vec2(r.width() / 2.0, CAP / 2.0 * self.app.zoom)
        }
        fn drag(&mut self, from: Pos2, to: Pos2) {
            self.button(from, true);
            self.go(to);
            self.button(to, false);
            self.rest();
        }
        /// Drags a thing by its name to a column.
        fn column(&mut self, name: &str, x: i32) {
            let plane = self.app.shown();
            let from = self.grip(name, plane);
            let by = (x - self.thing(name).x) as f32 * UNIT * self.app.zoom;
            self.drag(from, from + vec2(by, 0.0));
        }
        /// Adds a thing from the list, with its left edge near `x`.
        fn add(&mut self, kind: &str, plane: Plane, x: i32, to: i32) {
            self.turn_to(plane);
            // A window sends the letter along with the key.
            self.event(Key::A, true, Some("a"));
            self.key(Key::A, false);
            self.frame(0.016, vec![Event::Text(kind.to_lowercase())]);
            self.tap(Key::Enter);
            let k = KINDS.iter().find(|k| k.name == kind).unwrap();
            let y = match plane {
                Sound => (to as f32 + 0.2) * PITCH as f32,
                Picture => to as f32 + CAP / 2.0,
            };
            let v = vec2((x as f32 + k.w as f32 / 2.0) * UNIT, y);
            let at = self.app.at(plane, v);
            assert!(self.app.canvas.contains(at), "{kind} at {x} {to} is off");
            self.go(at);
            let count = self.app.patch().things.len();
            self.button(at, true);
            self.button(at, false);
            self.rest();
            let now = self.app.patch().things.len();
            assert_eq!(now, count + 1, "{kind}: {}", self.app.note);
        }
        /// Drags a wire. One that crosses is turned over on the way, with `V` or held `Space`.
        fn wire(&mut self, from: &str, to: &str, space: bool) {
            let p = self.app.patch();
            let (a, b) = p.wire(from, to).unwrap_or_else(|| panic!("{from} to {to}"));
            let over = p.crosses((a, b));
            let plane = p.socket(a).unwrap().1.plane;
            self.turn_to(plane);
            self.button(self.app.sock_at(a), true);
            if over {
                self.key(if space { Key::Space } else { Key::V }, true);
                if !space {
                    self.key(Key::V, false);
                }
                self.rest();
            }
            self.go(self.app.sock_at(b));
            self.button(self.app.sock_at(b), false);
            if over && space {
                self.key(Key::Space, false);
            }
            self.rest();
            let p = self.app.patch();
            assert!(
                p.wires.contains(&(a, b)),
                "{from} to {to}: {}",
                self.app.note
            );
        }
    }

    fn kind(name: &str) -> usize {
        KINDS.iter().position(|k| k.name == name).unwrap()
    }

    /// The three built-in patches.
    fn built_in() -> [Patch; 3] {
        let apps = [App::new(false), App::new(true)];
        let [a, b] = apps.map(|a| a.sessions.map(|s| s.patch));
        let ([list, free], [_, stress]) = (a, b);
        [list, free, stress]
    }

    fn check(p: &Patch, what: &str) {
        for plane in [Sound, Picture] {
            let on: Vec<_> = p.on(plane).collect();
            for (i, a) in on.iter().enumerate() {
                assert!(a.x >= 0 && a.y >= 0 && a.row >= 0, "{what}: {a:?}");
                for b in &on[i + 1..] {
                    let hit = a.area(plane).hits(&b.area(plane));
                    assert!(!hit, "{what}: {} over {} on {plane:?}", a.name, b.name);
                }
            }
        }
        for t in p.things.iter().filter(|t| t.pillar()) {
            let (s, v) = (t.area(Sound), t.area(Picture));
            assert_eq!((s.x0, s.x1), (v.x0, v.x1), "{what}: {}", t.name);
        }
        for w in &p.wires {
            assert!(p.socket(w.0).is_some() && p.socket(w.1).is_some());
        }
    }

    /// The order of every two things, but for the one that a hand moved sideways. Only a module
    /// that slides along its own row, as the rules want, may come past something that stands in
    /// another row or on Picture alone; `slides` says whether the operation can do that. Gives
    /// the number of such pairs.
    fn check_order(
        before: &Patch,
        after: &Patch,
        moved: Option<u32>,
        slides: bool,
        what: &str,
    ) -> u32 {
        let mut passed = 0;
        for (i, a) in before.things.iter().enumerate() {
            for b in &before.things[i + 1..] {
                let (Some(c), Some(d)) = (after.get(a.id), after.get(b.id)) else {
                    continue;
                };
                if moved.is_some_and(|m| m == a.id || m == b.id) {
                    continue;
                }
                let (was, is) = ((a.x - b.x).signum(), (c.x - d.x).signum());
                if slides && !side_by_side(a, b) {
                    passed += (was != is) as u32;
                } else {
                    assert_eq!(was, is, "{what}: {} and {}", a.name, b.name);
                }
            }
        }
        passed
    }

    struct Dice(u64);
    impl Dice {
        fn roll(&mut self, n: i32) -> i32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            ((self.0 >> 20) % n as u64) as i32
        }
        fn pick<'a>(&mut self, p: &'a Patch, is: impl Fn(&Thing) -> bool) -> Option<&'a Thing> {
            let all: Vec<_> = p.things.iter().filter(|t| is(t)).collect();
            (!all.is_empty()).then(|| all[self.roll(all.len() as i32) as usize])
        }
    }

    /// Around fifty things in few rows, and most drops aimed at a pillar in a row that is there,
    /// so that the rows are full and the drops have to make room.
    #[test]
    fn columns_are_shared_and_nothing_overlaps_or_changes_places() {
        const OPS: [usize; 20] = [0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 3, 4, 4, 5, 6, 6, 7, 8];
        for (which, start) in built_in().into_iter().enumerate() {
            // Per patch, over all seeds: the operations of each kind, those that made room, and
            // among these the ones with a pillar in the hand.
            let (mut seen, mut rooms, mut pillars) = ([0; 9], [0; 9], [0; 9]);
            let mut passed = 0;
            for seed in 1..=16 {
                let mut dice = Dice(0x9E37_79B9 * seed + which as u64);
                check(&start, "built in");
                let mut p = start.clone();
                let mut past: Vec<Patch> = vec![];
                let mut done = 0;
                while done < 2000 {
                    let plane = [Sound, Sound, Picture][dice.roll(3) as usize];
                    let near = dice.pick(&p, Thing::pillar).unwrap();
                    let (mut x, mut to) = (near.x + dice.roll(20) - 10, near.row);
                    if dice.roll(6) == 0 {
                        (x, to) = (dice.roll(p.end() + 12), dice.roll(4));
                    }
                    if plane == Picture {
                        to = 10 * dice.roll(180);
                    }
                    let mut op = OPS[dice.roll(OPS.len() as i32) as usize];
                    if op == 0 && p.things.len() > 55 {
                        op = 7;
                    }
                    let mut moved = None;
                    let step = match op {
                        0 => {
                            let all = KINDS.len() as i32;
                            // Every third is a pillar: they stand last.
                            let few = if dice.roll(3) == 0 { 5 } else { all };
                            let kind = all - 1 - dice.roll(few);
                            add(&p, kind as usize, x, plane, to)
                        }
                        1 | 3 => {
                            let id = dice.pick(&p, Thing::pillar).unwrap().id;
                            moved = Some(id);
                            match op {
                                1 => move_column(&p, id, x),
                                _ => move_both(&p, id, x, plane, to),
                            }
                        }
                        2 => {
                            let id = dice.pick(&p, Thing::pillar).unwrap().id;
                            move_height(&p, id, plane, to)
                        }
                        4 => match dice.pick(&p, |t| t.is().home == Some(plane)) {
                            Some(t) => {
                                moved = Some(t.id);
                                move_plain(&p, t.id, x, to)
                            }
                            None => continue,
                        },
                        5 => {
                            let col = dice.pick(&p, Thing::pillar).unwrap().x;
                            Ok(plain(make_room(&p, col, 1 + dice.roll(3))))
                        }
                        6 => close_gaps(&p),
                        7 => {
                            let id = dice.pick(&p, |_| true).unwrap().id;
                            remove(&p, id)
                        }
                        _ => {
                            let Some(before) = past.pop() else {
                                continue;
                            };
                            check(&before, "undo");
                            p = before;
                            (done, seen[op]) = (done + 1, seen[op] + 1);
                            continue;
                        }
                    };
                    let Ok(next) = step else {
                        continue;
                    };
                    let what = format!("patch {which}, seed {seed}, operation {done}, kind {op}");
                    check(&next.patch, &what);
                    let slides = !(5..=7).contains(&op);
                    passed += check_order(&p, &next.patch, moved, slides, &what);
                    if next.room > 0 {
                        let new = next.patch.things.last().filter(|_| op == 0).map(|t| t.id);
                        let hand = moved.or(new).and_then(|id| next.patch.get(id));
                        rooms[op] += 1;
                        pillars[op] += hand.is_some_and(Thing::pillar) as u32;
                    }
                    past.push(std::mem::replace(&mut p, next.patch));
                    (done, seen[op]) = (done + 1, seen[op] + 1);
                }
            }
            println!("patch {which}: {seen:?}, {passed} pairs passed in different rows");
            println!("  made room: {rooms:?}, for a pillar: {pillars:?}");
            assert!(seen.iter().all(|n| *n > 400), "{seen:?}");
            // Adds; then column, height, free and module drags.
            let least = |of: &[u32; 9], least: [u32; 5]| of.iter().zip(least).all(|(n, l)| *n >= l);
            assert!(least(&rooms, [1000, 300, 100, 600, 900]), "{rooms:?}");
            assert!(least(&pillars, [300, 300, 0, 600, 0]), "{pillars:?}");
        }
    }

    /// The new pillar takes the freed place; the one that stood there moves, once.
    #[test]
    fn a_pillar_in_a_full_row_takes_the_freed_place() {
        let start = build(START);
        let macros = kind("Macros");
        let below = add(&start, macros, 60, Sound, 3).unwrap().patch;
        let id = below.named("Macros").unwrap().id;
        for x in 1..=9 {
            // Osc fills the row in front of Shape.
            let new = add(&start, macros, x, Sound, 1).unwrap();
            let drag = move_both(&below, id, x, Sound, 1).unwrap();
            for (before, done) in [(&start, new), (&below, drag)] {
                let what = format!("Macros at {x}");
                check(&done.patch, &what);
                assert_eq!(
                    (done.room, done.at.as_deref()),
                    (5, Some("Shape")),
                    "{what}"
                );
                let at = |name: &str| done.patch.named(name).unwrap().x;
                assert_eq!((at("Osc"), at("Macros"), at("Shape")), (0, 7, 12), "{what}");
                for t in before.things.iter().filter(|t| t.id != id && !t.output()) {
                    let far = if t.x >= 7 { 5 } else { 0 };
                    assert_eq!(done.patch.get(t.id).unwrap().x, t.x + far, "{}", t.name);
                }
            }
        }
        // The same with every pillar at every column of the dense patch, row by row.
        let p = build(STRESS);
        let mut full = 0;
        for name in ["Macros", "Shape", "Path", "Canyon"] {
            for row in 0..p.rows() {
                for x in 0..p.end() {
                    let done = add(&p, kind(name), x, Sound, row).unwrap();
                    check(&done.patch, &format!("{name} at {x} in row {row}"));
                    full += (done.room > 0) as u32;
                }
            }
        }
        println!("{full} pillars made room in the dense patch");
        assert!(full >= 200, "{full}");
    }

    #[test]
    fn make_room_is_exact() {
        let exact = |p: &Patch, done: &Done, front: &str, by: i32| {
            check(&done.patch, "make room");
            assert_eq!((done.room, done.at.as_deref()), (by, Some(front)));
            let col = p.named(front).unwrap().x;
            for t in &p.things {
                let now = done.patch.get(t.id).unwrap();
                let far = if t.x >= col { by } else { 0 };
                let want = Thing {
                    x: t.x + far,
                    ..t.clone()
                };
                assert_eq!(*now, want, "only its column moved, and by {far}");
            }
        };
        // Osc fills the row in front of Shape.
        let p = build(START);
        exact(
            &p,
            &add(&p, kind("Drive"), 2, Sound, 1).unwrap(),
            "Shape",
            7,
        );
        // Two units are free: the next module misses three.
        let p = remove(&p, p.named("Osc").unwrap().id).unwrap().patch;
        let p = add(&p, kind("Clock"), 0, Sound, 1).unwrap();
        assert_eq!(p.room, 0, "it fits");
        let p = p.patch;
        exact(&p, &add(&p, kind("Kick"), 5, Sound, 1).unwrap(), "Shape", 3);
        // The dense patch: Osc 2 fills the row in front of Shape, with pillars all about.
        let p = build(STRESS);
        exact(
            &p,
            &add(&p, kind("Clock"), 9, Sound, 1).unwrap(),
            "Shape",
            5,
        );
        // A row with free rail gives that away first and no pillar moves.
        let done = add(&p, kind("LFO"), 34, Sound, 2).unwrap();
        assert_eq!(done.room, 0);
        for t in p.things.iter().filter(|t| t.pillar()) {
            assert_eq!(done.patch.get(t.id), Some(t));
        }
    }

    #[test]
    fn undo_restores_both_planes() {
        let mut rig = Rig::new(false);
        let mut back = |what: &str, act: &dyn Fn(&mut Rig)| {
            let before = rig.app.patch().clone();
            act(&mut rig);
            let after = rig.app.patch().clone();
            for plane in [Sound, Picture] {
                let seen = |p: &Patch| p.on(plane).map(|t| t.area(plane)).collect::<Vec<_>>();
                assert_ne!(seen(&before), seen(&after), "{what} is seen on {plane:?}");
            }
            rig.undo();
            assert_eq!(*rig.app.patch(), before, "{what}");
            act(&mut rig);
        };
        back("a column drag", &|r| r.column("Shape", 10));
        back("a make room", &|r| r.add("Drive", Sound, 8, 1));
        back("Output's column", &|r| r.column("Output", 60));
        back("Close gaps", &|r| {
            r.tap(Key::G);
            r.rest();
        });
        assert_eq!(rig.app.sessions[0].counts.gaps, 2);
        assert_eq!(rig.app.sessions[0].counts.undos, 4);
    }

    #[test]
    fn close_gaps_keeps_shared_columns() {
        let gone = |p: &Patch, name: &str| remove(p, p.named(name).unwrap().id).unwrap().patch;
        let mut sparse = build(STRESS);
        for name in ["Shape 3", "Feedback", "Reverb", "LFO 2", "Drum grid"] {
            sparse = gone(&sparse, name);
        }
        let mut wide = make_room(&build(START), 7, 4);
        wide = make_room(&wide, 40, 3);
        for (p, some) in [(sparse, false), (wide, true)] {
            let p = make_room(&p, 23, 6);
            let end = p.things.iter().map(Thing::right).max().unwrap();
            let on = |plane, u: i32| p.on(plane).any(|t| t.x <= u && u < t.right());
            let kept: Vec<i32> = (0..end)
                .filter(|&u| on(Sound, u) || on(Picture, u))
                .collect();
            assert!((kept.len() as i32) < end, "there is a gap");
            let done = close_gaps(&p).unwrap().patch;
            // Unit by unit: what stood in a kept strip stands in it still, and no other is left.
            for t in &p.things {
                let now = done.get(t.id).unwrap();
                assert_eq!(kept[now.x as usize], t.x, "{}", t.name);
                assert_eq!((now.row, now.y), (t.row, t.y));
            }
            let last = done.things.iter().map(Thing::right).max().unwrap();
            assert_eq!(last, kept.len() as i32);
            assert!(close_gaps(&done).is_err(), "nothing is left to close");
            check(&done, "close gaps");
            // A strip that is empty on one plane alone is kept.
            let one = kept.iter().any(|&u| on(Sound, u) != on(Picture, u));
            assert!(one || some);
        }
    }

    #[test]
    fn output_follows_until_dragged() {
        let out = |p: &Patch| p.named("Output").unwrap().clone();
        let p = build(START);
        assert_eq!(out(&p).x, p.end());
        // Past Output, on either plane, and by a make room.
        let p = add(&p, kind("Drive"), 60, Sound, 0).unwrap().patch;
        assert_eq!((out(&p).x, p.end()), (67, 67));
        let p = add(&p, kind("Ring"), 66, Picture, 0).unwrap().patch;
        assert_eq!((out(&p).x, p.end()), (74, 74));
        let p = add(&p, kind("Path"), 80, Picture, 0).unwrap().patch;
        assert_eq!((out(&p).x, p.end()), (88, 88));
        let room = add(&p, kind("LFO"), 2, Sound, 1).unwrap();
        assert_eq!(room.room, 7);
        let p = room.patch;
        assert_eq!((out(&p).x, p.end()), (95, 95));
        // Up and down is not a column drag.
        let p = move_height(&p, out(&p).id, Picture, 500).unwrap().patch;
        assert!(p.follows);
        let p = add(&p, kind("Drive"), 99, Sound, 0).unwrap().patch;
        assert_eq!(out(&p).x, p.end());

        let p = move_column(&p, out(&p).id, 130).unwrap().patch;
        assert_eq!((out(&p).x, p.follows), (130, false));
        let dragged = out(&p);
        let p = add(&p, kind("Drive"), 170, Sound, 0).unwrap().patch;
        let p = add(&p, kind("Ring"), 160, Picture, 0).unwrap().patch;
        let last = p.things.iter().max_by_key(|t| t.x).unwrap().id;
        let p = remove(&p, last).unwrap().patch;
        assert_eq!(out(&p), dragged, "it no longer moves by itself");
    }

    #[test]
    fn bar_stands_still() {
        for (stress, mode) in [(false, 0), (false, 1), (true, 1)] {
            for size in [vec2(1440.0, 900.0), vec2(1280.0, 800.0)] {
                let mut rig = Rig::new(stress);
                rig.size = size;
                if rig.app.mode != mode {
                    rig.tap(Key::M);
                }
                rig.tap(Key::Plus);
                rig.rest();
                let marks = |rig: &Rig| {
                    let mut all = rig.app.marks.clone();
                    all.sort_by(|a, b| a.0.cmp(&b.0));
                    all
                };
                let sound = marks(&rig);
                assert_eq!(sound.len(), 3 * rig.app.patch().pillars());
                // The turn itself: both planes are drawn, so every edge is there twice.
                rig.key(Key::V, true);
                rig.frame(0.05, vec![]);
                assert!(rig.app.mix > 0.0 && rig.app.mix < 1.0);
                let mut half = marks(&rig);
                half.dedup_by(|a, b| a.0 == b.0 && (a.1 - b.1).abs() < 0.5);
                rig.key(Key::V, false);
                rig.rest();
                assert_eq!((rig.app.shown(), rig.app.mix), (Picture, 1.0));
                for other in [half, marks(&rig)] {
                    assert_eq!(sound.len(), other.len());
                    for (a, b) in sound.iter().zip(&other) {
                        assert!(a.0 == b.0 && (a.1 - b.1).abs() < 0.5, "{a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn counters_follow_the_hand() {
        let mut rig = Rig::new(false);
        let log = std::env::current_exe().unwrap().with_extension("log");
        let _ = std::fs::remove_file(&log);
        rig.app.log = Some(log.clone());
        let panel = |r: &Rig| r.app.panel.join(" ");
        assert_eq!(
            panel(&rig),
            "pillars=2 column drags=0 output drags=0 make room=0 width added=0 close gaps=0 \
             pillars removed=0 undos=0"
        );
        // One column drag, one make room, one undo. Neither a height drag nor `Esc` counts.
        rig.column("Shape", 10);
        assert_eq!(rig.thing("Shape").x, 10);
        rig.add("Drive", Sound, 8, 1);
        let from = rig.grip("Shape", Sound);
        rig.button(from, true);
        rig.go(from + vec2(200.0, 0.0));
        rig.tap(Key::Escape);
        rig.button(from + vec2(200.0, 0.0), false);
        rig.turn_to(Picture);
        let from = rig.grip("Shape", Picture);
        rig.drag(from, from + vec2(0.0, 60.0));
        rig.undo();
        assert_eq!(
            panel(&rig),
            "pillars=2 column drags=1 output drags=0 make room=1 width added=4 close gaps=0 \
             pillars removed=0 undos=1"
        );
        // Output has a number of its own, and so has a pillar that is deleted and comes back
        // elsewhere: undo gives back the pillar and lowers nothing.
        rig.column("Output", 60);
        let at = rig.grip("Shape", Picture);
        rig.drag(at, at);
        rig.tap(Key::Delete);
        rig.undo();
        let list = "pillars=2 column drags=1 output drags=1 make room=1 width added=4 \
                    close gaps=0 pillars removed=1 undos=2";
        assert_eq!(panel(&rig), list);
        // The other mode counts for itself.
        rig.tap(Key::M);
        rig.rest();
        rig.column("Shape", 12);
        let free = "pillars=2 column drags=1 output drags=0 make room=0 width added=0 \
                    close gaps=0 pillars removed=0 undos=0";
        assert_eq!(panel(&rig), free);

        let text = std::fs::read_to_string(&log).unwrap();
        std::fs::remove_file(&log).unwrap();
        assert_eq!(text.lines().count(), 8, "{text}");
        let first = text.lines().next().unwrap();
        assert!(first.starts_with("List 1: column of Shape | pillars=2 column_drags=1 "));
        // The last line of each mode has that mode's numbers.
        let words = ["column drags", "output drags", "make room", "width added"];
        let more = ["close gaps", "pillars removed"];
        let last = |mode: &str| text.lines().rfind(|l| l.starts_with(mode)).unwrap();
        let ends = |now: &str| {
            let all = words.iter().chain(&more);
            all.fold(now.to_string(), |s, w| s.replace(w, &w.replace(' ', "_")))
        };
        let steps = format!(" steps_done=0/{}", STEPS.len());
        let (l, f) = (last("List 7: undo"), last("Free 8: column of Shape"));
        assert!(l.ends_with(&(ends(list) + &steps)), "{l}");
        assert!(f.ends_with(&ends(free)), "{f}");
    }

    #[test]
    fn a_drag_in_the_bar_and_a_height_drag_count_as_what_they_are() {
        let mut rig = Rig::new(false);
        let counts = |r: &Rig| {
            let c = &r.app.sessions[0].counts;
            (c.columns, c.outputs, c.rooms)
        };
        for (name, to, want) in [("Shape", 12, (1, 0, 0)), ("Output", 60, (1, 1, 0))] {
            let plates = rig.app.plates();
            let plate = plates.iter().find(|p| p.label == name).unwrap();
            let by = (to - rig.thing(name).x) as f32 * UNIT * rig.app.zoom;
            let from = plate.rect.center();
            rig.drag(from, from + vec2(by, 40.0));
            assert_eq!(rig.thing(name).x, to, "{name}: {}", rig.app.note);
            assert_eq!(counts(&rig), want, "{name}");
        }
        // Up into the row of Seq, Shape's column stays and everything from it on makes room.
        let mut rig = Rig::new(false);
        let from = rig.grip("Shape", Sound);
        rig.drag(from, from - vec2(0.0, PITCH as f32 * rig.app.zoom));
        assert_eq!(rig.thing("Shape").row, 0, "{}", rig.app.note);
        assert_eq!(counts(&rig), (0, 0, 1));
        assert_eq!(rig.thing("Shape").x, 7 + rig.app.sessions[0].counts.width);
        check(rig.app.patch(), "a height drag");
    }

    #[test]
    fn a_tick_stays() {
        let mut rig = Rig::new(false);
        rig.add("Shape", Sound, 14, 1);
        rig.wire("Shape 2 Out", "Mixer 3", false);
        assert_eq!(rig.app.sessions[0].ticked, 1);
        // What a later act takes away does not open the step again.
        rig.wire("Osc Out", "Mixer 3", false);
        assert!(!STEPS[0].1.iter().all(|n| n.met(rig.app.patch())));
        assert_eq!(rig.app.sessions[0].ticked, 1);
        rig.undo();
        assert_eq!(rig.app.sessions[0].ticked, 1);
        rig.undo();
        assert_eq!(rig.app.sessions[0].ticked, 0);
    }

    #[test]
    fn a_drop_lands_on_the_nearer_side() {
        let p = build(START);
        let x = |p: &Patch, name: &str| p.named(name).unwrap().x;
        // Wider than the module it is dropped on, and still between that and the pillar.
        let q = add(&p, kind("Shape"), 14, Sound, 1).unwrap().patch;
        assert_eq!(
            (x(&q, "Shape"), x(&q, "Shape 2"), x(&q, "Mixer")),
            (7, 16, 25)
        );
        // Over the pillar: on its nearer side, never on top. In another row and at another
        // height the two share the column.
        let q = add(&p, kind("Path"), 11, Sound, 1).unwrap().patch;
        assert_eq!((x(&q, "Shape"), x(&q, "Path")), (7, 16));
        let q = add(&p, kind("Path"), 7, Sound, 2).unwrap().patch;
        assert_eq!((x(&q, "Shape"), x(&q, "Path")), (7, 7));
        // A module on a pillar goes to the side its middle is on.
        let q = add(&p, kind("Clock"), 9, Sound, 1).unwrap().patch;
        assert_eq!((x(&q, "Clock 2"), x(&q, "Shape")), (16, 7));

        // By hand it may pass others, and the line at the pointer says which.
        let shape = p.named("Shape").unwrap().id;
        let done = move_column(&p, shape, 17).unwrap();
        assert!(x(&done.patch, "Shape") > x(&done.patch, "Mixer"));
        let line = tell(&p, &done, Some(shape), Sound);
        assert!(
            line.starts_with("now right of Mixer  |  Picture: "),
            "{line}"
        );
        // Up and down never takes another pillar's place.
        let q = add(&p, kind("Path"), 7, Sound, 2).unwrap().patch;
        let path = q.named("Path").unwrap().id;
        let no = move_height(&q, path, Sound, 1).unwrap_err();
        assert_eq!(no, "Shape already stands in this column in row 2");
    }

    #[test]
    fn the_bar_counts_from_the_third() {
        let mut rig = Rig::new(false);
        for (row, want) in [
            (2, "Shape, Path"),
            (3, "Shape, 2 more"),
            (4, "Shape, 3 more"),
        ] {
            rig.add("Path", Sound, 7, row);
            let plates = rig.app.plates();
            let near = plates.iter().filter(|p| !p.label.starts_with("Output"));
            let names: Vec<&str> = near.map(|p| p.label.as_str()).collect();
            assert_eq!(names.join(", "), want);
        }
    }

    #[test]
    fn a_held_key_only_looks() {
        let mut rig = Rig::new(false);
        for key in [Key::V, Key::Space] {
            rig.key(key, true);
            rig.rest();
            assert_eq!(rig.app.shown(), Picture);
            rig.key(key, false);
            rig.rest();
            assert_eq!(rig.app.shown(), Sound);
        }
        rig.tap(Key::V);
        assert_eq!(rig.app.shown(), Picture);
    }

    /// List mode, driven as a hand would do it: each step as its text reads, and each thing put
    /// where the patch reads best.
    #[test]
    fn the_list_can_be_done() {
        let mut rig = Rig::new(false);
        let r = &mut rig;
        type Do = fn(&mut Rig);
        let acts: [Do; 25] = [
            |r| {
                r.add("Shape", Sound, 14, 1);
                r.wire("Shape 2 Out", "Mixer 3", false);
            },
            |r| r.wire("LFO Out", "Field Scale", false),
            |r| {
                r.add("Macros", Sound, 0, 1);
                r.wire("Macros M1", "Filter CV", false);
            },
            |r| {
                r.add("Drum grid", Sound, 38, 0);
                r.add("Kick", Sound, 0, 2);
                r.add("Snare", Sound, 5, 2);
                r.wire("Drum grid Kick", "Kick Gate", false);
                r.wire("Drum grid Snare", "Snare Gate", false);
            },
            |r| {
                r.add("Ring", Picture, 1, 400);
                r.wire("Drum grid Hit", "Ring Spawn", true);
            },
            |r| {
                r.add("Canyon", Sound, 48, 1);
                r.wire("VCA Out", "Canyon In", false);
                r.wire("Canyon Out", "Reverb In", false);
            },
            |r| {
                r.add("Mask", Picture, 32, 420);
                r.wire("Ring Picture", "Mask Picture", false);
                r.wire("Shape 2 Picture", "Mask Matte", false);
            },
            |r| {
                r.add("Osc", Sound, 18, 2);
                r.add("Osc", Sound, 25, 2);
                r.add("Mixer", Sound, 32, 2);
                r.wire("Osc 2 Out", "Mixer 2 1", false);
                r.wire("Osc 3 Out", "Mixer 2 2", false);
            },
            |r| {
                r.add("Path", Sound, 10, 2);
                r.wire("Path Note", "Osc 2 Pitch", false);
            },
            |r| {
                r.add("Clip", Picture, 1, 700);
                r.wire("Clip Picture", "Path Picture", false);
            },
            |r| {
                r.add("Filter", Sound, 40, 2);
                r.add("VCA", Sound, 47, 2);
                r.wire("Mixer 2 Out", "Filter 2 In", false);
                r.wire("Filter 2 Out", "VCA 2 In", false);
            },
            |r| {
                r.add("ADSR", Sound, 53, 0);
                r.add("LFO", Sound, 60, 0);
                r.wire("ADSR 2 Out", "VCA 2 CV", false);
                r.wire("LFO 2 Out", "Ring Size", true);
            },
            |r| {
                r.add("Macros", Sound, 38, 2);
                r.wire("Macros 2 M1", "Filter 2 CV", false);
            },
            |r| {
                r.add("Gradient", Picture, 18, 0);
                r.wire("Gradient Picture", "Tint Map", false);
                r.add("Composite", Picture, 48, 420);
                r.wire("Mask Picture", "Composite A", false);
            },
            |r| {
                r.add("Chorus", Sound, 46, 1);
                r.wire("VCA Out", "Chorus In", false);
                r.wire("Chorus Out", "Canyon In", false);
                r.wire("LFO Out", "Chorus Depth", false);
            },
            |r| {
                r.column("VCA 2", 51);
                r.add("Shape", Sound, 56, 2);
                r.turn_to(Picture);
                r.column("Composite", 66);
                r.wire("Shape 3 Picture", "Composite B", false);
            },
            |r| {
                r.add("Warp", Picture, 10, 100);
                r.add("Mirror", Picture, 14, 400);
                r.wire("Field Picture", "Warp Picture", false);
                r.wire("Warp Picture", "Mirror Picture", false);
                r.wire("Mirror Picture", "Tint Picture", false);
            },
            |r| {
                r.add("Canyon", Sound, 66, 2);
                r.wire("Shape 3 Out", "Canyon 2 In", false);
            },
            |r| {
                r.add("Layers", Picture, 75, 300);
                r.add("Feedback", Picture, 84, 300);
                r.wire("Composite Picture", "Layers A", false);
                r.wire("Layers Picture", "Feedback Picture", false);
                r.wire("Feedback Picture", "Output Picture", false);
            },
            |r| {
                r.add("Path", Sound, 18, 3);
                r.wire("Path 2 Note", "Osc 3 Pitch", false);
            },
            |r| {
                // Between two pillars that stand side by side.
                r.add("Filter", Sound, 62, 2);
                r.wire("Shape 3 Out", "Filter 3 In", false);
                r.wire("Filter 3 Out", "Canyon 2 In", false);
            },
            |r| {
                // The sound now runs through Reverb first, so Canyon changes sides with it.
                r.wire("Chorus Out", "Reverb In", false);
                r.wire("Reverb Out", "Canyon In", false);
                r.wire("Canyon Out", "Output In", false);
                r.column("Canyon", r.thing("Reverb").right());
            },
            |r| {
                // Early in the sound and late in the picture: one of the two runs backwards.
                r.wire("Feedback Picture", "Path 2 Picture", false);
                r.wire("Path 2 Picture", "Output Picture", false);
            },
            |r| {
                r.add("Delay", Sound, 28, 3);
                r.add("Drive", Sound, 35, 3);
                r.add("Wavetable", Sound, 0, 3);
            },
            |r| {
                r.add("Seq", Sound, 68, 0);
                r.add("ADSR", Sound, 50, 3);
                r.add("LFO", Sound, 57, 3);
            },
        ];
        assert_eq!(acts.len(), STEPS.len());
        for (i, act) in acts.into_iter().enumerate() {
            assert_eq!(r.app.sessions[0].ticked, i, "{}", STEPS[i].0);
            act(r);
            check(r.app.patch(), STEPS[i].0);
            println!("{}: {}", i + 1, r.app.panel.join(", "));
            if r.app.sessions[0].ticked == i {
                for t in &r.app.patch().things {
                    println!(
                        "{} x {}..{} row {} y {}",
                        t.name,
                        t.x,
                        t.right(),
                        t.row,
                        t.y
                    );
                }
                let open = STEPS[i].1.iter().filter(|n| !n.met(r.app.patch()));
                panic!("{:?} is open", open.collect::<Vec<_>>());
            }
        }
        assert_eq!(r.app.sessions[0].ticked, STEPS.len());
        let p = r.app.patch();
        let of = |home| p.things.iter().filter(|t| t.is().home == home).count();
        assert_eq!((of(None), of(Some(Sound)), of(Some(Picture))), (10, 27, 12));
        println!("List mode, by the pointer: {}", r.app.panel.join(", "));
    }
}
