//! After a run that did not close normally, a dialog offers the autosave copies it left that may hold work their saved
//! projects lack: recover one, show it in its folder, or discard it. What is left unanswered is offered again. Opening
//! a saved project offers its own such copies the same way

use std::collections::HashSet;
use std::path::Path;

use egui::{Role, Ui, WidgetInfo};
use serde_json::json;
use texturecraft_engine::autosave_cmds::{AutosaveCopy, current_copy_version, newer_copies_of, recovery_copies};
use texturecraft_engine::copy_claim::CopyClaim;
use texturecraft_engine::session_marker::SessionMarker;

use crate::autosave_name::project_stem;
use crate::i18n::{tr, trf};
use crate::recovery_opening::RecoveryOpening;
use crate::recovery_request::RecoveryRequest;
use crate::widgets::primary_button;
use crate::{TextureCraftApp, user_dir};

/// The dialog's first width
const DIALOG_WIDTH_POINTS: f32 = 420.0;
/// The most height the list takes before it scrolls
const LIST_HEIGHT_POINTS: f32 = 280.0;
/// Bound layout and accessibility work per frame while keeping every copy reachable by keyboard
const COPIES_PER_PAGE: usize = 16;
/// Stable egui layer for the recovery dialog and its keyboard controls
const DIALOG_ID: &str = "autosave_recovery";

/// The interrupted runs this app has taken on, and the copies of theirs still unanswered
pub(crate) struct AutosaveRecovery {
    markers: Vec<SessionMarker>,
    copies: Vec<AutosaveCopy>,
    /// Names that need the copy suffix to distinguish their actions
    shared_names: HashSet<String>,
    /// Closed by Not now: the copies stay unanswered
    closed: bool,
    /// The path of the copy waiting for the answer to its delete question
    deleting: Option<String>,
    page: usize,
    /// The row whose safest answer should take keyboard focus on the next frame
    focus_row: Option<usize>,
    /// The copy being opened: the dialog says so for a frame before the app stops to read it
    opening: Option<RecoveryOpening>,
    /// The name of the saved project whose historical copies are listed
    opened_project: Option<String>,
}

impl TextureCraftApp {
    /// Mark this run in the autosave folder and offer what interrupted runs left there. The desktop app calls this
    /// once at startup; scripted runs do not, so no dialog covers their window
    pub fn watch_sessions(&mut self) {
        if self.session_recovery_enabled {
            return;
        }

        self.session_recovery_enabled = true;
        let folder = user_dir(crate::autosave_name::AUTOSAVE_DIR);
        if let Err(error) = self.ensure_session_marker(&folder) {
            log::warn!("could not mark this session for recovery: {error}");
            self.toast(trf("Automatic recovery may be unavailable for this session: {error}", &[("error", &error)]), true);
            self.announce_latest_toast();
        }

        match AutosaveRecovery::of(&folder) {
            Ok(recovery) => self.autosave_recovery = recovery,
            Err(error) => {
                log::warn!("could not look for interrupted sessions and their autosaves: {error}");
                self.toast(trf("Could not look for unsaved work: {error}", &[("error", &error)]), true);
                self.announce_latest_toast();
            }
        }

        // A restart after a GPU reset may already have opened one of the offered copies
        if let Some(opened) = self.startup_autosave.take() {
            self.answer_recovery(&opened);
        }

        self.offer_newer_copies();
    }

    /// Retry a failed startup marker before choosing and tagging an autosave
    pub(crate) fn ensure_session_marker(&mut self, folder: &Path) -> std::io::Result<()> {
        if self.session_recovery_enabled && self.session_marker.is_none() {
            self.session_marker = Some(SessionMarker::start(folder)?);
        }

        Ok(())
    }

    /// A normal quit: retire this run's marker and those of the interrupted runs whose copies were all answered
    pub fn finish_session(&mut self) {
        if let Some(marker) = self.session_marker.take() {
            retire(marker);
        }

        if let Some(mut recovery) = self.autosave_recovery.take() {
            retire_answered(&mut recovery.markers, &recovery.copies);
        }
    }

    /// Remove the answered copy and report whether it belonged to the recovery list
    pub(crate) fn answer_recovery(&mut self, path: &Path) -> bool {
        let Some(recovery) = &mut self.autosave_recovery else { return false };
        let Some(index) = recovery.copies.iter().position(|copy| Path::new(&copy.path) == path) else { return false };

        recovery.copies.remove(index);
        if recovery.deleting.as_deref().is_some_and(|asked| Path::new(asked) == path) {
            recovery.deleting = None;
        }

        recovery.focus(index.min(recovery.copies.len().saturating_sub(1)));
        true
    }

    /// Offer the autosave copies of the saved project just opened that may hold work its file lacks, as after an
    /// interrupted run. The desktop app only: scripted runs never watch the sessions
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn offer_newer_copies(&mut self) {
        let Some(project) = self.session.path.as_deref().filter(|_| self.session_recovery_enabled) else { return };

        let folder = user_dir(crate::autosave_name::AUTOSAVE_DIR);
        let own_run = self.session_marker.as_ref().map(SessionMarker::id);
        let recovery = self.autosave_recovery.get_or_insert_with(|| AutosaveRecovery::new(Vec::new(), Vec::new()));
        if let Err(error) = recovery.offer_project(&folder, Path::new(project), &self.session.doc.project.name, own_run) {
            log::warn!("could not look for autosave copies of {project}: {error}");
            self.toast(trf("Could not look for unsaved work: {error}", &[("error", &error)]), true);
            self.announce_latest_toast();
        }
    }

    /// Restore keyboard focus and announce an error after an attempted recovery
    pub(crate) fn recovery_failed(&mut self, path: &str) {
        if let Some(recovery) = &mut self.autosave_recovery
            && !recovery.closed
            && let Some(index) = recovery.copies.iter().position(|copy| copy.path == path)
        {
            recovery.focus(index);
            self.announce_latest_toast();
        }
    }
}

fn retire(marker: SessionMarker) {
    if let Err(error) = marker.retire() {
        log::warn!("could not remove a session marker: {error}");
    }
}

/// Retire markers with no unanswered copies, leaving the others locked for their caller
fn retire_answered(markers: &mut Vec<SessionMarker>, copies: &[AutosaveCopy]) {
    let outstanding: HashSet<&str> = copies.iter().filter_map(|copy| copy.session.as_deref()).collect();
    for marker in markers.extract_if(.., |marker| !outstanding.contains(marker.id())) {
        retire(marker);
    }
}

impl AutosaveRecovery {
    /// Offer newer copies left by interrupted runs. A marker with nothing to offer is retired.
    /// A listing error releases the locks and leaves the markers for a later start.
    fn of(folder: &Path) -> std::io::Result<Option<Self>> {
        let mut markers = SessionMarker::claim_interrupted(folder)?;
        if markers.is_empty() {
            return Ok(None);
        }

        let interrupted: HashSet<&str> = markers.iter().map(SessionMarker::id).collect();
        let mut offered = recovery_copies(folder, &interrupted)?;
        offered.shrink_to_fit();
        retire_answered(&mut markers, &offered);

        Ok((!offered.is_empty()).then(|| Self::new(markers, offered)))
    }

    fn new(markers: Vec<SessionMarker>, copies: Vec<AutosaveCopy>) -> Self {
        let shared_names = shared_names(&copies);
        Self { markers, copies, shared_names, closed: false, deleting: None, page: 0, focus_row: Some(0), opening: None, opened_project: None }
    }

    fn offer_project(&mut self, folder: &Path, project: &Path, name: &str, own_run: Option<&str>) -> std::io::Result<()> {
        let claimed: HashSet<&str> = self.markers.iter().map(SessionMarker::id).collect();
        let listed: HashSet<&str> = self.copies.iter().filter(|copy| run_is_claimed(copy, &claimed)).map(|copy| copy.path.as_str()).collect();
        let mut checked_runs = HashSet::new();
        let mut new_markers = Vec::new();
        let mut project_copies = Vec::new();
        let mut focus_path = None;

        for copy in newer_copies_of(folder, project)? {
            if own_run.is_some() && copy.session.as_deref() == own_run {
                continue;
            }

            if run_is_claimed(&copy, &claimed) {
                // Only offer the rows still unanswered from an already claimed run
                if listed.contains(copy.path.as_str()) {
                    focus_path.get_or_insert_with(|| copy.path.clone());
                }
            } else if let Some(run) = copy.session.as_deref()
                && SessionMarker::remains(folder, run)
            {
                if checked_runs.insert(run.to_owned())
                    && let Some(marker) = SessionMarker::claim_run(folder, run)?
                {
                    focus_path.get_or_insert_with(|| copy.path.clone());
                    new_markers.push(marker);
                }
            } else if CopyClaim::is_available(Path::new(&copy.path))? {
                focus_path.get_or_insert_with(|| copy.path.clone());
                project_copies.push(copy);
            }
        }

        let has_project_copies = !project_copies.is_empty();
        if !new_markers.is_empty() {
            // Retirement needs every unanswered copy from the newly claimed runs
            let new_runs = new_markers.iter().map(SessionMarker::id).collect();
            let interrupted_copies = recovery_copies(folder, &new_runs)?;
            retire_answered(&mut new_markers, &interrupted_copies);
            project_copies.extend(interrupted_copies);
        }

        if focus_path.is_none() && listed.len() == self.copies.len() {
            return Ok(());
        }

        if listed.is_empty() {
            self.copies = project_copies;
        } else {
            // A different writer can reuse the path of a discarded interrupted copy
            let replaced: HashSet<_> = project_copies.iter().map(|copy| copy.path.as_str()).filter(|path| listed.contains(path)).collect();
            self.copies.retain(|copy| run_is_claimed(copy, &claimed) && !replaced.contains(copy.path.as_str()));
            self.copies.splice(..0, project_copies);
        }

        self.markers.extend(new_markers);
        self.opened_project = has_project_copies.then(|| name.to_owned());
        self.shared_names = shared_names(&self.copies);
        self.deleting = None;
        self.opening = None;
        if focus_path.is_some() {
            self.closed = false;
        }

        self.focus(focus_path.and_then(|path| self.copies.iter().position(|copy| copy.path == path)).unwrap_or(0));

        Ok(())
    }

    fn focus(&mut self, index: usize) {
        self.page = index / COPIES_PER_PAGE;
        self.focus_row = Some(index);
    }

    fn owns_run(&self, copy: &AutosaveCopy) -> bool {
        self.markers.iter().any(|marker| Some(marker.id()) == copy.session.as_deref())
    }

    fn cancel_discard(&mut self) {
        if let Some(path) = self.deleting.take()
            && let Some(index) = self.copies.iter().position(|copy| copy.path == path)
        {
            self.focus(index);
        }
    }
}

fn run_is_claimed(copy: &AutosaveCopy, claimed: &HashSet<&str>) -> bool {
    copy.session.as_deref().is_some_and(|run| claimed.contains(run))
}

/// Find collisions across all pages once so a row keeps the same name as other copies are answered
fn shared_names(copies: &[AutosaveCopy]) -> HashSet<String> {
    let mut seen = HashSet::new();
    let mut shared = HashSet::new();
    for copy in copies {
        let name = project_stem(&copy.name);
        if !seen.insert(name) && !shared.contains(name) {
            shared.insert(name.to_owned());
        }
    }

    shared
}

/// Whether the dialog is on screen
pub(crate) fn visible(app: &TextureCraftApp) -> bool {
    app.autosave_recovery.as_ref().is_some_and(|recovery| !recovery.closed && !recovery.copies.is_empty())
}

/// Whether another surface owns Escape while the recovery window is open
pub(crate) fn escape_taken(app: &TextureCraftApp, ctx: &egui::Context) -> bool {
    let windows = &app.ui.windows;
    let export = &app.ui.export;
    egui::Popup::is_any_open(ctx)
        || ctx.memory(|memory| memory.top_modal_layer().is_some())
        || crate::framework::focused_widget(ctx).and_then(|id| ctx.read_response(id)).is_some_and(|widget| widget.layer_id.id != egui::Id::unique(DIALOG_ID))
        || crate::color_picker::open_window(ctx).is_some()
        || windows.unsaved.is_some()
        || windows.confirm_reset_ui
        || windows.project_config.is_some()
        || windows.import_resources.is_some()
        || export.ask.is_some()
        || export.pending_drop.is_some()
        || app.properties_popup.is_some()
        || app.layer_pick_list.is_some()
        || app.picking_color.is_some()
        || app.picking_id_color.is_some()
        || app.picking_symmetry_plane
        || crate::generator_point_pick::armed(ctx).is_some()
}

/// Route Escape before user shortcuts when recovery owns the key
pub(crate) fn keys_in(app: &mut TextureCraftApp, input: &mut egui::InputState) {
    if !input.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
        return;
    }

    if let Some(recovery) = &mut app.autosave_recovery
        && recovery.opening.is_none()
    {
        if recovery.deleting.is_some() {
            recovery.cancel_discard();
        } else {
            recovery.closed = true;
        }
    }
}

/// Check a selection and return its live archive version
pub(crate) fn checked_version(app: &mut TextureCraftApp, copy: &AutosaveCopy, expected: Option<u64>) -> Option<u64> {
    match current_copy_version(copy) {
        Ok(Some(version)) if expected.is_none_or(|expected| expected == version) => return Some(version),
        Ok(_) => {
            app.toast(trf("{name} has changed since this list was made", &[("name", &project_stem(&copy.name))]), true);
            if expected.is_some() {
                // An interrupted open keeps the original row and returns focus to it
                app.recovery_failed(&copy.path);
            } else {
                app.answer_recovery(Path::new(&copy.path));
                app.announce_latest_toast();
            }
        }
        Err(error) => {
            app.toast(trf("Could not read the autosave copy: {error}", &[("error", &error)]), true);
            app.recovery_failed(&copy.path);
        }
    }

    None
}

pub(crate) fn show(app: &mut TextureCraftApp, ctx: &egui::Context) {
    if !visible(app) || app.ui.windows.unsaved.is_some() {
        return;
    }

    let escape = ctx.input(|input| input.key_pressed(egui::Key::Escape)) && !escape_taken(app, ctx);
    let Some(recovery) = &mut app.autosave_recovery else { return };

    if let Some(opening) = &mut recovery.opening {
        if opening.announced {
            open_copy(app);
            return;
        }

        opening.announced = true;
        ctx.request_repaint();
    }

    let focus_row = recovery.focus_row.take();
    let escape = escape && recovery.opening.is_none();
    let asking = recovery.deleting.is_some();
    let mut open = true;
    let mut not_now = false;
    let mut request = None;

    // Leave the offered copies available while the user works in another project
    crate::windows::tool_dialog(ctx, DIALOG_ID, tr("Recover Unsaved Work"), &mut open).default_width(DIALOG_WIDTH_POINTS).show(ctx, |ui| {
        match (&recovery.opened_project, recovery.markers.is_empty()) {
            (Some(project), true) => ui.label(trf("These autosave copies of {name} may hold work its saved file lacks.", &[("name", project)])),
            (Some(_), false) => ui.label(tr("These autosave copies may hold work your saved projects lack.")),
            (None, _) => ui.label(tr("TextureCraft did not close normally. These autosave copies may hold work your saved projects lack.")),
        };
        ui.separator();

        let pages = recovery.copies.len().div_ceil(COPIES_PER_PAGE);
        if pages > 1 {
            ui.add_enabled_ui(recovery.opening.is_none(), |ui| {
                ui.horizontal(|ui| {
                    let page = recovery.page;
                    let previous = ui.add_enabled(page > 0, egui::Button::new(tr("Previous page"))).clicked();
                    ui.label(trf("Page {page} of {pages}", &[("page", &(page + 1)), ("pages", &pages)]));
                    let next = ui.add_enabled(page + 1 < pages, egui::Button::new(tr("Next page"))).clicked();

                    if previous || next {
                        recovery.deleting = None;
                        let selected_page = if previous { page - 1 } else { page + 1 };
                        recovery.focus(selected_page * COPIES_PER_PAGE);
                    }
                });
            });
        }

        let first = recovery.page * COPIES_PER_PAGE;
        egui::ScrollArea::vertical().id_salt(("recovery_copies", recovery.page)).max_height(LIST_HEIGHT_POINTS).auto_shrink([false, true]).show(ui, |ui| {
            for (index, copy) in recovery.copies.iter().enumerate().skip(first).take(COPIES_PER_PAGE) {
                let deleting = recovery.deleting.as_deref() == Some(copy.path.as_str());
                let opening = recovery.opening.is_some();
                let shared_name = recovery.shared_names.contains(project_stem(&copy.name));
                ui.add_enabled_ui(!opening, |ui| row(ui, index, copy, shared_name, deleting, focus_row == Some(index), &mut request));
                ui.separator();
            }
        });
        if let Some(opening) = &recovery.opening {
            let name = recovery.copies.iter().find(|copy| copy.path == opening.path).map_or_else(String::new, |copy| project_stem(&copy.name).to_owned());
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(trf("Recovering {name}...", &[("name", &name)]));
            });
        } else {
            not_now = ui.button(tr("Not now")).clicked();
        }
    });

    // Escape answers the delete question first, then closes the dialog
    if escape {
        if asking {
            request = Some(RecoveryRequest::Keep);
        } else {
            not_now = true;
        }
    }

    // Keep a pending open until the next frame reads its copy
    if let Some(request) = request {
        answer(app, request);
    } else if (not_now || !open)
        && let Some(recovery) = &mut app.autosave_recovery
        && recovery.opening.is_none()
    {
        recovery.closed = true;
    }
}

/// One copy and its buttons; `focus` moves the keyboard to its safest answer
fn row(ui: &mut Ui, index: usize, copy: &AutosaveCopy, shared_name: bool, deleting: bool, focus: bool, request: &mut Option<RecoveryRequest>) {
    let name = project_stem(&copy.name);
    ui.strong(name);
    ui.label(trf("Autosaved {time}", &[("time", &local_time(&copy.modified))]));
    match &copy.saved_project {
        Some(project) => ui.label(trf("Project: {path}", &[("path", project)])),
        None => ui.label(tr("No known saved project")),
    };

    let action_name = if shared_name { &copy.name } else { name };
    ui.horizontal_wrapped(|ui| {
        if deleting {
            ui.label(tr("Delete this copy? This cannot be undone."));
            if named_button(ui, egui::Button::new(tr("Delete copy")), tr("Delete copy"), action_name).clicked() {
                *request = Some(RecoveryRequest::Discard(index));
            }

            let keep = named_button(ui, egui::Button::new(tr("Cancel")), tr("Cancel"), action_name);
            if focus {
                keep.request_focus();
            }
            if keep.clicked() {
                *request = Some(RecoveryRequest::Keep);
            }

            return;
        }

        let recover = ui.add(primary_button(ui, tr("Recover")));
        name_button(&recover, tr("Recover"), action_name);
        if focus {
            recover.request_focus();
        }
        if recover.clicked() {
            *request = Some(RecoveryRequest::Recover(index));
        }
        if named_button(ui, egui::Button::new(tr("Show in folder")), tr("Show in folder"), action_name).clicked() {
            *request = Some(RecoveryRequest::Show(index));
        }
        if named_button(ui, egui::Button::new(tr("Discard")), tr("Discard"), action_name).clicked() {
            *request = Some(RecoveryRequest::AskToDiscard(index));
        }
    });
}

fn named_button(ui: &mut Ui, button: egui::Button<'_>, label: &str, copy: &str) -> egui::Response {
    let response = ui.add(button);
    name_button(&response, label, copy);
    response
}

/// Every row has the same buttons, so a screen reader hears which copy each acts on
fn name_button(response: &egui::Response, label: &str, copy: &str) {
    let name = format!("{label}: {copy}");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
}

fn answer(app: &mut TextureCraftApp, request: RecoveryRequest) {
    let Some(recovery) = &mut app.autosave_recovery else { return };
    let index = match request {
        RecoveryRequest::Keep => {
            recovery.cancel_discard();
            return;
        }
        RecoveryRequest::Recover(index) | RecoveryRequest::Show(index) | RecoveryRequest::AskToDiscard(index) | RecoveryRequest::Discard(index) => index,
    };
    let Some(copy) = recovery.copies.get(index).cloned() else { return };

    if matches!(request, RecoveryRequest::Recover(_)) {
        // Opening a project stops the app until it is read, so the dialog says what is happening first
        let name = project_stem(&copy.name).to_owned();
        recovery.opening = Some(RecoveryOpening { path: copy.path, announced: false });
        app.toast(trf("Recovering {name}...", &[("name", &name)]), false);
        app.announce_latest_toast();
        return;
    }

    let expected = match request {
        RecoveryRequest::AskToDiscard(_) | RecoveryRequest::Discard(_) if !recovery.owns_run(&copy) => copy.version,
        _ => None,
    };
    let Some(live_version) = checked_version(app, &copy, expected) else { return };

    let Some(recovery) = &mut app.autosave_recovery else { return };
    match request {
        RecoveryRequest::Recover(_) => {}
        RecoveryRequest::Show(_) => {
            let folder = Path::new(&copy.path).parent().map(Path::to_path_buf).unwrap_or_default();
            if let Err(error) = app.file_dialogs.show_folder(&folder) {
                app.toast(trf("Could not show {folder}: {error}", &[("folder", &folder.display()), ("error", &error)]), true);
                app.announce_latest_toast();
            }
        }
        RecoveryRequest::AskToDiscard(_) => {
            // Pin the version when asking so confirmation cannot delete a later replacement
            recovery.copies[index].version = Some(live_version);
            recovery.deleting = Some(copy.path);
            recovery.focus(index);
        }
        RecoveryRequest::Discard(_) => {
            if app.run("project.autosave.discard", json!({ "path": copy.path, "ifVersion": copy.version })).is_some() {
                app.answer_recovery(Path::new(&copy.path));
            } else {
                app.recovery_failed(&copy.path);
            }
        }
        RecoveryRequest::Keep => {}
    }
}

/// Open the copy Recover was pressed for, now that the dialog has said so
fn open_copy(app: &mut TextureCraftApp) {
    let Some(recovery) = &mut app.autosave_recovery else { return };
    let Some(opening) = recovery.opening.take() else { return };
    let Some(index) = recovery.copies.iter().position(|copy| copy.path == opening.path) else { return };
    let copy = recovery.copies[index].clone();

    // Return to this row if the unsaved-changes question is canceled
    recovery.focus(index);

    let expected = if recovery.owns_run(&copy) { None } else { copy.version };
    if let Some(version) = checked_version(app, &copy, expected) {
        crate::windows::recover_path(app, copy, version);
    }
}

/// The RFC 3339 time `modified` in local time, as written when it is not one
fn local_time(modified: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(modified)
        .map_or_else(|_| modified.to_owned(), |time| time.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
}
