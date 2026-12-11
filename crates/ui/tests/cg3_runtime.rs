//! Cue groups at runtime: each group keeps its own active cue, pads light at most one playing
//! and one queued cue per group, a macro-only cue waits for its boundary, and nothing stale
//! survives a load, a deleted cue or a deleted group.

use std::collections::HashMap;

use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
use kabl_core::{ModuleId, Vec2};
use kabl_engine::patch_engine::{Command, Timing};
use kabl_ui::{browser, cues, show, PatchEditor, UiState};

struct Rig {
    editor: PatchEditor,
    ui: UiState,
    id: ModuleId,
    clock: ModuleId,
    /// Sequencer → (playing, queued), as the engine would report it.
    banks: HashMap<ModuleId, (usize, Option<usize>)>,
}

/// Cue numbers in the rig.
const A: usize = 1; // group 0, seq 1 bank 0
const B: usize = 2; // group 0, seq 1 bank 1
const C: usize = 3; // group 1, seq 2 bank 0
const D: usize = 4; // group 1, macro only
const E: usize = 5; // group 1, seq 2 bank 1
const F: usize = 6; // group 2, seq 3 bank 1

fn rig() -> (Rig, [ModuleId; 3]) {
    let mut editor = PatchEditor::new();
    let at = Vec2 { x: 0.0, y: 0.0 };
    let clock = editor.add_module("clock", at);
    let seqs = [
        editor.add_module("seq", at),
        editor.add_module("seq", at),
        editor.add_module("seq", at),
    ];
    let mac = editor.add_module("macro", at);
    let id = editor.add_module("cues", at);
    assert_eq!(cues::add_group(&mut editor, id), Some(1));
    assert_eq!(cues::add_group(&mut editor, id), Some(2));
    // (cue, group, (sequencer index, bank) or a macro).
    let setup = [
        (A, 0, Some((0, 0))),
        (B, 0, Some((0, 1))),
        (C, 1, Some((1, 0))),
        (D, 1, None),
        (E, 1, Some((1, 1))),
        (F, 2, Some((2, 1))),
    ];
    for (n, g, target) in setup {
        assert_eq!(cues::add(&mut editor, id, &|_| 0), Some(n));
        for &s in &seqs {
            cues::set_target(&mut editor, id, n, s, None);
        }
        match target {
            Some((s, b)) => cues::set_target(&mut editor, id, n, seqs[s], Some(b)),
            None => cues::set_macro(&mut editor, id, n, mac, 0, Some(0.2)),
        }
        cues::set_group(&mut editor, id, n, g);
    }
    // Every sequencer on bank D, which no cue sets: only launches light pads.
    let banks = seqs.iter().map(|&s| (s, (3, None))).collect();
    (
        Rig {
            editor,
            ui: UiState::default(),
            id,
            clock,
            banks,
        },
        seqs,
    )
}

impl Rig {
    fn launch(&mut self, n: usize) {
        cues::launch(&mut self.ui.launches, self.editor.state(), self.id, n).unwrap();
        cues::launched(&mut self.ui, self.editor.state(), self.id, n);
    }

    fn active(&self, g: usize) -> Option<usize> {
        self.ui.cue_active.get(&(self.id, g)).map(|a| a.n)
    }

    /// (cue, group, playing, queued) for every cue, as the pads show them.
    fn pads(&self) -> Vec<(usize, usize, bool, bool)> {
        let state = self.editor.state();
        let all = cues::cues(state, self.id);
        let bank_of = |s: ModuleId| self.banks[&s];
        let standing = cues::standing_all(state, self.id, &all, &bank_of, &self.ui);
        all.iter()
            .zip(standing)
            .map(|(c, (p, q))| (c.n, cues::group_of(state, self.id, c.n), p, q))
            .collect()
    }

    fn playing(&self) -> Vec<usize> {
        self.pads()
            .into_iter()
            .filter(|p| p.2)
            .map(|p| p.0)
            .collect()
    }

    fn queued(&self) -> Vec<usize> {
        self.pads()
            .into_iter()
            .filter(|p| p.3)
            .map(|p| p.0)
            .collect()
    }

    fn assert_one_per_group(&self, when: &str) {
        let pads = self.pads();
        for g in 0..=cues::GROUPS {
            let count = |f: fn(&(usize, usize, bool, bool)) -> bool| {
                pads.iter().filter(|p| p.1 == g && f(p)).count()
            };
            assert!(count(|p| p.2) <= 1, "{when}: group {g} playing {pads:?}");
            assert!(count(|p| p.3) <= 1, "{when}: group {g} queued {pads:?}");
        }
    }
}

#[test]
fn launching_in_one_group_leaves_the_other_groups_active_cue() {
    let (mut r, _) = rig();
    r.launch(A);
    r.launch(F);
    r.launch(C);
    assert_eq!(r.active(0), Some(A));
    assert_eq!(r.active(1), Some(C));
    assert_eq!(r.active(2), Some(F));
    r.launch(D);
    assert_eq!(
        (r.active(0), r.active(1), r.active(2)),
        (Some(A), Some(D), Some(F))
    );
    // Re-launching the active cue keeps it.
    r.launch(D);
    assert_eq!(r.active(1), Some(D));
}

#[test]
fn each_group_shows_at_most_one_playing_and_one_queued_cue() {
    let (mut r, seqs) = rig();
    r.ui.clock_pos.insert(r.clock, 3.5);
    // Seq 1 plays bank 0 (A), seq 2 bank 0 (C), seq 3 bank 1 (F): one playing cue per group.
    r.banks.insert(seqs[0], (0, None));
    r.banks.insert(seqs[1], (0, None));
    r.banks.insert(seqs[2], (1, None));
    r.launch(A);
    r.launch(C);
    r.launch(F);
    r.assert_one_per_group("all landed");
    assert_eq!(r.playing(), vec![A, C, F]);
    // E queued on seq 2, then the macro-only D launched before the bar: D wins the queue.
    r.launch(E);
    r.banks.insert(seqs[1], (0, Some(1)));
    assert_eq!(r.queued(), vec![E]);
    r.launch(D);
    r.assert_one_per_group("D after E");
    assert_eq!(r.queued(), vec![D]);
    assert_eq!(r.playing(), vec![A, C, F]);
    // Past the bar: D plays, and so does E's bank, but group 1 shows only its active cue.
    r.ui.clock_pos.insert(r.clock, 16.0);
    r.banks.insert(seqs[1], (1, None));
    r.assert_one_per_group("landed");
    assert_eq!(r.playing(), vec![A, D, F]);
    assert!(r.queued().is_empty());
    // A queued launch in group 0 does not touch group 1.
    r.launch(B);
    r.banks.insert(seqs[0], (0, Some(1)));
    r.assert_one_per_group("B queued");
    assert_eq!(r.queued(), vec![B]);
    assert_eq!(r.playing(), vec![A, D, F]);
}

#[test]
fn a_macro_only_cue_is_queued_until_its_boundary_then_playing() {
    let (mut r, _) = rig();
    r.ui.clock_pos.insert(r.clock, 5.3);
    r.launch(D);
    assert_eq!((r.queued(), r.playing()), (vec![D], vec![]));
    r.ui.clock_pos.insert(r.clock, 15.9);
    assert_eq!((r.queued(), r.playing()), (vec![D], vec![]));
    r.ui.clock_pos.insert(r.clock, 16.0);
    assert_eq!((r.queued(), r.playing()), (vec![], vec![D]));

    // Step timing lands on the next 16th; a stopped clock or Now lands at once.
    cues::set_timing(&mut r.editor, r.id, D, Timing::NextStep);
    r.ui.clock_pos.insert(r.clock, 20.2);
    r.launch(D);
    assert_eq!(r.queued(), vec![D]);
    r.ui.clock_pos.insert(r.clock, 21.0);
    assert_eq!(r.playing(), vec![D]);
    r.ui.clock_running.insert(r.clock, false);
    r.launch(D);
    assert_eq!((r.queued(), r.playing()), (vec![], vec![D]));
    r.ui.clock_running.insert(r.clock, true);
    cues::set_timing(&mut r.editor, r.id, D, Timing::Now);
    r.launch(D);
    assert_eq!((r.queued(), r.playing()), (vec![], vec![D]));
}

#[test]
fn nothing_stale_survives_a_load_a_deleted_cue_or_a_deleted_group() {
    // Load.
    let (mut r, _) = rig();
    r.launch(D);
    assert_eq!(r.playing(), vec![D]);
    let log = r.editor.log().clone();
    browser::replace_patch(&mut r.editor, &mut r.ui, log);
    assert!(r.ui.cue_active.is_empty());
    assert!(r.playing().is_empty());

    // The active cue deleted.
    let (mut r, _) = rig();
    r.launch(D);
    cues::delete(&mut r.editor, r.id, D);
    assert!(r.playing().is_empty(), "{:?}", r.pads());

    // Its group deleted: D moves to Sections, where it is not the active cue.
    let (mut r, _) = rig();
    r.launch(D);
    cues::delete_group(&mut r.editor, r.id, 1);
    assert_eq!(cues::group_of(r.editor.state(), r.id, D), 0);
    assert!(r.playing().is_empty(), "{:?}", r.pads());
    r.assert_one_per_group("group deleted");
}

#[test]
fn undoing_a_group_change_while_a_cue_plays_follows_the_grouping() {
    let (mut r, seqs) = rig();
    r.banks.insert(seqs[2], (1, None));
    r.launch(D);
    r.launch(F);
    assert_eq!(r.playing(), vec![D, F]);
    cues::set_group(&mut r.editor, r.id, D, 2);
    // D left group 1, and group 2's active cue is F.
    assert_eq!(r.playing(), vec![F]);
    r.assert_one_per_group("moved");
    assert!(r.editor.undo());
    assert_eq!(r.playing(), vec![D, F]);
    r.assert_one_per_group("undone");
}

#[test]
fn cancel_drops_a_queued_macro_only_cue_and_its_morph() {
    let (mut r, _) = rig();
    r.ui.clock_pos.insert(r.clock, 5.3);
    r.launch(D);
    assert_eq!(r.queued(), vec![D]);
    r.ui.launches.clear();
    let all = cues::cues(r.editor.state(), r.id);
    let d = all.iter().find(|c| c.n == D).unwrap();
    cues::cancel(&mut r.ui, r.id, &[d]);
    let (mac, index, _) = d.macros[0];
    assert_eq!(r.ui.launches, vec![Command::CancelMacro { id: mac, index }]);
    assert_eq!(r.active(1), None);
    r.ui.clock_pos.insert(r.clock, 16.0);
    assert_eq!((r.queued(), r.playing()), (vec![], vec![]));
}

#[test]
fn cancelling_one_groups_cue_keeps_the_other_waiting_cues() {
    let (mut r, seqs) = rig();
    let mac = r.editor.add_module("macro", Vec2 { x: 0.0, y: 0.0 });
    // A second macro-only cue, in group 2.
    let g = cues::add(&mut r.editor, r.id, &|_| 0).unwrap();
    for &s in &seqs {
        cues::set_target(&mut r.editor, r.id, g, s, None);
    }
    cues::set_macro(&mut r.editor, r.id, g, mac, 0, Some(0.5));
    cues::set_group(&mut r.editor, r.id, g, 2);
    // And one in a second cues module.
    let other = r.editor.add_module("cues", Vec2 { x: 0.0, y: 0.0 });
    let o = cues::add(&mut r.editor, other, &|_| 0).unwrap();
    for &s in &seqs {
        cues::set_target(&mut r.editor, other, o, s, None);
    }
    cues::set_macro(&mut r.editor, other, o, mac, 1, Some(0.5));
    cues::clock_report(&mut r.ui, r.clock, true, 5.3);
    r.launch(D);
    r.launch(g);
    cues::launch(&mut r.ui.launches, r.editor.state(), other, o).unwrap();
    cues::launched(&mut r.ui, r.editor.state(), other, o);
    let other_queued = |r: &Rig| {
        let state = r.editor.state();
        let all = cues::cues(state, other);
        let bank_of = |s: ModuleId| r.banks[&s];
        cues::standing_all(state, other, &all, &bank_of, &r.ui)
    };
    assert_eq!(r.queued(), vec![D, g]);
    assert_eq!(other_queued(&r), vec![(false, true)]);
    // The rack face cancels the first queued cue: only its own macro's morph is dropped.
    r.ui.launches.clear();
    let all = cues::cues(r.editor.state(), r.id);
    let d = all.iter().find(|c| c.n == D).unwrap();
    cues::cancel(&mut r.ui, r.id, &[d]);
    let (dm, index, _) = d.macros[0];
    assert_eq!(r.ui.launches, vec![Command::CancelMacro { id: dm, index }]);
    assert_eq!(r.active(1), None);
    assert_eq!(r.queued(), vec![g], "{:?}", r.pads());
    assert_eq!(other_queued(&r), vec![(false, true)]);
    cues::clock_report(&mut r.ui, r.clock, true, 16.0);
    assert_eq!(
        (r.queued(), r.playing()),
        (vec![], vec![g]),
        "{:?}",
        r.pads()
    );
    assert_eq!(other_queued(&r), vec![(true, false)]);
}

#[test]
fn cancelling_a_cue_with_sequencers_and_macros_cancels_both() {
    let (mut r, seqs) = rig();
    let all = cues::cues(r.editor.state(), r.id);
    let (mac, _, _) = all.iter().find(|c| c.n == D).unwrap().macros[0];
    cues::set_macro(&mut r.editor, r.id, A, mac, 3, Some(0.4));
    cues::set_target(&mut r.editor, r.id, A, seqs[1], Some(1));
    cues::clock_report(&mut r.ui, r.clock, true, 5.3);
    r.launch(A);
    assert_eq!(r.active(0), Some(A));
    r.ui.launches.clear();
    let all = cues::cues(r.editor.state(), r.id);
    let a = all.iter().find(|c| c.n == A).unwrap();
    cues::cancel(&mut r.ui, r.id, &[a]);
    assert_eq!(
        r.ui.launches,
        vec![
            Command::Cancel(Some(seqs[0])),
            Command::Cancel(Some(seqs[1])),
            Command::CancelMacro { id: mac, index: 3 },
        ]
    );
    assert_eq!(r.active(0), None);
}

#[test]
fn a_restart_lands_a_waiting_macro_only_cue() {
    let (mut r, _) = rig();
    cues::clock_report(&mut r.ui, r.clock, true, 5.3);
    r.launch(D);
    assert_eq!(r.queued(), vec![D]);
    // The position goes back: a new epoch, past every boundary the engine waits for.
    cues::clock_report(&mut r.ui, r.clock, true, 0.2);
    assert_eq!((r.queued(), r.playing()), (vec![], vec![D]));
    // And it stays landed as the new epoch passes the old position.
    cues::clock_report(&mut r.ui, r.clock, true, 8.0);
    assert_eq!((r.queued(), r.playing()), (vec![], vec![D]));
}

#[test]
fn a_stop_holds_a_waiting_macro_only_cue_as_the_engine_holds_its_morph() {
    let (mut r, _) = rig();
    cues::clock_report(&mut r.ui, r.clock, true, 5.3);
    r.launch(D);
    // Stopped, the morph waits for the next tick, which Run starts at the frozen position.
    cues::clock_report(&mut r.ui, r.clock, false, 5.4);
    assert_eq!(r.queued(), vec![D]);
    cues::clock_report(&mut r.ui, r.clock, true, 6.1);
    assert_eq!(r.queued(), vec![D]);
    cues::clock_report(&mut r.ui, r.clock, true, 16.0);
    assert_eq!((r.queued(), r.playing()), (vec![], vec![D]));
    // Landed for good: a later stop does not change it.
    cues::clock_report(&mut r.ui, r.clock, false, 16.5);
    assert_eq!((r.queued(), r.playing()), (vec![], vec![D]));
}

/// Draws the rack with the drawer on the cues module, `n` frames.
fn frames(ctx: &egui::Context, r: &mut Rig, events: &mut Vec<Event>, n: usize) {
    let size = egui::vec2(1440.0, 900.0);
    for _ in 0..n {
        ctx.begin_pass(RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events: std::mem::take(events),
            modifiers: Modifiers::NONE,
            ..Default::default()
        });
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
        );
        show(&mut r.editor, &mut r.ui, &mut root);
        // The test reads state and hit rects, not the painted output.
        drop(ctx.end_pass());
    }
}

fn click(ctx: &egui::Context, r: &mut Rig, key: &str) {
    let p =
        r.ui.hits
            .get(key)
            .unwrap_or_else(|| panic!("no {key}"))
            .center();
    let mut events = vec![Event::PointerMoved(p)];
    frames(ctx, r, &mut events, 1);
    for pressed in [true, false] {
        events.push(Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        frames(ctx, r, &mut events, 1);
    }
    frames(ctx, r, &mut events, 4);
}

#[test]
fn a_cue_deleted_in_the_drawer_and_recreated_in_its_group_is_not_playing() {
    let (mut r, seqs) = rig();
    let ctx = egui::Context::default();
    r.launch(D);
    assert_eq!(r.playing(), vec![D]);
    r.ui.drawer_open = true;
    r.ui.selected_module = Some(r.id);
    frames(&ctx, &mut r, &mut Vec::new(), 4);
    let id = r.id;
    click(&ctx, &mut r, &format!("cue-card:{id}.{D}"));
    click(&ctx, &mut r, &format!("cue-delete:{id}.{D}"));
    assert!(cues::cues(r.editor.state(), r.id).iter().all(|c| c.n != D));
    // Re-added under the same number, macro only again, and moved back into group 1.
    assert_eq!(cues::add(&mut r.editor, r.id, &|_| 0), Some(D));
    for s in seqs {
        cues::set_target(&mut r.editor, r.id, D, s, None);
    }
    cues::set_group(&mut r.editor, r.id, D, 1);
    assert!(r.playing().is_empty(), "{:?}", r.pads());
}

#[test]
fn a_playing_cue_deleted_in_the_drawer_and_recreated_is_not_given_back() {
    let (mut r, seqs) = rig();
    let ctx = egui::Context::default();
    cues::clock_report(&mut r.ui, r.clock, true, 5.3);
    r.launch(D);
    cues::clock_report(&mut r.ui, r.clock, true, 16.5);
    assert_eq!(r.playing(), vec![D]);
    r.launch(E);
    r.ui.drawer_open = true;
    r.ui.selected_module = Some(r.id);
    frames(&ctx, &mut r, &mut Vec::new(), 4);
    let id = r.id;
    click(&ctx, &mut r, &format!("cue-card:{id}.{D}"));
    click(&ctx, &mut r, &format!("cue-delete:{id}.{D}"));
    assert_eq!(cues::add(&mut r.editor, r.id, &|_| 0), Some(D));
    for s in seqs {
        cues::set_target(&mut r.editor, r.id, D, s, None);
    }
    cues::set_group(&mut r.editor, r.id, D, 1);
    // Cancelling E leaves group 1 with nothing: the new D never played.
    let all = cues::cues(r.editor.state(), r.id);
    let e = all.iter().find(|c| c.n == E).unwrap();
    cues::cancel(&mut r.ui, r.id, &[e]);
    assert_eq!(r.active(1), None);
    assert!(r.playing().is_empty(), "{:?}", r.pads());
}
