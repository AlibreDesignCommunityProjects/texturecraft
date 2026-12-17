//! Navigate between a source and its linked layers in Properties

use egui::epaint::RectShape;
use egui::{Color32, CornerRadius, Painter, Rect, TextureId, Ui, pos2};
use serde_json::json;
use texturecraft_engine::compose::ThumbTarget;
use texturecraft_engine::core::{Channel, LayerId, Project};

use crate::TextureCraftApp;
use crate::i18n::{tr, trf};
use crate::property_sheet::PropertySheet;
use crate::slot_thumbnail::{THUMB_RADIUS, paint_empty_slot};
use crate::theme::Tokens;

/// An instance has no more properties below the list. A source keeps its own controls
pub(crate) fn linked_layers(app: &mut TextureCraftApp, ui: &mut Ui, selected: LayerId) -> bool {
    let project = &app.session.doc.project;
    let Some(layer) = project.layers.get(&selected) else { return false };
    let instance = layer.instance_source();
    if instance.is_none() && !project.layers.values().any(|other| other.instance_source() == Some(selected)) {
        return false;
    }

    let source = project.content_layer(selected).map_or(instance.unwrap_or(selected), |layer| layer.id);
    if instance.is_some() && source_card(app, ui, selected, source) {
        go_to(app, source);
        return true;
    }
    let project = &app.session.doc.project;
    if !project.layers.contains_key(&source) {
        return true;
    }

    let mut go = None;
    if instance.is_none() {
        let name = &project.layers[&source].name;
        let label = trf("{name} ({set}, source)", &[("name", name), ("set", &set_name(project, source))]);
        if link_button(ui, &label, true) {
            go = Some(source);
        }
    }

    ui.label(crate::theme::caption(tr("Instances")));
    let mut number = 0;
    for (ts, set) in project.texture_sets.iter().enumerate() {
        for (id, _) in project.walk(ts).into_iter().rev() {
            let Some(other) = project.layers.get(&id) else { continue };
            if other.instance_source().is_none() || project.content_layer(id).is_none_or(|content| content.id != source) {
                continue;
            }

            number += 1;
            let label = trf("{number}. {name} ({set})", &[("number", &number), ("name", &other.name), ("set", &set.name)]);
            if ui.push_id(id.0, |ui| link_button(ui, &label, id == selected)).inner {
                go = Some(id);
            }
        }
    }
    ui.separator();
    if let Some(id) = go {
        go_to(app, id);
        return true;
    }
    instance.is_some()
}

fn link_button(ui: &mut Ui, label: &str, current: bool) -> bool {
    let button = egui::Button::new(label).selected(current).truncate();
    ui.add_sized([ui.available_width(), crate::property_sheet::ROW_HEIGHT], button).on_hover_text(label).clicked()
}

fn go_to(app: &mut TextureCraftApp, id: LayerId) {
    if app.run("layer.select", json!({"layer": id.0, "target": "content"})).is_some() {
        app.session.open_folders_holding(id);
        app.layer_panel.reveal = Some(id);
        app.ui.dock.focus(crate::docking::Panel::Layers);
    }
}

fn source_card(app: &mut TextureCraftApp, ui: &mut Ui, layer: LayerId, source: LayerId) -> bool {
    let project = &app.session.doc.project;
    let missing = !project.layers.contains_key(&source);
    let name = project.layers.get(&source).map_or_else(|| tr("Missing layer").to_string(), |source_layer| source_layer.name.clone());

    // A missing source has no texture set left; the instance's own names where it was
    let set = set_name(project, if missing { layer } else { source });
    let picture = if missing {
        None
    } else {
        app.layer_panel.texture_outside(ui.ctx(), &app.session, ThumbTarget::Content { layer: source, channel: Channel::BaseColor })
    };
    let tokens = Tokens::get(ui.ctx());
    let thumbnail = |painter: &Painter, rect: Rect| paint_thumbnail(painter, rect, picture, missing, &tokens);

    PropertySheet::show(ui, ("instance_sheet", layer.0), |sheet| {
        sheet.section(tr("Instance of"), false);
        sheet.source_card(&thumbnail, &name, &set, missing)
    })
}

/// The name of the texture set holding `layer`, empty when none does
fn set_name(project: &Project, layer: LayerId) -> String {
    project.locate(layer).and_then(|(set_index, _, _)| project.texture_sets.get(set_index)).map(|texture_set| texture_set.name.clone()).unwrap_or_default()
}

/// The source's thumbnail with rounded corners (the field colour until it is rendered), or an empty outlined square for a missing source
fn paint_thumbnail(painter: &Painter, rect: Rect, picture: Option<TextureId>, missing: bool, tokens: &Tokens) {
    if missing {
        paint_empty_slot(painter, rect, tokens);
        return;
    }

    let radius = CornerRadius::same(THUMB_RADIUS);
    match picture {
        Some(texture) => {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.add(RectShape::filled(rect, radius, Color32::WHITE).with_texture(texture, uv));
        }
        None => {
            painter.rect_filled(rect, radius, tokens.field);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;
    use texturecraft_engine::compose::ThumbTarget;
    use texturecraft_engine::core::{Channel, LayerId};

    use crate::docking::Panel;

    #[test]
    fn the_source_card_renders_its_picture_while_layers_is_closed() {
        // Long enough for the render worker on a busy machine
        const ATTEMPTS: usize = 500;
        const WAIT: Duration = Duration::from_millis(10);
        let _language = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut harness = crate::frame_gizmo::tests::ball_app(false);
        let source = harness.state_mut().run("layer.add.fill", json!({})).unwrap()["layer"].as_u64().unwrap();
        let instance = harness.state_mut().run("layer.instance", json!({"layer": source})).unwrap()["layer"].as_u64().unwrap();
        harness.state_mut().run("layer.select", json!({"layer": instance, "target": "content"})).unwrap();
        harness.state_mut().ui.dock.close(Panel::Layers);
        let target = ThumbTarget::Content { layer: LayerId(source), channel: Channel::BaseColor };

        let rendered = (0..ATTEMPTS).any(|_| {
            harness.step();
            let fresh = harness.state().layer_panel.service().is_fresh(target);
            if !fresh {
                std::thread::sleep(WAIT);
            }
            fresh
        });

        assert!(!harness.state().ui.dock.is_open(Panel::Layers), "Layers stays closed");
        assert!(rendered, "the Instance card's source picture renders without the Layers panel");
    }
}
