//! The editor copies its automation lanes into the view, where lesson 8 reads them.
use super::tests::instrument;
use super::*;
use kabl_ui::lessons::{self, Active, Baseline, Cond};

/// Lesson 8 running on its "Give a macro a lane" step over the instrument's document.
fn on_lane_step(c: &mut Control) -> usize {
    let lesson = lessons::all()
        .iter()
        .position(|l| l.id == "kabl-in-a-daw")
        .unwrap();
    let l = &lessons::all()[lesson];
    let step = l
        .steps
        .iter()
        .position(|s| {
            s.done
                == [Cond::AutomationTarget {
                    kind: "macro".into(),
                }]
        })
        .unwrap();
    assert!(l.steps[step].applies(true), "a plugin step");
    let base = Baseline::of(&c.editor, &c.view.automation);
    c.view.lessons.active = Some(Active {
        lesson,
        step,
        editor: c.editor.instance(),
        detached: false,
        base: base.clone(),
        origin: base,
        completed_at: None,
        armed: true,
        done: vec![false; l.steps.len()],
        met_at_start: vec![false; l.steps.len()],
    });
    step
}

fn lane_on(c: &mut Control, module: u64, param: &str) {
    let kind = c.editor.state().modules[&module].kind.clone();
    c.lanes[0].target = Some(automation::Target {
        module,
        kind,
        param: param.into(),
    });
}

#[test]
fn a_lane_on_a_macro_completes_the_lesson_step_and_one_elsewhere_does_not() {
    let p = instrument();
    let mut c = p.shared.control.lock().unwrap();
    assert!(c.view.devices.is_none(), "the plugin view");
    c.editor.add_module("macro", kabl_core::Vec2::default());
    let delay = c.editor.add_module("delay", kabl_core::Vec2::default());
    // The slots filled the way a fresh instrument fills them, macros first, before the step.
    let candidates = automation::candidates(c.editor.state());
    for (lane, target) in c.lanes.iter_mut().zip(candidates) {
        lane.target = Some(target);
    }
    p.shared.copy_lanes(&mut c);
    assert!(
        c.view.automation.iter().any(|l| l.kind == "macro"),
        "the default slots hold a macro"
    );
    let step = on_lane_step(&mut c);
    let Control { editor, view, .. } = &mut *c;
    lessons::frame(editor, view, 0.0);
    let a = view.lessons.active.as_ref().unwrap();
    assert!(!a.done[step], "the default slots");
    assert_eq!(a.step, step);

    lane_on(&mut c, delay, "mix");
    p.shared.copy_lanes(&mut c);
    assert!(
        c.view.automation.iter().any(|l| l.module == delay),
        "the lane reaches the view"
    );
    let Control { editor, view, .. } = &mut *c;
    lessons::frame(editor, view, 0.05);
    assert_eq!(
        view.lessons.active.as_ref().unwrap().step,
        step,
        "a delay lane"
    );

    // Retargeted to another macro.
    let other = c.editor.add_module("macro", kabl_core::Vec2::default());
    lane_on(&mut c, other, "m1");
    p.shared.copy_lanes(&mut c);
    let Control { editor, view, .. } = &mut *c;
    lessons::frame(editor, view, 0.1);
    let a = view.lessons.active.as_ref().unwrap();
    assert!(a.done[step], "a macro lane");
    assert_eq!(a.step, step + 1);
}
