//! Section picks: a section launches the cue it picks in each part group along with it, in one
//! launch whose targets are the union (the section's value winning), within the launch limits,
//! and its picks become their groups' active cues.

use std::collections::HashMap;

use kabl_core::{ModuleId, Vec2};
use kabl_engine::patch_engine::{Command, Launch, MAX_TARGETS};
use kabl_ui::{cues, PatchEditor, UiState};

struct Rig {
    editor: PatchEditor,
    ui: UiState,
    id: ModuleId,
    clock: ModuleId,
    seqs: Vec<ModuleId>,
    macros: Vec<ModuleId>,
}

fn rig(seqs: usize, macros: usize) -> Rig {
    let mut editor = PatchEditor::new();
    let at = Vec2 { x: 0.0, y: 0.0 };
    let clock = editor.add_module("clock", at);
    let seqs = (0..seqs).map(|_| editor.add_module("seq", at)).collect();
    let macros = (0..macros)
        .map(|_| editor.add_module("macro", at))
        .collect();
    let id = editor.add_module("cues", at);
    assert_eq!(cues::add_group(&mut editor, id), Some(1));
    assert_eq!(cues::add_group(&mut editor, id), Some(2));
    Rig {
        editor,
        ui: UiState::default(),
        id,
        clock,
        seqs,
        macros,
    }
}

impl Rig {
    /// Adds a cue in group `g` setting `banks` (sequencer index, bank) and `macros` (macro
    /// module index, output, value), nothing else.
    fn cue(&mut self, g: usize, banks: &[(usize, usize)], macros: &[(usize, u8, f32)]) -> usize {
        let n = cues::add(&mut self.editor, self.id, &|_| 0).unwrap();
        for &s in &self.seqs {
            cues::set_target(&mut self.editor, self.id, n, s, None);
        }
        for &(s, b) in banks {
            cues::set_target(&mut self.editor, self.id, n, self.seqs[s], Some(b));
        }
        for &(m, k, v) in macros {
            cues::set_macro(&mut self.editor, self.id, n, self.macros[m], k, Some(v));
        }
        cues::set_group(&mut self.editor, self.id, n, g);
        n
    }

    fn pick(&mut self, section: usize, g: usize, cue: usize) {
        cues::set_pick(&mut self.editor, self.id, section, g, Some(cue));
    }

    /// The one launch a click on cue `n` sends.
    fn launch(&mut self, n: usize) -> Launch {
        self.ui.launches.clear();
        cues::launch(&mut self.ui.launches, self.editor.state(), self.id, n).unwrap();
        cues::launched(&mut self.ui, self.editor.state(), self.id, n);
        match self.ui.launches[..] {
            [Command::Launch(l)] => l,
            ref other => panic!("expected one launch, got {other:?}"),
        }
    }

    /// (cue, playing, queued) for every cue, as the pads show them; every sequencer reports
    /// `banks` or bank D (3), which no cue sets.
    fn pads(&self, banks: &HashMap<ModuleId, (usize, Option<usize>)>) -> Vec<(usize, bool, bool)> {
        let state = self.editor.state();
        let all = cues::cues(state, self.id);
        let bank_of = |s: ModuleId| banks.get(&s).copied().unwrap_or((3, None));
        let standing = cues::standing_all(state, self.id, &all, &bank_of, &self.ui);
        all.iter()
            .zip(standing)
            .map(|(c, (p, q))| (c.n, p, q))
            .collect()
    }
}

fn targets(l: &Launch) -> Vec<(ModuleId, u8)> {
    let mut t = l.targets[..l.count].to_vec();
    t.sort();
    t
}

fn macros(l: &Launch) -> Vec<(ModuleId, u8, f32)> {
    let mut m: Vec<_> = l.macros[..l.macro_count]
        .iter()
        .map(|m| (m.id, m.index, m.value))
        .collect();
    m.sort_by_key(|m| (m.0, m.1));
    m
}

#[test]
fn a_section_launches_the_union_of_its_picks_and_wins_on_overlap() {
    let mut r = rig(3, 1);
    let s = r.cue(0, &[(0, 0)], &[(0, 0, 0.5)]);
    // Group 1 also sets seq 0 (the section wins) and adds seq 1.
    let p1 = r.cue(1, &[(0, 2), (1, 1)], &[]);
    // Group 2 also sets macro 0 (the section wins) and adds macro 1.
    let p2 = r.cue(2, &[], &[(0, 0, 0.9), (0, 1, 0.3)]);
    r.pick(s, 1, p1);
    r.pick(s, 2, p2);
    cues::set_morph(&mut r.editor, r.id, s, 2.0);
    cues::set_morph(&mut r.editor, r.id, p2, 8.0);
    let l = r.launch(s);
    let (seq, mac) = (&r.seqs, r.macros[0]);
    assert_eq!(targets(&l), vec![(seq[0], 0), (seq[1], 1)]);
    assert_eq!(macros(&l), vec![(mac, 0, 0.5), (mac, 1, 0.3)]);
    assert_eq!(
        (l.clock, l.morph_pulses),
        (r.clock, 8.0),
        "the section's clock and morph"
    );

    // Double-tap: every macro of the union jumps at once.
    r.ui.launches.clear();
    cues::jump(&mut r.ui.launches, r.editor.state(), r.id, s).unwrap();
    let [Command::Launch(j)] = r.ui.launches[..] else {
        panic!("{:?}", r.ui.launches);
    };
    assert_eq!((j.count, j.morph_pulses), (0, 0.0));
    assert_eq!(macros(&j), vec![(mac, 0, 0.5), (mac, 1, 0.3)]);

    // Undo the pick of group 2: the launch uses the current params.
    r.editor.undo();
    r.editor.undo();
    r.editor.undo();
    assert_eq!(macros(&r.launch(s)), vec![(mac, 0, 0.5)]);
    r.editor.redo();
    assert_eq!(macros(&r.launch(s)).len(), 2);
}

#[test]
fn a_pick_fits_up_to_sixteen_sequencers_and_sixteen_macros() {
    let mut r = rig(17, 3);
    let seqs = |range: std::ops::Range<usize>| range.map(|s| (s, 1)).collect::<Vec<_>>();
    let outs = |m: usize, n: u8| (0..n).map(|k| (m, k, 0.5)).collect::<Vec<_>>();
    let s = r.cue(0, &seqs(0..8), &outs(0, 8));
    let eight = r.cue(1, &seqs(8..16), &[]);
    let nine = r.cue(1, &seqs(8..17), &[]);
    // A shared sequencer does not count twice.
    let shared = r.cue(1, &seqs(0..16), &[]);
    let m8 = r.cue(2, &[], &outs(1, 8));
    let m9 = r.cue(2, &[], &[outs(1, 8), outs(2, 1)].concat());
    let fits = |r: &Rig, g, c| cues::pick_fits(r.editor.state(), r.id, s, g, c);
    assert!(fits(&r, 1, eight));
    assert!(!fits(&r, 1, nine));
    assert!(fits(&r, 1, shared));
    assert!(fits(&r, 2, m8));
    assert!(!fits(&r, 2, m9));

    // The section's other picks count.
    let more = r.cue(2, &[(16, 0)], &[]);
    let seven = r.cue(1, &seqs(8..15), &[]);
    r.pick(s, 2, more);
    assert!(!fits(&r, 1, eight));
    assert!(fits(&r, 1, seven));

    // A hand-written pick over the limit is left out of the launch, whole, in group order,
    // without a panic.
    r.pick(s, 1, eight);
    let l = r.launch(s);
    assert_eq!(l.count, MAX_TARGETS);
    assert!(!targets(&l).contains(&(r.seqs[16], 0)));
    assert_ne!(r.ui.cue_active.get(&(r.id, 2)).map(|a| a.n), Some(more));
    assert_eq!(r.ui.cue_active.get(&(r.id, 1)).map(|a| a.n), Some(eight));
}

#[test]
fn a_section_launch_queues_its_picks_then_plays_them_at_the_boundary() {
    let mut r = rig(2, 1);
    let s = r.cue(0, &[(0, 1)], &[]);
    let p1 = r.cue(1, &[(1, 2)], &[]);
    let p2 = r.cue(2, &[], &[(0, 3, 0.7)]);
    let other = r.cue(2, &[], &[(0, 3, 0.1)]);
    r.pick(s, 1, p1);
    r.pick(s, 2, p2);
    r.ui.clock_pos.insert(r.clock, 5.3);
    r.launch(other);
    r.ui.clock_pos.insert(r.clock, 16.0);
    r.ui.clock_pos.insert(r.clock, 17.2);
    r.launch(s);
    assert_eq!(r.ui.cue_active.get(&(r.id, 1)).map(|a| a.n), Some(p1));
    assert_eq!(r.ui.cue_active.get(&(r.id, 2)).map(|a| a.n), Some(p2));
    let queued: HashMap<_, _> = [(r.seqs[0], (3, Some(1))), (r.seqs[1], (3, Some(2)))].into();
    let state = |pads: Vec<(usize, bool, bool)>, n| pads.into_iter().find(|p| p.0 == n).unwrap();
    for n in [s, p1, p2] {
        assert_eq!(
            state(r.pads(&queued), n),
            (n, false, true),
            "cue {n} queued"
        );
    }
    assert!(
        !state(r.pads(&queued), other).2,
        "the later launch wins group 2's queue"
    );
    r.ui.clock_pos.insert(r.clock, 32.0);
    let landed: HashMap<_, _> = [(r.seqs[0], (1, None)), (r.seqs[1], (2, None))].into();
    for n in [s, p1, p2] {
        assert_eq!(
            state(r.pads(&landed), n),
            (n, true, false),
            "cue {n} playing"
        );
    }
    assert_eq!(state(r.pads(&landed), other), (other, false, false));
}

#[test]
fn picks_naming_no_cue_of_their_group_or_on_a_part_cue_are_ignored() {
    let mut r = rig(3, 1);
    let s = r.cue(0, &[(0, 1)], &[]);
    let g1 = r.cue(1, &[(1, 1)], &[]);
    let g2 = r.cue(2, &[(2, 1)], &[]);
    // Missing cue in group 1, a group 2 cue picked for group 1, and a pick on a part cue.
    r.pick(s, 1, 30);
    r.pick(s, 2, g1);
    r.pick(g1, 2, g2);
    assert!(cues::picks(r.editor.state(), r.id, s).is_empty());
    assert!(cues::picks(r.editor.state(), r.id, g1).is_empty());
    assert_eq!(targets(&r.launch(s)), vec![(r.seqs[0], 1)]);
    assert_eq!(targets(&r.launch(g1)), vec![(r.seqs[1], 1)]);
    assert!(!r.ui.cue_active.contains_key(&(r.id, 2)));
    assert!(!cues::pick_fits(r.editor.state(), r.id, s, 1, 30));
}

#[test]
fn deleting_or_moving_a_picked_cue_keeps_picks_pointing_at_cues_of_their_group() {
    let mut r = rig(3, 1);
    let s = r.cue(0, &[(0, 1)], &[]);
    let a = r.cue(1, &[(1, 1)], &[]);
    let b = r.cue(1, &[(1, 2)], &[]);
    let c = r.cue(2, &[(2, 1)], &[]);
    r.pick(s, 1, b);
    r.pick(s, 2, c);
    // b moves to a's place and a to b's: the pick follows b.
    cues::reorder(&mut r.editor, r.id, b, a);
    assert_eq!(cues::picks(r.editor.state(), r.id, s), vec![(1, a), (2, c)]);
    assert_eq!(
        targets(&r.launch(s)),
        vec![(r.seqs[0], 1), (r.seqs[1], 2), (r.seqs[2], 1)]
    );
    // Deleting the picked cue drops the pick in the same undo step.
    cues::delete(&mut r.editor, r.id, a);
    assert_eq!(cues::picks(r.editor.state(), r.id, s), vec![(2, c)]);
    let n = r.cue(1, &[(1, 3)], &[]);
    assert_eq!(n, a, "the freed number is reused");
    assert_eq!(cues::picks(r.editor.state(), r.id, s), vec![(2, c)]);
    // Deleting group 2 drops its picks too.
    cues::delete_group(&mut r.editor, r.id, 2);
    assert!(cues::picks(r.editor.state(), r.id, s).is_empty());
    assert_eq!(targets(&r.launch(s)), vec![(r.seqs[0], 1)]);
}
