//! Opening a project or creating one from a mesh file away from the window thread.
//!
//! Reading the file, importing the mesh and building the [`Session`] need nothing from the open
//! project, so a desktop window runs them on a worker and swaps the finished session in afterwards
//! with [`adopt_loaded`]. `file.open` and `file.new` run the same task in place, so both ways
//! build the same session.

use std::borrow::Cow;

use serde_json::Value;

use super::native::{absolute, open_path, path_param, read_mesh};
use super::stem_of;
use crate::Result;
use crate::commands::{bad, boolp, u64p};
use crate::session::Session;
use crate::template_cmds::ProjectTemplate;

/// A project or mesh to load, with everything it needs copied out of the session that asked.
pub struct LoadTask {
    source: Source,
}

enum Source {
    Open { path: String },
    New(Box<NewProject>),
}

/// The settings of `file.new`, resolved against the session when the task was made.
struct NewProject {
    path: String,
    name: String,
    resolution: u64,
    uv_tiles: Option<bool>,
    rebuild_uvs: bool,
    keep_cameras: bool,
    template: Option<ProjectTemplate>,
}

impl Session {
    /// The load `file.open {path}` or `file.new {mesh, ...}` asks for, without doing any of it. Bad
    /// parameters and unknown templates are refused here, before any file is read.
    pub fn load_task(&self, cmd: &str, params: &Value) -> Result<LoadTask> {
        const DEFAULT_RESOLUTION_PX: u64 = 2048;

        let source = match cmd {
            "file.open" => Source::Open { path: path_param(params, "path", cmd)?.to_string() },
            "file.new" => {
                let path = path_param(params, "mesh", cmd)?;
                let template = crate::template_cmds::template_param(self, params, cmd)?;
                let resolution =
                    u64p(params, "resolution").or(template.as_ref().map(|template| u64::from(template.resolution))).unwrap_or(DEFAULT_RESOLUTION_PX);
                Source::New(Box::new(NewProject {
                    path: path.to_string(),
                    name: crate::commands::strp(params, "name").map(str::to_string).unwrap_or_else(|| stem_of(path)),
                    resolution,
                    uv_tiles: boolp(params, "uvTiles"),
                    rebuild_uvs: boolp(params, "rebuildUvs").unwrap_or(false),
                    keep_cameras: boolp(params, "importCameras") != Some(false),
                    template,
                }))
            }
            _ => return Err(bad(cmd, "is not a command that loads a project")),
        };
        Ok(LoadTask { source })
    }
}

impl LoadTask {
    /// The name of the file being loaded, for the progress text.
    pub fn file_name(&self) -> String {
        let path = match &self.source {
            Source::Open { path } => path,
            Source::New(new) => &new.path,
        };
        std::path::Path::new(path).file_name().map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned())
    }

    /// Read the file and build the session. Nothing outside the returned session changes, so a
    /// failed load leaves the project that asked for it as it was.
    pub fn run(self) -> Result<Session> {
        match self.source {
            Source::Open { path } => open_path(&path),
            Source::New(new) => {
                let mesh_file = read_mesh("file.new", &new.path)?;
                let mut next = Session::from_mesh_source(
                    &mesh_file.name,
                    Cow::Owned(mesh_file.bytes),
                    u32::try_from(new.resolution).unwrap_or(0),
                    &new.name,
                    new.uv_tiles,
                    new.rebuild_uvs,
                )?;
                next.doc.project.mesh_path = absolute(&new.path);
                next.log.warnings("Importer", mesh_file.warnings);
                if !new.keep_cameras {
                    next.doc.project.cameras.clear();
                }
                if let Some(template) = &new.template {
                    next.apply_template(template);
                }
                Ok(next)
            }
        }
    }
}

/// Make `next`, built by a [`LoadTask`], the open project, and give the reply `file.open` and
/// `file.new` give.
pub fn adopt_loaded(session: &mut Session, next: Session) -> Value {
    session.switch_to(next);
    crate::inspect::session(session)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const QUAD: &str = "v -1 -1 0\nv 1 -1 0\nv 1 1 0\nv -1 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nf 1/1 2/2 3/3 4/4\n";

    fn temp_dir(test: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tc-load-task-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn empty_session() -> Session {
        Session::new_project("old", texturecraft_geom::primitives::material_ball(), "builtin:material_ball", None, 128).unwrap()
    }

    #[test]
    fn a_load_task_can_move_to_a_worker() {
        fn assert_send<T: Send>() {}
        assert_send::<LoadTask>();
        assert_send::<Session>();
    }

    #[test]
    fn a_new_project_task_builds_what_file_new_builds() {
        let dir = temp_dir("new");
        let mesh = dir.join("quad.obj");
        std::fs::write(&mesh, QUAD).unwrap();
        let params = json!({"mesh": mesh.display().to_string(), "resolution": 128, "name": "Wall", "importCameras": false});

        let mut in_place = empty_session();
        crate::execute(&mut in_place, "file.new", &params).unwrap();

        let mut by_task = empty_session();
        let task = by_task.load_task("file.new", &params).unwrap();
        assert_eq!(task.file_name(), "quad.obj");
        let next = task.run().unwrap();
        assert_eq!(by_task.doc.project.name, "old", "building the session leaves the open project alone");
        adopt_loaded(&mut by_task, next);

        assert_eq!(by_task.doc.project.name, "Wall");
        assert_eq!(by_task.doc.project.name, in_place.doc.project.name);
        assert_eq!(by_task.doc.project.mesh_path, in_place.doc.project.mesh_path);
        assert_eq!(by_task.doc.project.texture_sets.len(), in_place.doc.project.texture_sets.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_open_task_builds_what_file_open_builds() {
        let dir = temp_dir("open");
        let mesh = dir.join("quad.obj");
        std::fs::write(&mesh, QUAD).unwrap();
        let saved = dir.join("wall.tcraft");
        let mut source = Session::from_mesh_bytes("quad.obj", QUAD.as_bytes(), 128, "Wall").unwrap();
        super::super::native::save_to(&mut source, &saved.display().to_string(), true).unwrap();
        let params = json!({"path": saved.display().to_string()});

        let mut in_place = empty_session();
        crate::execute(&mut in_place, "file.open", &params).unwrap();

        let mut by_task = empty_session();
        let next = by_task.load_task("file.open", &params).unwrap().run().unwrap();
        adopt_loaded(&mut by_task, next);

        assert_eq!(by_task.doc.project.name, "Wall");
        assert_eq!(by_task.path, in_place.path);
        assert!(!by_task.modified);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_cannot_be_read_fails_and_leaves_the_session_alone() {
        let dir = temp_dir("missing");
        let missing = dir.join("nothing.tcraft").display().to_string();
        let session = empty_session();
        let (revision, name) = (session.revision, session.doc.project.name.clone());

        for (cmd, params) in [("file.open", json!({"path": missing})), ("file.new", json!({"mesh": missing}))] {
            let error = session.load_task(cmd, &params).unwrap().run().err().expect("a missing file does not load");
            assert!(!error.to_string().is_empty(), "{cmd} says why");
        }
        assert_eq!((session.revision, session.doc.project.name.as_str()), (revision, name.as_str()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_parameters_are_refused_before_any_file_is_read() {
        let session = empty_session();
        assert!(session.load_task("file.open", &json!({})).is_err(), "a path is required");
        assert!(session.load_task("file.new", &json!({"mesh": " "})).is_err(), "a mesh is required");
        assert!(session.load_task("file.new", &json!({"mesh": "a.obj", "template": "no such template"})).is_err());
        assert!(session.load_task("file.save", &json!({})).is_err(), "only opening and creating load");
    }
}
