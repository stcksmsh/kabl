//! A mapped composite control (schema 11): one move writes every target through its own scale
//! as one undo step, and a snapshot recall moves the other targets with the first.
use kabl_core::composite::{Curve, Mapping, Scale, Snapshot};
use kabl_core::{CompositeId, Exposure, ModuleId, PortRef};
use kabl_modules::registry;
use kabl_ui::{composites, perform, routing, snapshots, PatchEditor, UiState};

const FILTER: ModuleId = 11;
const ENV: ModuleId = 12;

fn lin(lo: f32, hi: f32) -> Scale {
    Scale {
        lo,
        hi,
        curve: Curve::Linear,
    }
}

/// The composition piece with "Tone" around its first voice's filter and envelope, and one
/// control "Tone", 0-10, on cutoff 200-2000 Hz and decay 100-1000 ms.
fn fixture() -> (PatchEditor, CompositeId) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches/composition");
    let mut editor = PatchEditor::from_log(kabl_core::load(&dir).expect("patch"));
    let id = composites::encapsulate(
        &mut editor,
        [FILTER, ENV].into(),
        Default::default(),
        "Tone",
    )
    .unwrap();
    let mut c = editor.state().composites[&id].clone();
    let key = c.next_interface;
    c.next_interface += 1;
    c.controls.insert(
        key,
        Exposure {
            label: "Tone".into(),
            target: PortRef::Param {
                id: FILTER,
                param: "cutoff_hz".into(),
            },
            also: vec![PortRef::Param {
                id: ENV,
                param: "decay_ms".into(),
            }],
            mapping: Some(Mapping {
                default: None,
                display: lin(0.0, 10.0),
                unit: String::new(),
                scales: vec![lin(200.0, 2000.0), lin(100.0, 1000.0)],
            }),
        },
    );
    composites::set(&mut editor, id, c).unwrap();
    (editor, id)
}

fn value(e: &PatchEditor, id: ModuleId, param: &str) -> f32 {
    let s = e.state();
    let info = registry::info_for(&s.modules[&id].kind).unwrap();
    let p = info.params.iter().find(|p| p.name == param).unwrap();
    routing::base_value(s, id, p)
}

fn control(e: &PatchEditor, id: CompositeId) -> Exposure {
    e.state().composites[&id]
        .controls
        .values()
        .find(|e| e.mapping.is_some())
        .unwrap()
        .clone()
}

#[test]
fn a_drag_moves_every_target_by_its_scale_in_one_undo_step() {
    let (mut editor, id) = fixture();
    let e = control(&editor, id);
    let (before, entries) = (editor.state().clone(), editor.log().entries().len());
    perform::move_mapped(&mut editor, &e, 2.0, true);
    perform::move_mapped(&mut editor, &e, 5.0, false);
    assert_eq!(value(&editor, FILTER, "cutoff_hz"), 1100.0);
    assert_eq!(value(&editor, ENV, "decay_ms"), 550.0);
    assert_eq!(editor.log().entries().len(), entries + 1);
    let after = editor.state().clone();
    assert!(editor.undo());
    assert_eq!(editor.state(), &before);
    assert!(editor.redo());
    assert_eq!(editor.state(), &after);
}

#[test]
fn a_recall_moves_the_other_targets_with_the_first() {
    let (mut editor, id) = fixture();
    let key = *editor.state().composites[&id]
        .controls
        .iter()
        .find(|(_, e)| e.mapping.is_some())
        .unwrap()
        .0;
    let mut c = editor.state().composites[&id].clone();
    let snap = c.next_interface;
    c.next_interface += 1;
    // Cutoff 650 Hz is a quarter of the way: decay follows to 325 ms.
    c.snapshots.push(Snapshot {
        id: snap,
        name: "Dark".into(),
        values: [(key, 650.0)].into(),
        morph_beats: 0.0,
        clock: None,
    });
    composites::set(&mut editor, id, c).unwrap();
    let (before, entries) = (editor.state().clone(), editor.log().entries().len());
    let mut ui = UiState::default();
    assert!(snapshots::recall(&mut editor, &mut ui, id, snap));
    assert_eq!(value(&editor, FILTER, "cutoff_hz"), 650.0);
    assert!((value(&editor, ENV, "decay_ms") - 325.0).abs() < 1e-3);
    assert_eq!(editor.log().entries().len(), entries + 1);
    assert!(editor.undo());
    assert_eq!(editor.state(), &before);
}

/// Deleting the filter leaves decay as the control's target: a snapshot taken at cutoff
/// 650 Hz (a quarter) recalls decay to a quarter of its scale, not to 650 ms.
#[test]
fn a_recall_after_the_first_target_is_deleted_keeps_its_position() {
    let (mut editor, id) = fixture();
    let key = *editor.state().composites[&id]
        .controls
        .iter()
        .find(|(_, e)| e.mapping.is_some())
        .unwrap()
        .0;
    let mut c = editor.state().composites[&id].clone();
    let snap = c.next_interface;
    c.next_interface += 1;
    c.snapshots.push(Snapshot {
        id: snap,
        name: "Dark".into(),
        values: [(key, 650.0)].into(),
        morph_beats: 0.0,
        clock: None,
    });
    composites::set(&mut editor, id, c).unwrap();
    editor.remove_module(FILTER);
    let mut ui = UiState::default();
    assert!(snapshots::recall(&mut editor, &mut ui, id, snap));
    assert!((value(&editor, ENV, "decay_ms") - 325.0).abs() < 1e-3);
}
