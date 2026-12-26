//! A drum kit inside a piece is one card on the rack: its slots are rows of the kit's geometry,
//! through `rack::layout` and through real egui input (`show()`).

use std::collections::BTreeSet;
use std::path::Path;

use egui::accesskit::TreeUpdate;
use egui::{pos2, vec2, Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::sound_ref::{SoundRef, KIT_KIND, SLOT_KIND, SOUND_KIND};
use kabl_core::{Op, ParamTarget, PatchState, PortRef, Vec2};
use kabl_ui::rack::{self, Placed, View, JACK_R, RACK_X, ROW_PITCH, UNIT};
use kabl_ui::{browser, names, show, CableView, PatchEditor, UiState};

/// `crates/ui/tests/geometry.rs`.
const ZOOMS: [f32; 8] = [0.5, 0.58, 0.75, 0.77, 0.91, 1.0, 1.5, 2.0];
const KIT: u64 = 100;
const OUT: u64 = 200;
const LONG: &str = "An extraordinarily long name for one small drum";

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

/// `id` plays `user:<file>`, stored as `name`.
fn refer(p: &mut PatchState, id: u64, file: &str, name: &str) {
    p.apply(&Op::SetSound {
        id,
        value: Some(SoundRef {
            preset: format!("user:{file}"),
            hash: String::new(),
            name: name.into(),
        }),
    });
}

/// `KIT` with the slots 1 to `n`, each on the hit "Kick".
fn piece(n: u64) -> PatchState {
    let mut p = PatchState::new();
    add(&mut p, KIT, KIT_KIND, RACK_X);
    for id in 1..=n {
        // Where the slots' own cards would be: right of the kit.
        add(&mut p, id, SLOT_KIND, 3000.0 + id as f32 * 200.0);
        refer(&mut p, id, "kick", "Kick");
        connect(&mut p, jack(id, "out"), jack(KIT, "slots"));
    }
    p
}

/// Puts `members` into the composite 1.
fn nest(p: &mut PatchState, members: &[u64]) {
    let composite = kabl_core::Composite {
        name: "Face".into(),
        help: String::new(),
        definition: kabl_core::composite::Definition {
            id: "1".into(),
            version: 1,
        },
        parent: None,
        members: members.iter().copied().collect(),
        pos: Vec2 { x: 0.0, y: 370.0 },
        ports: Default::default(),
        controls: Default::default(),
        next_interface: 1,
        panel: None,
        snapshots: Vec::new(),
    };
    p.composites.insert(1, composite);
}

/// The user library the hits are in: `kick`, and `tone`, a Sound that is not a hit.
fn test_sounds() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kit-card-user");
        let sounds = root.join("sounds");
        std::fs::create_dir_all(&sounds).unwrap();
        let mut kick = PatchState::new();
        for (id, kind) in [(1, "drum.pad"), (2, "drum.kick"), (3, "out")] {
            add(&mut kick, id, kind, 0.0);
        }
        connect(&mut kick, jack(1, "gate"), jack(2, "gate"));
        connect(&mut kick, jack(1, "velocity"), jack(2, "velocity"));
        connect(&mut kick, jack(2, "out"), jack(3, "in"));
        let mut tone = PatchState::new();
        add(&mut tone, 1, "osc.va", 0.0);
        add(&mut tone, 2, "out", 0.0);
        connect(&mut tone, jack(1, "out"), jack(2, "in"));
        for (name, p) in [("kick", kick), ("tone", tone)] {
            let log = PatchEditor::seed_from(&p);
            kabl_core::format::save_kabl(&sounds.join(format!("{name}.kabl")), log.log()).unwrap();
        }
        std::env::set_var("KABL_USER_DIR", &root);
    });
}

struct H {
    ctx: egui::Context,
    editor: PatchEditor,
    ui: UiState,
    size: egui::Vec2,
    events: Vec<Event>,
    t: f64,
    tree: Option<TreeUpdate>,
}

impl H {
    fn new(p: &PatchState) -> Self {
        Self::sized(p, vec2(1600.0, 700.0), 1.0, true)
    }

    fn sized(p: &PatchState, size: egui::Vec2, zoom: f32, dark: bool) -> Self {
        test_sounds();
        let mut ui = UiState::default();
        ui.browser_open = false;
        ui.drawer_open = false;
        ui.theme = "kabl.line_solid".into();
        ui.dark = dark;
        ui.zoom = zoom;
        ui.pan = vec2(12.0, 12.0);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut h = H {
            ctx,
            editor: PatchEditor::seed_from(p),
            ui,
            size,
            events: Vec::new(),
            t: 0.0,
            tree: None,
        };
        for _ in 0..4 {
            h.frame();
            // The first frame frames the whole patch.
            h.ui.zoom = zoom;
            h.ui.pan = vec2(12.0, 12.0);
        }
        h.frame();
        assert_eq!(h.ui.zoom, zoom);
        h
    }

    /// One frame, returning what it painted.
    fn frame(&mut self) -> Vec<egui::epaint::ClippedShape> {
        let screen = Rect::from_min_size(Pos2::ZERO, self.size);
        self.ctx.begin_pass(RawInput {
            screen_rect: Some(screen),
            events: std::mem::take(&mut self.events),
            time: Some(self.t),
            ..Default::default()
        });
        self.t += 1.0 / 60.0;
        let mut root = egui::Ui::new(
            self.ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        show(&mut self.editor, &mut self.ui, &mut root);
        let out = self.ctx.end_pass();
        self.tree = out.platform_output.accesskit_update;
        out.shapes
    }

    /// Every shape one frame paints.
    fn shapes(&mut self) -> Vec<egui::Shape> {
        fn walk(s: egui::Shape, out: &mut Vec<egui::Shape>) {
            match s {
                egui::Shape::Vec(v) => v.into_iter().for_each(|s| walk(s, out)),
                s => out.push(s),
            }
        }
        let mut out = Vec::new();
        for c in self.frame() {
            walk(c.shape, &mut out);
        }
        out
    }

    /// Every text one frame paints, and where.
    fn painted(&mut self) -> Vec<(String, Rect)> {
        let shapes = self.shapes().into_iter();
        let texts = shapes.filter_map(|s| match s {
            egui::Shape::Text(t) if !t.galley.text().trim().is_empty() => {
                let shown: String = t.galley.rows.iter().map(|r| r.row.text()).collect();
                Some((shown, t.galley.rect.translate(t.pos.to_vec2())))
            }
            _ => None,
        });
        texts.collect()
    }

    /// The badges at the rows' jacks in the Hidden cable view: the only outlines of their height.
    fn badges(&mut self) -> Vec<Rect> {
        let height = 15.0 * 0.92 * self.ui.zoom;
        let shapes = self.shapes().into_iter();
        let rects = shapes.filter_map(|s| match s {
            egui::Shape::Rect(r) if r.stroke.width > 0.0 => Some(r.rect),
            _ => None,
        });
        rects
            .filter(|r| (r.height() - height).abs() < 0.01)
            .collect()
    }

    /// The centres of all jacks inside `key`'s rect.
    fn jacks_in(&self, key: &str) -> Vec<(String, Pos2)> {
        let r = self.hit(key);
        let hits = self.ui.hits.iter();
        hits.filter(|(k, j)| {
            (k.starts_with("in:") || k.starts_with("out:")) && r.contains(j.center())
        })
        .map(|(k, j)| (k.clone(), j.center()))
        .collect()
    }

    /// The texts painted in `key`'s rect.
    fn texts_in(&mut self, key: &str) -> Vec<(String, Rect)> {
        let r = self.hit(key);
        let mut texts = self.painted();
        texts.retain(|(_, t)| r.contains(t.center()));
        texts
    }

    fn reads(&mut self, key: &str) -> Vec<String> {
        self.texts_in(key).into_iter().map(|t| t.0).collect()
    }

    fn hit(&self, key: &str) -> Rect {
        let r = self.ui.hits.get(key);
        *r.unwrap_or_else(|| panic!("no hit target {key}"))
    }

    fn has(&self, key: &str) -> bool {
        self.ui.hits.contains_key(key)
    }

    fn point(&mut self, p: Pos2) {
        self.events.push(Event::PointerMoved(p));
        self.frame();
    }

    fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
        self.events.push(Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        });
        self.frame();
    }

    fn click(&mut self, p: Pos2, b: PointerButton) {
        self.point(p);
        self.button(p, b, true);
        self.button(p, b, false);
        self.frame();
    }

    fn drag(&mut self, from: Pos2, by: egui::Vec2) {
        self.point(from);
        self.button(from, PointerButton::Primary, true);
        for i in 1..=10 {
            self.point(from + by * (i as f32 / 10.0));
        }
        self.button(from + by, PointerButton::Primary, false);
        self.frame();
    }

    /// The names of the last frame's nodes for a screen reader.
    fn labels(&self) -> Vec<String> {
        let tree = self.tree.as_ref().unwrap();
        let labels = tree.nodes.iter().filter_map(|(_, n)| n.label());
        labels.map(str::to_string).collect()
    }
}

/// Every jack of a card: its own and its rows'.
fn jacks(m: &Placed) -> Vec<(u64, &'static str, Pos2)> {
    std::iter::once(m)
        .chain(&m.slots)
        .flat_map(|s| s.jacks.iter().map(|j| (s.id, j.port.name, j.c)))
        .collect()
}

fn text_of(row: &[String], text: &str) -> bool {
    row.iter().any(|t| t == text)
}

#[test]
fn slots_are_rows_of_their_kit() {
    let mut p = piece(5);
    add(&mut p, OUT, "out", RACK_X + 1.0);
    let lay = rack::layout(&p, &View::default());
    let ids: Vec<u64> = lay.mods.iter().map(|m| m.id).collect();
    assert_eq!(ids, [KIT, OUT]);
    let kit = lay.get(KIT).unwrap();
    let rows: Vec<u64> = kit.slots.iter().map(|s| s.id).collect();
    assert_eq!(rows, [1, 2, 3, 4, 5]);
    for id in 1..=5 {
        let row = lay.get(id).unwrap();
        assert_eq!((row.id, row.info.kind), (id, SLOT_KIND));
        assert!(kit.face.contains_rect(row.face), "{id}");
    }
    assert_eq!(lay.get(OUT).unwrap().rect.left(), kit.rect.right());

    let mut moved = piece(5);
    moved.apply(&Op::MoveModule {
        id: KIT,
        pos: Vec2 {
            x: RACK_X + UNIT,
            y: 0.0,
        },
    });
    let moved = rack::layout(&moved, &View::default());
    let to = moved.get(KIT).unwrap();
    let by = vec2(UNIT, 0.0);
    assert_eq!(to.face, kit.face.translate(by));
    for (a, b) in kit.slots.iter().zip(&to.slots) {
        assert_eq!(
            (b.face, b.rect),
            (a.face.translate(by), a.rect.translate(by))
        );
    }
    for (a, b) in jacks(kit).iter().zip(jacks(to)) {
        assert_eq!((b.0, b.1, b.2), (a.0, a.1, a.2 + by));
    }
}

#[test]
fn a_slot_in_two_kits_is_a_row_of_the_lower_one() {
    let mut p = piece(1);
    add(&mut p, KIT + 1, KIT_KIND, 900.0);
    connect(&mut p, jack(1, "out"), jack(KIT + 1, "slots"));
    let lay = rack::layout(&p, &View::default());
    assert_eq!(lay.get(KIT).unwrap().slots.len(), 1);
    assert!(lay.get(KIT + 1).unwrap().slots.is_empty());
    let mut t = H::new(&p);
    assert!(!t.has("cable:1") && !t.has("cable:2"));
    let empty = t.reads(&format!("module:{}", KIT + 1));
    assert!(text_of(&empty, "No drums in this kit"), "{empty:?}");
}

#[test]
fn the_app_draws_a_kit_as_one_card() {
    let mut t = H::new(&piece(5));
    let card = t.hit(&format!("module:{KIT}"));
    for id in 1..=5 {
        assert!(!t.has(&format!("module:{id}")));
        for key in [format!("in:{id}.gate"), format!("out:{id}.out")] {
            assert!(card.contains_rect(t.hit(&key)), "{key}");
        }
    }
    assert!(t.has(&format!("in:{KIT}.gate")) && !t.has(&format!("in:{KIT}.slots")));

    // What the layout reads shows at once: an open note, a cable, the chip.
    assert!(!t.has("in:2.open"));
    t.editor.set_param(2, "open_note", 46.0);
    t.frame();
    t.frame();
    assert!(t.has("in:2.open") && !t.has("in:1.open"));
    let wider = t.hit(&format!("module:{KIT}")).width();
    assert!(wider > card.width());

    let lfo = t.editor.add_module("lfo", Vec2 { x: 0.0, y: 400.0 });
    let cable = t.editor.connect(jack(lfo, "out"), jack(3, "velocity"));
    t.frame();
    t.frame();
    assert!(t.has("in:3.velocity") && t.has("in:1.accent"));
    t.editor.disconnect(cable);
    t.frame();
    t.frame();
    assert!(!t.has("in:3.velocity"));

    let chip = t.hit(&format!("kit-levels:{KIT}")).center();
    t.click(chip, PointerButton::Primary);
    assert!(t.has("in:3.velocity"));
}

#[test]
fn kit_rows_fit_the_card() {
    for n in [1, 5, 16, 25] {
        for (open, levels) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut p = piece(n);
            if open {
                for id in 1..=n {
                    set(&mut p, id, "open_note", 46.0);
                }
            }
            let on = BTreeSet::from([KIT]);
            let view = View {
                kit_levels: levels.then_some(&on),
                ..Default::default()
            };
            let lay = rack::layout(&p, &view);
            let kit = lay.get(KIT).unwrap();
            let what = format!("{n} slots, open {open}, levels {levels}");
            assert_eq!(kit.slots.len(), n as usize, "{what}");
            assert_eq!(kit.rect.width() % UNIT, 0.0, "{what}");
            for (i, s) in kit.slots.iter().enumerate() {
                let jacks = 2 + usize::from(open) + 2 * usize::from(levels);
                assert_eq!(s.jacks.len(), jacks, "{what}");
                assert!(kit.face.contains_rect(s.face), "{what}: row {}", s.id);
                for j in &s.jacks {
                    let around = Rect::from_center_size(j.c, vec2(JACK_R, JACK_R) * 2.0);
                    assert!(s.face.contains_rect(around), "{what}: {}", j.port.name);
                }
                for other in &kit.slots[i + 1..] {
                    let both = s.face.shrink(0.01).intersect(other.face.shrink(0.01));
                    assert!(!both.is_positive(), "{what}: {} {}", s.id, other.id);
                }
            }
            let jacks = jacks(kit);
            for (i, a) in jacks.iter().enumerate() {
                for b in &jacks[i + 1..] {
                    let apart = a.2.distance(b.2);
                    assert!(apart >= JACK_R * 2.8 - 0.01, "{what}: {a:?} {b:?}: {apart}");
                }
            }
        }
    }
}

/// Every text of the kit's card, checked against each other, the jacks and the card.
fn check_texts(t: &mut H, what: &str) -> Vec<String> {
    let card = t.hit(&format!("module:{KIT}"));
    let texts = t.texts_in(&format!("module:{KIT}"));
    let jacks: Vec<(String, Rect)> = t
        .ui
        .hits
        .iter()
        .filter(|(k, r)| (k.starts_with("in:") || k.starts_with("out:")) && card.contains_rect(**r))
        .map(|(k, r)| {
            let size = vec2(JACK_R, JACK_R) * 2.0 * t.ui.zoom;
            (k.clone(), Rect::from_center_size(r.center(), size))
        })
        .collect();
    assert!(jacks.len() >= 6, "{what}: {jacks:?}");
    for (i, (text, r)) in texts.iter().enumerate() {
        assert!(card.contains_rect(*r), "{what}: {text:?} leaves the card");
        // Half a pixel of rounding is no overlap.
        let r = r.shrink(0.5);
        for (other, o) in &texts[i + 1..] {
            assert!(!r.intersects(*o), "{what}: {text:?} on {other:?}");
        }
        for (jack, j) in &jacks {
            assert!(!r.intersects(*j), "{what}: {text:?} on {jack}");
        }
    }
    texts.into_iter().map(|t| t.0).collect()
}

/// The badges on the kit's card, checked against each other and the jacks.
fn check_badges(t: &mut H, count: usize, what: &str) {
    let key = format!("module:{KIT}");
    let card = t.hit(&key);
    let mut badges = t.badges();
    badges.retain(|b| card.contains(b.center()));
    assert_eq!(badges.len(), count, "{what}");
    // The ring a jack gets with its badge.
    let size = egui::Vec2::splat(2.0 * (JACK_R - 0.5) * t.ui.zoom);
    for (i, b) in badges.iter().enumerate() {
        for o in &badges[i + 1..] {
            assert!(!b.intersects(*o), "{what}: {b:?} on {o:?}");
        }
        for (jack, c) in t.jacks_in(&key) {
            let jack_rect = Rect::from_center_size(c, size);
            assert!(
                !b.shrink(0.01).intersects(jack_rect),
                "{what}: {b:?} on {jack}"
            );
        }
    }
}

#[test]
fn kit_texts_never_overlap() {
    for n in [1, 5, 16] {
        let mut p = piece(n);
        for id in 1..=n {
            refer(&mut p, id, "kick", if id % 2 == 0 { "Kick" } else { LONG });
            for (param, value) in [
                ("note", 126.0),
                ("pedal_note", 125.0),
                ("open_note", 127.0),
                ("level_db", -12.5),
                ("pan", -1.0),
                ("transpose", -12.5),
                ("choke", 8.0),
                ("mute", (id % 2) as f32),
                ("solo", (id % 3) as f32),
            ] {
                set(&mut p, id, param, value);
            }
        }
        // One row with a single note: the widest name with its number.
        for param in ["pedal_note", "open_note"] {
            set(&mut p, 1, param, -1.0);
        }
        for zoom in ZOOMS {
            for dark in [true, false] {
                let size = vec2(2600.0 * zoom + 500.0, 400.0 * zoom + 400.0);
                let mut t = H::sized(&p, size, zoom, dark);
                t.ui.keys_part = Some(KIT);
                for (levels, cables) in [
                    (false, CableView::All),
                    (true, CableView::All),
                    (true, CableView::Hidden),
                ] {
                    t.ui.cable_view = cables;
                    if levels {
                        t.ui.kit_levels.insert(KIT);
                    }
                    let hidden = cables == CableView::Hidden;
                    if hidden {
                        // Cables on all neighbours: a row's jacks, and the next block's.
                        let clock = t.editor.add_module("clock", Vec2 { x: 6000.0, y: 0.0 });
                        for id in 1..=n {
                            for port in ["gate", "open", "velocity", "accent"] {
                                t.editor.connect(jack(clock, "gate"), jack(id, port));
                            }
                            let x = 6500.0 + 400.0 * id as f32;
                            let to = t.editor.add_module("reverb", Vec2 { x, y: 0.0 });
                            t.editor.connect(jack(id, "out"), jack(to, "in"));
                        }
                    }
                    t.frame();
                    t.frame();
                    let what = format!("{n} slots, zoom {zoom}, dark {dark}, levels {levels}");
                    let texts = check_texts(&mut t, &what);
                    if hidden {
                        check_badges(&mut t, 5 * n as usize, &what);
                        let clocks = texts.iter().filter(|t| *t == "Clock");
                        assert_eq!(clocks.count(), 4 * n as usize, "{what}: {texts:?}");
                        continue;
                    }
                    let row = t.reads("kit-row:1");
                    if zoom <= 0.5 {
                        assert!(row.is_empty(), "{what}: {row:?}");
                        continue;
                    }
                    let hit = row.iter().any(|t| t.starts_with("An") && t.ends_with('…'));
                    assert!(hit, "{what}: {row:?}");
                    let full = zoom >= 0.9;
                    if full {
                        assert!(text_of(&row, "126 F#9"), "{what}: {row:?}");
                        assert!(text_of(&row, "-12.5 dB"), "{what}: {row:?}");
                        assert!(text_of(&row, "L 100"), "{what}: {row:?}");
                        let head = text_of(&texts, "Accent");
                        assert_eq!(head, levels, "{what}: {texts:?}");
                    }
                    if n > 1 {
                        assert!(text_of(&texts, "Kick"), "{what}");
                        assert_eq!(text_of(&texts, "126 125 127"), full, "{what}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_row_shows_its_slots_values() {
    let mut p = piece(2);
    for (param, value) in [
        ("note", 42.0),
        ("pedal_note", 44.0),
        ("open_note", 46.0),
        ("level_db", -4.5),
        ("pan", 0.25),
        ("transpose", 3.0),
        ("choke", 2.0),
    ] {
        set(&mut p, 2, param, value);
    }
    let mut t = H::new(&p);
    let plain = t.reads("kit-row:1");
    for text in ["36 C2", "Kick", "0 dB", "C", "0", "M", "S"] {
        assert!(text_of(&plain, text), "{text}: {plain:?}");
    }
    assert_eq!(plain.len(), 7, "{plain:?}");
    let row = t.reads("kit-row:2");
    for text in ["42 44 46", "Kick", "-4.5 dB", "R 25", "+3", "2"] {
        assert!(text_of(&row, text), "{text}: {row:?}");
    }
}

#[test]
fn membership_cables_are_not_drawn() {
    let mut p = piece(3);
    add(&mut p, OUT, "out", 1200.0);
    connect(&mut p, jack(2, "out"), jack(OUT, "in"));
    let mut t = H::new(&p);
    let mut cables: Vec<_> =
        t.ui.hits
            .keys()
            .filter(|k| k.starts_with("cable:"))
            .collect();
    cables.sort();
    assert_eq!(cables, ["cable:4"]);
    let labels = |t: &H| {
        let mut l = t.labels();
        l.retain(|l| l.starts_with("Kick Out"));
        l.sort();
        l
    };
    assert_eq!(
        labels(&t),
        [
            "Kick Out out, 0 cables",
            "Kick Out out, 0 cables",
            "Kick Out out, 1 cable"
        ]
    );
    // With the cables hidden, the text at a jack does not count them either.
    t.ui.cable_view = CableView::Hidden;
    t.frame();
    assert_eq!(t.reads("kit-row:1").len(), 7);
}

#[test]
fn optional_slot_jacks_show_when_used() {
    let mut p = piece(3);
    set(&mut p, 2, "open_note", 46.0);
    let mut t = H::new(&p);
    let shown = |t: &H, port: &str| -> Vec<u64> {
        (1..=3)
            .filter(|id| t.has(&format!("in:{id}.{port}")))
            .collect()
    };
    assert_eq!(shown(&t, "open"), [2]);
    assert!(shown(&t, "velocity").is_empty() && shown(&t, "accent").is_empty());

    let before = t.editor.state().clone();
    let chip = t.hit(&format!("kit-levels:{KIT}")).center();
    t.click(chip, PointerButton::Primary);
    assert_eq!(shown(&t, "velocity"), [1, 2, 3]);
    assert_eq!(shown(&t, "accent"), [1, 2, 3]);
    assert_eq!(*t.editor.state(), before);
    assert_eq!(t.ui.selected_module, None);
    let chip = t.hit(&format!("kit-levels:{KIT}")).center();
    t.click(chip, PointerButton::Primary);
    assert!(shown(&t, "velocity").is_empty());

    // A cable holds its jack: `open` without an open note, `velocity` with the chip off.
    let lfo = t.editor.add_module("lfo", Vec2 { x: 0.0, y: 400.0 });
    t.editor.connect(jack(lfo, "out"), jack(1, "velocity"));
    t.editor.connect(jack(lfo, "out"), jack(3, "open"));
    t.frame();
    t.frame();
    assert_eq!(shown(&t, "velocity"), [1, 2, 3]);
    assert_eq!(shown(&t, "open"), [2, 3]);
}

#[test]
fn a_row_is_part_of_the_card() {
    let mut t = H::new(&piece(2));
    let before = t.editor.state().clone();
    // On the hit's name, then on the level: nothing in a row takes a click.
    let r = t.hit("kit-row:2");
    let hit = pos2(r.left() + 200.0, r.center().y);
    let level = pos2(r.right() - 230.0, r.center().y);
    for p in [hit, level] {
        t.ui.selected_module = None;
        t.click(p, PointerButton::Primary);
        assert_eq!(t.ui.selected_module, Some(KIT));
        assert_eq!(*t.editor.state(), before);
    }

    t.drag(hit, vec2(5.0 * UNIT, 0.0));
    let after = t.editor.state().clone();
    // A drop snaps to whole units.
    assert_eq!(after.modules[&KIT].pos.x, 6.0 * UNIT);
    let mut only_the_kit = after.clone();
    only_the_kit.modules.get_mut(&KIT).unwrap().pos = before.modules[&KIT].pos;
    assert_eq!(only_the_kit, before);
    assert!(t.editor.undo());
    assert_eq!(*t.editor.state(), before);

    t.frame();
    t.click(hit, PointerButton::Secondary);
    let menu: Vec<_> = t.painted().into_iter().map(|t| t.0).collect();
    assert!(menu.iter().any(|t| t == "Remove module"), "{menu:?}");
}

#[test]
fn loose_empty_and_missing_slots() {
    let mut p = piece(3);
    p.apply(&Op::SetSound { id: 1, value: None });
    refer(&mut p, 2, "gone", "Kick");
    refer(&mut p, 3, "tone", "Tone");
    add(&mut p, 9, SLOT_KIND, 900.0);
    refer(&mut p, 9, "kick", "Kick");
    add(&mut p, KIT + 1, KIT_KIND, 1200.0);
    let mut t = H::new(&p);
    let row = t.reads("kit-row:1");
    assert!(text_of(&row, "Empty"), "{row:?}");
    let row = t.reads("kit-row:2");
    assert!(text_of(&row, "Kick (missing)"), "{row:?}");
    let row = t.reads("kit-row:3");
    assert!(text_of(&row, "Tone"), "{row:?}");
    for (id, tip) in [(2, "Hit not found"), (3, "Not a hit, so it is silent")] {
        let at = t.hit(&format!("kit-row:{id}")).center();
        t.point(at);
        for _ in 0..60 {
            t.frame();
        }
        let texts: Vec<_> = t.painted().into_iter().map(|t| t.0).collect();
        assert!(text_of(&texts, tip), "{tip}: {texts:?}");
    }

    let loose = t.reads("module:9");
    // A title is painted letter by letter.
    assert!(loose.concat().contains("KICK"), "{loose:?}");
    for text in ["Not in a kit", "Gate", "Open", "Vel", "Accent", "Out"] {
        assert!(text_of(&loose, text), "{text}: {loose:?}");
    }
    for key in [
        "in:9.gate",
        "in:9.open",
        "in:9.velocity",
        "in:9.accent",
        "out:9.out",
    ] {
        assert!(t.hit("module:9").contains_rect(t.hit(key)), "{key}");
    }
    assert_eq!(t.hit("module:9").width(), 6.0 * UNIT);
    let empty = t.reads(&format!("module:{}", KIT + 1));
    assert!(text_of(&empty, "No drums in this kit"), "{empty:?}");
    assert!(!t.has(&format!("kit-levels:{}", KIT + 1)));
}

#[test]
fn a_slot_away_from_its_kit_says_where_it_is() {
    let mut p = piece(2);
    nest(&mut p, &[1]);
    let mut t = H::new(&p);
    assert!(t.has("kit-row:2") && !t.has("kit-row:1"));
    let open = t.hit("composite:1:open").center();
    t.click(open, PointerButton::Primary);
    t.frame();
    let card = t.reads("module:1");
    assert!(
        text_of(&card, "Its kit is in another composite"),
        "{card:?}"
    );
}

#[test]
fn the_keys_tag_follows_the_keyboard() {
    const PART: u64 = 300;
    let mut p = piece(2);
    add(&mut p, PART, SOUND_KIND, 700.0);
    refer(&mut p, PART, "tone", "Tone");
    add(&mut p, 9, "clock", 1200.0);
    let tags = |p: &PatchState, keys: u64| {
        let mut t = H::new(p);
        t.ui.keys_part = Some(keys);
        t.frame();
        t.frame();
        (
            t.has(&format!("kit-keys:{KIT}")),
            t.has(&format!("part-keys:{PART}")),
        )
    };
    assert_eq!(tags(&p, KIT), (true, false));
    assert_eq!(tags(&p, PART), (false, true));
    connect(&mut p, jack(9, "gate"), jack(2, "gate"));
    assert_eq!(tags(&p, KIT), (false, false));
    connect(&mut p, jack(9, "gate"), jack(PART, "gate.2"));
    assert_eq!(tags(&p, PART), (false, false));
}

#[test]
fn a_resting_stub_never_points_at_another_jack() {
    const CLOCK: u64 = 300;
    let mut p = piece(6);
    let below = |row: f32, x: f32| Vec2 {
        x,
        y: row * ROW_PITCH,
    };
    let kit = below(1.0, 900.0);
    p.apply(&Op::MoveModule { id: KIT, pos: kit });
    add(&mut p, CLOCK, "clock", 0.0);
    // The first and the last row of a block, and the block beside it.
    for id in [1, 2, 5, 6] {
        for port in ["gate", "open", "velocity", "accent"] {
            connect(&mut p, jack(CLOCK, "gate"), jack(id, port));
        }
    }
    let mut t = H::sized(&p, vec2(3000.0, 1300.0), 1.0, true);
    // The rack rows above and below, then the kit's own: near, and all the way round.
    let mut spots: Vec<Vec2> = [-100.0, -200.0, -510.0]
        .map(|dx| below(1.0, kit.x + dx))
        .into();
    for row in [0.0, 1.0, 2.0] {
        spots.extend((0..36).map(|i| below(row, i as f32 * 2.0 * UNIT)));
    }
    for at in spots {
        t.editor.move_module(CLOCK, at);
        t.frame();
        let jacks = t.jacks_in(&format!("module:{KIT}"));
        assert!(jacks.len() >= 6 * 5, "{jacks:?}");
        let shapes = t.shapes();
        for id in [1, 2, 5, 6] {
            for port in ["gate", "open", "velocity", "accent"] {
                let key = format!("in:{id}.{port}");
                let own = t.hit(&key).center();
                let mut ends = Vec::new();
                for s in &shapes {
                    match s {
                        egui::Shape::Path(l) if !l.closed && l.points[0].distance(own) < 0.1 => {
                            ends.push(*l.points.last().unwrap());
                        }
                        _ => {}
                    }
                }
                assert!(!ends.is_empty(), "{at:?}: no stub at {key}");
                for end in ends {
                    let apart = end.distance(own);
                    assert!(apart > JACK_R + 8.0, "{at:?}: {key} hides its stub");
                    for (other, c) in jacks.iter().filter(|(k, _)| *k != key) {
                        let apart = end.distance(*c);
                        assert!(apart >= 24.0, "{at:?}: {key} ends {apart} from {other}");
                    }
                }
            }
        }
    }
    // The loose plug takes the pointer: the cable draws in full.
    let cable = *t.editor.state().cables.keys().last().unwrap();
    let loose = t.hit(&format!("cable:{cable}")).center();
    t.point(loose);
    t.frame();
    let lit = t.ui.stub_audit.iter().find(|s| s.0 == cable).unwrap();
    assert!(lit.2);
}

#[test]
fn a_load_forgets_the_open_levels() {
    let mut t = H::new(&piece(2));
    let chip = t.hit(&format!("kit-levels:{KIT}")).center();
    t.click(chip, PointerButton::Primary);
    assert!(t.has("in:1.velocity"));
    let log = t.editor.log().clone();
    browser::replace_patch(&mut t.editor, &mut t.ui, log);
    t.frame();
    t.frame();
    assert!(t.has("in:1.gate") && !t.has("in:1.velocity"));

    // The plugin's state load sets the editor and nothing else of the view.
    let chip = t.hit(&format!("kit-levels:{KIT}")).center();
    t.click(chip, PointerButton::Primary);
    assert!(t.has("in:1.velocity") && t.has("in:1.accent"));
    t.editor = PatchEditor::seed_from(t.editor.state());
    t.frame();
    t.frame();
    assert!(t.has("in:1.gate") && !t.has("in:1.velocity") && !t.has("in:1.accent"));
}

/// The pointer on a row's stub draws the cable in full, away from the stub: the ring is on it.
#[test]
fn the_ring_of_a_hovered_stub_is_on_its_cable() {
    const CLOCK: u64 = 300;
    let mut p = piece(2);
    let kit = Vec2 { x: 900.0, y: 0.0 };
    p.apply(&Op::MoveModule { id: KIT, pos: kit });
    add(&mut p, CLOCK, "clock", 0.0);
    connect(&mut p, jack(CLOCK, "gate"), jack(1, "gate"));
    let cable = *p.cables.keys().last().unwrap();
    let mut t = H::sized(&p, vec2(3000.0, 1300.0), 1.0, true);
    for x in [900.0, 400.0, 1800.0] {
        t.editor.move_module(CLOCK, Vec2 { x, y: ROW_PITCH });
        t.point(pos2(2900.0, 1250.0));
        t.frame();
        let spot = t.hit(&format!("cable:{cable}")).center();
        t.point(spot);
        t.frame();
        let own = t.hit("in:1.gate").center();
        let shapes = t.shapes();
        let ring = shapes.iter().find_map(|s| match s {
            egui::Shape::Circle(c) if c.radius == 7.0 && c.stroke.width == 1.5 => Some(c.center),
            _ => None,
        });
        let ring = ring.expect("a ring");
        // The part of the cable at the jack; the resting stub is 29 long.
        let far = shapes.iter().filter_map(|s| match s {
            egui::Shape::Path(l) if !l.closed && l.points.len() > 1 => {
                let ends = [l.points[0], l.points[l.points.len() - 1]].map(|p| p.distance(own));
                (ends[0].min(ends[1]) < 0.1 && ends[0].max(ends[1]) > 40.0).then_some(&l.points)
            }
            _ => None,
        });
        let off = far
            .flat_map(|l| l.windows(2))
            .map(|w| {
                let along = w[1] - w[0];
                let t = (ring - w[0]).dot(along) / along.length_sq().max(0.01);
                (w[0] + along * t.clamp(0.0, 1.0)).distance(ring)
            })
            .fold(f32::MAX, f32::min);
        assert!(off < 2.0, "clock at {x}: the ring is {off} off its cable");
    }
}

#[test]
fn a_kit_away_from_its_drums_says_where_they_are() {
    let mut p = piece(2);
    nest(&mut p, &[1, 2]);
    let mut t = H::new(&p);
    let card = t.reads(&format!("module:{KIT}"));
    assert!(
        text_of(&card, "Its drums are in another composite"),
        "{card:?}"
    );
}

/// The kit that plays slot 1 is in a composite; the cable to a second kit here places nothing.
#[test]
fn a_second_kit_here_does_not_take_the_slot() {
    let mut p = piece(1);
    add(&mut p, KIT + 1, KIT_KIND, 900.0);
    connect(&mut p, jack(1, "out"), jack(KIT + 1, "slots"));
    nest(&mut p, &[KIT]);
    let mut t = H::new(&p);
    assert!(!t.has("kit-row:1"));
    let slot = t.reads("module:1");
    assert!(
        text_of(&slot, "Its kit is in another composite"),
        "{slot:?}"
    );
    let second = t.reads(&format!("module:{}", KIT + 1));
    assert!(text_of(&second, "No drums in this kit"), "{second:?}");
}

#[test]
fn a_cable_holds_the_levels_chip() {
    let mut t = H::new(&piece(2));
    let lfo = t.editor.add_module("lfo", Vec2 { x: 0.0, y: 400.0 });
    let cable = t.editor.connect(jack(lfo, "out"), jack(1, "accent"));
    t.frame();
    t.frame();
    let chip = t.hit(&format!("kit-levels:{KIT}")).center();
    for chosen in [false, true] {
        if chosen {
            t.ui.kit_levels.insert(KIT);
        }
        t.click(chip, PointerButton::Primary);
        assert_eq!(t.ui.kit_levels.contains(&KIT), chosen);
    }
    t.ui.kit_levels.clear();
    // A tooltip waits for the pointer to move after a click.
    t.point(chip - vec2(0.0, 100.0));
    t.point(chip);
    for _ in 0..60 {
        t.frame();
    }
    let texts: Vec<_> = t.painted().into_iter().map(|t| t.0).collect();
    let tip = "A cable keeps the velocity and accent jacks open";
    assert!(text_of(&texts, tip), "{texts:?}");
    t.editor.disconnect(cable);
    t.frame();
    t.frame();
    assert!(!t.has("in:1.velocity"));
}

#[test]
fn a_rows_jacks_take_and_give_cables() {
    let mut p = piece(2);
    add(&mut p, 300, "midi.note", RACK_X + 1000.0);
    let mut t = H::new(&p);
    let before = t.editor.state().cables.clone();
    let (from, to) = (t.hit("out:300.gate").center(), t.hit("in:2.gate").center());
    t.drag(from, to - from);
    let mut cables = t.editor.state().cables.clone();
    cables.retain(|id, _| !before.contains_key(id));
    let made: Vec<_> = cables.values().map(|c| (&c.from, &c.to)).collect();
    assert_eq!(made, [(&jack(300, "gate"), &jack(2, "gate"))]);
    // Pulled out onto the bare rack.
    let bare = pos2(to.x, 650.0);
    t.drag(to, bare - to);
    assert_eq!(t.editor.state().cables, before);
}

#[test]
fn a_removed_kit_leaves_its_slots_and_undo_brings_it_back() {
    let mut t = H::new(&piece(2));
    let before = t.editor.state().clone();
    t.editor.remove_module(KIT);
    t.frame();
    t.frame();
    assert!(!t.has(&format!("module:{KIT}")) && !t.has("kit-row:1"));
    let loose = t.reads("module:1");
    assert!(text_of(&loose, "Not in a kit"), "{loose:?}");
    assert!(t.editor.undo());
    assert_eq!(*t.editor.state(), before);
    t.frame();
    t.frame();
    assert!(t.has("kit-row:1") && t.has("kit-row:2") && !t.has("module:1"));
}

#[test]
fn two_slots_with_one_hit_are_numbered_in_lists() {
    let p = piece(2);
    test_sounds();
    let names = names::names_of(&p, [1, 2]);
    assert_eq!(names[&1], "Kick (1)");
    assert_eq!(names[&2], "Kick (2)");
}

/// `piece(3)` with the kit's `out` at the output.
fn played() -> PatchState {
    let mut p = piece(3);
    add(&mut p, OUT, "out", 1200.0);
    connect(&mut p, jack(KIT, "out"), jack(OUT, "in"));
    p
}

/// What is painted once the drawer has slid open: text outside it is not painted at all.
fn drawer_texts(t: &mut H) -> Vec<String> {
    for _ in 0..30 {
        t.frame();
    }
    t.painted().into_iter().map(|t| t.0).collect()
}

/// What is painted with the explanation of module `id` open.
fn explained(p: &PatchState, id: u64) -> Vec<String> {
    let mut t = H::sized(p, vec2(1600.0, 1600.0), 1.0, true);
    kabl_ui::explain::open(&mut t.ui, kabl_ui::explain::Subject::Module(id), None);
    drawer_texts(&mut t)
}

#[test]
fn the_cable_list_leaves_out_kit_membership() {
    let mut p = played();
    connect(&mut p, jack(2, "out"), jack(OUT, "in"));
    let listed = |p: &PatchState| {
        let mut t = H::new(p);
        t.ui.drawer_open = true;
        let texts = drawer_texts(&mut t);
        let mut rows: Vec<String> =
            t.ui.hits
                .keys()
                .filter(|k| k.starts_with("cable-row:"))
                .cloned()
                .collect();
        rows.sort();
        (rows, texts)
    };
    let (rows, texts) = listed(&p);
    assert_eq!(rows, ["cable-row:4", "cable-row:5"]);
    assert!(text_of(&texts, "CABLES 2"), "{texts:?}");
    let (rows, texts) = listed(&piece(3));
    assert!(rows.is_empty(), "{rows:?}");
    assert!(
        texts.iter().any(|t| t.starts_with("No cables yet")),
        "{texts:?}"
    );
}

#[test]
fn a_kit_is_one_entry_in_the_composites_window() {
    let mut p = played();
    // A loose slot.
    add(&mut p, 4, SLOT_KIND, 1600.0);
    let mut t = H::new(&p);
    t.ui.composites.panel = true;
    t.frame();
    t.frame();
    assert!(t.has(&format!("composite:select:{KIT}")));
    assert!(t.has("composite:select:4"));
    for slot in 1..=3 {
        assert!(!t.has(&format!("composite:select:{slot}")), "slot {slot}");
    }
}

#[test]
fn a_composite_takes_a_kit_with_its_slots() {
    test_sounds();
    let mut editor = PatchEditor::seed_from(&played());
    let before = editor.state().clone();
    let kit_only = || BTreeSet::from([KIT]);
    let id =
        kabl_ui::composites::encapsulate(&mut editor, kit_only(), BTreeSet::new(), "Kit").unwrap();
    let c = &editor.state().composites[&id];
    assert_eq!(c.members, BTreeSet::from([KIT, 1, 2, 3]));
    let targets: Vec<&PortRef> = c.ports.values().map(|p| &p.target).collect();
    assert_eq!(targets, [&jack(KIT, "out")]);
    // Where the kit's card was, not where a slot's own card would be.
    assert_eq!(c.pos, before.modules[&KIT].pos);
    assert!(editor.undo());
    assert_eq!(*editor.state(), before);

    let mut p = played();
    nest(&mut p, &[2]);
    let mut editor = PatchEditor::seed_from(&p);
    let refused = kabl_ui::composites::encapsulate(&mut editor, kit_only(), BTreeSet::new(), "Kit")
        .unwrap_err();
    assert!(refused.contains("owned leaf"), "{refused}");
}

#[test]
fn explain_leaves_out_kit_membership() {
    let kit = explained(&played(), KIT);
    assert!(text_of(&kit, "Outputs"), "{kit:?}");
    assert!(!text_of(&kit, "Inputs"), "{kit:?}");
    assert!(!kit.iter().any(|t| t.starts_with("slots")), "{kit:?}");

    let slot = explained(&played(), 2);
    assert!(text_of(&slot, "kind “kit.slot”"), "{slot:?}");
    assert!(!text_of(&slot, "Outputs"), "{slot:?}");

    let mut p = played();
    connect(&mut p, jack(2, "out"), jack(OUT, "in"));
    let tapped = explained(&p, 2);
    let outs: Vec<&String> = tapped.iter().filter(|t| t.starts_with("out →")).collect();
    assert_eq!(outs.len(), 1, "{tapped:?}");
    assert!(!outs[0].contains("Kit"), "{outs:?}");
}

#[test]
fn an_uncabled_kit_is_not_an_open_gate() {
    test_sounds();
    let mut p = piece(3);
    add(&mut p, 201, "vca", 800.0);
    add(&mut p, 202, "env.adsr", 1000.0);
    add(&mut p, OUT, "out", 1200.0);
    connect(&mut p, jack(KIT, "out"), jack(201, "in"));
    connect(&mut p, jack(202, "out"), jack(201, "cv"));
    connect(&mut p, jack(201, "out"), jack(OUT, "in"));
    let clocks = std::collections::HashMap::new();
    let cx = kabl_ui::inspect::Context {
        clock_running: &clocks,
        output_level: Some(0.0),
        tap: None,
        midi_input: None,
        sample_rate: 48000.0,
        output: None,
    };
    for focus in [None, Some(KIT), Some(2)] {
        let d = kabl_ui::inspect::diagnose(&p, focus, &cx);
        let lines = d.facts.into_iter().chain(d.measured).chain(d.possible);
        let open: Vec<String> = lines.filter(|l| l.contains("No cable into")).collect();
        assert_eq!(open.len(), 1, "{focus:?}: {open:?}");
        assert!(!open[0].contains("Kit"), "{open:?}");
        assert!(!open[0].contains("Kick"), "{open:?}");
        assert!(open[0].contains("gate"), "{open:?}");
    }
}

#[test]
fn a_silent_drum_is_an_open_gate() {
    test_sounds();
    const CLOCK: u64 = 300;
    // Slot 1 is "Kick", slot 2 "Snare", both through a VCA to the output; 4 is in no kit.
    let mut base = piece(2);
    refer(&mut base, 2, "kick", "Snare");
    add(&mut base, 4, SLOT_KIND, 600.0);
    add(&mut base, 201, "vca", 800.0);
    add(&mut base, OUT, "out", 1200.0);
    add(&mut base, CLOCK, "clock", 1600.0);
    connect(&mut base, jack(KIT, "out"), jack(201, "in"));
    connect(&mut base, jack(201, "out"), jack(OUT, "in"));
    let clocks = std::collections::HashMap::new();
    let cx = kabl_ui::inspect::Context {
        clock_running: &clocks,
        output_level: Some(0.0),
        tap: None,
        midi_input: None,
        sample_rate: 48000.0,
        output: None,
    };
    let cases: [(&[(u64, &str)], &str); 7] = [
        (&[], ""),
        (&[(1, "gate")], "No cable into: Snare gate."),
        (&[(1, "open")], "No cable into: Snare gate."),
        (&[(KIT, "velocity")], "No cable into: Kit gate."),
        (&[(KIT, "pitch")], "No cable into: Kit gate."),
        (&[(KIT, "gate")], ""),
        (&[(KIT, "gate"), (1, "gate")], ""),
    ];
    for (cabled, expected) in cases {
        let mut p = base.clone();
        for &(id, port) in cabled {
            connect(&mut p, jack(CLOCK, "gate"), jack(id, port));
        }
        for focus in [None, Some(KIT), Some(2), Some(4)] {
            let facts = kabl_ui::inspect::diagnose(&p, focus, &cx).facts;
            let open = facts.iter().filter(|l| l.contains("gate."));
            let open: Vec<&str> = open.map(String::as_str).collect();
            // The loose slot is on no path to the kit.
            let expected = if focus == Some(4) { "" } else { expected };
            assert_eq!(open.concat(), expected, "{cabled:?} {focus:?}");
        }
    }
}

#[test]
fn a_composite_nests_the_one_that_holds_the_slots() {
    use kabl_ui::composites::encapsulate;
    test_sounds();
    // The inner composite holds some or all slots, one level down or two.
    for (held, deep) in [
        (vec![1], false),
        (vec![1, 2, 3], false),
        (vec![1, 2, 3], true),
    ] {
        let mut editor = PatchEditor::seed_from(&played());
        let slots = held.iter().copied().collect();
        let mut child = encapsulate(&mut editor, slots, BTreeSet::new(), "Drums").unwrap();
        if deep {
            let inner = BTreeSet::from([child]);
            child = encapsulate(&mut editor, BTreeSet::new(), inner, "Around").unwrap();
        }
        let id = encapsulate(
            &mut editor,
            BTreeSet::from([KIT]),
            BTreeSet::from([child]),
            "Kit",
        )
        .unwrap();
        let state = editor.state();
        assert_eq!(state.composites[&child].parent, Some(id));
        let all = kabl_core::composite::leaves(state, id);
        assert_eq!(all, BTreeSet::from([KIT, 1, 2, 3]), "{held:?} {deep}");
        let own = &state.composites[&id].members;
        assert!(held.iter().all(|s| !own.contains(s)), "{own:?}");
    }
}

#[test]
fn a_slot_whose_kit_is_grouped_is_offered() {
    let mut p = played();
    nest(&mut p, &[KIT]);
    let mut t = H::new(&p);
    t.ui.composites.panel = true;
    t.frame();
    t.frame();
    for slot in 1..=3 {
        assert!(t.has(&format!("composite:select:{slot}")), "slot {slot}");
    }
}

#[test]
fn a_ticked_slot_put_into_a_kit_is_no_longer_ticked() {
    let mut p = played();
    add(&mut p, 4, SLOT_KIND, 1600.0);
    let mut t = H::new(&p);
    t.ui.composites.panel = true;
    t.frame();
    t.frame();
    let tick = t.hit("composite:select:4").center();
    t.click(tick, PointerButton::Primary);
    assert_eq!(t.ui.composites.members, BTreeSet::from([4]));
    t.editor.connect(jack(4, "out"), jack(KIT, "slots"));
    t.frame();
    assert!(t.ui.composites.members.is_empty());
}

/// Two more Sounds in [`test_sounds`]' library: `keyed`, which the keys play, and `beat`, a kit
/// preset that cables its own gate.
fn rival_sounds() {
    test_sounds();
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kit-card-user");
        let mut keyed = PatchState::new();
        add(&mut keyed, 1, "midi.in", 0.0);
        add(&mut keyed, 2, "osc.va", 0.0);
        add(&mut keyed, 3, "out", 0.0);
        connect(&mut keyed, jack(1, "pitch"), jack(2, "pitch"));
        connect(&mut keyed, jack(2, "out"), jack(3, "in"));
        let mut beat = piece(1);
        add(&mut beat, 2, "clock", 0.0);
        add(&mut beat, OUT, "out", 0.0);
        connect(&mut beat, jack(2, "gate"), jack(KIT, "gate"));
        connect(&mut beat, jack(KIT, "out"), jack(OUT, "in"));
        for (name, p) in [("keyed", keyed), ("beat", beat)] {
            let log = PatchEditor::seed_from(&p);
            let path = root.join("sounds").join(format!("{name}.kabl"));
            kabl_core::format::save_kabl(&path, log.log()).unwrap();
        }
    });
}

/// The kit `KIT` (slot 1) or a Sound part on `part` in its place, and after it in the rack one
/// kit per further id of `others`, each with the slot `id + 10`, all into a mixer at the output.
fn keyboard_rivals(part: Option<&str>, others: &[u64]) -> PatchState {
    rival_sounds();
    let mut p = match part {
        Some(sound) => {
            let mut p = PatchState::new();
            add(&mut p, KIT, SOUND_KIND, RACK_X);
            refer(&mut p, KIT, sound, sound);
            p
        }
        None => piece(1),
    };
    add(&mut p, 201, "mixer", 4000.0);
    add(&mut p, OUT, "out", 4400.0);
    connect(&mut p, jack(KIT, "out"), jack(201, "in1"));
    connect(&mut p, jack(201, "out"), jack(OUT, "in"));
    for (i, &id) in others.iter().enumerate() {
        add(&mut p, id, KIT_KIND, 1000.0 * (i + 1) as f32);
        add(&mut p, id + 10, SLOT_KIND, 3000.0);
        refer(&mut p, id + 10, "kick", "Kick");
        connect(&mut p, jack(id + 10, "out"), jack(id, "slots"));
        let channel = format!("in{}", i + 2);
        connect(&mut p, jack(id, "out"), jack(201, &channel));
    }
    p
}

/// The lines of the diagnosis about who has the keyboard, with `keys` having it.
fn keyboard_lines(p: &PatchState, focus: Option<u64>, keys: Option<u64>) -> Vec<String> {
    let clocks = std::collections::HashMap::new();
    let cx = kabl_ui::inspect::Context {
        clock_running: &clocks,
        output_level: None,
        tap: None,
        midi_input: None,
        sample_rate: 48000.0,
        output: None,
    };
    let d = kabl_ui::inspect::diagnose_keyed(p, focus, &cx, keys);
    let lines = d.facts.into_iter().chain(d.measured).chain(d.possible);
    lines.filter(|l| l.contains("The keyboard")).collect()
}

fn title_of(p: &PatchState, id: u64) -> String {
    names::names_of(p, p.modules.keys().copied())
        .remove(&id)
        .unwrap()
}

#[test]
fn why_no_sound_names_the_part_or_kit_that_has_the_keyboard() {
    for part in [None, Some("keyed")] {
        let p = keyboard_rivals(part, &[101]);
        let line = format!(
            "The keyboard plays {}. Select {} to play it instead.",
            title_of(&p, KIT),
            title_of(&p, 101)
        );
        // A slot of the silent kit, and no selection.
        for focus in [Some(111), None] {
            assert_eq!(
                keyboard_lines(&p, focus, Some(KIT)),
                [line.as_str()],
                "part: {part:?}, focus: {focus:?}"
            );
        }
    }
}

#[test]
fn several_silent_kits_share_one_line() {
    let p = keyboard_rivals(None, &[101, 102]);
    let line = format!(
        "The keyboard plays {}. Select {} or {} to play it instead.",
        title_of(&p, KIT),
        title_of(&p, 101),
        title_of(&p, 102)
    );
    assert_eq!(keyboard_lines(&p, None, Some(KIT)), [line]);
}

#[test]
fn no_keyboard_line_without_a_silent_kit_to_select() {
    let none: [String; 0] = [];
    let mut p = keyboard_rivals(None, &[101]);
    // The examined kit has the keys.
    for focus in [101, 111] {
        assert_eq!(keyboard_lines(&p, Some(focus), Some(101)), none, "{focus}");
    }
    // Nobody has them.
    assert_eq!(keyboard_lines(&p, Some(111), None), none);
    // A cable takes the examined kit off the keyboard.
    add(&mut p, 300, "clock", 5000.0);
    connect(&mut p, jack(300, "gate"), jack(101, "pitch"));
    assert_eq!(keyboard_lines(&p, Some(111), Some(KIT)), none);
}

#[test]
fn the_why_panel_reads_the_keyboard() {
    let p = keyboard_rivals(None, &[101]);
    let mut t = H::new(&p);
    t.ui.drawer_open = true;
    t.ui.inspect.open = true;
    t.ui.inspect.why = true;
    t.ui.selected_module = Some(111);
    t.ui.keys_part = Some(KIT);
    t.frame();
    let painted: String = t.painted().into_iter().map(|t| t.0).collect();
    assert!(painted.contains("The keyboard plays"), "{painted}");
}

#[test]
fn a_part_is_offered_and_owns_the_keys_only_when_a_key_reaches_it() {
    let none: [String; 0] = [];
    // `tone` plays itself; `beat` is a kit preset.
    for (sound, reached) in [("keyed", true), ("tone", false), ("beat", false)] {
        let p = keyboard_rivals(Some(sound), &[101]);
        let line = |owner, offered| {
            format!(
                "The keyboard plays {}. Select {} to play it instead.",
                title_of(&p, owner),
                title_of(&p, offered)
            )
        };
        let offered = keyboard_lines(&p, None, Some(101));
        let owner = keyboard_lines(&p, Some(111), Some(KIT));
        if reached {
            assert_eq!(offered, [line(101, KIT)], "{sound}");
            assert_eq!(owner, [line(KIT, 101)], "{sound}");
        } else {
            assert_eq!(offered, none, "{sound}");
            assert_eq!(owner, none, "{sound}");
        }
    }
}
