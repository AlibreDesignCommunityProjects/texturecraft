use texturecraft_geom::glam::Vec3;

use super::{TraceDisplay, tonemap};

/// Denoised scene radiance, coverage and display-linear background at one pixel.
#[derive(Clone, Copy)]
pub(super) struct TracePixel {
    pub scene: Vec3,
    pub coverage: f32,
    pub backdrop: Vec3,
}

impl TracePixel {
    pub(super) fn premultiplied(self) -> Vec3 {
        self.scene * self.coverage
    }

    pub(super) fn shade(self, display: &TraceDisplay) -> Vec3 {
        self.backdrop.lerp(tonemap(self.scene, display), self.coverage)
    }
}
