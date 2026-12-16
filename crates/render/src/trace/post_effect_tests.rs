use texturecraft_core::project::DisplaySettings;
use texturecraft_geom::glam::Vec3;

use super::{Px, TraceDisplay, TraceEffects, Tracer};

pub(crate) const SIZE: [u32; 2] = [32, 24];
pub(crate) const SAMPLES: u32 = 4;

/// Distinct dark and bright regions, plus one noisy pixel within a flat surface.
pub(crate) fn accumulations() -> impl Iterator<Item = [[f32; 4]; 4]> {
    let [width, height] = SIZE;
    (0..width * height).map(move |i| {
        let (x, y) = (i % width, i / width);
        let bright = (12..20).contains(&x) && (8..16).contains(&y);
        let noisy = (x, y) == (6, 14);
        let intensity: f32 = if bright {
            4.0
        } else if noisy {
            0.6
        } else {
            0.25
        };
        let depth = if bright { 1.0 } else { 2.0 };
        let hits = SAMPLES as f32;
        let variance = if noisy { 0.3 } else { 0.0 };
        [
            [intensity * hits, intensity * hits, intensity * hits, (intensity.powi(2) + variance) * hits],
            [hits, hits, hits, hits],
            [0.0, 0.0, hits, depth * hits],
            [0.0; 4],
        ]
    })
}

pub(crate) fn assert_each_effect(mut output: impl FnMut(TraceEffects) -> Vec<u8>) {
    let [width, _] = SIZE;
    let pixel = |data: &[u8], x, y| data[((y * width + x) * 4) as usize];
    let disabled = TraceEffects::default();
    let plain = output(disabled);

    let glow = output(TraceEffects { bloom: 1.0, ..disabled });
    assert!(pixel(&glow, 11, 12) > pixel(&plain, 11, 12), "glow spreads a bright region's light into its darker neighbor");

    let vignette = output(TraceEffects { vignette: 1.0, ..disabled });
    assert!(pixel(&vignette, 0, 0) < pixel(&plain, 0, 0), "vignette darkens the corners");
    assert!(pixel(&vignette, 16, 12).abs_diff(pixel(&plain, 16, 12)) <= 1, "vignette preserves the center");

    let sharp = output(TraceEffects { sharpen: 1.0, ..disabled });
    assert!(pixel(&sharp, 11, 12) < pixel(&plain, 11, 12), "sharpen increases contrast across the edge");
    assert_eq!(pixel(&sharp, 1, 1), pixel(&plain, 1, 1), "sharpen preserves a flat patch");

    let grain_effect = TraceEffects { grain: 1.0, ..disabled };
    let grain = output(grain_effect);
    assert!((0..width).any(|x| pixel(&grain, x, 2) > pixel(&plain, x, 2)), "grain lightens some midtone pixels");
    assert!((0..width).any(|x| pixel(&grain, x, 2) < pixel(&plain, x, 2)), "grain darkens other midtone pixels");
    assert_eq!(output(grain_effect), grain, "film grain is stable on the same frame");
    assert_eq!(output(disabled), plain, "disabling effects restores the original output");
}

#[test]
fn post_effects_resolve_after_cpu_denoise() {
    let [width, height] = SIZE;
    let mut tracer = Tracer::new(width, height);
    tracer.samples = SAMPLES;
    for (pixel, [hit, albedo, normal, _]) in tracer.acc.iter_mut().zip(accumulations()) {
        let rgb = |[r, g, b, _]| Vec3::new(r, g, b);
        *pixel = Px { hit: rgb(hit), hit_lum2: hit[3], albedo: rgb(albedo), normal: rgb(normal), depth: normal[3], env: Vec3::ZERO, hits: albedo[3] };
    }
    let display = TraceDisplay::from_display(&DisplaySettings::default());
    let raw = tracer.rgba8(&display);
    let display = TraceDisplay { denoise: true, ..display };
    let finished = tracer.try_freeze_display(&display).unwrap();
    assert_ne!(finished.try_rgba8(display.effects).unwrap(), raw, "the fixture visibly exercises the denoiser");
    assert_each_effect(|effects| {
        let during = tracer.rgba8(&TraceDisplay { effects, ..display });
        assert_eq!(finished.try_rgba8(effects).unwrap(), during, "editing a finished render uses the same denoised input");
        during
    });
}
