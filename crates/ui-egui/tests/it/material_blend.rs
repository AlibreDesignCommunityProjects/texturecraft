//! Two ordinary shelf fills with a paintable mask, created from Texture Set Settings

use egui::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use texturecraft_engine::{
    StackTarget,
    core::{Channel, EffectKind},
};
use texturecraft_ui_egui::{TextureCraftApp, docking::Panel};

#[test]
fn material_blend_in_settings_selects_the_overlay_mask() {
    let session = texturecraft_engine::sample_session(128, 64).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1600.0, 1600.0))
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, session));
    h.state_mut().ui.prefs.language = "en".into();
    h.state_mut().ui.dock.focus(Panel::TextureSetSettings);
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Blend two materials").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Overlay material · Copper").click();
    h.run_steps(5);
    h.get_by_role_and_label(Role::ListBoxOption, "Brass").click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Overlay material · Brass");
    h.get_by_role_and_label(Role::Button, "Add material layers").click();
    h.run_steps(4);
    let s = &h.state().session;
    let overlay = s.doc.project.layer(s.selected_layer().unwrap()).unwrap();
    assert_eq!(s.target, StackTarget::Mask);
    assert!(s.doc.project.texture_sets[s.ts()].has_channel(Channel::BlendingMask));
    assert!(matches!(&overlay.content_effects[0].kind, EffectKind::Material(fill) if fill.material.as_deref() == Some("brass")));
    assert!(h.query_by_label("Add material layers").is_none());
}
