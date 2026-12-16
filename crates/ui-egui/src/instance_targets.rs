//! Choose the other texture sets that should share a layer's content.

use serde_json::json;
use texturecraft_engine::Session;
use texturecraft_engine::core::{Layer, LayerId};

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
    source: LayerId,
    from: usize,
    sets: Vec<(usize, String)>,
    chosen: Vec<bool>,
}

impl InstanceTargets {
    /// A set index can change meaning, and flattening an instance keeps its row ID
    /// while changing the layer that new instances would draw.
    fn current_source<'a>(&self, session: &'a Session) -> Option<&'a Layer> {
        let project = &session.doc.project;
        if !session.project_open
            || self.project != session.project_id
            || self.mesh != session.mesh_id
            || project.locate(self.layer)?.0 != self.from
            || !project.texture_sets.iter().map(|s| (s.material, &s.name)).eq(self.sets.iter().map(|(id, name)| (*id, name)))
        {
            return None;
        }

        project.content_layer(self.layer).filter(|layer| layer.id == self.source)
    }
}

pub(crate) fn open(app: &mut TextureCraftApp, layer: LayerId) {
    // A second menu request can arrive before the next frame validates the picker.
    if app.ui.windows.instance_targets.as_ref().and_then(|picker| picker.current_source(&app.session)).is_some() {
        return;
    }

    app.ui.windows.instance_targets = None;
    let project = &app.session.doc.project;
    let Some((from, _, _)) = project.locate(layer) else { return };
    let Some(source) = project.content_layer(layer) else { return };
    if project.texture_sets.len() < 2 {
        return;
    }

    app.ui.windows.instance_targets = Some(InstanceTargets {
        project: app.session.project_id,
        mesh: app.session.mesh_id,
        layer,
        source: source.id,
        from,
        sets: project.texture_sets.iter().map(|set| (set.material, set.name.clone())).collect(),
        chosen: (0..project.texture_sets.len()).map(|i| i != from).collect(),
    });
}

pub(crate) fn show(app: &mut TextureCraftApp, ctx: &egui::Context) {
    let Some(mut picker) = app.ui.windows.instance_targets.take() else { return };
    let Some(source) = picker.current_source(&app.session) else {
        if app.session.project_open && picker.project == app.session.project_id {
            app.toast(tr("The source layer or texture sets changed. Choose the destinations again."), true);
            app.announce_latest_toast();
        }
        return;
    };

    let project = &app.session.doc.project;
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
        if app.run("layer.instantiateSets", json!({"layer": picker.layer.0, "textureSets": sets})).is_none() {
            app.ui.windows.instance_targets = Some(picker);
        }
    } else if open && !cancel {
        app.ui.windows.instance_targets = Some(picker);
    }
}
