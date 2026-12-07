//! User-facing text names modules as the rack shows them, never by `#id`: one module of a
//! kind reads `VCA`, several in one list read `VCA (1)`, `VCA (2)` in rack order.
use std::collections::HashMap;

use egui::{vec2, Pos2, RawInput, Rect};
use kabl_core::{PortRef, Vec2};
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
    let first = e.add_module(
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
    assert!(!two.contains('#'), "{two}");
    let played = if two.contains("plays only Output (1)") {
        "Output (2)"
    } else {
        "Output (1)"
    };
    assert!(two.contains(&format!("{played} is not heard")), "{two}");
    assert!(e.state().modules.contains_key(&first));
}

/// Every string the composites window paints for `e`.
fn composites_window(e: &mut PatchEditor) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut view = UiState::default();
    let mut out = Vec::new();
    for i in 0..3 {
        ctx.begin_pass(RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
            time: Some(f64::from(i) / 60.0),
            ..Default::default()
        });
        composites::panel(e, &mut view, &ctx);
        // The first pass ties the window's state to this editor and closes it.
        view.composites.panel = true;
        out.clear();
        for s in ctx.end_pass().shapes {
            texts(&s.shape, &mut out);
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
    // Listed by id, named by rack order: the right one (lower id) is the second.
    assert!(pos("VA Oscillator (2)") < pos("VA Oscillator (1)"));
    pos("VCA");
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
    assert!(shown.iter().any(|l| l == "out · VCA"), "{shown:?}");
    let mut custom = s.composites[&id].ports.values().next().unwrap().clone();
    custom.label = "Voice out".into();
    assert_eq!(names::exposure_label(s, &custom), "Voice out");
}
