//! Scene warnings after a successful USD mesh import, separate from ordinary UV diagnostics

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use serde_json::json;
use texturecraft_engine::Session;
use texturecraft_ui_egui::TextureCraftApp;

use super::temp_dir::TempDir;

const TRIANGLE: &str = r#"#usda 1.0
def Mesh "Visible" {
    int[] faceVertexCounts = [3]
    int[] faceVertexIndices = [0, 1, 2]
    point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0)]
}
"#;
const OMITTED: &str = r#"def Xform "Chair" (
    prepend references = [</MissingLeg>, @./seat.usda@</Seat>]
) {
    variantSet "shape" = {
        "big" { def Mesh "Big" {} }
    }
}
"#;
const TITLE: &str = "Some USD content could not be loaded";

fn harness(session: Session) -> Harness<'static, TextureCraftApp> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 900.0))
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, session));
    h.state_mut().ui.prefs.language = "en".into();
    h.run_steps(4);
    h
}

#[test]
fn usd_warnings_are_announced_once_and_can_be_dismissed_or_opened_in_the_log() {
    let dir = TempDir::new("usd-notice");
    let path = dir.join("scene.usda");
    std::fs::write(&path, format!("{TRIANGLE}{OMITTED}")).unwrap();
    let mut h = harness(texturecraft_engine::sample_session(128, 64).unwrap());
    h.state_mut().run("file.new", json!({"mesh": path, "resolution": 128})).unwrap();
    h.run_steps(4);
    assert_eq!(h.state().session.mesh.triangle_count(), 1);
    let notice = h.get(by().label_contains(TITLE));
    assert_eq!(notice.accesskit_node().live(), egui::accesskit::Live::Polite);
    let text = notice.accesskit_node().value().unwrap();
    assert!(text.contains("MissingLeg") && text.contains("external references") && text.contains("variant sets"), "{text}");
    assert!(!text.contains("unwrap"));
    assert!(h.state().toasts.iter().any(|t| t.text.starts_with(TITLE) && t.until.is_infinite()));
    h.get_by_label("Dismiss").click();
    h.run_steps(5);
    assert!(h.query(by().label_contains(TITLE)).is_none());

    h.state_mut().run("file.reimportMesh", json!({"path": path})).unwrap();
    h.run_steps(4);
    assert!(h.get(by().label_contains(TITLE)).accesskit_node().value().unwrap().contains("MissingLeg"));
    h.get_by_label("Open Log").click();
    h.run_steps(4);
    assert!(h.query(by().label_contains(TITLE)).is_none());
    assert!(h.state().session.log.iter().any(|entry| entry.message.contains("MissingLeg")));
}

#[test]
fn usd_warnings_open_log_restores_full_details_after_general_is_cleared() {
    use texturecraft_engine::log::USD_SOURCE;
    use texturecraft_ui_egui::docking::Panel;

    let mut scene = TRIANGLE.to_owned();
    for index in 0..40 {
        scene.push_str(&format!("def Mesh \"Skipped{index}\" {{}}\n"));
    }
    let session = Session::from_mesh_bytes("many.usda", scene.as_bytes(), 128, "scene").unwrap();
    let warnings = |s: &Session| s.log.iter().filter(|e| e.source == USD_SOURCE).map(|e| e.message.clone()).collect::<Vec<_>>();
    let original = warnings(&session);
    assert_eq!(original.len(), 40);
    let mut h = harness(session);
    let preview = h.get(by().label_contains(TITLE));
    assert!(!preview.accesskit_node().value().unwrap().contains(original.last().unwrap().as_str()));

    h.state_mut().session.log.info("Importer", "Clear this line too");
    h.state_mut().ui.dock.focus(Panel::Log);
    h.run_steps(5);
    // The status bar repeats the last line below the log
    h.get_all_by_label("[Importer] Clear this line too").min_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).unwrap().click_secondary();
    h.run_steps(4);
    h.get_by_label("Clear").click();
    h.run_steps(4);
    assert!(warnings(&h.state().session).is_empty());

    h.get_by_label("Open Log").click();
    h.run_steps(4);
    assert_eq!(warnings(&h.state().session), original);
    assert!(!h.state().session.log.iter().any(|entry| entry.contains("Clear this line too")));
    assert!(h.query(by().label_contains(TITLE)).is_none());
}

#[test]
fn usd_warnings_follow_the_stored_mesh_and_leave_with_it() {
    let scene = format!("{TRIANGLE}{OMITTED}");
    let session = Session::from_mesh_bytes("scene.USD", scene.as_bytes(), 128, "scene").unwrap();
    let mut h = harness(Session::from_project_bytes(&session.to_project_bytes().unwrap()).unwrap());
    assert!(h.get(by().label_contains(TITLE)).accesskit_node().value().unwrap().contains("MissingLeg"));
    h.state_mut().run("file.reimportMesh", json!({})).unwrap();
    h.run_steps(4);
    assert_eq!(h.query_all(by().label_contains(TITLE)).count(), 1);
    let clean = Session::from_mesh_bytes("plain.usda", TRIANGLE.as_bytes(), 128, "plain").unwrap();
    h.state_mut().session.switch_to(clean);
    h.run_steps(4);
    assert!(h.query(by().label_contains(TITLE)).is_none(), "generating UVs alone does not mean USD content was skipped");
}

#[test]
fn usd_warnings_do_not_include_mixed_uv_diagnostics() {
    let second = r#"def Mesh "Mapped" {
    int[] faceVertexCounts = [3]
    int[] faceVertexIndices = [0, 1, 2]
    point3f[] points = [(2, 0, 0), (3, 0, 0), (2, 1, 0)]
    texCoord2f[] primvars:st = [(0, 0), (1, 0), (0, 1)] (
        interpolation = "vertex"
    )
}
"#;
    let scene = format!("{TRIANGLE}{second}");
    let session = Session::from_mesh_bytes("mixed.usda", scene.as_bytes(), 128, "scene").unwrap();
    assert!(session.log.iter().any(|entry| entry.message.contains("some polygons have no UVs")));
    let h = harness(session);
    assert!(h.query(by().label_contains(TITLE)).is_none());
}
