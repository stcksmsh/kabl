//! User-facing text names modules as the rack shows them, never by `#id`: one module of a
//! kind reads `VCA`, several in one list read `VCA (1)`, `VCA (2)` in rack order.
use std::collections::HashMap;

use egui::{vec2, Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::{Exposure, PortRef, Vec2};
use kabl_modules::builtins::DelayLock;
use kabl_ui::{composites, inspect, lessons, names, PatchEditor, UiState};

fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

/// Lesson 3's patch with the VCA → Output cable pulled, as "Break the chain" asks.
fn lesson_three_broken() -> PatchEditor {
    let mut e = lessons::patches::filter_movement();
    let s = e.state();
    let out = s
        .modules
        .iter()
        .find(|(_, m)| m.kind == "out")
        .map(|(&id, _)| id)
        .unwrap();
    let cable = s
        .cables
        .iter()
        .find(|(_, c)| matches!(&c.to, PortRef::Module { id, port } if *id == out && port == "in"))
        .map(|(&id, _)| id)
        .unwrap();
    e.disconnect(cable);
    e
}

fn diagnosis_lines(e: &PatchEditor, focus: Option<u64>) -> Vec<String> {
    let clocks = HashMap::new();
    let cx = inspect::Context {
        clock_running: &clocks,
        output_level: Some(0.0),
        tap: None,
        midi_input: None,
        sample_rate: 48000.0,
        output: None,
    };
    let d = inspect::diagnose(e.state(), focus, &cx);
    d.facts
        .into_iter()
        .chain(d.measured)
        .chain(d.possible)
        .collect()
}

#[test]
fn why_no_sound_on_lesson_three_names_modules_without_ids() {
    let e = lesson_three_broken();
    let osc = e
        .state()
        .modules
        .iter()
        .find(|(_, m)| m.kind == "osc.va")
        .map(|(&id, _)| id);
    for focus in [None, osc] {
        let lines = diagnosis_lines(&e, focus);
        assert!(!lines.is_empty());
        for l in &lines {
            assert!(!l.contains('#'), "id in Why no sound?: {l}");
        }
        assert!(
            lines.iter().any(|l| l == "Nothing is plugged into Output."),
            "{lines:?}"
        );
    }
}

#[test]
fn why_no_sound_numbers_two_outputs_in_rack_order() {
    let mut e = lesson_three_broken();
    // Left of the lesson's Output in the same row: first in rack order.
    e.add_module(
        "out",
        Vec2 {
            x: -400.0,
            y: 760.0,
        },
    );
    let lines = diagnosis_lines(&e, None);
    let two = lines
        .iter()
        .find(|l| l.starts_with("2 Output modules"))
        .unwrap_or_else(|| panic!("{lines:?}"));
    assert_eq!(
        two,
        "2 Output modules: the engine plays only Output (2) (the last in its processing order); \
         Output (1) is not heard."
    );
}

/// Every string the composites window paints for `e`.
fn composites_window(e: &mut PatchEditor) -> Vec<String> {
    composites_window_opened(e, &[])
}

/// The centre of the painted text `label`.
fn text_at(shape: &egui::Shape, label: &str) -> Option<Pos2> {
    match shape {
        egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.0),
        egui::Shape::Vec(v) => v.iter().find_map(|s| text_at(s, label)),
        _ => None,
    }
}

/// [`composites_window`] after a click on each heading of `open`, in order.
fn composites_window_opened(e: &mut PatchEditor, open: &[&str]) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut view = UiState::default();
    let mut out = Vec::new();
    let mut events = Vec::new().into_iter();
    // A click is one event per frame, then the frames its section needs to unfold.
    for i in 0..3 + 30 * open.len() {
        ctx.begin_pass(RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
            time: Some(i as f64 / 60.0),
            events: events.next().into_iter().collect(),
            ..Default::default()
        });
        composites::panel(e, &mut view, &ctx);
        // The first pass ties the window's state to this editor and closes it.
        view.composites.panel = true;
        out.clear();
        let shapes = ctx.end_pass().shapes;
        for s in &shapes {
            texts(&s.shape, &mut out);
        }
        if i % 30 == 10 {
            if let Some(label) = open.get(i / 30) {
                let pos = shapes
                    .iter()
                    .find_map(|s| text_at(&s.shape, label))
                    .unwrap_or_else(|| panic!("{label} not in {out:?}"));
                let button = |pressed| Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                };
                events = vec![Event::PointerMoved(pos), button(true), button(false)].into_iter();
            }
        }
    }
    out
}

#[test]
fn encapsulate_checkboxes_number_two_oscillators_in_rack_order() {
    let mut e = PatchEditor::new();
    let right = e.add_module("osc.va", Vec2 { x: 600.0, y: 0.0 });
    let left = e.add_module("osc.va", Vec2 { x: 0.0, y: 0.0 });
    e.add_module("vca", Vec2 { x: 0.0, y: 400.0 });
    assert!(right < left, "ids run against rack order");
    let shown = composites_window(&mut e);
    for t in &shown {
        assert!(!t.contains('#'), "id in the composites window: {t}");
    }
    let pos = |label: &str| {
        shown
            .iter()
            .position(|t| t == label)
            .unwrap_or_else(|| panic!("{label} not in {shown:?}"))
    };
    // Listed and numbered in rack order, whatever the ids.
    assert!(pos("VA Oscillator (1)") < pos("VA Oscillator (2)"));
    assert!(pos("VA Oscillator (2)") < pos("VCA"));
}

#[test]
fn automatic_exposure_labels_read_by_rack_name() {
    let mut e = lessons::patches::filter_movement();
    let members = e
        .state()
        .modules
        .iter()
        .filter(|(_, m)| m.kind != "out" && m.kind != "midi.in")
        .map(|(&id, _)| id)
        .collect();
    let id = composites::encapsulate(&mut e, members, Default::default(), "Voice").unwrap();
    let s = e.state();
    let ports: Vec<_> = s.composites[&id].ports.values().collect();
    assert!(!ports.is_empty());
    let mut shown = Vec::new();
    for x in ports {
        // The stored label stays the automatic one; only the shown text changes.
        assert_eq!(x.label, composites::binding_label(&x.target));
        let label = names::exposure_label(s, x);
        assert!(!label.contains('#'), "{label}");
        shown.push(label);
    }
    assert!(shown.iter().any(|l| l == "Out · VCA"), "{shown:?}");
    let mut custom = s.composites[&id].ports.values().next().unwrap().clone();
    custom.label = "Voice out".into();
    assert_eq!(names::exposure_label(s, &custom), "Voice out");
}

#[test]
fn automatic_labels_and_hovers_name_targets_as_the_rack_does() {
    let mut e = PatchEditor::new();
    let svf = e.add_module("filter.svf", Vec2::default());
    let seq = e.add_module("seq", Vec2 { x: 600.0, y: 0.0 });
    let s = e.state();
    let rack = names::rack_names(s);
    let auto = |target: PortRef| Exposure {
        label: composites::binding_label(&target),
        target,
        also: Vec::new(),
        mapping: None,
    };
    let cutoff = PortRef::Param {
        id: svf,
        param: "cutoff_hz".into(),
    };
    let mut x = auto(cutoff.clone());
    assert_eq!(x.label, format!("cutoff_hz · #{svf}"), "as stored");
    assert_eq!(names::exposure_label(s, &x), "Cutoff · SVF Filter");
    assert_eq!(
        names::target_text(s, &rack, &cutoff),
        "Cutoff on SVF Filter"
    );
    x.label = "cutoff_hz".into();
    assert_eq!(names::exposure_label(s, &x), "cutoff_hz", "as written");
    // What the registry does not know keeps its key.
    let gone = PortRef::Module {
        id: svf,
        port: "old_port".into(),
    };
    assert_eq!(
        names::exposure_label(s, &auto(gone)),
        "old_port · SVF Filter"
    );
    // The design page's "Add target" menu: the same step of another bank reads differently.
    let info = kabl_modules::registry::info_for("seq").unwrap();
    let mut shown = std::collections::BTreeSet::new();
    for p in info.params {
        let t = PortRef::Param {
            id: seq,
            param: p.name.into(),
        };
        let text = names::target_text(s, &rack, &t);
        assert!(shown.insert(text.clone()), "{text} twice");
    }
}

#[test]
fn the_composites_window_offers_targets_by_their_rack_words() {
    let mut e = PatchEditor::new();
    let svf = e.add_module("filter.svf", Vec2::default());
    composites::encapsulate(&mut e, [svf].into(), Default::default(), "Voice").unwrap();
    let shown = composites_window_opened(&mut e, &["Voice · instance", "SVF Filter"]);
    for want in [
        "Control: Cutoff",
        "Port: Cutoff CV",
        "Modulation input: Cutoff",
    ] {
        assert!(shown.iter().any(|t| t == want), "{want} not in {shown:?}");
    }
    for t in &shown {
        assert!(!t.contains("cutoff_"), "{t}");
    }
}

#[test]
fn the_delay_says_no_clock_and_nothing_before_a_status_arrives() {
    let mut e = PatchEditor::new();
    let id = e.add_module("delay", Vec2::default());
    let mut rack = |status: Option<(DelayLock, f32)>| {
        let ctx = egui::Context::default();
        let mut view = UiState::default();
        view.browser_open = false;
        view.delay_status.extend(status.map(|s| (id, s)));
        let size = vec2(1440.0, 900.0);
        let mut out = Vec::new();
        for i in 0..3 {
            ctx.begin_pass(RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(f64::from(i) / 60.0),
                ..Default::default()
            });
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::new("root"),
                egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
            );
            kabl_ui::show(&mut e, &mut view, &mut root);
            out.clear();
            for s in ctx.end_pass().shapes {
                texts(&s.shape, &mut out);
            }
        }
        assert!(!out.iter().any(|t| t.contains("unlocked")), "{out:?}");
        out
    };
    let free = rack(Some((DelayLock::Unlocked, 420.0)));
    assert!(free.iter().any(|t| t == "no clock · 420 ms"), "{free:?}");
    let silent = rack(None);
    assert!(silent.iter().any(|t| t == "..."), "{silent:?}");
    assert!(!silent.iter().any(|t| t.contains("no clock")), "{silent:?}");
}
