//! Properties of a levels effect: the remapped channel, histogram and curve, and scoped actions

use egui::Ui;
use egui_phosphor::regular as ic;
use serde_json::json;
use texturecraft_engine::core::{Channel, ChannelKind, Layer, LayerId, Levels, LevelsCurve};
use texturecraft_engine::{HistogramRequest, PanelHistogram};

use crate::TextureCraftApp;

use crate::i18n::{tr, trf};
use crate::levels_display::LevelsDisplay;
use crate::levels_editor::levels_editor;
use crate::property_sheet::PropertySheet;
use crate::theme::Tokens;

/// Share of the counted texels a bucket needs to hold for Auto to keep it in the input range
const AUTO_MIN_SHARE: f64 = 0.001;

/// The action row's buttons, by their place in it
const RESET_ACTION: usize = 0;
const AUTO_ACTION: usize = 1;
const INVERT_ACTION: usize = 2;

/// The properties of levels effect `effect_id` of `layer`; every edit goes through `effect.set`
pub(crate) fn levels_properties(app: &mut TextureCraftApp, ui: &mut Ui, layer: &Layer, effect_id: LayerId, levels: &Levels) {
    let is_content = layer.content_effects.iter().any(|effect| effect.id == effect_id);
    let choices = if is_content { affects_choices(app, layer, levels) } else { Vec::new() };
    let channel = levels.affects.or(choices.iter().copied().flatten().next()).unwrap_or(Channel::BaseColor);

    let shows_colors = is_content && channel.kind() == ChannelKind::Color;
    let project_id = app.session.project_id;
    let display_id = egui::Id::unique(("levels_display", effect_id.0));
    let mut display = if shows_colors {
        ui.data(|data| data.get_temp::<(u64, LevelsDisplay)>(display_id))
            .filter(|(project, _)| *project == project_id)
            .map(|(_, view)| view)
            .unwrap_or_default()
    } else {
        LevelsDisplay::Luminance
    };

    // Effect IDs can repeat when a command batch replaces the project between frames
    let editor_owner = egui::Id::unique(("levels_owner", project_id, effect_id, channel));
    let pending_display_id = egui::Id::unique("levels_pending_display");
    let pending_display = ui
        .data_mut(|data| data.remove_temp::<Option<(egui::Id, LevelsDisplay)>>(pending_display_id))
        .flatten()
        .filter(|(owner, _)| shows_colors && *owner == editor_owner)
        .map(|(_, view)| view);
    let tokens = Tokens::get(ui.ctx());

    let has_rgb_curves = shows_colors && levels.has_component_curves();
    let request_for = |view: LevelsDisplay| {
        if has_rgb_curves && view.component().is_none() {
            HistogramRequest::CombinedLevels(effect_id, channel)
        } else {
            HistogramRequest::Levels(effect_id, channel)
        }
    };
    let curve_for = |view: LevelsDisplay| view.component().map_or_else(|| levels.combined(), |component| levels.rgb[component]);
    let mut edited = curve_for(display);
    let mut edit = None;
    let mut reset_all = false;

    PropertySheet::show(ui, ("levels_sheet", effect_id.0), |sheet| {
        let target = if is_content { affects_name(levels.affects) } else { tr("Mask").to_string() };
        sheet.section(&trf("Levels - {target}", &[("target", &target)]), false);
        if is_content && let (Some(Some(picked)), _) = sheet.dropdown(tr("Affects"), levels.affects, &choices, affects_name, None) {
            app.histograms.cancel_auto();
            app.run("effect.set", json!({"effect": effect_id.0, "affects": picked.id()}));
            return;
        }

        let shown_request = request_for(display);
        let histogram = match app.histograms.show(&app.session, sheet.ui, shown_request) {
            Some(PanelHistogram::Levels(histogram)) => Some(histogram),
            _ => None,
        };
        let series = histogram.as_ref().map(|histogram| display.series(histogram, &tokens)).unwrap_or_default();
        let (editor_edit, focused_field) = sheet.embed(|ui| levels_editor(ui, (editor_owner, display), &series, &mut edited));
        edit = editor_edit;

        let picked = if shows_colors {
            let words = LevelsDisplay::ALL.map(|view| tr(view.word()));
            let tints = LevelsDisplay::ALL.map(LevelsDisplay::tints);
            let modified = LevelsDisplay::ALL.map(|view| view.component().is_some_and(|component| levels.rgb[component] != LevelsCurve::default()));
            let chosen = LevelsDisplay::ALL.iter().position(|view| *view == display).unwrap_or_default();
            sheet.wide_switch(&words, chosen, &tints, &modified).and_then(|index| LevelsDisplay::ALL.get(index).copied())
        } else {
            None
        };

        // A failed commit restores field focus, so switch only after the field lets go
        let next_display = picked.or(pending_display);
        if let (Some(view), Some(field)) = (picked, focused_field) {
            // The switch is drawn after the fields, so let the old field see focus loss on the next pass
            sheet.ui.memory_mut(|memory| memory.surrender_focus(field));
            sheet.ui.data_mut(|data| data.insert_temp(pending_display_id, Some((editor_owner, view))));
            sheet.ui.ctx().request_repaint();
        } else if let (Some(view), None) = (next_display, focused_field) {
            sheet.ui.data_mut(|data| data.insert_temp(display_id, (project_id, view)));
            if edit.is_none() {
                display = view;
                edited = curve_for(view);
            }
        }

        let request = request_for(display);

        // A tab can switch histogram stages after the current frame's chart was drawn
        let histogram = histogram.filter(|_| request == shown_request);
        let auto_range = histogram.and_then(|histogram| auto_input_range(display.auto_counts(histogram)));
        let counts_pending = histogram.is_none() && app.histograms.can_request_auto(&app.session, request);

        if edit.is_some() || next_display.is_some() {
            app.histograms.cancel_auto();
        }

        let current_curve = curve_for(display);
        let input_range = (current_curve.in_low, current_curve.in_high);
        let apply_auto = app.histograms.take_auto(display, input_range);
        let mut clamp = levels.clamp;
        let (reset, auto, invert) = (tr("Reset"), tr("Auto"), tr("Invert"));
        let buttons = [(reset, edited != LevelsCurve::default()), (auto, auto_range.is_some() || counts_pending), (invert, true)];
        let actions = sheet.action_row(&buttons, tr("Clamp"), &mut clamp);
        let input_changed = actions.toggled && matches!(request, HistogramRequest::CombinedLevels(..));
        if actions.toggled {
            if input_changed {
                app.histograms.cancel_auto();
            }
            app.run("effect.set", json!({"effect": effect_id.0, "clamp": clamp}));
        }

        // An explicit Auto in the same pass as Clamp can request the newly committed input
        let action = actions.clicked.or((apply_auto && !input_changed).then_some(AUTO_ACTION));
        let auto_range = auto_range.filter(|_| !input_changed);
        match (action, auto_range) {
            (Some(AUTO_ACTION), None) if counts_pending || input_changed => {
                app.histograms.request_auto(&app.session, request, display, input_range);
                sheet.ui.ctx().request_repaint();
            }
            (Some(RESET_ACTION), _) => edited = LevelsCurve::default(),
            (Some(AUTO_ACTION), Some((low, high))) => (edited.in_low, edited.in_high) = (low, high),
            (Some(INVERT_ACTION), _) => std::mem::swap(&mut edited.out_low, &mut edited.out_high),
            _ => {}
        }
        if action.is_some() {
            edit = Some(false);
        }
        if shows_colors {
            reset_all = sheet.button_enabled(ic::ARROW_CLOCKWISE, tr("Reset all"), false, *levels != levels.reset()).clicked();
        }
    });

    let (mut params, merge) = if reset_all {
        let mut params = json!(LevelsCurve::default());
        let defaults = Levels::RGB_COMPONENTS.into_iter().map(|name| (name.to_owned(), serde_json::Value::Null)).collect();
        params["rgb"] = serde_json::Value::Object(defaults);
        (params, false)
    } else if let Some(merge) = edit
        && edited != curve_for(display)
    {
        let params = match display.component() {
            Some(index) => json!({"rgb": {(Levels::RGB_COMPONENTS[index]): edited}}),
            None => json!(edited),
        };
        (params, merge)
    } else {
        return;
    };

    params["effect"] = json!(effect_id.0);
    params["merge"] = json!(merge);
    app.histograms.cancel_auto();
    app.run("effect.set", params);
}

/// What a content levels can remap: its texture set's channels but normal maps (levels pass them through); levels from before the choice first, remapping all of them
fn affects_choices(app: &TextureCraftApp, layer: &Layer, levels: &Levels) -> Vec<Option<Channel>> {
    let project = &app.session.doc.project;
    let channels = project.locate(layer.id).and_then(|(set, _, _)| project.texture_set(set).ok()).map(|set| set.channel_list()).unwrap_or_default();
    let remappable = channels.into_iter().filter(|channel| channel.kind() != ChannelKind::NormalMap).map(Some);
    levels.affects.is_none().then_some(None).into_iter().chain(remappable).collect()
}

/// The name of what a levels remaps
fn affects_name(affects: Option<Channel>) -> String {
    affects.map_or_else(|| tr("All channels").to_string(), |channel| tr(channel.label()).to_string())
}

/// The input range Auto picks: the first to the last bucket holding more than [`AUTO_MIN_SHARE`] of the texels
fn auto_input_range(counts: &[u32]) -> Option<(f32, f32)> {
    let total: u64 = counts.iter().map(|&count| u64::from(count)).sum();
    let holds_enough = |count: &u32| f64::from(*count) > total as f64 * AUTO_MIN_SHARE;
    let first = counts.iter().position(holds_enough)?;
    let last = counts.iter().rposition(holds_enough)?;
    let bucket_count = counts.len() as f32;
    Some((first as f32 / bucket_count, (last + 1) as f32 / bucket_count))
}

#[cfg(test)]
mod tests {
    use super::auto_input_range;
    use crate::histogram_cache::HISTOGRAM_BUCKETS;

    #[test]
    fn auto_skips_buckets_under_the_share() {
        let mut counts = vec![0u32; HISTOGRAM_BUCKETS];
        counts[3] = 1;
        counts[10] = 5_000;
        counts[40] = 5_000;
        counts[60] = 1;

        assert_eq!(auto_input_range(&counts), Some((10.0 / HISTOGRAM_BUCKETS as f32, 41.0 / HISTOGRAM_BUCKETS as f32)));
    }

    #[test]
    fn auto_has_nothing_to_fit_in_an_empty_histogram() {
        assert_eq!(auto_input_range(&[0; HISTOGRAM_BUCKETS]), None);
        assert_eq!(auto_input_range(&[]), None);
    }
}
