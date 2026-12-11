//! The Microsoft Store build (feature `store`): the standalone app only, so it points to the
//! kabl website for the VST3 and CLAP plugins: a one-time note on the first launch of a profile
//! and a permanent "Install plugins..." item in the settings menu.
//!
//! The code is compiled in every build so the default build lints and tests it; only the
//! standalone start-up turns it on (`UiState::store` from `STORE_BUILD`). The plugin never does.

use crate::kit::g4::{self, Size};
use crate::kit::{self, Tone};
use crate::style::Role;
use crate::UiState;

/// True in a build with the `store` feature.
pub const STORE_BUILD: bool = cfg!(feature = "store");

/// The page that links to the Windows plugin installer (VST3/CLAP).
pub const PLUGINS_URL: &str = "https://kostavukicevic.com/kabl/win-plugins/";

pub const MENU_LABEL: &str = "Install plugins...";
pub const MENU_TIP: &str = "Get the VST3 and CLAP plugins for your DAW";
pub const NOTE_TITLE: &str = "Plugins are a separate download";
pub const NOTE_BODY: &str = "This is the standalone kabl app. To play kabl inside your DAW as a \
     VST3 or CLAP plugin, install the plugins from the kabl website. The link is always in the \
     settings menu under Install plugins...";

/// The first-run note is due: a Store build whose profile has not dismissed it. Without a
/// library (no profile to read) it shows once per session.
pub fn note_due(ui: &UiState) -> bool {
    ui.store && !ui.store_note_seen && ui.library.as_ref().is_none_or(|l| !l.prefs.store_note_seen)
}

/// Asks the system browser for the plugins page.
pub fn open_page(ctx: &egui::Context) {
    ctx.open_url(egui::OpenUrl::new_tab(PLUGINS_URL));
}

/// Marks the note seen for this session and, when `remember`, in `library.json`. A failed write
/// is logged, never fatal: the note stays dismissed for this session.
fn dismiss(ui: &mut UiState, remember: bool) {
    ui.store_note_seen = true;
    if let Some(lib) = ui.library.as_mut().filter(|_| remember) {
        lib.prefs.store_note_seen = true;
        if let Some(e) = lib.save_prefs() {
            log::warn!(target: "app", "plugins note: {e}");
        }
    }
}

/// The one-time note, over everything else (lesson 00's Start card included). Open the page, OK
/// and the title bar's close button dismiss it for good. Esc and a click on the backdrop (which
/// may be a click meant for the Start card behind it) only hide it for this session.
pub fn note(ctx: &egui::Context, ui_state: &mut UiState) {
    if !note_due(ui_state) {
        return;
    }
    let st = ui_state.style.clone();
    let st = &*st;
    let mut hits: Vec<(&str, egui::Rect)> = Vec::new();
    let (mut open, mut ok) = (false, false);
    let closed = g4::modal_framed_close(
        ctx,
        st,
        "dlg-store-note",
        Size::S,
        NOTE_TITLE,
        |ui| {
            kit::paragraph(ui, st, Role::Body, Tone::Text2, NOTE_BODY);
        },
        |_| {},
        |ui| {
            // Right to left: the primary action sits last, at the right edge.
            let r = ui.add(kit::Button::new(st, "Open the page").g4(32.0).primary());
            hits.push(("store-note:open", r.rect));
            open = r.clicked();
            let r = ui.add(kit::Button::new(st, "OK").g4(32.0));
            hits.push(("store-note:ok", r.rect));
            ok = r.clicked();
        },
    );
    if open {
        open_page(ctx);
    }
    if let Some(r) = closed.x_rect {
        hits.push(("store-note:close", r));
    }
    let remember = open || ok || closed.x;
    if remember || closed.dismissed {
        dismiss(ui_state, remember);
    }
    for (k, r) in hits {
        ui_state.record(k.into(), r);
    }
}
