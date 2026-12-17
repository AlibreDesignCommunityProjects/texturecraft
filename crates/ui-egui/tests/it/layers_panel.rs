//! The Layers panel rows: thumbnails select and disclose their own effects without editing the
//! document, and the thumbnail images arrive from the worker.

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable, by};
use serde_json::{Value, json};
use texturecraft_engine::compose::ThumbTarget;
use texturecraft_engine::core::{Channel, EffectKind, LayerId, LayerKind, Source};
use texturecraft_engine::{StackTarget, execute};
use texturecraft_ui_egui::TextureCraftApp;

use crate::SETTLE_FRAMES;

fn id(v: Value, key: &str) -> u64 {
    v[key].as_u64().unwrap()
}

/// A session whose top layer, "Masked fill", has one content effect and a mask with one effect.
fn harness() -> (Harness<'static, TextureCraftApp>, LayerId) {
    let mut session = texturecraft_engine::sample_session(256, 64).unwrap();
    let layer = LayerId(id(execute(&mut session, "layer.add.fill", &json!({"color": "#336699"})).unwrap(), "layer"));
    execute(&mut session, "layer.rename", &json!({"layer": layer.0, "name": "Masked fill"})).unwrap();
    execute(&mut session, "effect.add.filter", &json!({"target": "content", "filter": "invert", "name": "Effect A"})).unwrap();
    execute(&mut session, "mask.add.black", &Value::Null).unwrap();
    execute(&mut session, "effect.add.generator", &json!({"generator": "position", "level": 0.5, "name": "Effect M"})).unwrap();
    execute(&mut session, "layer.select", &json!({"layer": layer.0})).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1600.0, 1200.0))
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, session));
    h.run_steps(4);
    (h, layer)
}

/// Centre of the content (`mask` false) or mask thumbnail of the top-level, non-folder row
/// labelled `name`: after the 7-point edge, the 20-point eye column, then 36-point squares 4 apart.
fn thumb(h: &Harness<'_, TextureCraftApp>, name: &str, mask: bool) -> egui::Pos2 {
    let row = h.get_by_label(name).rect();
    let x = row.left() + 7.0 + 20.0 + 18.0 + if mask { 40.0 } else { 0.0 };
    egui::pos2(x, row.center().y)
}

/// The accessible name of the mask thumbnail of the layer "Masked fill"
const MASK_THUMBNAIL_NAME: &str = "Select the mask (Alt+click: show it in the viewport, Shift+click: switch it on or off) (Masked fill)";

/// Toggle the effect rows through the selected layer's content thumbnail.
pub(super) fn click_selected_content_thumbnail(h: &mut Harness<'_, TextureCraftApp>) {
    let layer = h.state().session.selected_layer().unwrap();
    let name = &h.state().session.doc.project.layers[&layer].name;
    h.get_by_label(&format!("Select the layer content ({name})")).click();
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, TextureCraftApp>, at: egui::Pos2) {
    h.drag_at(at);
    h.drop_at(at);
    h.run_steps(3);
}

/// An instance without a mask of its own shows its source's mask thumbnail with the effect badge, so
/// that thumbnail opens the source mask's effects and each of those rows can be selected from the instance.
#[test]
fn an_instance_mask_thumbnail_opens_the_inherited_mask_effects() {
    let (mut h, source) = harness();
    let instance = LayerId(id(execute(&mut h.state_mut().session, "layer.instance", &json!({"layer": source.0})).unwrap(), "layer"));
    execute(&mut h.state_mut().session, "layer.rename", &json!({"layer": instance.0, "name": "Instance row"})).unwrap();
    execute(&mut h.state_mut().session, "layer.select", &json!({"layer": instance.0})).unwrap();
    h.run_steps(4);
    assert!(h.state().session.doc.project.layers[&instance].mask.is_none(), "the instance draws with its source's mask");
    assert!(h.query_by_label("Effect M").is_none(), "stacks start closed");

    let mask = thumb(&h, "Instance row", true);
    click(&mut h, mask);
    assert_eq!(h.state().session.selected_layer(), Some(instance));
    assert_eq!(h.state().session.target, StackTarget::Mask);
    assert!(h.query_by_label("Effect M").is_some(), "the inherited mask effect is listed");
    click(&mut h, mask);
    assert!(h.query_by_label("Effect M").is_none(), "the same thumbnail closes the stack");
    click(&mut h, mask);

    // Select the effect through the instance
    let row = h.get_by_label("Effect M").rect();
    click(&mut h, row.center());

    let StackTarget::Effect(effect) = h.state().session.target else { panic!("{:?}", h.state().session.target) };
    assert_eq!(h.state().session.doc.project.effect(effect).map(|(owner, _)| owner), Some(source));
    assert_eq!(h.state().session.selected_layer(), Some(instance));
    assert!(h.query_by_label("Effect M").is_some(), "selecting an effect leaves its stack open");
}

/// An instance with a mask of its own lists that mask's effects, not its source's.
#[test]
fn an_instance_with_its_own_mask_opens_its_own_mask_effects() {
    let (mut h, source) = harness();
    let instance = LayerId(id(execute(&mut h.state_mut().session, "layer.instance", &json!({"layer": source.0})).unwrap(), "layer"));
    execute(&mut h.state_mut().session, "layer.rename", &json!({"layer": instance.0, "name": "Instance row"})).unwrap();
    execute(&mut h.state_mut().session, "layer.select", &json!({"layer": instance.0})).unwrap();
    execute(&mut h.state_mut().session, "mask.add.black", &Value::Null).unwrap();
    execute(&mut h.state_mut().session, "effect.add.generator", &json!({"generator": "position", "level": 0.5, "name": "Own effect"})).unwrap();
    execute(&mut h.state_mut().session, "layer.select", &json!({"layer": instance.0})).unwrap();
    h.run_steps(4);

    let mask = thumb(&h, "Instance row", true);
    click(&mut h, mask);

    assert!(h.query_by_label("Own effect").is_some(), "the instance's own mask effect is listed");
    assert!(h.query_by_label("Effect M").is_none(), "the source's mask effect is not");
}

#[test]
fn mask_and_content_thumbnails_toggle_their_own_stacks() {
    let (mut h, layer) = harness();
    let content = thumb(&h, "Masked fill", false);
    let mask = thumb(&h, "Masked fill", true);
    assert!(h.query_by_label("Effect A").is_none() && h.query_by_label("Effect M").is_none(), "stacks start closed");

    click(&mut h, mask);
    assert_eq!(h.state().session.selected_layer(), Some(layer));
    assert_eq!(h.state().session.target, StackTarget::Mask);
    assert!(h.query_by_label("Effect M").is_some());
    click(&mut h, mask);
    assert!(h.query_by_label("Effect M").is_none(), "the same mask thumbnail closes its stack");
    click(&mut h, mask);
    assert!(h.query_by_label("Effect M").is_some());

    click(&mut h, content);
    assert_eq!(h.state().session.target, StackTarget::Content);
    assert!(h.query_by_label("Effect M").is_none(), "switching thumbnails closes the mask stack");
    assert!(h.query_by_label("Effect A").is_some());
    click(&mut h, content);
    assert!(h.query_by_label("Effect A").is_none(), "the same content thumbnail closes its stack");
    click(&mut h, content);
    let row = h.get_by_label("Effect A").rect();
    click(&mut h, row.center());
    assert!(matches!(h.state().session.target, StackTarget::Effect(_)));
    assert!(h.query_by_label("Effect A").is_some(), "selecting an effect leaves its stack open");
}

#[test]
fn keyboard_toggles_effects_without_editing_the_document() {
    let (mut h, layer) = harness();
    let session = &h.state().session;
    let (project, history, modified) = (session.doc.project.clone(), session.history_labels(), session.modified);
    let content = "Select the layer content (Masked fill)";
    assert_eq!(h.get_by_label(content).accesskit_node().data().is_expanded(), Some(false));

    // Use the standard button keys so both paths preserve focus
    h.get_by_label(content).focus();
    h.run_steps(3);
    assert!(h.get_by_label(content).is_focused());
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.query_by_label("Effect A").is_some());
    h.key_press(egui::Key::Space);
    h.run_steps(3);
    assert!(h.query_by_label("Effect A").is_none());
    assert_eq!(h.get_by_label(content).accesskit_node().data().is_expanded(), Some(false));

    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.get_by_label(content).is_focused());
    assert_eq!(h.get_by_label(content).accesskit_node().data().is_expanded(), Some(true));

    let session = &h.state().session;
    let empty = session.doc.project.texture_sets[session.ts()]
        .stack
        .iter()
        .rev()
        .find_map(|id| {
            let layer = session.doc.project.layers.get(id)?;
            (layer.mask.is_none() && layer.content_effects.is_empty()).then(|| (*id, layer.name.clone()))
        })
        .expect("sample contains an empty paint layer");
    let empty_thumbnail = format!("Select the layer content ({})", empty.1);
    h.get_by_label(&empty_thumbnail).focus();
    h.run_steps(3);
    assert!(h.get_by_label(&empty_thumbnail).is_focused());
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().session.selected_layer(), Some(empty.0));
    assert_ne!(empty.0, layer);
    assert!(h.query_by_label("Effect A").is_none() && h.query_by_label("Effect M").is_none(), "switching layers closes the old stack");
    assert_eq!(h.get_by_label(&empty_thumbnail).accesskit_node().data().is_expanded(), None);

    let session = &h.state().session;
    assert_eq!(session.doc.project, project);
    assert_eq!(session.history_labels(), history);
    assert_eq!(session.modified, modified);
}

#[test]
fn visible_rows_get_their_thumbnails() {
    let (mut h, layer) = harness();
    let content = ThumbTarget::Content { layer, channel: Channel::BaseColor };
    let mask = ThumbTarget::Mask { layer };
    let effect = h.state().session.doc.project.layers[&layer].content_effects[0].id;
    let stage = ThumbTarget::Stage { effect, channel: Channel::BaseColor };
    click_selected_content_thumbnail(&mut h);
    let t0 = std::time::Instant::now();
    while ![content, mask, stage].iter().all(|target| h.state().layer_panel.service().is_fresh(*target)) {
        assert!(t0.elapsed().as_secs() < 60, "thumbnails never arrived");
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn deeply_nested_effect_visibility_is_reachable_in_a_narrow_panel() {
    use craft_behavior::dock::Node;
    use craft_behavior::dock::SplitSize;
    use texturecraft_ui_egui::docking::Dock;

    let (mut harness, layer) = harness();
    for _ in 0..6 {
        execute(&mut harness.state_mut().session, "layer.group", &Value::Null).unwrap();
    }

    let workspace = harness.state().ui.dock.workspace().clone();
    let mut layout = workspace.layout().clone();
    let Some(Node::Split { second, .. }) = layout.root.as_mut() else { panic!("default columns") };
    let Node::Split { size, second: column, .. } = second.as_mut() else { panic!("viewport and right column") };
    *size = SplitSize::Ratio(0.99);

    // Give Layers enough height to show the nested stack
    let Node::Split { second: below_sets, .. } = column.as_mut() else { panic!("texture sets and the rest") };
    let Node::Split { size: layers_share, .. } = below_sets.as_mut() else { panic!("layers and properties") };
    *layers_share = SplitSize::Ratio(0.9);
    let workspace = texturecraft_ui_egui::docking::Workspace::from_parts(layout, workspace.hidden().to_vec(), workspace.floated().to_vec());
    harness.state_mut().ui.dock = Dock::from_value(serde_json::to_value(workspace).unwrap());

    // Closing Properties lets the column shrink to the Layers minimum
    harness.state_mut().ui.dock.close(texturecraft_ui_egui::docking::Panel::Properties);
    harness.run_steps(4);

    harness.state_mut().run("layer.select", json!({"layer": layer.0})).unwrap();
    harness.run_steps(3);
    click_selected_content_thumbnail(&mut harness);
    let row = harness.get_by_label("Effect A").rect();
    assert!(row.width() < 180.0, "the test must use a compact panel: {row:?}");

    // The nesting gives way to the row's edge, eye column, preview, gap, name and remove column
    let indent = (row.width() - 7.0 - 22.0 - 21.6 - 8.0 - 20.0 - 27.0).max(0.0);
    click(&mut harness, egui::pos2(row.left() + 15.0 + indent, row.center().y));

    let content = &harness.state().session.doc.project.layers[&layer].content_effects;
    assert!(!content.iter().find(|effect| effect.name == "Effect A").unwrap().visible, "the compact eye toggles the effect instead of missing the panel");
}

/// Every painted shape of the last frame, folded groups flattened.
fn shapes(h: &Harness<'_, TextureCraftApp>) -> Vec<egui::Shape> {
    fn flatten(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
        match shape {
            egui::Shape::Vec(inner) => inner.iter().for_each(|shape| flatten(shape, out)),
            other => out.push(other.clone()),
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|clipped| flatten(&clipped.shape, &mut out));
    out
}

fn hidpi_harness() -> (Harness<'static, TextureCraftApp>, LayerId) {
    let mut session = texturecraft_engine::sample_session(256, 64).unwrap();
    let layer = LayerId(id(execute(&mut session, "layer.add.fill", &json!({"color": "#336699"})).unwrap(), "layer"));
    execute(&mut session, "layer.rename", &json!({"layer": layer.0, "name": "Active one"})).unwrap();
    execute(&mut session, "layer.select", &json!({"layer": layer.0})).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .with_pixels_per_point(2.0)
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, session));
    h.run_steps(4);
    (h, layer)
}

#[test]
fn the_active_layer_row_has_its_own_strong_fill_and_a_wide_edge_at_scale_two() {
    use texturecraft_ui_egui::dock::selected_layer_fill;
    use texturecraft_ui_egui::theme::{Accent, Brightness, Tokens};

    let (h, _) = hidpi_harness();
    assert_eq!(h.ctx.pixels_per_point(), 2.0);
    let tokens = Tokens::get(&h.ctx);
    let row = h.get_by_label("Active one").rect();
    let fill = selected_layer_fill(&tokens);
    assert_ne!(fill, tokens.row_selected, "the active layer row is more tinted than the plain selected shade");
    let painted = shapes(&h);
    let rects: Vec<_> = painted
        .iter()
        .filter_map(|shape| match shape {
            egui::Shape::Rect(rect) => Some((rect.rect, rect.fill)),
            _ => None,
        })
        .collect();
    assert!(
        rects.iter().any(|(rect, color)| *color == fill && rect.width() >= row.width() - 1.0 && rect.contains(row.center())),
        "the whole active row gets the highlight fill"
    );
    assert!(
        rects.iter().any(|(rect, color)| *color == tokens.accent
            && (rect.width() - 4.0).abs() < 0.01
            && rect.left() <= row.left() + 0.5
            && rect.contains(egui::pos2(rect.center().x, row.center().y))),
        "a 4 point accent edge marks the row"
    );

    // Neighbouring rows keep the alternating shades
    assert!(rects.iter().all(|(rect, color)| *color != fill || rect.contains(row.center())), "only the active row carries the highlight");

    // The lettering keeps its contrast on the stronger fill in every theme
    let lum = |c: egui::Color32| {
        let f = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    };
    let contrast = |a: egui::Color32, b: egui::Color32| (lum(a).max(lum(b)) + 0.05) / (lum(a).min(lum(b)) + 0.05);
    for brightness in Brightness::ALL {
        for accent in Accent::ALL {
            let tokens = Tokens::for_brightness(brightness).with_accent(accent);
            let fill = selected_layer_fill(&tokens);
            assert!(contrast(tokens.text_strong, fill) >= 4.5, "{brightness:?} {accent:?}: name on the active row");
            assert!(
                contrast(tokens.text_dim, fill) >= (contrast(tokens.text_dim, tokens.row_selected) - 0.5).min(3.0),
                "{brightness:?} {accent:?}: subtitle on the active row is not much dimmer than on the plain selected shade"
            );
            assert!(contrast(fill, tokens.panel) >= 1.15, "{brightness:?} {accent:?}: the active row stands out from the panel");
        }
    }
}

#[test]
fn the_layer_eye_looks_clearly_different_when_visible_and_hidden_at_scale_two() {
    let (mut h, layer) = hidpi_harness();
    let tokens = texturecraft_ui_egui::theme::Tokens::get(&h.ctx);
    let row = h.get_by_label("Active one").rect();
    let eye_center = egui::pos2(row.left() + 7.0 + 8.0, row.center().y);

    // What is painted on the eye: (glyph, glyph colour, chip fill behind it)
    let eye = |h: &Harness<'_, TextureCraftApp>| {
        let painted = shapes(h);
        let glyph = painted
            .iter()
            .find_map(|shape| match shape {
                egui::Shape::Text(text) if text.visual_bounding_rect().contains(eye_center) && !text.galley.text().trim().is_empty() => {
                    Some((text.galley.text().to_string(), text.galley.job.sections[0].format.color))
                }
                _ => None,
            })
            .expect("the eye glyph is painted");
        let chip = painted.iter().find_map(|shape| match shape {
            egui::Shape::Rect(rect) if rect.rect.contains(eye_center) && rect.rect.width() < 20.0 => Some(rect.fill),
            _ => None,
        });
        (glyph.0, glyph.1, chip)
    };
    let (on_glyph, on_color, on_chip) = eye(&h);
    execute(&mut h.state_mut().session, "layer.visible", &json!({"layer": layer.0})).unwrap();
    h.run_steps(3);
    let (off_glyph, off_color, off_chip) = eye(&h);
    assert_ne!(on_glyph, off_glyph, "a hidden layer shows the crossed-out eye");
    assert_ne!(on_color, off_color, "the glyph colour changes with the state");
    assert_eq!(on_color, tokens.text_strong);
    assert_eq!(off_color, tokens.text_dim);
    assert_eq!(on_chip, Some(tokens.accent_dim), "a visible layer's eye sits on an accent chip");
    assert_eq!(off_chip, None, "a hidden layer's eye has no chip");
}

const LONG_NAME: &str = "Weathered painted steel plate with scratched edges";

/// The app in a 1280 x 800 window with one layer named `LONG_NAME`.
fn narrow_harness() -> Harness<'static, TextureCraftApp> {
    let mut session = texturecraft_engine::sample_session(256, 64).unwrap();
    let layer = id(execute(&mut session, "layer.add.fill", &json!({"color": "#336699"})).unwrap(), "layer");
    execute(&mut session, "layer.rename", &json!({"layer": layer, "name": LONG_NAME})).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, session));
    h.state_mut().ui.prefs.language = "en".into();
    h.run_steps(4);
    h
}

#[test]
fn layer_toolbar_stays_on_one_row_in_a_1280_by_800_window() {
    let h = narrow_harness();
    let buttons = ["Add paint layer", "Add fill layer", "Add smart material", "Add folder"].map(|label| h.get_by_label(label).rect());

    let wand = h.get_by_label("Add effect").rect();
    let remove = h.query_all_by_label_contains("Remove layer").next().expect("the remove button").rect();
    for rect in buttons.into_iter().chain([remove]) {
        assert!((rect.center().y - wand.center().y).abs() < 1.0, "the toolbar wrapped: {rect:?} against {wand:?}");
    }
    let row = h.get_by_label(LONG_NAME).rect();
    assert!(remove.right() <= row.right() + 1.0, "the last button stays inside the panel: {remove:?} against {row:?}");
}

#[test]
fn a_layer_name_cut_short_shows_in_full_on_hover() {
    let mut h = narrow_harness();
    let row = h.get_by_label(LONG_NAME).rect();
    let before = h.query_all_by_label_contains(LONG_NAME).count();
    h.hover_at(egui::pos2(row.left() + 125.0, row.center().y));
    h.run_steps(30);
    assert_eq!(h.query_all_by_label_contains(LONG_NAME).count(), before + 1, "the tooltip carries the full name");
}

const LONG_EFFECT_NAME: &str = "Edge wear from curvature with dirt accumulation";

#[test]
fn an_effect_name_cut_short_shows_in_full_on_hover() {
    let mut session = texturecraft_engine::sample_session(256, 64).unwrap();
    let layer = id(execute(&mut session, "layer.add.fill", &json!({"color": "#336699"})).unwrap(), "layer");
    execute(&mut session, "effect.add.filter", &json!({"target": "content", "filter": "invert", "name": LONG_EFFECT_NAME})).unwrap();
    execute(&mut session, "layer.select", &json!({"layer": layer})).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, session));
    h.state_mut().ui.prefs.language = "en".into();
    h.run_steps(4);

    click_selected_content_thumbnail(&mut h);
    let row = h.get_by_label(LONG_EFFECT_NAME).rect();
    let before = h.query_all_by_label_contains(LONG_EFFECT_NAME).count();
    h.hover_at(egui::pos2(row.left() + 75.0, row.center().y));
    h.run_steps(30);
    assert_eq!(h.query_all_by_label_contains(LONG_EFFECT_NAME).count(), before + 1, "the tooltip carries the full effect name");
}

fn right_click(h: &mut Harness<'_, TextureCraftApp>, at: egui::Pos2) {
    h.hover_at(at);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
    }
    h.run_steps(3);
}

#[test]
fn instance_targets_mark_the_source_and_warn_about_missing_channels() {
    let (mut h, layer) = harness();
    let from = h.state().session.ts();
    let to = 1 - from;
    let sets = &mut h.state_mut().session.doc.project.texture_sets;
    sets[from].name = "Original".into();
    sets[to].name = "Destination".into();
    sets[to].channels.retain(|(ch, _)| *ch != Channel::Metallic);
    h.run_steps(SETTLE_FRAMES);
    let history = h.state().session.history_labels();
    let at = h.get_by_label("Masked fill").rect().center();
    right_click(&mut h, at);
    h.get_by_label("Instantiate across texture sets").click();
    h.run_steps(SETTLE_FRAMES);
    let original = format!("{}. Original (source)", from + 1);
    let destination = format!("{}. Destination", to + 1);
    assert!(h.get_by_role_and_label(egui::Role::CheckBox, &original).accesskit_node().is_disabled());
    h.get_by_label("Missing Metallic");
    assert!(!h.get_by_label("Create instances").accesskit_node().is_disabled());
    h.get_by_label("Select none").click();
    h.run_steps(3);
    assert!(h.get_by_label("Create instances").accesskit_node().is_disabled());
    let ctx = h.ctx.clone();
    let reply = texturecraft_ui_egui::control::handle(h.state_mut(), &ctx, "ui.menu.invoke", &json!({"id": "layer.instantiateAll"}));
    assert_eq!(reply["ok"], true);
    h.run_steps(3);
    assert!(h.get_by_label("Create instances").accesskit_node().is_disabled(), "reopening the menu keeps an empty choice");
    h.get_by_label("Select all").click();
    h.run_steps(3);
    h.get_by_role_and_label(egui::Role::CheckBox, &destination).click();
    h.run_steps(3);
    assert!(h.get_by_label("Create instances").accesskit_node().is_disabled());
    h.get_by_role_and_label(egui::Role::CheckBox, &destination).click();
    h.run_steps(3);
    assert_eq!(h.state().session.history_labels(), history);
    h.get_by_label("Create instances").focus();
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(SETTLE_FRAMES);
    let s = &h.state().session;
    let created = *s.doc.project.texture_sets[to].stack.last().unwrap();
    assert_eq!(s.doc.project.layer(created).unwrap().instance_source(), Some(layer));
    assert_eq!(s.history_labels().len(), history.len() + 1);
}

#[test]
fn instance_targets_distinguish_sets_with_duplicate_names() {
    let mut mesh = texturecraft_engine::geom::primitives::material_ball();
    mesh.materials.push("Extra".into());
    let mut s = texturecraft_engine::Session::new_project("t", mesh, "builtin:material_ball", None, 256).unwrap();
    let other = id(execute(&mut s, "layer.add.fill", &json!({})).unwrap(), "layer");
    let src = LayerId(id(execute(&mut s, "layer.add.fill", &json!({})).unwrap(), "layer"));
    for ts in [1, 2] {
        execute(&mut s, "textureSet.rename", &json!({"ts": ts, "name": "Trim"})).unwrap();
    }
    let untouched = s.doc.project.texture_sets[1].stack.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1600.0, 1200.0))
        .with_context_setup(texturecraft_ui_egui::framework::install_headless)
        .build_eframe(|cc| TextureCraftApp::new(cc, s));
    h.run_steps(SETTLE_FRAMES);
    let ctx = h.ctx.clone();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "layer.instantiateAll");
    h.run_steps(SETTLE_FRAMES);
    h.get_by_role_and_label(egui::Role::CheckBox, "2. Trim").click();
    h.run_steps(3);
    h.get_by_role_and_label(egui::Role::CheckBox, "3. Trim");
    // A caller can select another layer and invoke the menu before the user confirms.
    execute(&mut h.state_mut().session, "layer.select", &json!({"layer": other})).unwrap();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "layer.instantiateAll");
    h.run_steps(3);
    h.get_by_label("Create instances").click();
    h.run_steps(SETTLE_FRAMES);
    let project = &h.state().session.doc.project;
    assert_eq!(project.texture_sets[1].stack, untouched);
    let created = *project.texture_sets[2].stack.last().unwrap();
    assert_eq!(project.layer(created).unwrap().instance_source(), Some(src));
}

#[test]
fn instance_targets_reopen_after_a_set_rename_in_the_same_control_batch() {
    let (mut h, source) = harness();
    h.state_mut().ui.prefs.language = "en".into();
    let ctx = h.ctx.clone();
    let to = 1 - h.state().session.ts();
    let menu = json!({"id": "layer.instantiateAll"});
    let control = texturecraft_ui_egui::control::handle;
    assert_eq!(control(h.state_mut(), &ctx, "ui.menu.invoke", &menu)["ok"], true);
    h.run_steps(SETTLE_FRAMES);
    h.get_by_label("Select none").click();
    h.run_steps(3);

    // Both requests arrive before the next frame.
    let rename = json!({"id":"textureSet.rename", "params":{"ts":to, "name":"New trim"}});
    assert_eq!(control(h.state_mut(), &ctx, "command.run", &rename)["ok"], true);
    assert_eq!(control(h.state_mut(), &ctx, "ui.menu.invoke", &menu)["ok"], true);
    h.run_steps(SETTLE_FRAMES);
    h.get_by_role_and_label(egui::Role::CheckBox, &format!("{}. New trim", to + 1));
    h.get_by_label("Create instances").click();
    h.run_steps(SETTLE_FRAMES);
    let project = &h.state().session.doc.project;
    let created = *project.texture_sets[to].stack.last().unwrap();
    assert_eq!(project.layer(created).unwrap().instance_source(), Some(source));
}

#[test]
fn instance_targets_cancel_when_flatten_rebinds_the_same_row() {
    let (mut h, _) = harness();
    h.state_mut().ui.prefs.language = "en".into();
    let ctx = h.ctx.clone();
    let s = &mut h.state_mut().session;
    let source = id(execute(s, "layer.add.fill", &json!({})).unwrap(), "layer");
    let row = LayerId(id(execute(s, "layer.instance", &json!({"layer":source})).unwrap(), "layer"));
    let to = 1 - s.ts();
    let before = s.doc.project.texture_sets[to].stack.clone();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "layer.instantiateAll");
    h.run_steps(SETTLE_FRAMES);
    h.get_by_label("Create instances");

    let flatten = json!({"id":"layer.flatten", "params":{"layer":row.0}});
    let reply = texturecraft_ui_egui::control::handle(h.state_mut(), &ctx, "command.run", &flatten);
    assert_eq!(reply["ok"], true, "{reply}");
    h.run_steps(SETTLE_FRAMES);
    let project = &h.state().session.doc.project;
    assert_eq!(project.content_layer(row).unwrap().id, row);
    assert!(h.query_by_label("Create instances").is_none());
    let notice = h.get_by_label_contains("Choose the destinations again");
    assert_eq!(notice.accesskit_node().live(), egui::accesskit::Live::Polite);
    assert_eq!(project.texture_sets[to].stack, before);
}

#[test]
fn instance_targets_keep_the_source_when_the_active_set_has_no_selection() {
    let (mut h, source) = harness();
    h.state_mut().ui.prefs.language = "en".into();
    let ctx = h.ctx.clone();
    let from = h.state().session.ts();
    let to = 1 - from;
    let s = &mut h.state_mut().session;
    execute(s, "textureSet.select", &json!({"ts":to})).unwrap();
    let selected = s.selected_layer().unwrap();
    execute(s, "layer.select", &json!({"layer":selected.0, "toggle":true})).unwrap();
    execute(s, "textureSet.select", &json!({"ts":from})).unwrap();
    texturecraft_ui_egui::menus::invoke(h.state_mut(), &ctx, "layer.instantiateAll");
    h.run_steps(SETTLE_FRAMES);

    let switch = json!({"id":"textureSet.select", "params":{"ts":to}});
    let reply = texturecraft_ui_egui::control::handle(h.state_mut(), &ctx, "command.run", &switch);
    assert_eq!(reply["ok"], true, "{reply}");
    h.run_steps(3);
    let s = &mut h.state_mut().session;
    assert_eq!(s.selected_layer(), None);
    assert!(execute(s, "layer.instantiateSets", &json!({"textureSets":[to]})).is_err());
    let history = s.history_labels();
    h.get_by_label("Create instances").click();
    h.run_steps(SETTLE_FRAMES);
    let s = &h.state().session;
    assert_eq!(s.ts(), to);
    let created = *s.doc.project.texture_sets[to].stack.last().unwrap();
    assert_eq!(s.doc.project.layer(created).unwrap().instance_source(), Some(source));
    assert_eq!(s.history_labels().len(), history.len() + 1);
}

#[test]
fn instance_targets_escape_and_mesh_changes_cancel_without_editing() {
    let (mut h, _) = harness();
    let history = h.state().session.history_labels();
    h.state_mut().ui.keymap.insert("layer.instantiateAll".into(), "F7".into());
    h.run_steps(2);
    for change_mesh in [false, true] {
        h.key_press(egui::Key::F7);
        h.run_steps(SETTLE_FRAMES);
        assert!(!h.get_by_label("Create instances").accesskit_node().is_disabled(), "a fresh dialog starts with destinations selected");
        if change_mesh {
            h.state_mut().session.mesh_id += 1;
        } else {
            h.get_by_label("Select none").click();
            h.run_steps(3);
            assert!(h.get_by_label("Create instances").accesskit_node().is_disabled());
            h.key_press(egui::Key::Escape);
        }
        h.run_steps(SETTLE_FRAMES);
        assert!(h.query_by_label("Create instances").is_none());
        assert_eq!(h.state().session.history_labels(), history);
    }
}

#[test]
fn thumbnail_menus_apply_actions_to_the_clicked_layer_and_stack() {
    let (mut h, clicked) = harness();
    let selected = {
        let session = &mut h.state_mut().session;
        let layer = LayerId(id(execute(session, "layer.add.fill", &json!({"name": "Another fill"})).unwrap(), "layer"));
        execute(session, "mask.add.white", &Value::Null).unwrap();
        layer
    };
    h.run_steps(3);

    assert_eq!(h.state().session.selected_layer(), Some(selected));

    let at = thumb(&h, "Masked fill", true);
    right_click(&mut h, at);
    assert!(h.query_by_label("Flatten layer").is_none());
    h.get_by_label("Toggle mask").click();
    h.run_steps(3);
    let project = &h.state().session.doc.project;

    assert!(!project.layers[&clicked].mask.as_ref().unwrap().enabled);
    assert!(project.layers[&selected].mask.as_ref().unwrap().enabled);
    assert_eq!(h.state().session.target, StackTarget::Mask);

    // Opening the material menu must preserve the selected mask
    let at = thumb(&h, "Masked fill", false);
    right_click(&mut h, at);
    assert!(h.query_by_label("Toggle mask").is_none());

    // The same items as the toolbar's Add effect on the content: a generator can't go there, so it is greyed
    assert!(h.get_by_label_contains("Add generator").accesskit_node().is_disabled());
    h.get_by_label_contains("Add levels").click();
    h.run_steps(3);
    let layer = &h.state().session.doc.project.layers[&clicked];

    assert_eq!(layer.content_effects.len(), 2);
    assert_eq!(layer.mask.as_ref().unwrap().effects.len(), 1);
}

/// The mask thumbnail keeps the keyboard route from #771: Shift+F10 opens its menu, the arrow
/// keys move focus into it, Escape dismisses it and focus returns to the thumbnail. This is
/// separate from the mouse fill case below, not a replacement for it.
#[test]
fn focused_mask_thumbnail_opens_and_dismisses_its_menu_from_the_keyboard() {
    let (mut h, _) = harness();

    h.get_by_label(MASK_THUMBNAIL_NAME).focus();
    h.run_steps(3);
    assert!(h.get_by_label(MASK_THUMBNAIL_NAME).is_focused());

    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::F10);
    h.run_steps(3);
    assert!(h.query_by_label("Toggle mask").is_some());

    h.key_press(egui::Key::ArrowDown);
    h.run_steps(3);
    assert!(h.get_by_label("Toggle mask").is_focused());

    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_label("Toggle mask").is_none());
    assert!(h.get_by_label(MASK_THUMBNAIL_NAME).is_focused());
}

#[test]
fn the_mask_thumbnail_menu_adds_effects_to_the_mask() {
    let (mut h, layer) = harness();
    let at = thumb(&h, "Masked fill", false);
    click(&mut h, at);
    assert_eq!(h.state().session.target, StackTarget::Content);

    let at = thumb(&h, "Masked fill", true);
    right_click(&mut h, at);
    assert_eq!(h.state().session.target, StackTarget::Content, "opening the menu does not select a different target");
    assert!(
        h.query_by_label(&format!("{}  Add anchor point", egui_phosphor::regular::ANCHOR)).is_none(),
        "the mask menu leaves out anchor points, which record layer content"
    );
    h.get_by_label(&format!("{}  Add fill", egui_phosphor::regular::PAINT_BUCKET)).click();
    h.run_steps(3);

    let layer = &h.state().session.doc.project.layers[&layer];
    let mask = layer.mask.as_ref().expect("the layer keeps its mask");
    assert_eq!(mask.effects.len(), 2, "the mask menu adds a fill beside the existing mask effect");
    assert_eq!(layer.content_effects.len(), 1, "the content effects are untouched");
    let added = mask.effects.last().expect("the mask menu adds an effect");
    assert!(matches!(added.kind, texturecraft_engine::core::EffectKind::Fill { .. }));
    assert_eq!(h.state().session.target, StackTarget::Effect(added.id), "the new mask effect is selected");
}

/// Click the eye of the top-level row `name` with `modifiers` held (the eye sits in the first 20 points after the 7-point edge).
fn click_eye(h: &mut Harness<'_, TextureCraftApp>, name: &str, modifiers: egui::Modifiers) {
    let row = h.get_by_label(name).rect();
    h.event(egui::Event::ModifiersChanged(modifiers));
    click(h, egui::pos2(row.left() + 17.0, row.center().y));
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(2);
}

#[test]
fn the_row_menu_adds_a_height_combination_to_the_clicked_layers_mask() {
    let (mut h, layer) = harness();
    let row = h.get_by_label("Masked fill").rect();
    right_click(&mut h, row.center());
    h.get_by_label("Add mask with height combination").click();
    h.run_steps(3);

    let mask = h.state().session.doc.project.layers[&layer].mask.clone().unwrap();
    assert_eq!(mask.effects.len(), 2, "the compare lands in the existing mask");
    assert!(mask.effects.iter().any(|effect| matches!(effect.kind, texturecraft_engine::core::EffectKind::Compare { .. })));
}

#[test]
fn the_context_menu_solos_a_layer_without_touching_the_document() {
    let (mut h, layer) = harness();
    let (project, history, modified) = (h.state().session.doc.project.clone(), h.state().session.history_labels(), h.state().session.modified);
    let row = h.get_by_label("Masked fill").rect();
    right_click(&mut h, row.center());
    h.get_by_label("Solo layer").click();
    h.run_steps(3);
    assert_eq!(h.state().session.solo, Some(texturecraft_engine::Solo { layer, ignore_mask: false }));
    assert_eq!(h.state().session.doc.project, project, "soloing is not an edit");
    assert_eq!((h.state().session.history_labels(), h.state().session.modified), (history.clone(), modified));

    // The entry is lit while the layer is soloed; clicking it again ends the solo
    right_click(&mut h, row.center());
    h.get_by_label("Solo layer").click();
    h.run_steps(3);
    assert_eq!(h.state().session.solo, None);

    right_click(&mut h, row.center());
    h.get_by_label("Solo layer without its mask").click();
    h.run_steps(3);
    assert_eq!(h.state().session.solo, Some(texturecraft_engine::Solo { layer, ignore_mask: true }));
    right_click(&mut h, row.center());
    h.get_by_label("Solo layer without its mask").click();
    h.run_steps(3);
    assert_eq!(h.state().session.solo, Some(texturecraft_engine::Solo { layer, ignore_mask: false }), "the second entry only switches the mask back on");
    assert_eq!((h.state().session.doc.project.clone(), h.state().session.history_labels()), (project, history));
}

#[test]
fn alt_click_on_the_eye_solos_and_a_plain_click_still_hides() {
    let (mut h, layer) = harness();
    click_eye(&mut h, "Masked fill", egui::Modifiers::ALT);
    assert_eq!(h.state().session.solo, Some(texturecraft_engine::Solo { layer, ignore_mask: false }));
    assert!(h.state().session.doc.project.layers[&layer].visible, "Alt+click does not touch the layer's own eye");
    click_eye(&mut h, "Masked fill", egui::Modifiers::ALT);
    assert_eq!(h.state().session.solo, None, "Alt+click on the soloed layer ends the solo");
    click_eye(&mut h, "Masked fill", egui::Modifiers::ALT | egui::Modifiers::SHIFT);
    assert_eq!(h.state().session.solo, Some(texturecraft_engine::Solo { layer, ignore_mask: true }), "Alt+Shift also ignores the mask");
    click_eye(&mut h, "Masked fill", egui::Modifiers::ALT);
    assert_eq!(h.state().session.solo, None);
    click_eye(&mut h, "Masked fill", egui::Modifiers::NONE);
    assert!(!h.state().session.doc.project.layers[&layer].visible, "a plain click hides the layer as before");
    assert_eq!(h.state().session.solo, None);
}

fn alt_click(h: &mut Harness<'_, TextureCraftApp>, at: egui::Pos2) {
    click_with(h, at, egui::Modifiers::ALT);
}

/// A primary click at `position` with `modifiers` held
fn click_with(h: &mut Harness<'_, TextureCraftApp>, position: egui::Pos2, modifiers: egui::Modifiers) {
    h.event(egui::Event::ModifiersChanged(modifiers));
    h.hover_at(position);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: position, button: egui::PointerButton::Primary, pressed, modifiers });
        h.run_steps(2);
    }

    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(3);
}

#[test]
fn alt_click_on_a_mask_thumbnail_shows_that_mask_alone_without_changing_the_document() {
    let (mut h, layer) = harness();
    let history = h.state().session.history_labels().len();
    let project = h.state().session.doc.project.clone();

    let at = thumb(&h, "Masked fill", true);
    click(&mut h, at);
    assert_eq!(h.state().session.view, texturecraft_engine::ViewMode::Material, "a plain click only selects");

    alt_click(&mut h, at);
    assert_eq!(h.state().session.view, texturecraft_engine::ViewMode::Mask(layer));
    let gray = h.state().session.mask_view_rgba(layer, (64, 64)).unwrap();
    assert!(gray.chunks(4).all(|px| px[0] == px[1] && px[1] == px[2] && px[3] == 255), "the mask is shown in gray");
    assert!(gray.chunks(4).any(|px| px[0] != gray[0]), "the position generator shapes the mask");
    assert_eq!(h.state().session.history_labels().len(), history, "view only: no history step");
    assert_eq!(h.state().session.doc.project, project, "view only: the project is unchanged");

    execute(&mut h.state_mut().session, "viewport.displayMaterial", &Value::Null).unwrap();
    h.run_steps(2);
    assert_eq!(h.state().session.view, texturecraft_engine::ViewMode::Material, "Display material (M) returns");
}

#[test]
fn alt_click_on_the_content_thumbnail_leaves_the_view_alone() {
    let (mut h, layer) = harness();
    let content_thumbnail = thumb(&h, "Masked fill", false);
    let mask_thumbnail = thumb(&h, "Masked fill", true);

    alt_click(&mut h, content_thumbnail);

    assert_eq!(h.state().session.view, texturecraft_engine::ViewMode::Material);

    alt_click(&mut h, mask_thumbnail);

    assert_eq!(h.state().session.view, texturecraft_engine::ViewMode::Mask(layer));
    assert_eq!(h.state().session.target, StackTarget::Mask);

    alt_click(&mut h, content_thumbnail);

    assert_eq!(h.state().session.view, texturecraft_engine::ViewMode::Mask(layer));
    assert_eq!(h.state().session.target, StackTarget::Content);
}

/// Whether a bypassed mask's strike is painted across the thumbnail at `position`
fn mask_strike_shown(h: &Harness<'_, TextureCraftApp>, position: egui::Pos2) -> bool {
    let danger = texturecraft_ui_egui::theme::Tokens::get(&h.ctx).danger;
    shapes(h).iter().any(|shape| matches!(shape, egui::Shape::LineSegment { points, stroke } if stroke.color == danger && egui::Rect::from_two_pos(points[0], points[1]).contains(position)))
}

#[test]
fn shift_click_on_a_mask_thumbnail_switches_the_mask_off_and_on_in_one_undo_step_each() {
    let (mut h, layer) = harness();
    let at = thumb(&h, "Masked fill", true);
    let target = h.state().session.target;
    let history = h.state().session.history_labels().len();
    let mask = h.state().session.doc.project.layers[&layer].mask.clone().unwrap();

    assert!(!mask_strike_shown(&h, at));
    assert_eq!(h.get_by_label(MASK_THUMBNAIL_NAME).accesskit_node().description().as_deref(), Some("Mask on"));

    click_with(&mut h, at, egui::Modifiers::SHIFT);

    let bypassed = h.state().session.doc.project.layers[&layer].mask.as_ref().unwrap();
    assert!(!bypassed.enabled);
    assert_eq!(bypassed.effects, mask.effects, "the mask keeps its effects while bypassed");
    assert_eq!(h.state().session.history_labels().len(), history + 1);
    assert_eq!(h.state().session.target, target, "Shift+click toggles instead of selecting the mask");
    assert!(mask_strike_shown(&h, at), "the disabled indicator shows while the mask is bypassed");

    let thumbnail = h.get_by_label(MASK_THUMBNAIL_NAME);
    assert!(thumbnail.is_focused());
    assert_eq!(thumbnail.accesskit_node().description().as_deref(), Some("Mask off"));

    click_with(&mut h, at, egui::Modifiers::SHIFT);

    assert_eq!(h.state().session.doc.project.layers[&layer].mask, Some(mask), "toggling back restores the mask as it was");
    assert_eq!(h.state().session.history_labels().len(), history + 2);
    assert!(!mask_strike_shown(&h, at));
    assert_eq!(h.get_by_label(MASK_THUMBNAIL_NAME).accesskit_node().description().as_deref(), Some("Mask on"));

    h.state_mut().session.undo().unwrap();

    assert!(!h.state().session.doc.project.layers[&layer].mask.as_ref().unwrap().enabled, "one undo undoes one toggle");
}

#[test]
fn shift_click_on_a_mask_thumbnail_works_with_no_layer_selected() {
    let (mut harness, layer) = harness();
    let row = harness.get_by_label("Masked fill").rect();
    let mask_thumbnail = thumb(&harness, "Masked fill", true);
    let history = harness.state().session.history_labels().len();

    click_with(&mut harness, row.center(), egui::Modifiers::COMMAND);

    assert!(harness.state().session.selected_layers().is_empty());
    assert!(harness.state().session.doc.project.layers[&layer].mask.as_ref().unwrap().enabled);

    click_with(&mut harness, mask_thumbnail, egui::Modifiers::SHIFT);

    assert!(!harness.state().session.doc.project.layers[&layer].mask.as_ref().unwrap().enabled);
    assert!(harness.state().session.selected_layers().is_empty());
    assert_eq!(harness.state().session.history_labels().len(), history + 1);
}

#[test]
fn the_mask_toggle_shortcut_requires_a_selected_layer() {
    let (mut harness, layer) = harness();
    let row = harness.get_by_label("Masked fill").rect();
    harness.state_mut().ui.keymap.insert("mask.toggle".into(), "F7".into());

    harness.key_press(egui::Key::F7);
    harness.run_steps(3);

    assert!(!harness.state().session.doc.project.layers[&layer].mask.as_ref().unwrap().enabled);

    click_with(&mut harness, row.center(), egui::Modifiers::COMMAND);
    assert!(harness.state().session.selected_layers().is_empty());
    let toast_count = harness.state().toasts.len();

    harness.key_press(egui::Key::F7);
    harness.run_steps(3);

    assert_eq!(harness.state().toasts.len(), toast_count, "the shortcut is inactive when it has no target");
    assert!(!harness.state().session.doc.project.layers[&layer].mask.as_ref().unwrap().enabled);
}

#[test]
fn clicking_the_material_thumbnail_leaves_the_mask_view() {
    let (mut h, layer) = harness();
    let mask_thumbnail = thumb(&h, "Masked fill", true);
    let material_thumbnail = thumb(&h, "Masked fill", false);

    alt_click(&mut h, mask_thumbnail);

    assert_eq!(h.state().session.view, texturecraft_engine::ViewMode::Mask(layer));

    click(&mut h, material_thumbnail);

    assert_eq!(h.state().session.view, texturecraft_engine::ViewMode::Material);
    assert_eq!(h.state().session.target, StackTarget::Content, "the layer content is selected");
}

/// Pointer moves of the opacity cell drag, one per frame
const OPACITY_DRAG_MOVES: usize = 4;

/// How far left each move of the opacity cell drag goes, in points
const OPACITY_DRAG_STEP: f32 = 10.0;

/// A drag on a row's opacity cell is one undo step, however many frames it spans
#[test]
fn dragging_a_row_opacity_adds_one_undo_step() {
    let (mut h, layer) = harness();
    let row = h.get_by_label("Masked fill").rect();
    let cell = h.get_all_by_role(egui::accesskit::Role::SpinButton).map(|node| node.rect()).find(|cell| row.contains(cell.center())).unwrap();
    let opacity = |h: &Harness<'_, TextureCraftApp>| h.state().session.doc.project.layers[&layer].blend(Channel::BaseColor).unwrap().opacity;
    let (before, steps) = (opacity(&h), h.state().session.history_labels().len());

    // A leftward drag lowers it from 100 %, a frame per move as a real drag arrives
    let from = cell.center();
    h.hover_at(from);
    h.run_steps(1);
    h.event(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE });
    h.run_steps(1);
    let step_left = |step: usize| from - egui::vec2(OPACITY_DRAG_STEP * step as f32, 0.0);
    for step in 1..=OPACITY_DRAG_MOVES {
        h.hover_at(step_left(step));
        h.run_steps(1);
    }
    h.event(egui::Event::PointerButton {
        pos: step_left(OPACITY_DRAG_MOVES),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(SETTLE_FRAMES);

    assert!(opacity(&h) < before, "the drag lowers the opacity: {}", opacity(&h));
    assert_eq!(h.state().session.history_labels().len(), steps + 1, "every frame of the drag merges into one step");
}

/// When the selection moves to a layer below the panel's visible rows (a pick on the mesh, a command), its row scrolls into view
#[test]
fn a_newly_selected_layer_out_of_view_scrolls_into_view() {
    let (mut h, _) = harness();
    for index in 0..20 {
        execute(&mut h.state_mut().session, "layer.add.fill", &json!({"name": format!("Filler {index}")})).unwrap();
    }
    h.run_steps(SETTLE_FRAMES);
    let bottom = h.state().session.doc.project.texture_sets[h.state().session.ts()].stack[0];
    let name = h.state().session.doc.project.layers[&bottom].name.clone();

    let before = h.get_by_label(&name).rect();
    assert!(before.top() > properties_top(&h), "the bottom layer starts out of view");
    execute(&mut h.state_mut().session, "layer.select", &json!({"layer": bottom.0})).unwrap();
    h.run_steps(SETTLE_FRAMES);

    let after = h.get_by_label(&name).rect();
    assert!(after.bottom() <= properties_top(&h), "its row is inside the panel");
}

/// The top of the Properties tab, which sits under the Layers panel
fn properties_top(h: &Harness<'_, TextureCraftApp>) -> f32 {
    h.query_all(by().role(egui::Role::Tab).label_contains("Properties")).next().map(|tab| tab.rect().top()).unwrap_or(f32::MAX)
}

/// Holding R and clicking the model lists the layers laying something down there instead of painting with the current tool; a row of the list, clicked or reached with the arrow keys and Enter, selects its layer, and Escape closes it
#[test]
fn r_and_a_click_on_the_model_list_the_layers_there_and_a_row_selects_one_without_painting() {
    let (mut h, _) = harness();
    h.state_mut().ui.keymap.insert("ui.pickLayer".into(), "R".into());
    let session = &mut h.state_mut().session;
    let lower = LayerId(id(execute(session, "layer.add.fill", &json!({"name": "Lower fill", "color": "#aa3322"})).unwrap(), "layer"));
    let upper = LayerId(id(execute(session, "layer.add.fill", &json!({"name": "Upper fill", "color": "#2233aa"})).unwrap(), "layer"));
    let empty = LayerId(id(execute(session, "layer.add.paint", &json!({"name": "Empty on top"})).unwrap(), "layer"));
    h.run_steps(SETTLE_FRAMES);
    let steps = h.state().session.history_labels().len();
    let view = h.state().viewport_rect;
    let in_list = |h: &Harness<'_, TextureCraftApp>, name: &str| h.get_all_by_label(name).map(|node| node.rect()).find(|rect| view.contains(rect.center()));
    let open_list = |h: &mut Harness<'_, TextureCraftApp>| {
        let key = |pressed| egui::Event::Key { key: egui::Key::R, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        h.event(key(true));
        h.hover_at(view.center());
        h.run_steps(1);
        click(h, view.center());
        h.event(key(false));
        h.run_steps(SETTLE_FRAMES);
    };

    open_list(&mut h);

    assert!(in_list(&h, "Upper fill").is_some() && in_list(&h, "Lower fill").is_some(), "both fills under the click are listed over the view");
    assert!(in_list(&h, "Empty on top").is_none(), "the empty top layer lays nothing down there");
    assert_eq!(h.state().session.selected_layer(), Some(empty), "opening the list selects nothing yet");

    h.key_press(egui::Key::ArrowDown);
    h.key_press(egui::Key::Enter);
    h.run_steps(SETTLE_FRAMES);

    assert_eq!(h.state().session.selected_layer(), Some(lower), "Down from the top row and Enter select the second layer");
    assert!(h.state().layer_pick_list.is_none(), "picking closes the list");

    open_list(&mut h);
    let row = in_list(&h, "Upper fill").unwrap().center();
    click(&mut h, row);
    h.run_steps(SETTLE_FRAMES);

    assert_eq!(h.state().session.selected_layer(), Some(upper), "the clicked row's layer is selected");
    assert_eq!(h.state().session.history_labels().len(), steps, "no stroke was painted");

    // The first Escape moves egui's focus off the top row: the list must close on it all the same
    open_list(&mut h);
    h.key_press(egui::Key::Escape);
    h.run_steps(SETTLE_FRAMES);

    assert!(h.state().layer_pick_list.is_none(), "Escape closes the list");
    assert_eq!(h.state().session.selected_layer(), Some(upper), "and selects nothing");
}

/// Two fills over the whole model, so R + click opens the list; returns the 3D view
fn two_fills(h: &mut Harness<'_, TextureCraftApp>) -> egui::Rect {
    for name in ["Lower fill", "Upper fill"] {
        execute(&mut h.state_mut().session, "layer.add.fill", &json!({"name": name, "color": "#aa3322"})).unwrap();
    }
    h.run_steps(SETTLE_FRAMES);
    h.state().viewport_rect
}

/// R + click at the middle of the 3D view
fn open_pick_list(h: &mut Harness<'_, TextureCraftApp>) {
    let middle = h.state().viewport_rect.center();
    let key = |pressed| egui::Event::Key { key: egui::Key::R, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
    h.event(key(true));
    h.hover_at(middle);
    h.run_steps(1);
    click(h, middle);
    h.event(key(false));
    h.run_steps(SETTLE_FRAMES);
    assert!(h.state().layer_pick_list.is_some(), "the list is open");
}

/// The list opened over an armed point pick is the innermost thing: Escape closes it first, and a press that closes it sets no point
#[test]
fn the_layer_pick_list_takes_escape_and_its_closing_press_before_an_armed_point_pick() {
    let (mut h, _) = harness();
    h.state_mut().ui.keymap.insert("ui.pickLayer".into(), "R".into());
    let view = two_fills(&mut h);
    execute(&mut h.state_mut().session, "mask.add.black", &Value::Null).unwrap();
    let effect = id(execute(&mut h.state_mut().session, "effect.add.generator", &json!({"generator": "3dDistance"})).unwrap(), "effect");
    h.run_steps(SETTLE_FRAMES);
    let generator = |h: &Harness<'_, TextureCraftApp>| h.state().session.doc.project.effect(LayerId(effect)).unwrap().1.kind.clone();
    let armed =
        |h: &Harness<'_, TextureCraftApp>| h.get_by_label("Pick 3D Position on the mesh").accesskit_node().toggled() == Some(egui::accesskit::Toggled::True);
    h.get_by_label("Pick 3D Position on the mesh").click();
    h.run_steps(SETTLE_FRAMES);
    assert!(armed(&h), "the pick is armed");
    let before = generator(&h);

    open_pick_list(&mut h);
    h.key_press(egui::Key::Escape);
    h.run_steps(SETTLE_FRAMES);

    assert!(h.state().layer_pick_list.is_none(), "Escape closes the list");
    assert!(armed(&h), "and leaves the point pick armed");

    open_pick_list(&mut h);
    click(&mut h, view.center() - egui::vec2(60.0, 40.0));
    h.run_steps(SETTLE_FRAMES);

    assert!(h.state().layer_pick_list.is_none(), "a press outside closes the list");
    assert_eq!(generator(&h), before, "and sets no point");
    assert!(armed(&h));
}

/// The list names layers of the stack it was opened on: an edit, an undo or another project closes it
#[test]
fn the_layer_pick_list_closes_when_the_document_changes() {
    let (mut h, _) = harness();
    h.state_mut().ui.keymap.insert("ui.pickLayer".into(), "R".into());
    two_fills(&mut h);
    open_pick_list(&mut h);

    execute(&mut h.state_mut().session, "edit.undo", &Value::Null).unwrap();
    h.run_steps(SETTLE_FRAMES);

    assert!(h.state().layer_pick_list.is_none());
}

/// In the split view, a press on the 2D view that closes the list paints nothing there
#[test]
fn a_press_on_the_2d_view_that_closes_the_layer_pick_list_does_not_paint() {
    let (mut h, _) = harness();
    h.state_mut().ui.keymap.insert("ui.pickLayer".into(), "R".into());
    two_fills(&mut h);
    execute(&mut h.state_mut().session, "layer.add.paint", &Value::Null).unwrap();
    h.state_mut().ui.layout = texturecraft_ui_egui::state::ViewLayout::Split;
    h.run_steps(SETTLE_FRAMES);
    let view = h.state().viewport_rect;
    let over_2d = egui::pos2(view.right() + view.width() * 0.5, view.center().y);
    let steps = h.state().session.history_labels().len();
    open_pick_list(&mut h);

    click(&mut h, over_2d);
    h.run_steps(SETTLE_FRAMES);

    assert!(h.state().layer_pick_list.is_none(), "the press closes the list");
    assert_eq!(h.state().session.history_labels().len(), steps, "and paints no stroke");

    click(&mut h, over_2d);
    h.run_steps(SETTLE_FRAMES);

    assert!(h.state().session.history_labels().len() > steps, "the next press paints there");
}

/// The list holds the spot it was opened on: a view that changed size or camera no longer has it under that point
#[test]
fn the_layer_pick_list_closes_when_the_view_changes() {
    let (mut h, _) = harness();
    h.state_mut().ui.keymap.insert("ui.pickLayer".into(), "R".into());
    two_fills(&mut h);
    open_pick_list(&mut h);

    h.state_mut().session.camera.yaw += 0.5;
    h.run_steps(SETTLE_FRAMES);

    assert!(h.state().layer_pick_list.is_none(), "the camera turned");

    open_pick_list(&mut h);
    h.set_size(egui::vec2(1300.0, 1000.0));
    h.run_steps(SETTLE_FRAMES);

    assert!(h.state().layer_pick_list.is_none(), "the view was resized");
}

#[test]
fn r_and_a_click_leaves_an_armed_eyedropper_armed() {
    let (mut h, _) = harness();
    h.state_mut().ui.keymap.insert("ui.pickLayer".into(), "R".into());
    two_fills(&mut h);
    h.state_mut().picking_color = Some(egui::Id::unique("armed eyedropper"));
    h.run_steps(SETTLE_FRAMES);
    assert!(h.state().picking_color.is_some(), "armed before the list opens");

    open_pick_list(&mut h);

    assert!(h.state().picking_color.is_some());

    h.key_press(egui::Key::Escape);
    h.run_steps(SETTLE_FRAMES);

    assert!(h.state().layer_pick_list.is_none(), "Escape closes the list first");
    assert!(h.state().picking_color.is_some(), "and leaves the eyedropper armed");
}

#[test]
fn a_stroke_released_while_r_is_held_ends() {
    let (mut h, _) = harness();
    h.state_mut().ui.keymap.insert("ui.pickLayer".into(), "R".into());
    execute(&mut h.state_mut().session, "layer.add.paint", &Value::Null).unwrap();
    h.run_steps(SETTLE_FRAMES);
    let middle = h.state().viewport_rect.center();
    let end = middle + egui::vec2(60.0, 0.0);
    h.drag_at(middle);
    h.run_steps(1);
    h.hover_at(middle + egui::vec2(30.0, 0.0));
    h.run_steps(1);
    assert!(h.state().session.stroke_active(), "the stroke is under way");

    h.event(egui::Event::Key { key: egui::Key::R, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
    h.hover_at(end);
    h.run_steps(1);
    h.drop_at(end);
    h.run_steps(SETTLE_FRAMES);

    assert!(!h.state().session.stroke_active());
}

#[test]
fn the_label_under_the_pointer_is_announced_while_r_is_held() {
    let (mut h, _) = harness();
    h.state_mut().ui.keymap.insert("ui.pickLayer".into(), "R".into());
    let view = two_fills(&mut h);
    h.event(egui::Event::Key { key: egui::Key::R, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
    h.hover_at(view.center());
    h.run_steps(SETTLE_FRAMES);

    let announced = h.query_all(by().label_contains("Upper fill  +")).any(|node| node.accesskit_node().live() == egui::accesskit::Live::Polite);

    assert!(announced, "the layer's name is announced without moving the focus");
}

#[test]
fn a_long_layer_pick_hint_stays_inside_the_viewport() {
    let (mut harness, _) = harness();
    harness.state_mut().ui.keymap.insert("ui.pickLayer".into(), "R".into());
    let view = two_fills(&mut harness);
    let layer_name = "Wide fill ".repeat(24);
    execute(&mut harness.state_mut().session, "layer.rename", &json!({"name": layer_name})).unwrap();

    harness.event(egui::Event::Key { key: egui::Key::R, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
    harness.hover_at(view.center());
    harness.run_steps(SETTLE_FRAMES);

    let hint = harness.query_all(by().label_contains(layer_name.trim())).find(|node| node.accesskit_node().live() == egui::accesskit::Live::Polite).unwrap();
    assert!(view.contains_rect(hint.rect()), "the whole hint fits in the viewport");
}

/// The row menu's Add bitmap mask opens the texture picker; the pick lands in the layer's existing mask
#[test]
fn the_row_menu_adds_a_bitmap_to_the_clicked_layers_mask() {
    let (mut h, layer) = harness();
    h.state_mut().ui.prefs.language = "en".into();
    let row = h.get_by_label("Masked fill").rect();
    right_click(&mut h, row.center());
    crate::click_widget(&mut h, egui::Role::Button, "Add bitmap mask");
    let alpha = texturecraft_engine::paint::alphas::find("round_soft").unwrap();
    let tile = h.get_by_label(&alpha.label).rect();
    crate::click_at(&mut h, tile.center());

    let mask = h.state().session.doc.project.layers[&layer].mask.clone().unwrap();
    let name = texturecraft_engine::fill_alpha::resource_name(alpha);
    let reads = |kind: &EffectKind| matches!(kind, EffectKind::Fill { source: Source::Image { name: read, .. }, .. } if *read == name);
    assert_eq!(mask.effects.len(), 2, "the bitmap lands in the existing mask");
    assert!(mask.effects.iter().any(|effect| reads(&effect.kind)), "{:?}", mask.effects);
}

/// Ctrl+Alt+C copies the selected layer's mask and Ctrl+Alt+V pastes it on the layer selected then
#[test]
fn the_mask_shortcuts_copy_a_mask_to_another_layer() {
    let (mut h, source) = harness();
    let other = LayerId(id(execute(&mut h.state_mut().session, "layer.add.fill", &json!({"name": "Plain fill"})).unwrap(), "layer"));
    h.state_mut().run("layer.select", json!({"layer": source.0}));
    h.run_steps(SETTLE_FRAMES);
    h.state_mut().ui.keymap.insert("mask.copy".into(), "Ctrl+Alt+C".into());
    h.state_mut().ui.keymap.insert("mask.paste".into(), "Ctrl+Alt+V".into());
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::ALT, egui::Key::C);
    h.run_steps(SETTLE_FRAMES);
    h.state_mut().run("layer.select", json!({"layer": other.0}));
    h.run_steps(SETTLE_FRAMES);
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::ALT, egui::Key::V);
    h.run_steps(SETTLE_FRAMES);

    let project = &h.state().session.doc.project;
    let kinds = |layer: LayerId| project.layers[&layer].mask.as_ref().map(|mask| mask.effects.iter().map(|effect| effect.kind.clone()).collect::<Vec<_>>());
    assert!(kinds(other).is_some_and(|pasted| !pasted.is_empty() && Some(pasted) == kinds(source)), "{:?}", kinds(other));
}

/// The row menu's Flatten all instances is greyed for a layer without instances, and flattens every instance of it
#[test]
fn the_row_menu_flattens_all_instances_of_the_clicked_layer() {
    let (mut h, source) = harness();
    let row = h.get_by_label("Masked fill").rect();
    right_click(&mut h, row.center());
    assert!(h.get_by_label("Flatten all instances").accesskit_node().is_disabled(), "nothing to flatten without instances");
    h.key_press(egui::Key::Escape);
    h.run_steps(SETTLE_FRAMES);

    let instance = LayerId(id(execute(&mut h.state_mut().session, "layer.instance", &json!({"layer": source.0})).unwrap(), "layer"));
    execute(&mut h.state_mut().session, "layer.rename", &json!({"layer": instance.0, "name": "Instance row"})).unwrap();
    h.run_steps(4);
    let row = h.get_by_label("Masked fill").rect();
    right_click(&mut h, row.center());
    crate::click_widget(&mut h, egui::Role::Button, "Flatten all instances");

    let project = &h.state().session.doc.project;
    assert!(matches!(project.layers[&instance].kind, LayerKind::Paint), "the instance is flattened");
    assert!(matches!(project.layers[&source].kind, LayerKind::Fill(_)), "the clicked layer stays");
}

#[test]
fn layer_edge_drag_scrolls_both_ways_and_stops_outside_the_list() {
    let (mut h, _) = harness();
    for index in 0..30 {
        execute(&mut h.state_mut().session, "layer.add.paint", &json!({"name": format!("Edge {index}")})).unwrap();
    }
    h.run_steps(SETTLE_FRAMES);
    let row = |h: &Harness<'_, TextureCraftApp>| h.get_by_label("Edge 29").rect();
    let first = row(&h);
    let bottom = egui::pos2(first.center().x, properties_top(&h) - 16.0);
    let top = first.center_top() + egui::vec2(0.0, 6.0);
    let middle = top.lerp(bottom, 0.5);
    let history = h.state().session.history_labels();

    h.hover_at(bottom);
    h.run_steps(4);
    assert_eq!(row(&h), first, "hover alone must not scroll");
    h.drag_at(first.center());
    h.run_steps(2);
    h.hover_at(bottom);
    h.run_steps(5);
    let moving = row(&h).top();
    assert!(h.ctx.has_requested_repaint(), "a stationary pointer must keep the list moving");
    h.run_steps(16);
    assert!(row(&h).top() < moving - first.height(), "holding still reveals lower rows");

    for at in [middle, egui::pos2(bottom.x, properties_top(&h) + 10.0)] {
        h.hover_at(at);
        h.run_steps(3);
        let stopped = row(&h);
        h.run_steps(4);
        assert_eq!(row(&h), stopped);
    }
    let down = row(&h).top();
    h.hover_at(top);
    h.run_steps(6);
    assert!(row(&h).top() > down, "holding at the top scrolls back up");
    h.drop_at(h.state().viewport_rect.center());
    h.run_steps(3);
    assert_eq!(h.state().session.history_labels(), history);
}

#[test]
fn layer_edge_drag_stops_an_active_selection_reveal() {
    let (mut h, selected) = harness();
    for index in 0..30 {
        execute(&mut h.state_mut().session, "layer.add.paint", &json!({"name": format!("Edge {index}")})).unwrap();
    }
    h.run_steps(SETTLE_FRAMES);
    let top = h.get_by_label("Edge 29").rect().center_top();
    let middle = top.lerp(egui::pos2(top.x, properties_top(&h)), 0.5);
    let target = |h: &Harness<'_, TextureCraftApp>| h.get_by_label("Masked fill").rect().top();
    let before = target(&h);

    // The harness disables animations by default and advances a quarter second per frame
    h.ctx.all_styles_mut(|style| style.scroll_animation = egui::style::ScrollAnimation::duration(6.0));
    execute(&mut h.state_mut().session, "layer.select", &json!({"layer": selected.0})).unwrap();
    h.run_steps(3);
    assert!(target(&h) < before && target(&h) > properties_top(&h), "the reveal is in progress");

    let first = texturecraft_engine::materials::MATERIALS.iter().filter(|m| !m.smart).min_by_key(|m| m.label.to_lowercase()).unwrap();
    let start = h.get_all_by_label(first.label).next().unwrap().rect().center();
    h.drag_at(start);
    h.run_steps(2);
    h.hover_at(start + egui::vec2(12.0, 12.0));
    h.run_steps(2);
    h.hover_at(middle);
    h.run_steps(2);
    assert!(egui::DragAndDrop::has_any_payload(&h.ctx));
    let stopped = target(&h);
    assert!(stopped > properties_top(&h), "the reveal has not finished");
    h.run_steps(4);
    assert_eq!(target(&h), stopped, "rows stay still under a drag in the middle");

    h.hover_at(egui::pos2(top.x, properties_top(&h) - 16.0));
    h.run_steps(4);
    assert!(target(&h) < stopped, "edge scrolling takes over");
}

#[test]
fn layer_edge_drag_moves_to_a_previously_hidden_row_in_one_undo_step() {
    let (mut h, _) = harness();
    for index in 0..20 {
        execute(&mut h.state_mut().session, "layer.add.paint", &json!({"name": format!("Move {index}")})).unwrap();
    }
    h.run_steps(SETTLE_FRAMES);
    let stack = |h: &Harness<'_, TextureCraftApp>| h.state().session.doc.project.texture_sets[h.state().session.ts()].stack.clone();
    let original = stack(&h);
    let history = h.state().session.history_labels().len();
    let start = h.get_by_label("Move 19").rect().center();
    let bottom = properties_top(&h);
    let target = |h: &Harness<'_, TextureCraftApp>| h.get_by_label("Move 5").rect().center();
    assert!(target(&h).y > bottom);
    h.drag_at(start);
    h.run_steps(2);
    h.hover_at(egui::pos2(start.x, bottom - 16.0));
    for _ in 0..150 {
        if target(&h).y < bottom - 60.0 {
            break;
        }
        h.run_steps(1);
    }
    let at = target(&h);
    assert!(at.y < bottom - 40.0, "the target scrolled into reach");
    h.hover_at(at);
    h.run_steps(3);
    h.drop_at(at);
    h.run_steps(3);
    assert_eq!(h.state().session.history_labels().len(), history + 1);
    let target_id = original.iter().copied().find(|id| h.state().session.doc.project.layers[id].name == "Move 5").unwrap();
    let moved = stack(&h);
    assert!(moved.windows(2).any(|pair| pair == [target_id, *original.last().unwrap()]));
    execute(&mut h.state_mut().session, "edit.undo", &Value::Null).unwrap();
    assert_eq!(stack(&h), original);
}

#[test]
fn layer_edge_drag_accepts_effects_and_shelf_materials() {
    for from_shelf in [false, true] {
        let (mut h, _) = harness();
        let s = &mut h.state_mut().session;
        for index in 0..15 {
            execute(s, "layer.add.paint", &json!({"name": format!("Edge {index}")})).unwrap();
        }
        let layer = s.selected_layer().unwrap();
        execute(s, "effect.add.filter", &json!({"target":"content","filter":"invert","name":"Edge filter"})).unwrap();
        execute(s, "layer.select", &json!({"layer":layer.0})).unwrap();
        h.run_steps(SETTLE_FRAMES);
        click_selected_content_thumbnail(&mut h);
        let row = h.get_by_label("Edge 14").rect();
        let start = if from_shelf {
            let first = texturecraft_engine::materials::MATERIALS.iter().filter(|m| !m.smart).min_by_key(|m| m.label.to_lowercase()).unwrap();
            h.get_all_by_label(first.label).next().unwrap().rect().center()
        } else {
            h.get_by_label("Edge filter").rect().center()
        };
        h.drag_at(start);
        h.run_steps(2);
        h.hover_at(start + egui::vec2(12.0, 12.0));
        h.run_steps(2);
        h.hover_at(egui::pos2(row.center().x, properties_top(&h) - 16.0));
        h.run_steps(10);
        assert!(h.get_by_label("Edge 14").rect().top() < row.top(), "from shelf: {from_shelf}");
    }
}
