//! Choose the other texture sets that should share a layer's content.

use serde_json::json;
use texturecraft_engine::core::LayerId;

use crate::TextureCraftApp;
use crate::i18n::{tr, trf};
use crate::theme::Tokens;
use crate::widgets::primary_button;

pub(crate) const DIALOG_ID: &str = "instance_targets";

#[derive(Clone, Debug, PartialEq)]
pub struct InstanceTargets {
    project: u64,
    mesh: u64,
    layer: LayerId,
    from: usize,
    sets: Vec<(usize, String)>,
    chosen: Vec<bool>,
}

pub(crate) fn open(app: &mut TextureCraftApp, layer: LayerId) {
    let project = &app.session.doc.project;
    let Some((from, _, _)) = project.locate(layer) else { return };
    if project.texture_sets.len() < 2 {
        return;
    }
    // Repeated menu requests must keep the pending source and destination choices.
    app.ui.windows.instance_targets.get_or_insert_with(|| InstanceTargets {
        project: app.session.project_id,
        mesh: app.session.mesh_id,
        layer,
        from,
        sets: project.texture_sets.iter().map(|set| (set.material, set.name.clone())).collect(),
        chosen: (0..project.texture_sets.len()).map(|i| i != from).collect(),
    });
}

pub(crate) fn show(app: &mut TextureCraftApp, ctx: &egui::Context) {
    let Some(mut picker) = app.ui.windows.instance_targets.take() else { return };
    let project = &app.session.doc.project;
    // A changed mesh or set order can give an old index a different meaning
    if !app.session.project_open
        || picker.project != app.session.project_id
        || picker.mesh != app.session.mesh_id
        || project.locate(picker.layer).map(|(ts, _, _)| ts) != Some(picker.from)
        || !project.texture_sets.iter().map(|s| (s.material, &s.name)).eq(picker.sets.iter().map(|(id, name)| (*id, name)))
    {
        return;
    }
    let Some(source) = project.content_layer(picker.layer) else { return };
    let mut open = true;
    let (mut apply, mut cancel) = (false, false);
    crate::windows::dialog(ctx, DIALOG_ID, tr("Instantiate across texture sets"), &mut open).show(ctx, |ui| {
        ui.set_width((ctx.content_rect().width() * 0.8).min(420.0));
        ui.label(trf("Layer {name}", &[("name", &project.layers[&picker.layer].name)]));
        ui.horizontal(|ui| {
            if ui.button(tr("Select all")).clicked() {
                picker.chosen.fill(true);
                picker.chosen[picker.from] = false;
            }
            if ui.button(tr("Select none")).clicked() {
                picker.chosen.fill(false);
            }
        });
        egui::ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.5).auto_shrink([false, true]).show(ui, |ui| {
            for (i, set) in project.texture_sets.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    let name = trf("{number}. {name}", &[("number", &(i + 1)), ("name", &set.name)]);
                    if i == picker.from {
                        let label = trf("{name} (source)", &[("name", &name)]);
                        ui.add_enabled(false, egui::Checkbox::new(&mut picker.chosen[i], label));
                        return;
                    }
                    let row = ui.checkbox(&mut picker.chosen[i], name);
                    let missing = source.channels.keys().filter(|ch| !set.has_channel(**ch)).map(|ch| tr(ch.label())).collect::<Vec<_>>();
                    if !missing.is_empty() {
                        let note = trf("Missing {channels}", &[("channels", &missing.join(", "))]);
                        ui.ctx().accesskit_node_builder(row.id, |node| node.set_description(note.clone()));
                        ui.colored_label(Tokens::get(ui.ctx()).warning, note);
                    }
                });
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            cancel = ui.button(tr("Cancel")).clicked();
            apply = ui.add_enabled(picker.chosen.iter().any(|&v| v), primary_button(ui, tr("Create instances"))).clicked();
        });
    });
    if apply {
        let sets: Vec<_> = picker.chosen.iter().enumerate().filter_map(|(i, &v)| v.then_some(i)).collect();
        app.run("layer.instantiateSets", json!({"layer": picker.layer.0, "textureSets": sets}));
    } else if open && !cancel {
        app.ui.windows.instance_targets = Some(picker);
    }
}
