//! Quitting or replacing the project during a bake asks Stop Bake / Keep Baking (the default); an automatic rebake stops without asking

use crate::TextureCraftApp;
use crate::i18n::{n_, tr};
use crate::property_sheet::paint_keyboard_focus;
use crate::state::Unsaved;
use crate::theme::Tokens;
use crate::widgets::primary_button;

/// The dialog's id, which keeps its place across UI languages
pub(crate) const DIALOG_ID: &str = "bake_running";
/// The progress bar's narrowest width, so the dialog does not shrink to its buttons
const PROGRESS_WIDTH: f32 = 280.0;

/// Why an agent or the control channel may not replace the open project now
pub(crate) const BAKE_RUNNING: &str = "a bake is running, which this would stop: cancel it first (ui.bake.cancel), or ask the person";

pub(crate) const EXIT_PENDING: &str = n_("Answer the project exit prompt before starting another bake");

/// Whether the current project is waiting for a decision about leaving.
pub(crate) fn exit_pending(app: &TextureCraftApp) -> bool {
    app.prompt_project_id == app.session.project_id && (app.ui.windows.bake_running.is_some() || app.ui.windows.unsaved.is_some())
}

/// Whether a bake the person started runs; an automatic rebake is not one
pub(crate) fn holds_project(app: &TextureCraftApp) -> bool {
    app.bake.as_ref().is_some_and(|job| job.rebake.is_none())
}

/// Stop an automatic rebake, then hold `then` behind the question when a bake the person started runs; false when it can go ahead now
pub(crate) fn ask_to_stop(app: &mut TextureCraftApp, then: &Unsaved) -> bool {
    crate::auto_rebake::stop(app);
    if app.bake.is_none() {
        return false;
    }

    app.ui.windows.bake_running = Some(then.clone());
    true
}

/// The question, while one waits; Stop cancels the bake and goes on to the unsaved-changes question or the action
pub(crate) fn show(app: &mut TextureCraftApp, ctx: &egui::Context) {
    let Some(pending) = app.ui.windows.bake_running.clone() else { return };

    // A bake that ended while asked no longer holds anything up
    if app.bake.is_none() {
        app.ui.windows.bake_running = None;
        ctx.data_mut(|data| data.remove::<Option<u64>>(focused_id()));
        go_on(app, ctx, pending);
        return;
    }

    let (body, stop) = wording(&pending);
    let tokens = Tokens::get(ctx);
    let project_id = app.session.project_id;
    let (mut open, mut keep, mut stop_bake) = (true, false, false);
    crate::windows::dialog(ctx, DIALOG_ID, tr("Bake Running"), &mut open).show(ctx, |ui| {
        if let Some(status) = app.bake_status() {
            ui.label(status);
        }
        if let Some(progress) = app.bake_progress() {
            ui.add(egui::ProgressBar::new(progress).desired_width(ui.available_width().max(PROGRESS_WIDTH)).show_percentage());
        }
        ui.label(tr(body));
        ui.add_space(crate::windows::DIALOG_BUTTON_GAP);

        // One row keeps the window to its contents; a bare right-to-left layout fills the screen height
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let keep_button = ui.add(primary_button(ui, tr("Keep Baking")));

                // Keep Baking takes the focus once, when the question appears
                let focused_project = ctx.data_mut(|data| data.get_temp_mut_or_default::<Option<u64>>(focused_id()).replace(project_id));
                if focused_project != Some(project_id) {
                    keep_button.request_focus();
                }

                paint_keyboard_focus(ui, &keep_button, &tokens);
                keep = keep_button.clicked();
                let stop_button = ui.button(tr(stop));
                paint_keyboard_focus(ui, &stop_button, &tokens);
                stop_bake = stop_button.clicked();
            });
        });
        keep |= ui.input(|input| input.key_pressed(egui::Key::Escape));
    });

    if keep || !open || stop_bake {
        ctx.data_mut(|data| data.remove::<Option<u64>>(focused_id()));
    }

    if keep || !open {
        app.ui.windows.bake_running = None;
        #[cfg(not(target_arch = "wasm32"))]
        if pending == Unsaved::Quit {
            app.cancel_close_after_save();
        }
    } else if stop_bake {
        app.ui.windows.bake_running = None;
        app.cancel_bake_for_leaving();
        go_on(app, ctx, pending);
    }
}

/// With the bake gone, `then` asks about unsaved changes or happens
fn go_on(app: &mut TextureCraftApp, ctx: &egui::Context, then: Unsaved) {
    if !crate::windows::ask_to_save(app, then.clone()) {
        crate::windows::go_ahead(app, ctx, then, false);
    }
}

/// The dialog's line and its Stop button for what waits
fn wording(pending: &Unsaved) -> (&'static str, &'static str) {
    match pending {
        Unsaved::Quit => (n_("Quitting stops the bake."), n_("Stop Bake and Quit")),
        Unsaved::CreateProject(_) => (n_("Creating a project stops the bake."), n_("Stop Bake and Create")),
        Unsaved::Command(id) if id == "file.close" => (n_("Closing the project stops the bake."), n_("Stop Bake and Close")),
        _ => (n_("Opening a project stops the bake."), n_("Stop Bake and Open")),
    }
}

/// The project whose Bake Running dialog already gave Keep Baking the focus
fn focused_id() -> egui::Id {
    egui::Id::unique(DIALOG_ID).with("focused")
}
