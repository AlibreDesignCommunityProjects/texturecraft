//! Opening a project and creating one from a mesh file run on a worker, so the window keeps
//! drawing while a large file is read, its mesh imported and its tangents computed.
//!
//! The open project stays visible and is not touched until the new one is ready: while the load
//! runs, commands are refused and a layer over the window takes the pointer. Cancel drops the
//! load, and a file that cannot be read says why; both leave the project, its undo history and its
//! unsaved changes as they were. The control channel, the CLI and the engine keep the blocking
//! `file.open` and `file.new`; only the desktop window starts a job.

use std::sync::mpsc;
use std::time::Duration;

use serde_json::Value;
use texturecraft_engine::Session;

use crate::{
    TextureCraftApp,
    i18n::{tr, trf},
    state::Mode,
};

/// How often a running load is looked at while nothing else repaints the window
const LOAD_POLL_INTERVAL: Duration = Duration::from_millis(80);

/// What the window does once the project is open.
pub(crate) enum AfterLoad {
    /// Remember the path in the recent projects and show the Painting mode.
    Open { path: String },
    /// Close the New Project window, remember its template and apply what it chose.
    Create,
}

/// A project being read on a worker.
pub(crate) struct LoadJob {
    cmd: &'static str,
    params: Value,
    file_name: String,
    output: mpsc::Receiver<texturecraft_engine::Result<Session>>,
    after: AfterLoad,
    /// A failed load puts the unsaved-changes mark back when "Don't save" had cleared it.
    restore_modified: bool,
    /// Images dropped after the project file in the same drop, for the import queue of the new project.
    images: Vec<std::path::PathBuf>,
}

impl LoadJob {
    /// The text beside the progress bar.
    pub(crate) fn label(&self) -> String {
        let template = if self.cmd == "file.new" { "Creating {name}" } else { "Opening {name}" };
        trf(template, &[("name", &self.file_name)])
    }

    /// Queue `images` for import once this project is open.
    pub(crate) fn queue_when_open(&mut self, images: Vec<std::path::PathBuf>) {
        self.images.extend(images);
    }

    /// Mark that a failed load must leave the project marked as having unsaved changes.
    pub(crate) fn restore_modified_if_it_fails(&mut self) {
        self.restore_modified = true;
    }
}

impl TextureCraftApp {
    /// Start reading `file.open` or `file.new` with `params` on a worker. False, with the reason
    /// shown, when it did not start: another load is running or the parameters are refused.
    pub(crate) fn start_load(&mut self, cmd: &'static str, params: Value, after: AfterLoad) -> bool {
        if self.load_job.is_some() {
            self.toast(tr("A project is already loading"), true);
            return false;
        }

        self.ui.prefs.apply_resource_limits();
        let task = match self.session.load_task(cmd, &params) {
            Ok(task) => task,
            Err(error) => {
                self.toast(error.to_string(), true);
                return false;
            }
        };

        let file_name = task.file_name();
        let output = crate::spawn_worker("texturecraft-load", move || task.run());
        self.load_job = Some(LoadJob { cmd, params, file_name, output, after, restore_modified: false, images: Vec::new() });
        true
    }

    /// Give up on the running load. The worker finishes reading the file, and its result is dropped.
    pub(crate) fn cancel_load(&mut self) {
        if let Some(job) = self.load_job.take() {
            self.toast(trf("Canceled loading {name}", &[("name", &job.file_name)]), false);
        }
    }

    pub(crate) fn poll_load(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.load_job else { return };

        let result = match job.output.try_recv() {
            Ok(result) => result.map_err(|error| error.to_string()),
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(LOAD_POLL_INTERVAL);
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => Err(tr("The project loader stopped").into()),
        };

        let Some(job) = self.load_job.take() else { return };
        match result {
            Ok(next) => {
                if self.run_loaded(job.cmd, job.params, next).is_some() {
                    if !job.images.is_empty() {
                        crate::import_resources::queue_dropped_images(self, job.images, &mut false);
                        crate::import_resources::announce_drop_additions(self, None);
                    }
                    match job.after {
                        AfterLoad::Open { path } => {
                            crate::windows::remember(self, &path);
                            self.ui.mode = Mode::Painting;
                        }
                        AfterLoad::Create => crate::new_project_advanced::complete_create(self),
                    }
                }
            }
            Err(error) => {
                if job.restore_modified {
                    self.session.modified = true;
                }
                self.session.log.warn("Project", error.clone());
                self.toast(error, true);
                if let AfterLoad::Open { path } = &job.after {
                    self.recovery_failed(path);
                }
            }
        }
        self.announce_latest_toast();
    }

    /// Whether a project is loading, so the rest of the window is not editable.
    pub fn loading(&self) -> bool {
        self.load_job.is_some()
    }

    /// A transparent layer over everything but the status bar, which holds the Cancel button.
    /// It takes the pointer, so nothing under it can be edited while the old project waits.
    pub(crate) fn block_input_while_loading(&self, ctx: &egui::Context) {
        const STATUS_BAR_HEIGHT_POINTS: f32 = 22.0;

        if !self.loading() {
            return;
        }

        let mut area = ctx.content_rect();
        area.max.y -= STATUS_BAR_HEIGHT_POINTS;
        egui::Area::new(egui::Id::unique("project_loading_blocker")).order(egui::Order::Foreground).fixed_pos(area.min).interactable(true).show(ctx, |ui| {
            ui.allocate_response(area.size(), egui::Sense::click_and_drag());
        });
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use serde_json::json;

    use super::*;

    const QUAD: &str = "v -1 -1 0\nv 1 -1 0\nv 1 1 0\nv -1 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nf 1/1 2/2 3/3 4/4\n";

    fn harness() -> Harness<'static, TextureCraftApp> {
        let mut session = texturecraft_engine::sample_session(256, 64).unwrap();
        session.modified = true;
        let mut h = Harness::builder()
            .with_size(egui::vec2(1600.0, 960.0))
            .with_context_setup(crate::framework::install_headless)
            .build_eframe(|cc| TextureCraftApp::new(cc, session));

        // Match English labels independently of the system locale
        h.state_mut().ui.prefs.language = "en".into();
        h.run_steps(2);
        h
    }

    /// A load the test finishes by hand: the worker's answer is whatever the test sends.
    fn start_held_load(h: &mut Harness<'_, TextureCraftApp>, cmd: &'static str, after: AfterLoad) -> mpsc::Sender<texturecraft_engine::Result<Session>> {
        let (sender, output) = mpsc::channel();
        let file_name = "wall.obj".to_string();
        h.state_mut().load_job = Some(LoadJob { cmd, params: json!({}), file_name, output, after, restore_modified: false, images: Vec::new() });
        h.run_steps(3);
        sender
    }

    fn new_wall() -> Session {
        Session::from_mesh_bytes("quad.obj", QUAD.as_bytes(), 128, "Wall").unwrap()
    }

    fn open_after() -> AfterLoad {
        AfterLoad::Open { path: "wall.tcraft".into() }
    }

    #[test]
    fn the_window_keeps_drawing_and_offers_cancel_while_a_project_loads() {
        let _language = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut h = harness();
        let (name, revision) = (h.state().session.doc.project.name.clone(), h.state().session.revision);
        let _held = start_held_load(&mut h, "file.open", open_after());

        h.run_steps(5);
        assert!(h.query_by_label("Opening wall.obj").is_some(), "the status bar names the file");
        assert!(h.query_by_label("Cancel").is_some());
        assert_eq!((h.state().session.doc.project.name.as_str(), h.state().session.revision), (name.as_str(), revision));
    }

    #[test]
    fn canceling_keeps_the_project_exactly_as_it_was() {
        let _language = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut h = harness();
        let (name, revision) = (h.state().session.doc.project.name.clone(), h.state().session.revision);
        let sender = start_held_load(&mut h, "file.open", open_after());

        h.get_by_label("Cancel").click();
        h.run_steps(3);
        assert!(h.state().load_job.is_none());
        assert!(sender.send(Ok(new_wall())).is_err(), "nobody is waiting for the result any more");
        h.run_steps(3);

        let session = &h.state().session;
        assert_eq!((session.doc.project.name.as_str(), session.revision, session.modified), (name.as_str(), revision, true));
    }

    #[test]
    fn a_file_that_fails_to_load_says_so_and_changes_nothing() {
        let _language = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut h = harness();
        let (name, revision) = (h.state().session.doc.project.name.clone(), h.state().session.revision);
        let sender = start_held_load(&mut h, "file.open", open_after());

        sender.send(Err(texturecraft_engine::EngineError::BadParams { cmd: "file.open".into(), msg: "cannot read wall.tcraft: gone".into() })).unwrap();
        h.run_steps(3);

        let app = h.state();
        assert!(app.load_job.is_none());
        assert!(app.toasts.last().is_some_and(|toast| toast.error && toast.text.contains("cannot read wall.tcraft")));
        assert_eq!((app.session.doc.project.name.as_str(), app.session.revision, app.session.modified), (name.as_str(), revision, true));
    }

    #[test]
    fn a_finished_load_replaces_the_project() {
        let _language = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut h = harness();
        h.state_mut().ui.mode = Mode::Baking;
        let sender = start_held_load(&mut h, "file.open", open_after());

        sender.send(Ok(new_wall())).unwrap();
        h.run_steps(3);

        let app = h.state();
        assert!(app.load_job.is_none());
        assert_eq!(app.session.doc.project.name, "Wall");
        assert_eq!(app.ui.mode, Mode::Painting);
    }

    #[test]
    fn commands_and_a_second_load_wait_while_a_project_loads() {
        let _language = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut h = harness();
        let revision = h.state().session.revision;
        let _held = start_held_load(&mut h, "file.open", open_after());

        assert!(h.state_mut().run("layer.add.paint", json!({})).is_none(), "the old project cannot be edited");
        assert!(!h.state_mut().start_load("file.open", json!({"path": "other.tcraft"}), open_after()));
        assert_eq!(h.state().session.revision, revision);
        assert!(h.state().load_job.as_ref().is_some_and(|job| job.file_name == "wall.obj"), "the first load goes on");
    }

    #[test]
    fn a_failed_create_after_discarding_changes_keeps_the_unsaved_mark() {
        let _language = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut h = harness();
        let sender = start_held_load(&mut h, "file.new", AfterLoad::Create);
        h.state_mut().load_job.as_mut().unwrap().restore_modified_if_it_fails();
        h.state_mut().session.modified = false;

        sender.send(Err(texturecraft_engine::EngineError::BadParams { cmd: "file.new".into(), msg: "cannot read wall.obj".into() })).unwrap();
        h.run_steps(3);

        assert!(h.state().session.modified);
    }
}
