//! KeyLab Essential mk3 pads on a cues module with part groups: bank A launches the sections,
//! bank B the groups' lanes; in a flat patch bank A is cue n as before and bank B does nothing.

use kabl_core::{ModuleId, PatchState, Vec2};
use kabl_engine::patch_engine::Command;
use kabl_ui::{cues, knob_maps, perform, PatchEditor, UiState};

const PORT: &str = "KL Essential 49 mk3 MIDI 24:0";
/// Bank A, then bank B, pads 1-4 (top row) and 5-8, as the KeyLab sends them on channel 10
/// (manual 1.0.0, 4.5).
const BANK_A: [u8; 8] = [40, 41, 42, 43, 36, 37, 38, 39];
const BANK_B: [u8; 8] = [48, 49, 50, 51, 44, 45, 46, 47];

type Launch = fn(&mut Vec<Command>, &PatchState, ModuleId, usize) -> Result<(), String>;

struct Rig {
    editor: PatchEditor,
    ui: UiState,
    last: perform::LastTap,
    id: ModuleId,
    mac: ModuleId,
    now: f64,
}

/// A clock, a sequencer, a macro and a cues module holding exactly part groups `groups`.
fn rig(groups: &[usize]) -> Rig {
    let mut editor = PatchEditor::new();
    let at = Vec2 { x: 0.0, y: 0.0 };
    editor.add_module("clock", at);
    editor.add_module("seq", at);
    let mac = editor.add_module("macro", at);
    let id = editor.add_module("cues", at);
    for _ in 0..cues::GROUPS {
        cues::add_group(&mut editor, id);
    }
    for g in 1..=cues::GROUPS {
        if !groups.contains(&g) {
            cues::delete_group(&mut editor, id, g);
        }
    }
    let have: Vec<usize> = (cues::groups(editor.state(), id).iter())
        .map(|g| g.g)
        .collect();
    assert_eq!(have, groups);
    Rig {
        editor,
        ui: UiState::default(),
        last: None,
        id,
        mac,
        now: 0.0,
    }
}

impl Rig {
    /// Adds a cue in group `g` (0 = Sections) holding a macro value, so a jump sends something.
    fn cue(&mut self, g: usize) -> usize {
        let n = cues::add(&mut self.editor, self.id, &|_| 0).unwrap();
        cues::set_macro(&mut self.editor, self.id, n, self.mac, 0, Some(0.5));
        cues::set_group(&mut self.editor, self.id, n, g);
        assert_eq!(cues::group_of(self.editor.state(), self.id, n), g);
        n
    }

    /// Presses the KeyLab pad that sends `note`, `gap` s after the last press: the cue it
    /// launched, if any, and the commands it sent.
    fn press(&mut self, note: u8, gap: f64) -> (Option<usize>, Vec<Command>) {
        let pad = knob_maps::pads(PORT)
            .unwrap()
            .cue(&[0x99, note, 100])
            .unwrap();
        self.ui.launches.clear();
        self.ui.last_cue.clear();
        self.now += gap;
        perform::tap_cue(&self.editor, &mut self.ui, &mut self.last, pad, self.now);
        assert_eq!(self.ui.last_message, None);
        (
            self.ui.last_cue.get(&self.id).copied(),
            std::mem::take(&mut self.ui.launches),
        )
    }

    /// The cue each of `notes` launches, pressed one second apart.
    fn row(&mut self, notes: &[u8]) -> Vec<Option<usize>> {
        notes.iter().map(|&n| self.press(n, 1.0).0).collect()
    }

    fn sent(&self, f: Launch, n: usize) -> Vec<Command> {
        let mut out = Vec::new();
        f(&mut out, self.editor.state(), self.id, n).unwrap();
        out
    }
}

/// One or two groups: bank B's top row is group 1's lane, the bottom row group 2's, each in
/// cue order with sections and the other group's cues between; a fifth cue has no pad.
#[test]
fn bank_b_rows_are_the_lanes_of_one_or_two_groups() {
    let mut r = rig(&[1, 2]);
    let mut one = Vec::new();
    let mut two = Vec::new();
    for i in 0..5 {
        r.cue(0);
        one.push(r.cue(1));
        if i < 3 {
            two.push(r.cue(2));
        }
    }
    let launched = r.row(&BANK_B);
    let want: Vec<_> = (one[..4].iter().chain(&two).map(|&n| Some(n)))
        .chain([None])
        .collect();
    assert_eq!(launched, want);
    let (n, sent) = r.press(BANK_B[1], 1.0);
    assert_eq!(n, Some(one[1]));
    assert_eq!(sent, r.sent(cues::launch, one[1]), "a launch as a click");

    let mut r = rig(&[3]);
    let lane: Vec<_> = (0..3).map(|_| r.cue(3)).collect();
    r.cue(0);
    assert_eq!(
        r.row(&BANK_B),
        [
            Some(lane[0]),
            Some(lane[1]),
            Some(lane[2]),
            None,
            None,
            None,
            None,
            None
        ],
        "one group: the bottom row has none"
    );
}

/// Three or four groups: each column is a group, in order whatever their numbers, its first cue
/// on top and its second below; third cues have no pad.
#[test]
fn bank_b_columns_are_three_or_four_groups() {
    let mut r = rig(&[1, 2, 3, 4]);
    let lanes: Vec<Vec<usize>> = (1..=4)
        .map(|g| (0..3).map(|_| r.cue(g)).collect())
        .collect();
    let top: Vec<_> = lanes.iter().map(|l| Some(l[0])).collect();
    let bottom: Vec<_> = lanes.iter().map(|l| Some(l[1])).collect();
    assert_eq!(r.row(&BANK_B[..4]), top);
    assert_eq!(r.row(&BANK_B[4..]), bottom);

    // Groups 1, 3 and 4: columns 1-3; column 4 has no group, group 3 only one cue.
    let mut r = rig(&[1, 3, 4]);
    let g4: Vec<_> = (0..2).map(|_| r.cue(4)).collect();
    let g3 = r.cue(3);
    let g1: Vec<_> = (0..2).map(|_| r.cue(1)).collect();
    assert_eq!(
        r.row(&BANK_B),
        [
            Some(g1[0]),
            Some(g3),
            Some(g4[0]),
            None,
            Some(g1[1]),
            None,
            Some(g4[1]),
            None
        ]
    );
}

/// With part groups bank A pad n is the n-th section, part cues skipped; with none it is cue n
/// as before, a gap included, and bank B launches nothing.
#[test]
fn bank_a_launches_sections_and_a_flat_patch_is_as_before() {
    let mut r = rig(&[1]);
    let part = r.cue(1);
    let s: Vec<_> = (0..3).map(|_| r.cue(0)).collect();
    r.cue(1);
    let s4 = r.cue(0);
    assert_eq!(
        r.row(&BANK_A),
        [
            Some(s[0]),
            Some(s[1]),
            Some(s[2]),
            Some(s4),
            None,
            None,
            None,
            None
        ]
    );
    assert_ne!(s[0], part);

    let mut r = rig(&[]);
    for _ in 0..5 {
        r.cue(0);
    }
    cues::delete(&mut r.editor, r.id, 2);
    assert_eq!(
        r.row(&BANK_A),
        [Some(1), None, Some(3), Some(4), Some(5), None, None, None]
    );
    for note in BANK_B {
        assert_eq!(r.press(note, 1.0), (None, vec![]), "bank B note {note}");
    }
}

/// The same bank B pad again within the double-tap window jumps; after it, it launches.
#[test]
fn a_bank_b_double_tap_jumps() {
    let mut r = rig(&[1, 2]);
    r.cue(1);
    let n = r.cue(2);
    let launch = r.sent(cues::launch, n);
    let jump = r.sent(cues::jump, n);
    assert!(!jump.is_empty());
    assert_ne!(launch, jump);
    assert_eq!(r.press(BANK_B[4], 1.0), (Some(n), launch.clone()));
    assert_eq!(
        r.press(BANK_B[4], 0.2),
        (Some(n), jump),
        "within 0.3 s: a jump"
    );
    assert_eq!(
        r.press(BANK_B[4], 0.4),
        (Some(n), launch),
        "after it: a launch"
    );
}
