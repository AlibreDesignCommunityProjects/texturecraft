//! An open dialog holds the input: the menus, panels and shortcuts behind it wait for its answer (#1018).

#[cfg(not(target_arch = "wasm32"))]
mod dropped_path;

use egui::{Key, Modifiers, ViewportCommand, ViewportEvent, ViewportId};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;
use texturecraft_ui_egui::TextureCraftApp;

fn harness() -> Harness<'static, TextureCraftApp> {
    let session = texturecraft_engine::sample_session(256, 64).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1600.0, 960.0))
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, session));

    // A first run would speak the system's language
    h.state_mut().ui.prefs.language = "en".into();
    h.run_steps(4);
    h
}

fn project_name(h: &Harness<'_, TextureCraftApp>) -> String {
    h.state().session.doc.project.name.clone()
}

/// An undo step that the test can watch: the project's name
fn rename(h: &mut Harness<'_, TextureCraftApp>) -> String {
    let before = project_name(h);
    assert!(h.state_mut().run("project.rename", json!({"name": format!("{before} renamed")})).is_some());
    h.run_steps(2);
    before
}

fn file_menu_opens(h: &mut Harness<'_, TextureCraftApp>) -> bool {
    h.get_by_label("File").click();
    h.run_steps(3);
    let open = h.query_by_label("Recent Projects").is_some();
    if open {
        h.key_press(Key::Escape);
        h.run_steps(2);
    }
    open
}

#[test]
fn a_dialog_keeps_clicks_and_shortcuts_from_the_interface_behind_it() {
    let mut h = harness();
    let before = rename(&mut h);
    let renamed = project_name(&h);

    h.state_mut().ui.windows.about = true;
    h.run_steps(3);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!(project_name(&h), renamed, "Undo waits behind the dialog");
    assert!(!file_menu_opens(&mut h), "the menu bar behind the dialog takes no click");

    h.state_mut().ui.windows.about = false;
    h.run_steps(3);
    assert!(file_menu_opens(&mut h), "the menu bar answers again once the dialog closed");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!(project_name(&h), before, "and so does Undo");
}

#[test]
fn the_dialogs_own_buttons_still_answer_it() {
    let mut h = harness();
    h.state_mut().ui.windows.confirm_reset_ui = true;
    h.run_steps(3);
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert!(!h.state().ui.windows.confirm_reset_ui, "Cancel closed the question");
    assert!(file_menu_opens(&mut h), "and the interface answers again");
}

#[test]
fn dialog_focus_returns_through_reopened_and_nested_questions() {
    let mut h = harness();
    h.get_by_label("Add paint layer").focus();
    h.run_steps(2);

    for _ in 0..2 {
        assert!(h.get_by_label("Add paint layer").is_focused());
        h.state_mut().ui.windows.confirm_reset_ui = true;
        h.run_steps(3);

        assert!(h.get_by_role_and_label(egui::Role::Window, "Reset UI").is_focused());
        h.get_by_label("Cancel").focus();
        h.run_steps(2);
        assert!(h.get_by_label("Cancel").is_focused());

        h.state_mut().ui.windows.about = true;
        h.run_steps(3);

        assert!(!h.get_by_label("Cancel").is_focused());
        h.state_mut().ui.windows.about = false;
        h.run_steps(3);
        assert!(h.get_by_label("Cancel").is_focused());

        h.key_press(Key::Escape);
        h.run_steps(3);
        assert!(!h.state().ui.windows.confirm_reset_ui);
        assert!(h.get_by_label("Add paint layer").is_focused());
    }
}

#[test]
fn dialog_focus_skips_a_removed_parent_and_a_replacement_project() {
    let mut h = harness();
    h.get_by_label("Add paint layer").focus();
    h.run_steps(2);
    h.state_mut().ui.windows.confirm_reset_ui = true;
    h.run_steps(3);
    h.state_mut().ui.windows.about = true;
    h.run_steps(3);

    h.state_mut().ui.windows.confirm_reset_ui = false;
    h.run_steps(2);
    assert!(!h.get_by_label("Add paint layer").is_focused());
    h.state_mut().ui.windows.about = false;
    h.run_steps(3);
    assert!(h.get_by_label("Add paint layer").is_focused());

    h.state_mut().ui.windows.confirm_reset_ui = true;
    h.run_steps(3);
    h.state_mut().session = texturecraft_engine::sample_session(256, 64).unwrap();
    h.state_mut().ui.windows.confirm_reset_ui = false;
    h.run_steps(3);

    assert!(!h.get_by_label("Add paint layer").is_focused());
}

#[test]
fn tab_moves_focus_inside_the_dialog_without_hiding_the_panels() {
    let mut h = harness();
    h.get_by_label("Add paint layer").focus();
    h.run_steps(3);
    h.state_mut().ui.windows.confirm_reset_ui = true;
    h.run_steps(3);

    let mut reached_button = false;
    for _ in 0..3 {
        h.key_press(Key::Tab);
        h.run_steps(2);
        reached_button |= ["Reset", "Cancel"].into_iter().any(|label| h.get_by_label(label).is_focused());
        assert!(!h.state().ui.hide_ui, "Tab leaves the panels visible while the dialog owns the keyboard");
    }

    assert!(reached_button, "Tab moved focus to a dialog button");
}

#[test]
fn the_brush_size_keys_wait_behind_a_dialog() {
    let mut h = harness();
    h.state_mut().ui.mode = texturecraft_ui_egui::state::Mode::Painting;
    let size = h.state().session.tool.brush.size;

    h.state_mut().ui.windows.about = true;
    h.run_steps(3);
    h.key_press(Key::CloseBracket);
    h.run_steps(2);
    assert_eq!(h.state().session.tool.brush.size, size, "] waits behind the dialog");

    h.state_mut().ui.windows.about = false;
    h.run_steps(3);
    h.key_press(Key::CloseBracket);
    h.run_steps(2);
    assert!(h.state().session.tool.brush.size > size, "] grows the brush once the dialog closed");
}

#[test]
fn a_dialog_under_another_one_leaves_its_keys_to_the_one_on_top() {
    let mut h = harness();
    h.state_mut().ui.windows.confirm_reset_ui = true;
    h.run_steps(3);
    h.state_mut().ui.windows.about = true;
    h.run_steps(3);

    for key in [Key::Enter, Key::Escape] {
        h.key_press(key);
        h.run_steps(2);
        assert!(h.state().ui.windows.confirm_reset_ui, "{key:?} does not answer the Reset UI question under About");
    }

    h.state_mut().ui.windows.about = false;
    h.run_steps(3);
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(!h.state().ui.windows.confirm_reset_ui, "Escape answers it once it is on top again");
}

#[test]
fn escape_closes_export_before_cancelling_the_symmetry_point_pick() {
    let mut h = harness();
    h.state_mut().run("tool.brush", json!({"symmetryX": true})).unwrap();
    h.state_mut().picking_symmetry_plane = true;
    h.run_steps(2);

    let ctx = h.ctx.clone();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "ui.export");
    h.run_steps(3);
    assert!(h.state().ui.windows.export);
    assert!(h.state().picking_symmetry_plane);

    h.key_press(Key::Escape);
    h.run_steps(3);

    assert!(!h.state().ui.windows.export, "Escape closes the top Export dialog");
    assert!(h.state().picking_symmetry_plane, "the pick waits behind Export");

    h.key_press(Key::Escape);
    h.run_steps(3);

    assert!(!h.state().picking_symmetry_plane, "Escape cancels the pick with no dialog open");
}

fn accessibility_click(h: &mut Harness<'_, TextureCraftApp>, (target_node, target_tree): (egui::accesskit::NodeId, egui::accesskit::TreeId)) {
    h.input_mut().events.push(egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
        action: egui::accesskit::Action::Click,
        target_node,
        target_tree,
        data: None,
    }));
    h.run_steps(2);
}

#[test]
fn an_accessibility_action_cannot_answer_a_covered_dialog() {
    let mut h = harness();
    h.state_mut().ui.windows.confirm_reset_ui = true;
    h.run_steps(3);
    let reset = h.get_by_label("Reset").accesskit_node().locate();

    h.state_mut().ui.windows.about = true;
    h.run_steps(3);

    assert!(h.get_by_label("Reset").accesskit_node().is_disabled());
    accessibility_click(&mut h, reset);
    assert!(h.state().ui.windows.confirm_reset_ui, "a covered Reset button does not answer the prompt");

    h.state_mut().ui.windows.about = false;
    h.run_steps(3);
    assert!(!h.get_by_label("Reset").accesskit_node().is_disabled());
    accessibility_click(&mut h, reset);
    assert!(!h.state().ui.windows.confirm_reset_ui, "Reset answers the prompt once it is exposed");
}

#[test]
fn an_accessibility_action_cannot_add_a_layer_behind_a_dialog() {
    let mut h = harness();
    let layers = |h: &Harness<'_, TextureCraftApp>| h.state().session.doc.project.layers.len();
    let before = layers(&h);
    let add = h.get_by_label("Add paint layer").accesskit_node().locate();

    h.state_mut().ui.windows.about = true;
    h.run_steps(3);

    assert!(h.get_by_label("Add paint layer").accesskit_node().is_disabled());
    accessibility_click(&mut h, add);
    assert_eq!(layers(&h), before);

    h.state_mut().ui.windows.about = false;
    h.run_steps(3);
    accessibility_click(&mut h, add);
    assert!(layers(&h) > before);
}

#[test]
fn about_opening_pass_blocks_a_background_accessibility_click() {
    let mut h = harness();
    let before = h.state().session.doc.project.layers.len();
    let add = h.get_by_label("Add paint layer").accesskit_node().locate();

    let ctx = h.ctx.clone();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "ui.about");
    accessibility_click(&mut h, add);

    assert_eq!(h.state().session.doc.project.layers.len(), before, "About holds input from its opening pass");
    assert!(h.get_by_label("Add paint layer").accesskit_node().is_disabled());
}

#[test]
fn about_opening_pass_blocks_a_background_shortcut() {
    let mut h = harness();
    rename(&mut h);
    let renamed = project_name(&h);

    let ctx = h.ctx.clone();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "ui.about");
    h.input_mut().events.extend([
        egui::Event::ModifiersChanged(Modifiers::COMMAND),
        egui::Event::Key { key: Key::Z, physical_key: Some(Key::Z), pressed: true, repeat: false, modifiers: Modifiers::COMMAND },
    ]);
    h.step();

    assert_eq!(project_name(&h), renamed, "Undo waits from About's opening pass");
}

#[test]
fn a_foreground_modal_also_holds_the_background_controls() {
    let mut h = harness();
    h.set_size(egui::vec2(1600.0, 2400.0));
    h.state_mut().ui.dock.focus(texturecraft_ui_egui::docking::Panel::TextureSetSettings);
    h.run_steps(3);

    let opener = h.get_by_role_and_label(egui::Role::Button, "Add or remove channels").accesskit_node().locate();
    h.get_by_role_and_label(egui::Role::Button, "Add or remove channels").click();
    h.run_steps(5);

    let user_channel = |h: &Harness<'_, TextureCraftApp>| h.get_by_role_and_label(egui::Role::CheckBox, "User0").accesskit_node().toggled();
    let initial = user_channel(&h);
    let checkbox = h.get_by_role_and_label(egui::Role::CheckBox, "User0").accesskit_node().locate();
    accessibility_click(&mut h, checkbox);
    assert_ne!(user_channel(&h), initial);

    accessibility_click(&mut h, opener);

    assert_ne!(user_channel(&h), initial, "the opener cannot replace pending changes behind a modal");
    assert!(!h.get_by_label("Apply").accesskit_node().is_disabled());
    assert!(h.get_by_role_and_label(egui::Role::Button, "Add or remove channels").accesskit_node().is_disabled());

    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!h.get_by_role_and_label(egui::Role::Button, "Add or remove channels").accesskit_node().is_disabled());
}

#[test]
fn the_system_close_request_waits_while_a_dialog_is_open() {
    let mut h = harness();
    h.state_mut().ui.windows.about = true;
    h.run_steps(3);

    let close = |h: &mut Harness<'_, TextureCraftApp>| {
        h.input_mut().viewports.entry(ViewportId::ROOT).or_default().events.push(ViewportEvent::Close);
        h.step();
        h.input_mut().viewports.entry(ViewportId::ROOT).or_default().events.clear();
        h.output().viewport_output[&ViewportId::ROOT].commands.contains(&ViewportCommand::CancelClose)
    };
    assert!(close(&mut h), "a native close cannot skip an open dialog even with a clean project");

    h.state_mut().ui.windows.about = false;
    h.run_steps(3);
    if !cfg!(target_os = "macos") {
        assert!(!close(&mut h), "the clean project can close after the dialog is answered");
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_file_drop_cannot_replace_a_project_while_configuration_holds_its_draft() {
    let mut h = harness();
    let dir = super::temp_dir::TempDir::new("modal-project-drop");
    let path = dir.join("replacement.tcraft");
    let mut replacement = texturecraft_engine::sample_session(256, 64).unwrap();
    replacement.doc.project.name = "Replacement".into();
    std::fs::write(&path, replacement.to_project_bytes().unwrap()).unwrap();
    let dropped = std::sync::Arc::new(dropped_path::DroppedPath(path));

    let ctx = h.ctx.clone();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "ui.projectConfig");
    h.run_steps(3);
    h.get_by_role_and_label(egui::Role::TextInput, "Project name").focus();
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_role_and_label(egui::Role::TextInput, "Project name").type_text("Keep this draft");
    h.run_steps(2);
    assert!(!h.state().session.modified, "the dialog has a draft on a clean project");
    assert_eq!(h.state().ui.windows.project_config.as_ref().unwrap().draft_name.as_deref(), Some("Keep this draft"));
    let original = h.state().session.project_id;

    h.input_mut().dropped_files.push(dropped.clone());
    h.run_steps(2);

    assert_eq!(h.state().session.project_id, original, "the drop cannot replace the project behind the dialog");
    assert_eq!(h.state().ui.windows.project_config.as_ref().unwrap().draft_name.as_deref(), Some("Keep this draft"));

    h.get_by_label("Cancel").click();
    h.run_steps(3);
    h.get_by_role_and_label(egui::Role::Button, "Resources Updater").click();
    h.run_steps(3);
    assert!(h.state().ui.windows.resources_updater.is_some());
    assert_eq!(h.state().session.project_id, original, "the blocked drop is not replayed");

    h.input_mut().dropped_files.push(dropped);
    h.run_steps(2);
    super::project_loading::settle(&mut h);

    assert_eq!(project_name(&h), "Replacement", "the modeless updater leaves file drops available");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn about_opening_pass_blocks_a_forwarded_shortcut() {
    let mut h = harness();
    let before = rename(&mut h);
    let renamed = project_name(&h);
    let undo = |h: &mut Harness<'_, TextureCraftApp>| {
        let event = egui::Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
        let ctx = h.ctx.clone();
        texturecraft_ui_egui::menus::forwarded_shortcuts(h.state_mut(), &ctx, vec![event], Modifiers::COMMAND);
    };

    let ctx = h.ctx.clone();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "ui.about");
    undo(&mut h);
    assert_eq!(project_name(&h), renamed, "forwarded Undo waits from About's opening pass");

    h.run_steps(3);
    undo(&mut h);
    assert_eq!(project_name(&h), renamed, "forwarded Undo waits behind the dialog");

    h.state_mut().ui.windows.about = false;
    h.run_steps(3);
    undo(&mut h);
    assert_eq!(project_name(&h), before, "forwarded Undo resumes once the dialog is closed");
}
