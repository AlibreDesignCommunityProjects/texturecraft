//! File > Import resources...: the window that collects files and imports them together. File
//! pickers are answered by the override, never shown.

use std::path::{Path, PathBuf};

use egui::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use texturecraft_engine::Session;
use texturecraft_ui_egui::TextureCraftApp;
use texturecraft_ui_egui::file_dialogs::{Answer, Request};

use super::temp_dir::TempDir;

#[path = "../ui_snapshots/dropped_path.rs"]
mod dropped_path;

const TITLE: &str = "Import Resources";
/// The prefix field's tooltip, which is its accessible label.
const PREFIX_HINT: &str = "Put in front of the resource's name. Characters other than letters, digits and _ . - become _";

fn app() -> Harness<'static, TextureCraftApp> {
    let session = Session::new_project("Test", texturecraft_engine::geom::primitives::cube(1.0), "builtin:cube", None, 128).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1600.0, 960.0))
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, session));
    h.state_mut().ui.prefs.language = "en".into();
    h.run_steps(4);

    h
}

fn png(dir: &Path, name: &str) -> PathBuf {
    let file = dir.join(name);
    image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 200, 30, 255])).save(&file).unwrap();

    file
}

fn invoke(h: &mut Harness<'_, TextureCraftApp>) {
    let ctx = h.ctx.clone();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "resource.import");
    h.run_steps(3);
}

fn is_open(h: &Harness<'_, TextureCraftApp>) -> bool {
    h.query_by_label(TITLE).is_some()
}

fn click(h: &mut Harness<'_, TextureCraftApp>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_steps(3);
}

/// Add resources, answered with `files`.
fn add(h: &mut Harness<'_, TextureCraftApp>, files: &[PathBuf]) {
    let files = files.to_vec();
    h.state_mut().file_dialogs.set_override(Some(Box::new(move |_: &Request| Answer::Paths(files.clone()))));
    click(h, "Add resources");
}

/// The dropdowns showing `value` (they have no label, only a value).
fn combos<'h>(h: &'h Harness<'_, TextureCraftApp>, value: &'h str) -> impl Iterator<Item = egui_kittest::Node<'h>> {
    h.get_all_by_role(Role::ComboBox).filter(move |node| node.value().as_deref() == Some(value))
}

fn resources(h: &Harness<'_, TextureCraftApp>) -> Vec<String> {
    h.state().session.doc.resources.keys().cloned().collect()
}

/// Pick `usage` in the dropdown of the `n`th row (the dropdowns show "undefined" until changed).
fn choose_usage(h: &mut Harness<'_, TextureCraftApp>, n: usize, usage: &str) {
    let combo = combos(h, "undefined").nth(n).expect("a usage dropdown");
    combo.click();
    h.run_steps(3);
    h.get_by_label(usage).click();
    h.run_steps(3);
}

#[test]
fn the_menu_opens_the_window_without_importing_or_asking() {
    let mut h = app();
    invoke(&mut h);

    assert!(is_open(&h));
    assert!(resources(&h).is_empty());
    assert!(h.query_by_label("Choose files and assign their roles").is_some());
    assert!(combos(&h, "All files (0)").next().is_some());
    assert!(h.get_by_label("Remove selected resources").accesskit_node().is_disabled(), "nothing is selected");
}

#[test]
fn added_files_are_listed_and_import_keeps_their_names() {
    let dir = TempDir::new("import-resources-add");
    let (a, b) = (png(&dir, "bluenoise.png"), png(&dir, "scratch.png"));
    let mut h = app();
    invoke(&mut h);
    add(&mut h, &[a.clone(), b]);

    assert!(combos(&h, "All files (2)").next().is_some());
    assert!(h.query_by_label("bluenoise.png").is_some() && h.query_by_label("scratch.png").is_some());
    assert!(resources(&h).is_empty(), "adding only lists");

    // The same file twice is one row
    add(&mut h, &[a]);
    assert!(combos(&h, "All files (2)").next().is_some());

    click(&mut h, "Import");
    assert!(!is_open(&h));
    assert_eq!(resources(&h), ["bluenoise.png", "scratch.png"]);
}

#[test]
fn dropped_images_wait_for_a_usage_and_merge_into_the_open_dialog() {
    let dir = TempDir::new("import-resources-drop");
    let alpha = png(&dir, "brush.PNG");
    let texture = png(&dir, "reference.png");
    let mut h = app();

    h.input_mut().dropped_files = vec![dropped_path::handle(alpha.clone())];
    h.run_steps(3);

    assert!(is_open(&h));
    assert!(h.query_by_label("brush.PNG").is_some());
    assert!(resources(&h).is_empty());

    combos(&h, "texture").next().expect("dropped images default to texture").click();
    h.run_steps(3);
    h.get_by_label("alpha").click();
    h.run_steps(3);

    h.input_mut().dropped_files = [alpha, texture.clone(), texture].map(dropped_path::handle).into();
    h.run_steps(3);

    assert!(h.query_by_label("reference.png").is_some());
    assert!(combos(&h, "All files (2)").next().is_some(), "the second drop adds only the new file");
    assert!(resources(&h).is_empty());

    click(&mut h, "Import");

    assert_eq!(resources(&h), ["brush.PNG", "reference.png"]);
    assert_eq!(h.state().session.tool.brush.alpha_image.as_deref(), Some("brush.PNG"));
}

#[test]
fn a_drop_announces_new_rows_once_without_moving_prefix_focus() {
    let dir = TempDir::new("import-resources-drop-announcement");
    let existing = png(&dir, "existing.png");
    let first = png(&dir, "first.png");
    let second = png(&dir, "second.png");
    let mut h = app();
    invoke(&mut h);
    add(&mut h, std::slice::from_ref(&existing));
    h.get_by_role_and_label(Role::TextInput, PREFIX_HINT).click();
    h.run_steps(2);

    let prefix_focus = h.ctx.memory(|memory| memory.focused());
    assert!(h.get_by_role_and_label(Role::TextInput, PREFIX_HINT).is_focused());

    let files = [first.clone(), existing, dir.join("missing.tcmat"), second.clone(), first.clone()];
    h.input_mut().dropped_files = files.map(dropped_path::handle).into();
    h.run_steps(3);

    assert!(combos(&h, "All files (3)").next().is_some());
    assert_eq!(h.ctx.memory(|memory| memory.focused()), prefix_focus);
    let notice = h.query_by_label("Queued 2 files for import").expect("a queue status for the whole drop");
    assert_eq!(notice.accesskit_node().live(), egui::accesskit::Live::Polite);
    assert_eq!(h.query_all_by_label("Queued 2 files for import").count(), 1);
    assert!(h.query_by_label("Queued 1 file for import").is_none());

    h.input_mut().dropped_files = [first, second].map(dropped_path::handle).into();
    h.run_steps(3);

    assert_eq!(h.query_all_by_label("Queued 2 files for import").count(), 1, "dropping only duplicates adds no status");
    assert!(h.query_by_label("Queued 1 file for import").is_none());
    assert!(h.query_by_label("Queued 0 files for import").is_none());
}

#[test]
fn typing_edits_the_same_prefix_after_a_drop_clears_the_filter() {
    let dir = TempDir::new("import-resources-drop-filter-focus");
    let first = png(&dir, "first.png");
    let second = png(&dir, "second.png");
    let new_image = png(&dir, "new.png");
    let mut h = app();
    invoke(&mut h);
    add(&mut h, &[first, second]);
    choose_usage(&mut h, 1, "alpha");
    combos(&h, "All files (2)").next().expect("the usage filter").click();
    h.run_steps(3);
    h.get_by_label("alpha (1)").click();
    h.run_steps(3);
    assert!(h.query_by_label("first.png").is_none());
    assert!(h.query_by_label("second.png").is_some());
    h.get_by_role_and_label(Role::TextInput, PREFIX_HINT).click();
    h.run_steps(2);
    assert!(h.get_by_role_and_label(Role::TextInput, PREFIX_HINT).is_focused());

    h.input_mut().dropped_files = vec![dropped_path::handle(new_image)];
    h.run_steps(3);
    assert!(combos(&h, "All files (3)").next().is_some());
    h.event(egui::Event::Text("edited/".into()));
    h.run_steps(2);
    click(&mut h, "Import");

    assert_eq!(resources(&h), ["edited_second.png", "first.png", "new.png"]);
}

#[test]
fn closing_import_resources_releases_prefix_editors() {
    use egui::cache::{CacheTrait, FramePublisher};
    use egui::text_edit::TextEditState;

    let dir = TempDir::new("import-resources-prefix-editor-lifetime");
    let image = png(&dir, "reference.png");
    let mut h = app();
    let mut editor_ids = Vec::new();
    let mut live_counts = Vec::new();
    let mut closed_counts = Vec::new();
    let editor_count = |ctx: &egui::Context, ids: &[egui::Id]| {
        let persisted = ids.iter().filter(|&&id| TextEditState::load(ctx, id).is_some()).count();
        let cached = ctx.memory_mut(|memory| memory.caches.cache::<FramePublisher<egui::Id, TextEditState>>().len());
        persisted + cached
    };

    for _ in 0..3 {
        invoke(&mut h);
        add(&mut h, std::slice::from_ref(&image));
        h.get_by_role_and_label(Role::TextInput, PREFIX_HINT).click();
        h.run_steps(2);
        editor_ids.push(h.ctx.memory(|memory| memory.focused()).expect("a focused prefix editor"));
        h.event(egui::Event::Text("prefix_".into()));
        h.run_steps(2);
        live_counts.push(editor_count(&h.ctx, &editor_ids));
        click(&mut h, "Cancel");
        closed_counts.push(editor_count(&h.ctx, &editor_ids));
    }

    println!("Live prefix editors after typing: {live_counts:?}; after closing: {closed_counts:?}");
    assert!(closed_counts.iter().all(|&count| count == 0), "closed dialogs retain prefix editors: {closed_counts:?}");
}

#[test]
fn a_mixed_drop_shows_pbr_first_and_queues_only_the_loose_image() {
    let dir = TempDir::new("import-resources-mixed-drop");
    let files = [png(&dir, "m_albedo.png"), png(&dir, "m_roughness.png"), png(&dir, "reference.png")];
    let mut h = app();

    h.input_mut().dropped_files = files.into_iter().map(dropped_path::handle).collect();
    h.run_steps(3);

    assert!(h.query_by_label("Import PBR Textures").is_some());
    assert!(!is_open(&h));
    assert!(resources(&h).is_empty());

    click(&mut h, "Cancel");

    assert!(is_open(&h));
    assert!(h.query_by_label("reference.png").is_some());
    assert!(combos(&h, "All files (1)").next().is_some(), "recognized PBR maps belong to their own dialog");

    click(&mut h, "Cancel");
    assert!(resources(&h).is_empty());
}

#[test]
fn a_drop_preserves_pending_project_configuration() {
    let dir = TempDir::new("import-resources-project-config");
    let replacement_path = dir.join("replacement.tcraft");
    let replacement = texturecraft_engine::sample_session(256, 64).unwrap();
    std::fs::write(&replacement_path, replacement.to_project_bytes().unwrap()).unwrap();

    let mut h = app();
    let project_id = h.state().session.project_id;
    let ctx = h.ctx.clone();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "ui.projectConfig");
    h.state_mut().ui.windows.project_config.as_mut().unwrap().draft_name = Some("Pending name".into());
    h.run_steps(3);

    h.hover_at(egui::pos2(800.0, 480.0));
    h.run_steps(1);

    h.input_mut().dropped_files = [replacement_path, png(&dir, "reference.png")].map(dropped_path::handle).into();
    h.run_steps(3);

    assert_eq!(h.state().session.project_id, project_id);
    assert_eq!(h.state().ui.windows.project_config.as_ref().unwrap().draft_name.as_deref(), Some("Pending name"));
    assert!(!is_open(&h));

    h.key_press(egui::Key::Escape);
    h.run_steps(3);

    assert!(h.state().ui.windows.project_config.is_none());
    assert!(is_open(&h));
    assert!(h.query_by_label("reference.png").is_some());
    assert!(resources(&h).is_empty());
}

#[test]
fn enter_applies_project_configuration_without_importing_queued_images() {
    let dir = TempDir::new("import-resources-config-enter");
    let mut h = app();
    let ctx = h.ctx.clone();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "ui.projectConfig");
    let project_name = "Renamed project";
    h.state_mut().ui.windows.project_config.as_mut().unwrap().draft_name = Some(project_name.into());
    h.input_mut().dropped_files = vec![dropped_path::handle(png(&dir, "reference.png"))];
    h.run_steps(3);

    h.key_press(egui::Key::Enter);
    h.run_steps(3);

    assert_eq!(h.state().session.doc.project.name, project_name);
    assert!(h.state().ui.windows.project_config.is_none());
    assert!(is_open(&h));
    assert!(h.query_by_label("reference.png").is_some());
    assert!(resources(&h).is_empty());
}

#[test]
fn a_mixed_drop_without_an_open_project_announces_rejection_once() {
    let dir = TempDir::new("import-resources-drop-no-project");
    let mut h = app();
    h.state_mut().run("file.close", serde_json::json!({})).unwrap();
    h.run_steps(3);

    let files = [png(&dir, "first-reference.png"), dir.join("missing.tcmat"), png(&dir, "second-reference.png")];
    h.input_mut().dropped_files = files.map(dropped_path::handle).into();
    h.run_steps(3);

    assert!(!is_open(&h));
    assert!(resources(&h).is_empty());
    let mut notices = h.query_all_by_label("No project is open");
    let notice = notices.next().expect("a rejection message for the drop");
    assert_eq!(notice.accesskit_node().live(), egui::accesskit::Live::Polite);
    assert!(notices.next().is_none(), "the batch is announced once");
}

#[test]
fn a_drop_can_queue_images_after_opening_a_project() {
    let dir = TempDir::new("import-resources-drop-open-project");
    let rejected = png(&dir, "rejected.png");
    let accepted = png(&dir, "accepted.png");
    let project_path = dir.join("opened.tcraft");
    let project = Session::new_project("Opened", texturecraft_engine::geom::primitives::cube(1.0), "builtin:cube", None, 128).unwrap();
    std::fs::write(&project_path, project.to_project_bytes().unwrap()).unwrap();
    let mut h = app();
    h.state_mut().run("file.close", serde_json::json!({})).unwrap();
    h.run_steps(3);

    h.input_mut().dropped_files = [rejected, project_path, accepted].map(dropped_path::handle).into();
    h.run_steps(3);
    super::project_loading::settle(&mut h);

    assert_eq!(h.state().session.doc.project.name, "Opened");
    assert!(h.query_by_label("rejected.png").is_none());
    assert!(h.query_by_label("accepted.png").is_some());
    assert_eq!(h.query_all_by_label("No project is open").count(), 1);
    assert_eq!(h.query_all_by_label("Queued 1 file for import").count(), 1);
}

#[test]
fn a_drop_of_two_projects_and_an_image_opens_both_in_order_and_queues_the_image_in_the_last() {
    let dir = TempDir::new("import-resources-drop-two-projects");
    let image = png(&dir, "last.png");
    let mut paths = Vec::new();
    for name in ["First", "Second"] {
        let path = dir.join(format!("{name}.tcraft"));
        let project = Session::new_project(name, texturecraft_engine::geom::primitives::cube(1.0), "builtin:cube", None, 128).unwrap();
        std::fs::write(&path, project.to_project_bytes().unwrap()).unwrap();
        paths.push(path);
    }
    let mut h = app();
    h.state_mut().session.modified = false;

    h.hover_at(egui::pos2(800.0, 480.0));
    h.run_steps(1);
    h.input_mut().dropped_files = [paths[0].clone(), paths[1].clone(), image].map(dropped_path::handle).into();
    h.run_steps(3);
    super::project_loading::settle(&mut h);

    assert_eq!(h.state().session.doc.project.name, "Second", "the second project opens after the first, as it did when opening was instant");
    assert!(h.query_by_label("last.png").is_some(), "the image waits for the project that opens last");
}

#[test]
fn a_drop_waiting_for_discard_confirmation_keeps_its_image_with_the_open_request() {
    let dir = TempDir::new("import-resources-drop-confirm");
    let image = png(&dir, "next.png");
    let path = dir.join("Next.tcraft");
    let project = Session::new_project("Next", texturecraft_engine::geom::primitives::cube(1.0), "builtin:cube", None, 128).unwrap();
    std::fs::write(&path, project.to_project_bytes().unwrap()).unwrap();
    let mut h = app();
    h.state_mut().session.modified = true;
    let original = h.state().session.project_id;

    h.input_mut().dropped_files = [path, image].map(dropped_path::handle).into();
    h.run_steps(3);

    assert_eq!(h.state().session.project_id, original);
    assert!(h.state().ui.windows.import_resources.is_none());

    h.get_by_label("Don't save").click();
    h.run_steps(3);
    super::project_loading::settle(&mut h);

    assert_eq!(h.state().session.doc.project.name, "Next");
    assert!(h.query_by_label("next.png").is_some());
}

#[test]
fn a_project_dropped_with_an_image_waits_for_the_running_bake_decision() {
    let dir = TempDir::new("drop-project-during-bake");
    let image = png(&dir, "after-bake.png");
    let path = dir.join("Next.tcraft");
    let project = Session::new_project("Next", texturecraft_engine::geom::primitives::cube(1.0), "builtin:cube", None, 128).unwrap();
    std::fs::write(&path, project.to_project_bytes().unwrap()).unwrap();
    let mut h = app();
    h.state_mut().session.modified = false;
    let original = h.state().session.project_id;
    super::close_unsaved::start_a_long_bake(&mut h);

    h.input_mut().dropped_files = [path, image].map(dropped_path::handle).into();
    h.run_steps(3);

    assert!(!h.state().loading(), "the dropped project must wait for the bake decision");
    assert_eq!(h.state().session.project_id, original);
    assert!(h.state().bake.is_some());
    assert!(h.get_by_label("Keep Baking").is_focused());

    h.get_by_label("Stop Bake and Open").click();
    h.step();
    super::project_loading::settle(&mut h);

    assert_eq!(h.state().session.doc.project.name, "Next");
    assert!(h.state().bake.is_none());
    assert!(h.query_by_label("after-bake.png").is_some(), "the rest of the drop waits for the new project");
}

#[test]
fn dropped_images_belong_to_the_project_open_at_their_position_in_the_drop() {
    let dir = TempDir::new("import-resources-drop-project-switch");
    let first = png(&dir, "previous.png");
    let second = png(&dir, "current.png");
    let replacement_path = dir.join("replacement.tcraft");
    let replacement = Session::new_project("Replacement", texturecraft_engine::geom::primitives::cube(1.0), "builtin:cube", None, 128).unwrap();
    std::fs::write(&replacement_path, replacement.to_project_bytes().unwrap()).unwrap();
    let mut h = app();
    h.state_mut().session.modified = false;

    let files = [first, replacement_path, second].map(dropped_path::handle);
    let handles = files.each_ref().map(std::sync::Arc::downgrade);
    h.hover_at(egui::pos2(800.0, 480.0));
    h.run_steps(1);
    h.input_mut().dropped_files = files.into();
    h.run_steps(3);
    super::project_loading::settle(&mut h);

    assert_eq!(h.state().session.doc.project.name, "Replacement");
    assert!(h.query_by_label("previous.png").is_none());
    assert!(h.query_by_label("current.png").is_some());
    assert!(resources(&h).is_empty());
    assert!(handles.iter().all(|handle| handle.upgrade().is_none()), "the OS file handles are released after the drop");
    let notice = h.query_by_label("Queued 1 file for import").expect("a queue status for the replacement project's image");
    assert_eq!(notice.accesskit_node().live(), egui::accesskit::Live::Polite);
    assert_eq!(h.query_all_by_label("Queued 1 file for import").count(), 1);
    assert!(h.query_by_label("Queued 2 files for import").is_none());

    click(&mut h, "Import");

    assert_eq!(resources(&h), ["current.png"]);
}

#[test]
fn remove_selected_drops_only_the_selected_rows() {
    let dir = TempDir::new("import-resources-remove");
    let mut h = app();
    invoke(&mut h);
    add(&mut h, &[png(&dir, "one.png"), png(&dir, "two.png")]);

    h.get_by_label("one.png").click();
    h.run_steps(3);
    click(&mut h, "Remove selected resources");

    assert!(h.query_by_label("one.png").is_none());
    assert!(h.query_by_label("two.png").is_some());
    assert!(combos(&h, "All files (1)").next().is_some());
    click(&mut h, "Import");
    assert_eq!(resources(&h), ["two.png"]);
}

#[test]
fn the_usage_defaults_to_undefined_and_the_choice_reaches_the_import() {
    let dir = TempDir::new("import-resources-usage");
    let mut h = app();
    invoke(&mut h);
    add(&mut h, &[png(&dir, "plain.png"), png(&dir, "brush.png"), png(&dir, "sky.png")]);
    assert_eq!(combos(&h, "undefined").count(), 3);

    click(&mut h, "brush.png");
    choose_usage(&mut h, 1, "alpha");

    h.get_by_label("plain.png").click_modifiers(egui::Modifiers::SHIFT);
    h.run_steps(3);
    assert_eq!(h.state().ui.windows.import_resources.as_ref().unwrap().selected.len(), 2);

    choose_usage(&mut h, 1, "environment");

    assert_eq!(combos(&h, "undefined").count(), 1, "editing an unselected row keeps the selected images' usages");

    click(&mut h, "Import");

    assert_eq!(resources(&h), ["brush.png", "plain.png", "sky.png"]);
    let project = &h.state().session.doc.project;
    assert_eq!(project.display.environment_resource(), Some("sky.png"), "the environment usage lights the scene");
    assert_eq!(h.state().session.tool.brush.alpha_image.as_deref(), Some("brush.png"), "the alpha usage sets the brush alpha");
}

#[test]
fn choosing_a_usage_updates_the_selected_images() {
    let dir = TempDir::new("import-resources-multi-usage");
    let mut h = app();
    invoke(&mut h);
    add(&mut h, &[png(&dir, "one.png"), png(&dir, "two.png"), dir.join("material.TCMAT"), dir.join("coat.MTLX"), png(&dir, "three.png")]);
    choose_usage(&mut h, 1, "alpha");

    click(&mut h, "one.png");
    h.get_by_label("coat.MTLX").click_modifiers(egui::Modifiers::SHIFT);
    h.run_steps(3);
    combos(&h, "All files (5)").next().expect("the filter dropdown").click();
    h.run_steps(3);
    h.get_by_label("undefined (4)").click();
    h.run_steps(3);

    assert_eq!(h.state().ui.windows.import_resources.as_ref().unwrap().selected.len(), 4);
    assert!(h.query_by_label("two.png").is_none(), "the selected image with a different usage is filtered out");

    choose_usage(&mut h, 0, "texture");

    let rows = &h.state().ui.windows.import_resources.as_ref().unwrap().rows;
    assert_eq!(rows.iter().map(|row| row.usage.name()).collect::<Vec<_>>(), ["texture", "texture", "undefined", "undefined", "undefined"]);
}

#[test]
fn a_prefix_goes_in_front_of_the_resource_name() {
    let dir = TempDir::new("import-resources-prefix");
    let mut h = app();
    invoke(&mut h);
    add(&mut h, &[png(&dir, "dust.png")]);

    h.get_by_role_and_label(Role::TextInput, PREFIX_HINT).click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, PREFIX_HINT).type_text("wear/");
    h.run_steps(3);
    click(&mut h, "Import");

    assert_eq!(resources(&h), ["wear_dust.png"]);
}

#[test]
fn unsupported_usages_and_the_user_library_are_listed_but_disabled() {
    let dir = TempDir::new("import-resources-disabled");
    let mut h = app();
    invoke(&mut h);
    add(&mut h, &[png(&dir, "x.png")]);

    combos(&h, "undefined").next().expect("the dropdown").click();
    h.run_steps(3);
    for usage in ["colorlut", "postfx"] {
        assert!(h.get_by_label(usage).accesskit_node().is_disabled(), "{usage}");
    }
    assert!(!h.get_by_label("texture").accesskit_node().is_disabled());
    h.get_by_label("texture").click();
    h.run_steps(3);

    combos(&h, "Open project").next().expect("the dropdown").click();
    h.run_steps(3);
    assert!(h.get_by_label("Asset library").accesskit_node().is_disabled());
}

#[test]
fn cancel_imports_nothing() {
    let dir = TempDir::new("import-resources-cancel");
    let mut h = app();
    invoke(&mut h);
    add(&mut h, &[png(&dir, "never.png")]);
    click(&mut h, "Cancel");

    assert!(!is_open(&h));
    assert!(resources(&h).is_empty());

    // Reopening starts empty
    invoke(&mut h);
    assert!(combos(&h, "All files (0)").next().is_some());
}

#[test]
fn the_engine_command_still_imports_a_path_with_an_optional_prefix() {
    let dir = TempDir::new("import-resources-command");
    let file = png(&dir, "tile.png");
    let mut session = Session::new_project("Test", texturecraft_engine::geom::primitives::cube(1.0), "builtin:cube", None, 128).unwrap();

    let plain = texturecraft_engine::execute(&mut session, "resource.import", &serde_json::json!({"path": file.display().to_string()})).unwrap();
    let prefixed =
        texturecraft_engine::execute(&mut session, "resource.import", &serde_json::json!({"path": file.display().to_string(), "prefix": "a/b/"})).unwrap();

    assert_eq!(plain["name"], "tile.png");
    assert_eq!(prefixed["name"], "a_b_tile.png");
}

#[test]
fn a_materialx_document_imports_as_a_layer() {
    let dir = TempDir::new("import-resources-materialx");
    let file = dir.join("paint.MTLX");
    std::fs::write(
        &file,
        r#"<?xml version="1.0"?>
<materialx version="1.39">
  <open_pbr_surface name="S" type="surfaceshader">
    <input name="base_color" type="color3" value="0.8, 0.2, 0.1" />
  </open_pbr_surface>
  <surfacematerial name="Paint" type="material"><input name="surfaceshader" type="surfaceshader" nodename="S" /></surfacematerial>
</materialx>"#,
    )
    .unwrap();
    let mut h = app();
    let layers = h.state().session.doc.project.layers.len();
    invoke(&mut h);
    add(&mut h, &[file]);

    click(&mut h, "Import");

    assert!(!is_open(&h), "the document was imported");
    assert!(h.state().session.doc.project.layers.len() > layers, "the material became a layer");
    assert!(resources(&h).is_empty(), "the document itself is not an image resource");
}

#[test]
fn only_failed_rows_remain_after_a_partial_import() {
    let dir = TempDir::new("import-resources-retry");
    let good = png(&dir, "good.png");
    let failed = dir.join("retry.png");
    let mut h = app();
    invoke(&mut h);
    add(&mut h, &[good, failed.clone()]);
    choose_usage(&mut h, 1, "alpha");
    {
        let rows = &mut h.state_mut().ui.windows.import_resources.as_mut().unwrap().rows;
        rows[1].prefix = "brush_".into();
    }
    h.run_steps(2);

    click(&mut h, "Import");

    let rows = &h.state().ui.windows.import_resources.as_ref().expect("failed row stays open").rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, failed);
    assert_eq!(rows[0].prefix, "brush_");
    assert_eq!(resources(&h), ["good.png"]);

    png(&dir, "retry.png");
    click(&mut h, "Import");

    assert!(!is_open(&h));
    assert_eq!(resources(&h), ["brush_retry.png", "good.png"]);
    assert_eq!(h.state().session.tool.brush.alpha_image.as_deref(), Some("brush_retry.png"));
}

#[test]
fn opening_import_resources_replaces_project_configuration() {
    let mut h = app();
    let ctx = h.ctx.clone();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "ui.projectConfig");
    assert!(h.state().ui.windows.project_config.is_some());

    invoke(&mut h);

    assert!(is_open(&h));
    assert!(h.state().ui.windows.project_config.is_none());
}

#[test]
#[ignore = "offscreen GPU snapshot; set TC_UI_SNAPSHOTS to an output directory"]
fn import_resources_snapshot() {
    let output_dir = PathBuf::from(std::env::var_os("TC_UI_SNAPSHOTS").expect("set TC_UI_SNAPSHOTS"));
    let dir = TempDir::new("import-resources-snapshot");
    let session = Session::new_project("Resources", texturecraft_engine::geom::primitives::cube(1.0), "builtin:cube", None, 128).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1600.0, 960.0))
        .with_pixels_per_point(1.0)
        .wgpu()
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, session));
    h.run_steps(4);

    invoke(&mut h);
    add(&mut h, &[png(&dir, "panel_basecolor.png"), png(&dir, "brush_alpha.png")]);
    choose_usage(&mut h, 1, "alpha");

    std::fs::create_dir_all(&output_dir).unwrap();
    h.render().unwrap().save(output_dir.join("import-resources.png")).unwrap();
}
