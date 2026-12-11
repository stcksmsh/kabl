//! Double-clicking a composite's face control, as the player resets a knob, in a headless
//! frame of the whole UI.
use egui::{Event, PointerButton, Pos2, RawInput, Rect};
use kabl_core::CompositeId;
use kabl_ui::{show, PatchEditor, UiState};

/// Draws `n` frames of the whole UI at 1440x900 from time `t`, the first with `events`.
fn frames(
    e: &mut PatchEditor,
    ui: &mut UiState,
    ctx: &egui::Context,
    t: &mut f64,
    n: usize,
    mut events: Vec<Event>,
) {
    let size = egui::vec2(1440.0, 900.0);
    for _ in 0..n {
        ctx.begin_pass(RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(*t),
            events: std::mem::take(&mut events),
            ..Default::default()
        });
        *t += 1.0 / 60.0;
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::new("root"),
            egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, size)),
        );
        show(e, ui, &mut root);
        // The frame's output is not inspected: the tests read the patch.
        drop(ctx.end_pass());
    }
}

/// Double-clicks the face control of card `id` labelled `label`.
pub fn double_click(e: &mut PatchEditor, id: CompositeId, label: &str) {
    let key = *e.state().composites[&id]
        .controls
        .iter()
        .find(|(_, x)| x.label == label)
        .unwrap_or_else(|| panic!("no control {label}"))
        .0;
    let (ctx, mut ui, mut t) = (egui::Context::default(), UiState::default(), 0.0);
    frames(e, &mut ui, &ctx, &mut t, 3, Vec::new());
    let hit = format!("composite:{id}:control:{key}");
    let at = ui
        .hits
        .get(&hit)
        .unwrap_or_else(|| panic!("{label} on the face"))
        .center();
    frames(e, &mut ui, &ctx, &mut t, 1, vec![Event::PointerMoved(at)]);
    for _ in 0..2 {
        for pressed in [true, false] {
            let press = Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frames(e, &mut ui, &ctx, &mut t, 1, vec![press]);
        }
    }
    frames(e, &mut ui, &ctx, &mut t, 2, Vec::new());
}
