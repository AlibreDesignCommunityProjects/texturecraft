//! One sampled properties histogram in flight. Obsolete results never reach the panel.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use texturecraft_engine::{HistogramInput, HistogramRequest, OverviewSnapshot, PanelHistogram, Session};

#[cfg(test)]
pub(crate) const HISTOGRAM_BUCKETS: usize = 64;

use crate::levels_display::LevelsDisplay;

mod histogram_job;
use histogram_job::HistogramJob;

mod histogram_stamp;
use histogram_stamp::HistogramStamp;

mod histograms;
pub(crate) use histograms::Histograms;

#[cfg(target_arch = "wasm32")]
mod histogram_schedule;
#[cfg(target_arch = "wasm32")]
use histogram_schedule::HistogramSchedule;

#[cfg(not(target_arch = "wasm32"))]
type HistogramSchedule = ();

#[cfg(not(target_arch = "wasm32"))]
fn schedule_count(count: impl FnOnce() + Send + 'static) -> Result<HistogramSchedule, String> {
    std::thread::Builder::new().name("texturecraft-histogram".into()).spawn(count).map(|_| ()).map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
fn schedule_count(count: impl FnOnce() + 'static) -> Result<HistogramSchedule, String> {
    HistogramSchedule::start(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use texturecraft_engine::{
        compose::EffectHistogram,
        core::{Channel, EffectKind, LayerId},
        execute,
        geom::primitives,
    };

    #[test]
    fn auto_levels_can_request_and_reuse_counts_while_the_chart_is_scrolled_away() {
        let mut session = Session::new_project("Levels", primitives::plane(1.0, 1), "builtin:plane", None, 128).unwrap();
        execute(&mut session, "layer.add.fill", &json!({})).unwrap();
        execute(&mut session, "mask.add.black", &json!({})).unwrap();
        let levels = execute(&mut session, "effect.add.levels", &json!({"target":"mask"})).unwrap()["effect"].as_u64().unwrap();
        let request = HistogramRequest::Levels(LayerId(levels), Channel::BaseColor);
        let mut histograms = Histograms::default();
        let context = egui::Context::default();
        let clipped_frame = |histograms: &mut Histograms, session: &Session| {
            let mut ready = false;
            let mut output = context.run_ui(Default::default(), |ui| {
                ui.set_clip_rect(egui::Rect::NOTHING);
                ready = matches!(histograms.show(session, ui, request), Some(PanelHistogram::Levels(_)));
            });
            output.textures_delta.clear();
            ready
        };

        assert!(!clipped_frame(&mut histograms, &session));
        assert!(histograms.job.is_none());

        // A previous attempt reached the worker, which then reported a device error
        histograms.checked = Some(HistogramStamp::new(&session, request));
        histograms.input = request.snapshot(&session).map(|(input, _)| input);
        let (send, result) = mpsc::channel();
        #[cfg(not(target_arch = "wasm32"))]
        let schedule = ();
        #[cfg(target_arch = "wasm32")]
        let schedule = schedule_count(|| {}).unwrap();
        histograms.job = Some(HistogramJob::new(Arc::new(AtomicBool::new(false)), result, schedule));
        send.send(Err("transient histogram error".into())).unwrap();
        histograms.collect();
        histograms.request_auto(&session, request, LevelsDisplay::Luminance, (0.0, 1.0));
        let previous_revision = session.revision;
        execute(&mut session, "layer.add.fill", &json!({})).unwrap();
        assert_ne!(session.revision, previous_revision);
        assert!(request.snapshot(&session).is_some_and(|(input, _)| Some(&input) == histograms.input.as_ref()));

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !clipped_frame(&mut histograms, &session) {
            assert!(std::time::Instant::now() < deadline, "a clipped chart never supplied the requested Auto counts");
            std::thread::yield_now();
        }

        assert!(histograms.take_auto(LevelsDisplay::Luminance, (0.0, 1.0)));
        assert!(clipped_frame(&mut histograms, &session));
        assert!(!histograms.take_auto(LevelsDisplay::Luminance, (0.0, 1.0)));
        execute(&mut session, "effect.set", &json!({"effect":levels,"visible":false})).unwrap();

        assert!(!clipped_frame(&mut histograms, &session));
    }

    #[test]
    fn pending_auto_only_applies_to_unchanged_destination_bounds() {
        let cases = [
            (LevelsDisplay::Colors, json!({"inHigh": 0.75}), false),
            (LevelsDisplay::Red, json!({"rgb": {"red": {"inHigh": 0.75}}}), false),
            (LevelsDisplay::Red, json!({"rgb": {"blue": {"outLow": 0.3}}}), true),
            (LevelsDisplay::Colors, json!({"inHigh": 1.0}), true),
        ];

        for (display, mut edit, should_apply) in cases {
            let mut session = Session::new_project("Levels", primitives::plane(1.0, 1), "builtin:plane", None, 128).unwrap();
            execute(&mut session, "layer.add.fill", &json!({})).unwrap();
            let effect = execute(&mut session, "effect.add.levels", &json!({"target": "content"})).unwrap()["effect"].as_u64().unwrap();
            execute(&mut session, "effect.set", &json!({"effect": effect, "rgb": {"red": {"outLow": 0.2}}})).unwrap();
            let effect = LayerId(effect);
            let request = match display.component() {
                Some(_) => HistogramRequest::Levels(effect, Channel::BaseColor),
                None => HistogramRequest::CombinedLevels(effect, Channel::BaseColor),
            };
            let input_range = |session: &Session| {
                let EffectKind::Levels(levels) = &session.doc.project.effect(effect).unwrap().1.kind else {
                    panic!("expected a Levels effect");
                };
                let curve = display.component().map_or_else(|| levels.combined(), |component| levels.rgb[component]);
                (curve.in_low, curve.in_high)
            };

            // Hold the result until the control command edits the live effect
            let mut histograms = Histograms::default();
            histograms.checked = Some(HistogramStamp::new(&session, request));
            histograms.input = request.snapshot(&session).map(|(input, _)| input);
            let (send, result) = mpsc::channel();
            #[cfg(not(target_arch = "wasm32"))]
            let schedule = ();
            #[cfg(target_arch = "wasm32")]
            let schedule = schedule_count(|| {}).unwrap();
            histograms.job = Some(HistogramJob::new(Arc::new(AtomicBool::new(false)), result, schedule));
            histograms.request_auto(&session, request, display, input_range(&session));

            edit["effect"] = json!(effect.0);
            let revision = session.revision;
            execute(&mut session, "effect.set", &edit).unwrap();
            assert_ne!(session.revision, revision);
            let (_, snapshot) = request.snapshot_if_changed(&session, histograms.input.as_ref()).unwrap();
            assert!(snapshot.is_none(), "these edits do not change the sampled input");
            let mut histogram = EffectHistogram::new(HISTOGRAM_BUCKETS, true);
            histogram.add_color([0.25, 0.4, 0.6]);
            send.send(Ok(Some(PanelHistogram::Levels(histogram.clone())))).unwrap();

            let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
                ui.set_clip_rect(egui::Rect::NOTHING);
                assert!(matches!(histograms.show(&session, ui, request), Some(PanelHistogram::Levels(counts)) if counts == &histogram));
            });
            output.textures_delta.clear();

            let current_range = input_range(&session);
            assert_eq!(histograms.take_auto(display, current_range), should_apply, "{display:?}: {edit}");
            assert!(!histograms.take_auto(display, current_range), "a pending Auto can apply only once");
        }
    }

    #[test]
    fn changing_a_clipped_levels_input_invalidates_the_pending_auto_request() {
        let mut session = Session::new_project("Levels", primitives::plane(1.0, 1), "builtin:plane", None, 128).unwrap();
        execute(&mut session, "layer.add.fill", &json!({})).unwrap();
        execute(&mut session, "mask.add.black", &json!({})).unwrap();
        let levels = execute(&mut session, "effect.add.levels", &json!({"target":"mask"})).unwrap()["effect"].as_u64().unwrap();
        let request = HistogramRequest::Levels(LayerId(levels), Channel::BaseColor);
        let mut histograms = Histograms::default();
        histograms.request_auto(&session, request, LevelsDisplay::Luminance, (0.0, 1.0));
        execute(&mut session, "mask.invertBackground", &json!({})).unwrap();

        let context = egui::Context::default();
        let mut output = context.run_ui(Default::default(), |ui| {
            ui.set_clip_rect(egui::Rect::NOTHING);
            assert!(histograms.show(&session, ui, request).is_none());
        });
        output.textures_delta.clear();

        assert!(histograms.job.is_none(), "the changed input needs a fresh Auto request");
        assert!(!histograms.take_auto(LevelsDisplay::Luminance, (0.0, 1.0)));
    }
}
