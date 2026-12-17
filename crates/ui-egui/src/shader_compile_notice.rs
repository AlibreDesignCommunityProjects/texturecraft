//! The viewport's notice while the GPU compiles composite pipelines: how many of them are done,
//! and the first time also what this is, so a view that does not update yet does not look hung.
//! The views keep their last image (or the material's start preview) meanwhile. The notice is a
//! polite live region for screen readers and `ui.inspect`'s `shaderCompile` for automation.
//! The compiled pipelines go into the app's cache folder on Vulkan, so a later start skips most of it.

use egui::{Rect, Ui, pos2, vec2};
use serde::Serialize;

use crate::TextureCraftApp;
use crate::i18n::{tr, trf};
use crate::theme::Tokens;

/// The notice's state: pipelines done and in the round, and whether it shows the line on what this is
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ShaderCompileNotice {
    pub(crate) done: usize,
    pub(crate) total: usize,
    pub(crate) hint: bool,
    #[serde(skip)]
    round_id: u64,
}

/// How often the notice looks again while pipelines compile
const COMPILE_PROGRESS_INTERVAL: std::time::Duration = std::time::Duration::from_millis(30);
/// The notice's gap above the viewport's bottom edge, the room around its text and its border (points)
const BOTTOM_GAP: f32 = 16.0;
const PADDING: f32 = 6.0;
const BORDER_WIDTH: f32 = 1.0;

/// The notice's widget: one, whichever views are open
fn notice_id() -> egui::Id {
    egui::Id::unique("texturecraft-shader-compile-notice")
}

#[cfg(not(target_arch = "wasm32"))]
impl TextureCraftApp {
    /// Select the desktop profile before either the viewport or a separate baking device is created.
    pub fn configure_shader_cache(app_version: &str) {
        texturecraft_render::pipeline_cache::set_profile(crate::shader_cache_folder(), app_version);
    }

    /// Write the pipelines compiled since the cache file was last written (at exit)
    pub fn save_shader_cache(&self) {
        if let Some(gpu) = &self.gpu {
            gpu.compiles.save();
        }
    }
}

/// Read live compile progress and keep the hint for the first round that draws it.
pub(crate) fn current(app: &TextureCraftApp) -> Option<ShaderCompileNotice> {
    if !app.session.project_open {
        return None;
    }

    app.gpu.as_ref().and_then(|gpu| gpu.compiles.progress()).map(|progress| {
        let hint = !app.ui.shader_compile_hint_shown || app.shader_compile.is_some_and(|shown| shown.round_id == progress.round_id && shown.hint);
        ShaderCompileNotice { done: progress.done, total: progress.total, round_id: progress.round_id, hint }
    })
}

fn text(notice: ShaderCompileNotice) -> String {
    let count = trf("Compiling GPU shaders… {done} of {total}", &[("done", &notice.done), ("total", &notice.total)]);
    if notice.hint { format!("{count}\n{}", tr("This happens once per material and GPU; the view updates when they are ready.")) } else { count }
}

/// The notice at the bottom of the viewport `view` while pipelines compile (above bake mode's `bar` when given), and where it drew
pub(crate) fn show(app: &mut TextureCraftApp, ui: &Ui, view: Rect, bar: Option<Rect>) -> Option<Rect> {
    let notice = app.shader_compile?;

    app.ui.shader_compile_hint_shown |= notice.hint;
    ui.ctx().request_repaint_after(COMPILE_PROGRESS_INTERVAL);
    let tokens = Tokens::get(ui.ctx());
    let painter = ui.painter_at(view);
    let text = text(notice);

    // The text keeps a padding inside the frame and the frame keeps one from each side of the view
    let wrap = (view.width() - 4.0 * PADDING).max(0.0);
    let galley = painter.layout_job(egui::text::LayoutJob::simple(text.clone(), egui::TextStyle::Small.resolve(ui.style()), tokens.text, wrap));
    let size = (galley.size() + vec2(2.0 * PADDING, 2.0 * PADDING)).min(view.size());
    let bottom = bar.map_or(view.bottom(), |bar| bar.top().min(view.bottom())) - BOTTOM_GAP;
    let frame = Rect::from_min_size(pos2(view.center().x - size.x * 0.5, (bottom - size.y).max(view.top())), size);
    let corner = tokens.cr();
    painter.rect_filled(frame, corner, tokens.panel);
    painter.rect_stroke(frame, corner, egui::Stroke::new(BORDER_WIDTH, tokens.separator), egui::StrokeKind::Inside);
    painter.galley(frame.min + vec2(PADDING, PADDING), galley, tokens.text);

    let announced = ui.interact(frame, notice_id(), egui::Sense::empty());
    announced.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
    ui.ctx().accesskit_node_builder(announced.id, |node| node.set_live(egui::accesskit::Live::Polite));
    Some(frame)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui_kittest::kittest::{NodeT, Queryable};

    use crate::TextureCraftApp;

    /// While pipelines compile the viewport says how many are done, announced politely and in
    /// `ui.inspect`; the line on what this is shows through the first round only; the notice goes
    /// when the round ends
    #[test]
    fn the_viewport_counts_compiling_shaders_and_explains_them_once() {
        let _language = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let session = texturecraft_engine::sample_session(256, 64).unwrap();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1600.0, 960.0))
            .with_context_setup(crate::framework::install_headless)
            .build_eframe(|context| TextureCraftApp::new(context, session));
        let compiles = Arc::new(texturecraft_render::PipelineCompiles::default());
        let mut link = crate::gpu::tests::link();
        link.compiles = compiles.clone();
        harness.state_mut().gpu = Some(link);
        let inspect = |harness: &mut egui_kittest::Harness<'_, TextureCraftApp>| {
            let ctx = harness.ctx.clone();
            crate::control::handle(harness.state_mut(), &ctx, "ui.inspect", &serde_json::Value::Null)["result"]["shaderCompile"].clone()
        };

        for _ in 0..3 {
            compiles.start();
        }
        compiles.finish();

        assert_eq!(inspect(&mut harness), serde_json::json!({"done": 1, "total": 3, "hint": true}), "inspection leaves the first hint available");
        harness.run_steps(2);

        let notice = harness.get_by_label_contains("Compiling GPU shaders… 1 of 3");
        assert_eq!(notice.accesskit_node().live(), egui::accesskit::Live::Polite, "announced away from focus");
        assert!(notice.accesskit_node().value().is_some_and(|text| text.contains("once per material and GPU")), "the first round explains itself");
        assert_eq!(inspect(&mut harness), serde_json::json!({"done": 1, "total": 3, "hint": true}));

        compiles.finish();

        assert_eq!(inspect(&mut harness), serde_json::json!({"done": 2, "total": 3, "hint": true}), "inspection sees progress before another draw");

        assert!(compiles.finish());
        assert_eq!(inspect(&mut harness), serde_json::Value::Null, "inspection sees completion before another draw");

        compiles.start();
        harness.run_steps(2);

        let notice = harness.get_by_label_contains("Compiling GPU shaders… 0 of 1");
        assert!(notice.accesskit_node().value().is_some_and(|text| !text.contains("once per material")), "later rounds only count");
        assert_eq!(inspect(&mut harness), serde_json::json!({"done": 0, "total": 1, "hint": false}));

        compiles.finish();
        harness.run_steps(2);

        assert!(harness.query_by_label_contains("Compiling GPU shaders").is_none(), "the notice goes with the round");
        assert_eq!(inspect(&mut harness), serde_json::Value::Null);
    }

    /// In bake mode the notice stacks above the bake bar, which used to hide all but a sliver of it
    #[test]
    fn the_notice_sits_above_the_bake_bar() {
        let _language = crate::i18n::TEST_LANGUAGE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let session = texturecraft_engine::sample_session(256, 64).unwrap();
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1600.0, 960.0))
            .with_context_setup(crate::framework::install_headless)
            .build_eframe(|context| TextureCraftApp::new(context, session));
        let compiles = Arc::new(texturecraft_render::PipelineCompiles::default());
        let mut link = crate::gpu::tests::link();
        link.compiles = compiles.clone();
        harness.state_mut().gpu = Some(link);
        harness.state_mut().ui.mode = crate::state::Mode::Baking;
        compiles.start();
        harness.run_steps(2);

        let notice = harness.get_by_label_contains("Compiling GPU shaders").rect();
        let back = harness.get_by_role_and_label(egui::Role::Button, "Return to Painting Mode").rect();

        assert!(notice.bottom() < back.top(), "the notice {notice:?} must sit above the bake bar's button {back:?}");
    }
}
