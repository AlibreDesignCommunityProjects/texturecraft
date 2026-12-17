//! The instance in Properties: INSTANCE OF holds the card of the layer it draws, a click on it selects that layer; a source that is gone shows a missing layer that takes no click

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;
use texturecraft_engine::core::{LayerId, LayerKind};
use texturecraft_engine::execute;
use texturecraft_ui_egui::TextureCraftApp;

use crate::{BAKE_RESOLUTION, FRAME_SECONDS, PROPERTIES_WINDOW, SETTLE_FRAMES, STARTUP_FRAMES, TEXTURE_RESOLUTION};

/// No layer has this id
const GONE: LayerId = LayerId(999_999);

/// A fill named Steel and an instance of it (its source swapped for a layer that is gone when `dangling`), the instance selected: (harness, instance, source)
fn instance_harness(dangling: bool) -> (Harness<'static, TextureCraftApp>, LayerId, LayerId) {
    let mut session = texturecraft_engine::sample_session(TEXTURE_RESOLUTION, BAKE_RESOLUTION).unwrap();
    let source = LayerId(execute(&mut session, "layer.add.fill", &json!({})).unwrap()["layer"].as_u64().unwrap());
    execute(&mut session, "layer.rename", &json!({"layer": source.0, "name": "Steel"})).unwrap();
    let instance = LayerId(execute(&mut session, "layer.instance", &json!({"layer": source.0})).unwrap()["layer"].as_u64().unwrap());
    if dangling {
        session.doc.project.layers.get_mut(&instance).unwrap().kind = LayerKind::Instance { source: GONE };
    }
    execute(&mut session, "layer.select", &json!({"layer": instance.0, "target": "content"})).unwrap();
    let mut harness = Harness::builder()
        .with_size(PROPERTIES_WINDOW)
        .with_step_dt(FRAME_SECONDS)
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, session));
    harness.state_mut().ui.prefs.language = "en".into();
    harness.run_steps(STARTUP_FRAMES);
    (harness, instance, source)
}

/// The name of the texture set holding `layer`
fn set_name(harness: &Harness<'_, TextureCraftApp>, layer: LayerId) -> String {
    let project = &harness.state().session.doc.project;
    let (set, _, _) = project.locate(layer).unwrap();
    project.texture_set(set).unwrap().name.clone()
}

#[test]
fn linked_layers_navigate_across_sets_from_both_ends_without_an_edit() {
    let (mut h, first, source) = instance_harness(false);
    let s = &mut h.state_mut().session;
    let other = 1 - s.ts();
    let second = LayerId(execute(s, "layer.instance", &json!({"layer": source.0, "ts": other})).unwrap()["layer"].as_u64().unwrap());
    execute(s, "layer.select", &json!({"layer": source.0})).unwrap();
    let history = s.history_labels();
    h.run_steps(SETTLE_FRAMES);

    let here = set_name(&h, source);
    let there = set_name(&h, second);
    let first_label = format!("{}. Steel ({here})", 2 - other);
    let second_label = format!("{}. Steel ({there})", other + 1);
    h.get_by_role_and_label(Role::Button, &format!("Steel ({here}, source)"));
    h.get_by_role_and_label(Role::Button, &first_label);
    h.get_by_role_and_label(Role::Button, &second_label).click();
    h.run_steps(SETTLE_FRAMES);
    assert_eq!(h.state().session.ts(), other);
    assert_eq!(h.state().session.selected_layer(), Some(second));

    h.get_by_role_and_label(Role::Button, &first_label).focus();
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(SETTLE_FRAMES);
    assert_eq!(h.state().session.selected_layer(), Some(first));
    assert_ne!(h.state().session.ts(), other);
    h.get_by_role_and_label(Role::Button, &format!("Steel {here}")).click();
    h.run_steps(SETTLE_FRAMES);
    assert_eq!(h.state().session.selected_layer(), Some(source));
    assert_eq!(h.state().session.history_labels(), history);
}

#[test]
fn linked_layers_keep_polygon_fill_controls_while_editing_the_quick_mask() {
    let (mut h, instance, source) = instance_harness(false);
    let source_card = format!("Steel {}", set_name(&h, source));
    let session = &mut h.state_mut().session;
    let history = session.history_labels();
    execute(session, "viewport.quickMask.toggleEdit", &json!({})).unwrap();
    execute(session, "tool.polygonFill", &json!({})).unwrap();
    let visible_only = session.tool.fill_visible_only;
    h.run_steps(SETTLE_FRAMES);

    h.get_by_role_and_label(Role::Button, &source_card);
    h.get_by_label("Hit-test");
    h.get_by_role_and_label(Role::CheckBox, "Visible polygons only").focus();
    h.run_steps(SETTLE_FRAMES);
    h.key_press(egui::Key::Space);
    h.run_steps(SETTLE_FRAMES);
    assert_ne!(h.state().session.tool.fill_visible_only, visible_only);

    h.get_by_label("Blending").scroll_to_me();
    h.run_steps(SETTLE_FRAMES);
    h.get_by_label("Blending").click();
    h.run_steps(SETTLE_FRAMES);
    h.get_by_role_and_label(Role::Label, "Opacity");

    execute(&mut h.state_mut().session, "viewport.quickMask.toggleEdit", &json!({})).unwrap();
    h.run_steps(SETTLE_FRAMES);
    h.get_by_role_and_label(Role::Button, &source_card);
    assert!(h.query_by_label("Hit-test").is_none());
    assert_eq!(h.state().session.selected_layer(), Some(instance));
    assert_eq!(h.state().session.history_labels(), history);
}

#[test]
fn linked_layers_row_buttons_reopen_properties_for_the_clicked_layer() {
    use texturecraft_ui_egui::docking::Panel;

    let (mut h, instance, source) = instance_harness(false);
    execute(&mut h.state_mut().session, "layer.rename", &json!({"layer": instance.0, "name": "Trim"})).unwrap();
    let history = h.state().session.history_labels();
    let set = set_name(&h, instance);
    for (layer, name) in [(source, "Steel"), (instance, "Trim")] {
        h.state_mut().ui.dock.close(Panel::Properties);
        h.run_steps(SETTLE_FRAMES);
        assert!(!h.state().ui.dock.is_open(Panel::Properties));
        h.get_by_role_and_label(Role::Button, &format!("Show linked layers for {name}")).click();
        h.run_steps(SETTLE_FRAMES);
        assert_eq!(h.state().session.selected_layer(), Some(layer));
        assert!(h.state().ui.dock.is_open(Panel::Properties));
        h.get_by_role_and_label(Role::Button, &format!("1. Trim ({set})"));
        assert_eq!(h.state().session.history_labels(), history);
    }
}

#[test]
fn linked_layers_reveal_a_target_inside_closed_folders() {
    let (mut h, instance, source) = instance_harness(false);
    let s = &mut h.state_mut().session;
    execute(s, "layer.rename", &json!({"layer": instance.0, "name": "Nested trim"})).unwrap();
    let mut child = instance;
    for _ in 0..2 {
        let folder = execute(s, "layer.group", &json!({"layer": child.0})).unwrap();
        child = LayerId(folder["layer"].as_u64().unwrap());
        let LayerKind::Group { collapsed, .. } = &mut s.doc.project.layer_mut(child).unwrap().kind else { unreachable!() };
        *collapsed = true;
    }
    execute(s, "layer.select", &json!({"layer": source.0})).unwrap();
    let history = s.history_labels();
    h.run_steps(SETTLE_FRAMES);
    assert!(h.query_by_role_and_label(Role::ListItem, "Nested trim").is_none());
    let label = format!("1. Nested trim ({})", set_name(&h, instance));
    h.get_by_role_and_label(Role::Button, &label).click();
    h.run_steps(SETTLE_FRAMES);
    assert_eq!(h.state().session.selected_layer(), Some(instance));
    h.get_by_role_and_label(Role::ListItem, "Nested trim");
    assert_eq!(h.state().session.history_labels(), history);
}

#[test]
fn the_source_card_names_the_source_and_its_texture_set_and_a_click_selects_it() {
    let (mut harness, instance, source) = instance_harness(false);
    assert_eq!(harness.state().session.selected_layer(), Some(instance));

    let card = format!("Steel {}", set_name(&harness, source));
    harness.get_by_role_and_label(Role::Button, &card).click();
    harness.run_steps(SETTLE_FRAMES);

    assert_eq!(harness.state().session.selected_layer(), Some(source), "the click goes to the source");
}

#[test]
fn a_source_that_is_gone_shows_a_missing_layer_that_takes_no_click() {
    let (mut harness, instance, _) = instance_harness(true);
    let card = format!("Missing layer {}", set_name(&harness, instance));
    let missing = harness.get_by_role_and_label(Role::Button, &card);
    assert!(missing.accesskit_node().is_disabled(), "a missing source can't be gone to");

    // A real press and release on the card
    let steps = harness.state().session.history_labels().len();
    let at = missing.rect().center();
    harness.drag_at(at);
    harness.run_steps(1);
    harness.drop_at(at);
    harness.run_steps(SETTLE_FRAMES);

    assert_eq!(harness.state().session.selected_layer(), Some(instance));
    assert_eq!(harness.state().session.history_labels().len(), steps, "the click ran nothing");
}
