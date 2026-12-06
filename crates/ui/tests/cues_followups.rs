//! Cancel-all clears the cues still waiting for their boundary, and the Capture tooltip says
//! what Capture stores in a flat preset, a grouped preset's Sections and a part group.

use kabl_core::{ModuleId, Vec2};
use kabl_engine::patch_engine::Command;
use kabl_ui::{cues, PatchEditor, UiState};

/// A clock, a sequencer, a macro and a cues module whose cue 1 (group 1) sets only the macro
/// and cue 2 (group 2) sets only the macro's second output.
fn rig() -> (PatchEditor, ModuleId, ModuleId) {
    let mut editor = PatchEditor::new();
    let at = Vec2 { x: 0.0, y: 0.0 };
    let clock = editor.add_module("clock", at);
    let seq = editor.add_module("seq", at);
    let mac = editor.add_module("macro", at);
    let id = editor.add_module("cues", at);
    assert_eq!(cues::add_group(&mut editor, id), Some(1));
    assert_eq!(cues::add_group(&mut editor, id), Some(2));
    for (n, g) in [(1, 1), (2, 2)] {
        assert_eq!(cues::add(&mut editor, id, &|_| 0), Some(n));
        cues::set_target(&mut editor, id, n, seq, None);
        cues::set_macro(&mut editor, id, n, mac, n as u8 - 1, Some(0.2));
        cues::set_group(&mut editor, id, n, g);
    }
    (editor, id, clock)
}

/// (playing, queued) for every cue of `id`.
fn pads(editor: &PatchEditor, ui: &UiState, id: ModuleId) -> Vec<(bool, bool)> {
    let state = editor.state();
    let all = cues::cues(state, id);
    cues::standing_all(state, id, &all, &|_| (0, None), ui)
}

fn launch(editor: &PatchEditor, ui: &mut UiState, id: ModuleId, n: usize) {
    cues::launch(&mut ui.launches, editor.state(), id, n).unwrap();
    cues::launched(ui, editor.state(), id, n);
}

#[test]
fn cancel_all_clears_a_waiting_macro_only_cue() {
    let (editor, id, clock) = rig();
    let mut ui = UiState::default();
    cues::clock_report(&mut ui, clock, true, 5.3);
    launch(&editor, &mut ui, id, 1);
    assert_eq!(pads(&editor, &ui, id)[0], (false, true));
    ui.launches.clear();
    cues::cancel_all(&mut ui);
    assert_eq!(ui.launches, vec![Command::Cancel(None)]);
    assert!(ui.cue_active.is_empty(), "{:?}", ui.cue_active);
    assert_eq!(pads(&editor, &ui, id)[0], (false, false));
    // The boundary passes: nothing lands.
    cues::clock_report(&mut ui, clock, true, 16.0);
    assert_eq!(pads(&editor, &ui, id), vec![(false, false); 2]);
}

#[test]
fn cancel_all_keeps_a_landed_cue_and_clears_the_waiting_one() {
    let (editor, id, clock) = rig();
    let mut ui = UiState::default();
    cues::clock_report(&mut ui, clock, true, 5.3);
    launch(&editor, &mut ui, id, 1);
    // Cue 1 lands on the bar and its morph runs; cue 2 waits for the next one.
    cues::clock_report(&mut ui, clock, true, 16.5);
    launch(&editor, &mut ui, id, 2);
    assert_eq!(pads(&editor, &ui, id), vec![(true, false), (false, true)]);
    cues::cancel_all(&mut ui);
    assert_eq!(pads(&editor, &ui, id), vec![(true, false), (false, false)]);
    cues::clock_report(&mut ui, clock, true, 32.0);
    assert_eq!(pads(&editor, &ui, id), vec![(true, false), (false, false)]);
}

#[test]
fn cancel_all_with_nothing_queued_changes_no_cue() {
    let (editor, id, clock) = rig();
    let mut ui = UiState::default();
    cues::clock_report(&mut ui, clock, true, 5.3);
    launch(&editor, &mut ui, id, 1);
    cues::clock_report(&mut ui, clock, true, 16.5);
    let before = ui.cue_active.clone();
    cues::cancel_all(&mut ui);
    assert_eq!(ui.cue_active, before);
}

#[test]
fn capture_tooltip_says_what_each_lane_stores() {
    let (mut editor, id, _) = rig();
    let state = editor.state();
    let sections = cues::capture_hint(state, id, 0);
    let group = cues::capture_hint(state, id, 1);
    assert!(!sections.contains("every sequencer"), "{sections}");
    assert!(sections.contains("no part group owns"), "{sections}");
    assert!(group.contains("this group"), "{group}");
    let flat = editor.add_module("cues", Vec2 { x: 0.0, y: 0.0 });
    let flat_hint = cues::capture_hint(editor.state(), flat, 0);
    assert_eq!(flat_hint, "Set every sequencer to the bank it plays now");
    assert!(sections != group && group != flat_hint);
}
