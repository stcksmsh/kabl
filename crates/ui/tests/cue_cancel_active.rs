//! Cancelling a queued cue gives its group back the cue that still plays, whether it is
//! cancelled on its own or with Cancel all.

use kabl_core::{ModuleId, Vec2};
use kabl_ui::{browser, cues, PatchEditor, UiState};

/// Macro-only cues 1 (A), 2 (B) and 3 (C) in group 1; their pads light from the group's
/// active cue alone.
const A: usize = 1;
const B: usize = 2;
const C: usize = 3;

struct Rig {
    editor: PatchEditor,
    ui: UiState,
    id: ModuleId,
    clock: ModuleId,
}

fn rig() -> Rig {
    let mut editor = PatchEditor::new();
    let at = Vec2 { x: 0.0, y: 0.0 };
    let clock = editor.add_module("clock", at);
    let seq = editor.add_module("seq", at);
    let mac = editor.add_module("macro", at);
    let id = editor.add_module("cues", at);
    assert_eq!(cues::add_group(&mut editor, id), Some(1));
    assert_eq!(cues::add_group(&mut editor, id), Some(2));
    for n in [A, B, C] {
        assert_eq!(cues::add(&mut editor, id, &|_| 0), Some(n));
        cues::set_target(&mut editor, id, n, seq, None);
        cues::set_macro(&mut editor, id, n, mac, 0, Some(0.1 * n as f32));
        cues::set_group(&mut editor, id, n, 1);
    }
    let mut ui = UiState::default();
    cues::clock_report(&mut ui, clock, true, 5.3);
    Rig {
        editor,
        ui,
        id,
        clock,
    }
}

impl Rig {
    fn launch(&mut self, n: usize) {
        cues::launch(&mut self.ui.launches, self.editor.state(), self.id, n).unwrap();
        cues::launched(&mut self.ui, self.editor.state(), self.id, n);
    }

    /// Cue A launched and landed on the bar.
    fn a_playing(mut self) -> Self {
        self.launch(A);
        cues::clock_report(&mut self.ui, self.clock, true, 16.5);
        assert_eq!(self.pads(), vec![(A, true, false)]);
        self
    }

    fn cancel(&mut self, n: usize) {
        let all = cues::cues(self.editor.state(), self.id);
        let c = all.iter().find(|c| c.n == n).unwrap();
        cues::cancel(&mut self.ui, self.id, &[c]);
    }

    fn active(&self) -> Option<usize> {
        self.ui.cue_active.get(&(self.id, 1)).map(|a| a.n)
    }

    /// (cue, playing, queued) for every cue that is lit.
    fn pads(&self) -> Vec<(usize, bool, bool)> {
        let state = self.editor.state();
        let all = cues::cues(state, self.id);
        cues::standing_all(state, self.id, &all, &|_| (0, None), &self.ui)
            .into_iter()
            .zip(&all)
            .filter(|((p, q), _)| *p || *q)
            .map(|((p, q), c)| (c.n, p, q))
            .collect()
    }
}

#[test]
fn cancelling_the_queued_cue_gives_back_the_playing_one() {
    let mut r = rig().a_playing();
    r.launch(B);
    assert_eq!(r.pads(), vec![(B, false, true)]);
    r.cancel(B);
    assert_eq!(r.active(), Some(A));
    assert_eq!(r.pads(), vec![(A, true, false)]);
    // B's boundary passes: nothing lands.
    cues::clock_report(&mut r.ui, r.clock, true, 32.5);
    assert_eq!(r.pads(), vec![(A, true, false)]);
}

#[test]
fn cancel_all_gives_back_the_playing_one() {
    let mut r = rig().a_playing();
    r.launch(B);
    cues::cancel_all(&mut r.ui);
    assert_eq!(r.active(), Some(A));
    assert_eq!(r.pads(), vec![(A, true, false)]);
    cues::clock_report(&mut r.ui, r.clock, true, 32.5);
    assert_eq!(r.pads(), vec![(A, true, false)]);
}

#[test]
fn cancelling_with_nothing_landed_before_leaves_none() {
    let mut r = rig();
    r.launch(B);
    assert_eq!(r.pads(), vec![(B, false, true)]);
    r.cancel(B);
    assert_eq!(r.active(), None);
    assert_eq!(r.pads(), vec![]);
}

#[test]
fn two_cancels_in_a_row_keep_the_playing_one() {
    let mut r = rig().a_playing();
    r.launch(B);
    r.cancel(B);
    r.launch(C);
    assert_eq!(r.pads(), vec![(C, false, true)]);
    r.cancel(C);
    assert_eq!(r.active(), Some(A));
    assert_eq!(r.pads(), vec![(A, true, false)]);
}

#[test]
fn a_queued_cue_replacing_another_still_gives_back_the_playing_one() {
    let mut r = rig().a_playing();
    r.launch(B);
    r.launch(C);
    r.cancel(C);
    assert_eq!(r.active(), Some(A));
    assert_eq!(r.pads(), vec![(A, true, false)]);
}

#[test]
fn a_landed_cue_does_not_give_back_the_one_before() {
    let mut r = rig().a_playing();
    r.launch(B);
    cues::clock_report(&mut r.ui, r.clock, true, 32.5);
    assert_eq!(r.pads(), vec![(B, true, false)]);
    r.launch(C);
    r.cancel(C);
    assert_eq!(r.active(), Some(B));
    assert_eq!(r.pads(), vec![(B, true, false)]);
}

#[test]
fn a_deleted_playing_cue_is_not_given_back() {
    let mut r = rig().a_playing();
    r.launch(B);
    cues::delete(&mut r.editor, r.id, A);
    r.cancel(B);
    assert_eq!(r.pads(), vec![]);
}

#[test]
fn a_playing_cue_that_left_the_group_is_not_given_back() {
    let mut r = rig().a_playing();
    r.launch(B);
    cues::set_group(&mut r.editor, r.id, A, 2);
    r.cancel(B);
    assert_eq!(r.pads(), vec![]);
}

#[test]
fn a_restart_lands_the_queued_cue_for_good() {
    let mut r = rig().a_playing();
    r.launch(B);
    cues::clock_report(&mut r.ui, r.clock, true, 0.5);
    assert_eq!(r.pads(), vec![(B, true, false)]);
    r.launch(C);
    r.cancel(C);
    assert_eq!(r.active(), Some(B));
}

#[test]
fn a_load_forgets_the_cue_to_go_back_to() {
    let mut r = rig().a_playing();
    r.launch(B);
    let log = r.editor.log().clone();
    browser::replace_patch(&mut r.editor, &mut r.ui, log);
    cues::clock_report(&mut r.ui, r.clock, true, 40.3);
    r.launch(C);
    r.cancel(C);
    assert_eq!(r.active(), None);
    assert_eq!(r.pads(), vec![]);
}
