//! The "Use IOR for specular reflection" shader setting persists with projects and templates
//! and stays off for projects and templates without it (texturecraft #749).

use std::io::{Cursor, Write};

use serde_json::json;
use texturecraft_engine::{Session, execute, geom::primitives};
use zip::{ZipWriter, write::SimpleFileOptions};

const IOR: f32 = 1.8;

fn session() -> Session {
    Session::new_project("Ior", primitives::sphere(1.0, 16, 8), "builtin:sphere", None, 128).unwrap()
}

#[test]
fn undoing_a_stroke_keeps_the_current_shader_and_display() {
    let mut session = session();
    execute(&mut session, "layer.add.paint", &json!({})).unwrap();
    let before = session.history_labels();
    session.begin_stroke_uv([0.5, 0.5].into(), 1.0).unwrap();
    session.end_stroke().unwrap();
    let painted = session.history_labels();
    assert_ne!(before, painted);
    execute(&mut session, "display.set", &json!({"ior": 2.0, "environment": "Night", "exposure": 2.0, "postEffects": true})).unwrap();
    let edited = session.doc.project.display.clone();

    session.undo().unwrap();

    assert_eq!(session.history_labels(), before);
    assert_eq!(session.doc.project.display, edited);

    execute(&mut session, "display.set", &json!({"exposure": -1.0})).unwrap();
    session.redo().unwrap();

    assert_eq!(session.history_labels(), painted);
    assert_eq!(session.doc.project.display.env_exposure, -1.0);
    assert_eq!(session.doc.project.display.ior, edited.ior);
}

#[test]
fn shader_history_leaves_layers_and_lighting_alone() {
    let mut session = session();
    let initial = session.doc.project.display.ior;
    execute(&mut session, "display.set", &json!({"ior": 1.8})).unwrap();
    execute(&mut session, "display.set", &json!({"ior": 2.0, "merge": true})).unwrap();
    execute(&mut session, "layer.add.fill", &json!({})).unwrap();
    let layer = session.selected_layer();
    execute(&mut session, "display.set", &json!({"environment": "Night"})).unwrap();

    execute(&mut session, "shader.undo", &json!({})).unwrap();

    assert_eq!(session.doc.project.display.ior, initial);
    assert_eq!(session.doc.project.display.environment, "Night");
    assert_eq!(session.selected_layer(), layer);
    assert!(session.can_undo());
    assert!(execute(&mut session, "shader.undo", &json!({})).is_err());

    session.undo().unwrap();
    execute(&mut session, "shader.redo", &json!({})).unwrap();

    assert_eq!(session.doc.project.display.ior, 2.0);
    assert!(session.can_redo());
    execute(&mut session, "shader.undo", &json!({})).unwrap();
    execute(&mut session, "display.set", &json!({"parallax": true})).unwrap();
    assert!(execute(&mut session, "shader.redo", &json!({})).is_err());
}

#[test]
fn environment_follows_renames_and_falls_back_when_undo_removes_the_image() {
    let mut session = session();
    execute(&mut session, "display.set", &json!({"environment": "Night"})).unwrap();
    let png = texturecraft_formats::gray16_png(1, 1, [0.5].into_iter()).unwrap();
    let name = session.import_resource_bytes("sky.png", png).unwrap();
    let renamed = execute(&mut session, "resource.rename", &json!({"name": name, "to": "sunset"})).unwrap()["name"].as_str().unwrap().to_string();
    execute(&mut session, "display.set", &json!({"environment": format!("resource:{renamed}"), "exposure": 1.0})).unwrap();

    session.undo().unwrap();
    assert_eq!(session.doc.project.display.environment_resource(), Some(name.as_str()));
    session.redo().unwrap();
    assert_eq!(session.doc.project.display.environment_resource(), Some(renamed.as_str()));
    session.undo().unwrap();
    session.undo().unwrap();

    let display = &session.doc.project.display;
    assert!(texturecraft_engine::core::project::ENVIRONMENTS.contains(&display.environment.as_str()));
    assert_eq!(display.env_exposure, 1.0);
}

fn opt_in(session: &mut Session) {
    execute(session, "display.set", &json!({"iorSpecular": true, "ior": IOR})).unwrap();
}

fn new_project_uses_ior_specular(session: &mut Session, template: &str) -> bool {
    execute(session, "project.new", &json!({"template": template})).unwrap();
    session.doc.project.display.ior_specular
}

#[test]
fn the_opt_in_survives_save_and_reopen() {
    let mut session = session();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("ior.tcraft");
    opt_in(&mut session);

    execute(&mut session, "file.saveAs", &json!({"path": path})).unwrap();
    execute(&mut session, "project.new", &json!({})).unwrap();
    let new_project_uses_it = session.doc.project.display.ior_specular;
    execute(&mut session, "file.open", &json!({"path": path})).unwrap();

    assert!(!new_project_uses_it, "a new project starts with the setting off");
    let display = &session.doc.project.display;
    assert!(display.ior_specular);
    assert_eq!(display.ior, IOR);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_older_save_cannot_clear_ior_specular_changes() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("ior.tcraft");

    for params in [json!({"iorSpecular": false}), json!({"ior": 2.0}), json!({"specGloss": true})] {
        let mut session = session();
        opt_in(&mut session);
        let save = session.save_task(path.to_str().unwrap(), true);

        execute(&mut session, "display.set", &params).unwrap();
        save.run(None).unwrap().apply(&mut session);

        assert!(session.modified, "the archive predates the edit {params}");
        let archived = texturecraft_engine::file_cmds::open_path(path.to_str().unwrap()).unwrap();
        assert_ne!(archived.doc.project.display, session.doc.project.display);
    }
}

#[test]
fn a_project_saved_before_the_setting_opens_with_it_off() {
    let mut session = session();
    opt_in(&mut session);
    let mut project = serde_json::to_value(&session.doc.project).unwrap();
    let removed = project["display"].as_object_mut().unwrap().remove("ior_specular");
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    archive.start_file("project.json", SimpleFileOptions::default()).unwrap();
    archive.write_all(&serde_json::to_vec(&project).unwrap()).unwrap();
    let bytes = archive.finish().unwrap().into_inner();

    let older = Session::from_project_bytes(&bytes).unwrap();

    assert_eq!(removed, Some(json!(true)), "the stripped field is the saved setting");
    let display = &older.doc.project.display;
    assert!(!display.ior_specular);
    assert_eq!(display.ior, IOR, "the other shader settings still load");
}

#[test]
fn the_opt_in_survives_a_template_and_other_templates_leave_it_off() {
    let library = tempfile::tempdir().unwrap();
    let mut author = session();
    author.load_templates(library.path().to_path_buf());
    opt_in(&mut author);
    execute(&mut author, "project.template.save", &json!({"name": "Glass"})).unwrap();

    // A template written before the setting existed
    let older = json!({"name": "Older", "resolution": 128, "ior": IOR});
    std::fs::write(library.path().join("Older.json"), serde_json::to_vec(&older).unwrap()).unwrap();

    let mut user = session();
    let warnings = user.load_templates(library.path().to_path_buf());
    let listed = execute(&mut user, "project.templates", &json!({})).unwrap();

    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(new_project_uses_ior_specular(&mut user, "Glass"));
    assert_eq!(user.doc.project.display.ior, IOR);
    assert!(!new_project_uses_ior_specular(&mut user, "Older"));
    for template in listed.as_array().unwrap() {
        let name = template["name"].as_str().unwrap();
        assert_eq!(template["iorSpecular"], json!(name == "Glass"), "{name}");
        assert_eq!(new_project_uses_ior_specular(&mut user, name), name == "Glass", "{name}");
    }
}
