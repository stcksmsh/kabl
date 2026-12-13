//! A closed composite's face names each port and control once: no "IN In" / "OUT Out", and no
//! control name drawn both by the face label and by the knob.

use std::collections::BTreeSet;

use kabl_core::panel::{Kind, Panel, Placement};
use kabl_core::{CompositeId, PortRef};
use kabl_ui::{composites, show, PatchEditor, UiState};

fn placement(kind: Kind, x: f32, y: f32, width: f32, height: f32) -> Placement {
    Placement {
        kind,
        x,
        y,
        width,
        height,
        source: None,
        label: None,
        icons: Vec::new(),
    }
}

fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

/// Every string the closed composite's face paints, after relabelling its exposures with
/// `ports` (in key order) and `controls`.
fn face_texts(ports: &[&str], controls: &[&str]) -> Vec<String> {
    let (e, _) = voice(ports, controls, true);
    Run::new(e).frames(3)
}

/// The default patch with its voice in a composite, its exposures relabelled with `ports` (in
/// key order) and `controls`, and with an authored face when `authored`.
fn voice(ports: &[&str], controls: &[&str], authored: bool) -> (PatchEditor, CompositeId) {
    let mut e = PatchEditor::seed_from(&kabl_standalone::default_patch());
    let members = e
        .state()
        .modules
        .iter()
        .filter(|(_, m)| m.kind != "out" && m.kind != "midi.in")
        .map(|(&id, _)| id)
        .collect();
    let id = composites::encapsulate(&mut e, members, BTreeSet::new(), "Voice").unwrap();
    for param in ["cutoff_hz", "resonance"] {
        composites::add_exposure(
            &mut e,
            id,
            PortRef::Param {
                id: 3,
                param: param.into(),
            },
            true,
        )
        .unwrap();
    }
    let mut c = e.state().composites[&id].clone();
    for (x, label) in c.ports.values_mut().zip(ports) {
        x.label = label.to_string();
    }
    let added: Vec<_> = c
        .controls
        .values_mut()
        .filter(|x| matches!(&x.target, PortRef::Param { id: 3, param } if param == "cutoff_hz" || param == "resonance"))
        .collect();
    for (x, label) in added.into_iter().zip(controls) {
        x.label = label.to_string();
    }
    let mut panel = Panel {
        width: 480.0,
        ..Panel::default()
    };
    for (i, &key) in c.ports.keys().enumerate() {
        let x = 10.0 + 80.0 * i as f32;
        panel
            .placements
            .insert(key, placement(Kind::Jack, x, 220.0, 60.0, 60.0));
    }
    for (i, &key) in c.controls.keys().enumerate() {
        let x = 10.0 + 100.0 * i as f32;
        panel
            .placements
            .insert(key, placement(Kind::Knob, x, 70.0, 90.0, 120.0));
    }
    if authored {
        c.panel = Some(Box::new(panel));
    }
    composites::set(&mut e, id, c).unwrap();
    (e, id)
}

/// The whole UI drawn over one editor, frame by frame.
struct Run {
    e: PatchEditor,
    view: UiState,
    ctx: egui::Context,
    time: f64,
}

impl Run {
    fn new(e: PatchEditor) -> Self {
        Run {
            e,
            view: UiState::default(),
            ctx: egui::Context::default(),
            time: 0.0,
        }
    }

    /// Draws `n` frames and returns every string the last one paints.
    fn frames(&mut self, n: usize) -> Vec<String> {
        (0..n).fold(Vec::new(), |_, _| self.frame(Vec::new()))
    }

    /// Draws one frame with `events` and returns every string it paints.
    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<String> {
        let size = egui::vec2(1440.0, 900.0);
        self.ctx.begin_pass(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            time: Some(self.time),
            events,
            ..Default::default()
        });
        self.time += 0.02;
        let mut root = egui::Ui::new(
            self.ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        );
        show(&mut self.e, &mut self.view, &mut root);
        let mut out = Vec::new();
        for s in self.ctx.end_pass().shapes {
            texts(&s.shape, &mut out);
        }
        out
    }

    /// Presses and releases the primary button on the widget recorded as `key`.
    fn click(&mut self, key: &str) {
        let at = self.view.hits[key].center();
        for pressed in [true, false] {
            self.frame(vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
    }
}

fn count(t: &[String], s: &str) -> usize {
    t.iter().filter(|x| x.as_str() == s).count()
}

#[test]
fn port_labels_do_not_repeat_the_direction() {
    let ports: Vec<String> = {
        let t = face_texts(&["In", "Out", "Out"], &["Tone", "Edge"]);
        t.into_iter().collect()
    };
    for bad in ["IN In", "OUT Out"] {
        assert!(!ports.iter().any(|x| x == bad), "{bad} painted: {ports:?}");
    }
    assert!(ports.iter().any(|x| x == "In"), "{ports:?}");
}

#[test]
fn direction_words_in_labels_are_not_repeated() {
    let t = face_texts(&["Input", "in L", "Out R"], &["Tone", "Edge"]);
    for bad in ["IN Input", "IN in L", "OUT Out R"] {
        assert!(!t.iter().any(|x| x == bad), "{bad} painted: {t:?}");
    }
    let t = face_texts(&["Audio", "Audio", "Audio"], &["Tone", "Edge"]);
    assert!(t.iter().any(|x| x == "IN Audio") || t.iter().any(|x| x == "OUT Audio"));
}

#[test]
fn empty_port_label_is_the_bare_cue() {
    // The model rejects an empty label; a blank one is the nearest thing a file can carry.
    let t = face_texts(&[" ", "  ", "   "], &["Tone", "Edge"]);
    assert!(count(&t, "IN") >= 1 && count(&t, "OUT") >= 1, "{t:?}");
}

#[test]
fn each_control_is_named_once_by_its_exposure_label() {
    let t = face_texts(&["In", "Out", "Out"], &["Tone", "Edge"]);
    assert_eq!(count(&t, "Tone"), 1, "{t:?}");
    assert_eq!(count(&t, "Edge"), 1, "{t:?}");
    // The knob's own name would be a second label for the same control.
    for own in ["Cutoff", "Reso", "Resonance"] {
        assert_eq!(count(&t, own), 0, "{own} painted next to its label: {t:?}");
    }
}

#[test]
fn blank_control_label_falls_back_to_the_param_name_once() {
    let t = face_texts(&["In", "Out", "Out"], &[" ", "Edge"]);
    assert_eq!(count(&t, "Cutoff"), 1, "{t:?}");
}

/// Asserts each of `want` is painted once and none of `not` is. The default face's ports are
/// two inputs then one output, in key order.
fn painted(t: &[String], want: &[&str], not: &[&str]) {
    for w in want {
        assert_eq!(count(t, w), 1, "{w} not painted once: {t:?}");
    }
    for n in not {
        assert_eq!(count(t, n), 0, "{n} painted: {t:?}");
    }
}

#[test]
fn direction_word_at_the_end_of_a_label_stands_alone() {
    let t = face_texts(&["Dry In", "Extra In", "Main Out"], &["Tone", "Edge"]);
    painted(
        &t,
        &["Dry In", "Extra In", "Main Out"],
        &["IN Dry In", "IN Extra In", "OUT Main Out"],
    );
    let t = face_texts(
        &["Sidechain input", "Left IN", "Send output"],
        &["Tone", "Edge"],
    );
    painted(
        &t,
        &["Sidechain input", "Left IN", "Send output"],
        &["IN Sidechain input", "IN Left IN", "OUT Send output"],
    );
}

#[test]
fn direction_word_at_the_start_of_a_label_still_stands_alone() {
    let t = face_texts(&["In R", "Input", "Out L"], &["Tone", "Edge"]);
    painted(
        &t,
        &["In R", "Input", "Out L"],
        &["IN In R", "IN Input", "OUT Out L"],
    );
}

#[test]
fn words_that_only_contain_a_direction_word_keep_the_cue() {
    let t = face_texts(&["Pinch", "Drain", "Hats/Bus"], &["Tone", "Edge"]);
    painted(
        &t,
        &["IN Pinch", "IN Drain", "OUT Hats/Bus"],
        &["Pinch", "Drain", "Hats/Bus"],
    );
    let t = face_texts(&["Pitch", "Gain Out", "In Bus"], &["Tone", "Edge"]);
    // The MIDI module's own jack paints a bare "Pitch" too, so only the face's text is checked.
    painted(
        &t,
        &["IN Pitch", "IN Gain Out", "OUT In Bus"],
        &["Gain Out", "In Bus"],
    );
    let t = face_texts(&["Main", "Main", "Shout"], &["Tone", "Edge"]);
    painted(&t, &["OUT Shout"], &["Shout"]);
}

#[test]
fn blank_port_labels_are_exactly_the_bare_cue() {
    let t = face_texts(&[" ", "\t", "  "], &["Tone", "Edge"]);
    painted(&t, &["OUT"], &["IN ", "OUT "]);
    assert_eq!(count(&t, "IN"), 2, "{t:?}");
}

/// The open card, the "More controls" fallback and the subpatch boundary list ports by the same
/// rule as the face, each with its own separator.
#[test]
fn port_lists_drop_the_cue_by_the_face_rule() {
    let labels = ["Dry In", "Pitch", "Main Out"];
    let doubled = ["IN Dry In", "OUT Main Out", "IN · Dry In", "OUT · Main Out"];
    let (e, id) = voice(&labels, &["Tone", "Edge"], false);
    let mut run = Run::new(e);
    let card = run.frames(3);
    painted(&card, &["Dry In", "IN Pitch", "Main Out"], &doubled);

    run.click(&format!("composite:{id}:open"));
    let boundary = run.frames(2);
    painted(&boundary, &["IN Pitch"], &doubled);

    let (e, id) = voice(&labels, &["Tone", "Edge"], true);
    let mut run = Run::new(e);
    run.frames(3);
    run.click(&format!("composite:{id}:fallback"));
    let fallback = run.frames(2);
    painted(&fallback, &["IN · Pitch"], &doubled);
}

/// A group with no authored face and `n` exposed ports.
fn crowded(n: u64) -> (PatchEditor, CompositeId) {
    let (mut e, id) = voice(&["In", "Out", "Out"], &["Tone", "Edge"], false);
    let mut c = e.state().composites[&id].clone();
    let proto = c.ports.values().next().unwrap().clone();
    for _ in 0..n {
        c.ports.insert(c.next_interface, proto.clone());
        c.next_interface += 1;
    }
    composites::set(&mut e, id, c).unwrap();
    (e, id)
}

/// Recorded hit rects of the face's own widgets, other than the card body.
fn face_hits(run: &Run, id: CompositeId) -> Vec<(String, egui::Rect)> {
    let prefix = format!("composite:{id}:");
    let body = format!("composite:{id}:body");
    run.view
        .hits
        .iter()
        .filter(|(k, _)| k.starts_with(&prefix) && **k != body)
        .map(|(k, r)| (k.clone(), *r))
        .collect()
}

#[test]
fn default_face_with_many_ports_stays_inside_the_card() {
    let (e, id) = crowded(20);
    let mut run = Run::new(e);
    run.frames(3);
    let card = run.view.hits[&format!("composite:{id}:body")];
    let hits = face_hits(&run, id);
    assert!(
        hits.iter().any(|(k, _)| k.contains(":port:")),
        "no port drawn: {hits:?}"
    );
    for (k, r) in hits {
        assert!(card.contains_rect(r), "{k} {r:?} outside card {card:?}");
    }
}

#[test]
fn scrolling_the_default_face_reaches_the_last_port() {
    let (e, id) = crowded(20);
    let mut run = Run::new(e);
    run.frames(3);
    let card = run.view.hits[&format!("composite:{id}:body")];
    let last = *run.e.state().composites[&id].ports.keys().last().unwrap();
    let last = format!("composite:{id}:port:{last}");
    assert!(
        !run.view.hits.contains_key(&last),
        "last port visible unscrolled"
    );
    let first = *run.e.state().composites[&id].ports.keys().next().unwrap();
    let at = run.view.hits[&format!("composite:{id}:port:{first}")].center();
    for _ in 0..40 {
        run.frame(vec![
            egui::Event::PointerMoved(at),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -200.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
    }
    run.frames(2);
    let r = run.view.hits[&last];
    assert!(card.contains_rect(r), "{r:?} outside card {card:?}");
}
