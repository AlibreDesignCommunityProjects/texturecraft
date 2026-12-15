//! The line above the Bake button after a bake in which maps failed, read from the Baking Log, so the next clean bake or another project clears it

use egui::text::LayoutJob;
use egui::{Align2, Context, Rect, TextFormat, vec2};
use egui_phosphor::regular as icon;
use texturecraft_engine::bake::BakeMapState;

use crate::TextureCraftApp;
use crate::docking::Panel;
use crate::i18n::{tr, trf};
use crate::property_sheet::paint_focus_outline;
use crate::theme::Tokens;

/// How far the link's focus ring stands off its underline
const FOCUS_OFFSET: f32 = 3.0;

/// Draws the line above `below` when the last bake left failed maps; returns its rect
pub(crate) fn failed_maps_line(app: &mut TextureCraftApp, ctx: &Context, viewport: Rect, below: Rect) -> Option<Rect> {
    if app.bake_progress().is_some() {
        return None;
    }

    let text = failed_text(app)?;
    let tokens = Tokens::get(ctx);
    let above = (viewport.bottom() - below.top()).max(0.0) + super::bake_checks::CARD_GAP;
    let shown = egui::Area::new(egui::Id::unique("bake_failed_maps")).constrain_to(viewport).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -above)).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).fill(tokens.panel).show(ui, |ui| {
            ui.horizontal(|ui| {
                let (glyph, words) = line_colors(&tokens);
                let font = egui::TextStyle::Body.resolve(ui.style());
                let mut job = LayoutJob::default();
                job.append(icon::WARNING_CIRCLE, 0.0, TextFormat::simple(font.clone(), glyph));
                job.append(&format!("  {text}"), 0.0, TextFormat::simple(font, words));
                let line = ui.label(job);
                ui.ctx().accesskit_node_builder(line.id, |node| node.set_live(egui::accesskit::Live::Polite));

                // Room for the focus ring on both sides of the link
                ui.add_space(FOCUS_OFFSET);
                let link = ui.link(tr("Open the Baking Log"));
                ui.add_space(FOCUS_OFFSET);
                if link.has_focus() {
                    paint_focus_outline(ui.painter(), link.rect.expand(FOCUS_OFFSET), tokens.text_strong);
                }
                if link.clicked() {
                    app.ui.dock.focus(Panel::BakingLog);
                }
            });
        });
    });

    Some(shown.response.rect)
}

/// The warning glyph's colour and the words': red marks the line, the words keep the text colour, which reads in every theme
fn line_colors(tokens: &Tokens) -> (egui::Color32, egui::Color32) {
    (tokens.danger, tokens.text)
}

/// What failed in the Baking Log's latest bake: the failed maps and the one set they belong to, or how many sets
fn failed_text(app: &TextureCraftApp) -> Option<String> {
    let failed: Vec<_> = app.session.bake_log.maps.iter().filter(|row| matches!(row.state, BakeMapState::Failed(_))).collect();
    let first = failed.first()?;
    let mut sets: Vec<usize> = failed.iter().map(|row| row.texture_set).collect();
    sets.dedup();
    let maps = failed.len();

    Some(match (maps, sets.len()) {
        (1, _) => trf("1 map of {set} failed.", &[("set", &first.set_name)]),
        (_, 1) => trf("{n} maps of {set} failed.", &[("n", &maps), ("set", &first.set_name)]),
        (_, count) => trf("{n} maps of {count} texture sets failed.", &[("n", &maps), ("count", &count)]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Accent, Brightness, apply, contrast_ratio};

    #[test]
    fn the_words_read_as_text_and_the_glyph_as_a_graphic_in_each_theme() {
        let context = egui::Context::default();
        for brightness in Brightness::ALL {
            for accent in Accent::ALL {
                apply(&context, brightness, accent);
                let tokens = Tokens::get(&context);
                let (glyph, words) = line_colors(&tokens);

                assert!(contrast_ratio(words, tokens.panel) >= 4.5, "{brightness:?} {accent:?}: words");
                assert!(contrast_ratio(glyph, tokens.panel) >= 3.0, "{brightness:?} {accent:?}: glyph");
            }
        }
    }
}
