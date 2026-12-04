//! "Rename for DAW…": a control's own short name for the host's automation list. It is the
//! module label `daw.<param>`, so it is saved with the patch, is one undo step, and goes with
//! the module. The plugin shows it as `Slot N: <name>` on whatever slot the control has.
use crate::kit::{self, Tone};
use crate::style::Role;
use crate::{PatchEditor, UiState};
use kabl_core::{ModuleId, PatchState};
use kabl_modules::{ParamInfo, Taper};

pub const PREFIX: &str = "daw.";
/// The longest name, in bytes: the cap on a param name a slot may carry, so a custom name is
/// never longer than an automatic one may be.
pub const MAX: usize = 128;
/// The longest label key a saved patch accepts.
const MAX_KEY: usize = 128;

pub fn key(param: &str) -> String {
    format!("{PREFIX}{param}")
}

/// The custom name of control `param` on module `id`, if it has one.
pub fn name<'a>(state: &'a PatchState, id: ModuleId, param: &str) -> Option<&'a str> {
    state.label(id, &key(param))
}

/// Whether `text` can be confirmed as a name: at most [`MAX`] bytes once trimmed.
pub fn fits(text: &str) -> bool {
    text.trim().len() <= MAX
}

/// Sets the custom name (empty = back to the automatic name). Refuses a name over [`MAX`].
/// One undo step, no audio rebuild.
pub fn rename(editor: &mut PatchEditor, id: ModuleId, param: &str, text: &str) -> bool {
    if !fits(text) || key(param).len() > MAX_KEY {
        return false;
    }
    let text = text.trim();
    editor.set_label(
        id,
        &key(param),
        (!text.is_empty()).then(|| text.to_string()),
    );
    true
}

/// Controls a host slot can carry: continuous runtime params (`automation::resolve` in the
/// plugin) whose label key fits a saved patch.
pub fn renamable(kind: &str, param: &ParamInfo) -> bool {
    param.taper != Taper::Stepped
        && kabl_engine::runtime::param_class(kind, param.name)
            == kabl_engine::runtime::ParamClass::Runtime
        && !(kind == "seq" && kabl_modules::builtins::seq::is_step_param(param.name))
        && key(param.name).len() <= MAX_KEY
}

/// The right-click menu over control `param` of module `id`, on the hit rect the control
/// recorded this frame. Hover only: the control under it keeps every click and drag.
pub(crate) fn menu(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &egui::Ui,
    id: ModuleId,
    kind: &str,
    param: &ParamInfo,
) {
    let hit = ui_state
        .frame_hits
        .get(&format!("knob:{id}.{}", param.name));
    let Some(&rect) = hit.filter(|_| renamable(kind, param)) else {
        return;
    };
    let resp = ui.interact(
        rect,
        egui::Id::new(("daw-name-menu", id, param.name)),
        egui::Sense::hover(),
    );
    let open = resp.contains_pointer() && ui.input(|i| i.pointer.secondary_clicked());
    if open {
        ui_state.daw_rename = None;
    }
    let st = ui_state.style.clone();
    let shown = egui::Popup::menu(&resp)
        .open_memory(open.then_some(egui::SetOpenCommand::Bool(true)))
        .at_pointer_fixed()
        .frame(kit::popover_frame(&st))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(240.0)
        .show(|ui| items(editor, ui_state, ui, id, param.name));
    let typing = (ui_state.daw_rename.as_ref()).is_some_and(|r| r.0 == id && r.1 == param.name);
    if shown.is_none() && typing {
        ui_state.daw_rename = None;
    }
}

/// "Rename for DAW…", then in its place the name field and Rename (disabled over [`MAX`]).
pub(crate) fn items(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    id: ModuleId,
    param: &str,
) {
    let st = ui_state.style.clone();
    let st = &*st;
    let (mut text, fresh) = match ui_state.daw_rename.take() {
        Some((i, p, t, fresh)) if i == id && p == param => (t, fresh),
        other => {
            ui_state.daw_rename = other;
            let r = kit::menu_item(ui, st, "Rename for DAW…", false);
            ui_state.record("menu:daw-rename".into(), r.rect);
            if r.clicked() {
                let current = name(editor.state(), id, param).unwrap_or("").to_string();
                ui_state.daw_rename = Some((id, param.to_string(), current, true));
            }
            return;
        }
    };
    kit::label(
        ui,
        st,
        Role::Label,
        Tone::Text2,
        "Name in the DAW (empty = automatic)",
    );
    let r = kit::field(ui, st, &mut text, "", None, Some(220.0));
    ui_state.record("menu:daw-name".into(), r.rect);
    if fresh {
        r.request_focus();
    }
    let ok = fits(&text);
    if !ok {
        kit::label(
            ui,
            st,
            Role::Caption,
            Tone::Warn,
            format!("At most {MAX} bytes"),
        );
    }
    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let b = ui.add(kit::Button::new(st, "Rename").primary().small().enabled(ok));
    ui_state.record("menu:daw-rename-ok".into(), b.rect);
    if ok && (enter || b.clicked()) && rename(editor, id, param, &text) {
        ui.close();
    } else {
        ui_state.daw_rename = Some((id, param.to_string(), text, false));
    }
}

/// The control drawer's line under the header when the inspected control has a custom name.
pub(crate) fn drawer_line(
    state: &PatchState,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    id: ModuleId,
    param: &str,
) {
    let Some(n) = name(state, id, param) else {
        return;
    };
    let st = ui_state.style.clone();
    let r = kit::label(
        ui,
        &st,
        Role::Caption,
        Tone::Text2,
        format!("DAW name: {n}"),
    );
    ui_state.record(format!("daw-name:{id}.{param}"), r.rect);
}
