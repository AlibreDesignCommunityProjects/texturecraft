use texturecraft_engine::core::Projection;

use super::{GizmoMode, WarpTarget, WarpToolbarSettings};
use crate::TextureCraftApp;
use crate::frame_gizmo::selected_fill_projection;
use crate::move_on_model::MoveOnModel;
use crate::state::{Mode, ViewLayout};

/// The projector whose handles the transform bar controls
#[derive(Clone, Copy)]
pub(crate) enum TransformTarget {
    Warp(WarpTarget),
    Planar,
    Volume,
}

impl TransformTarget {
    pub(crate) fn of(app: &TextureCraftApp) -> Option<Self> {
        if let Some(target) = WarpTarget::of(app) {
            return Some(Self::Warp(target));
        }
        if app.ui.mode != Mode::Painting || app.ui.layout == ViewLayout::Only2D {
            return None;
        }

        // Match the frame and round gizmos, including effective masks and content fill effects
        if let Some((_, _, Projection::Planar { .. })) = selected_fill_projection(app) {
            return Some(Self::Planar);
        }

        let (projection, _) = MoveOnModel::selected(app)?.projection_editor(app)?;
        matches!(projection, Projection::Triplanar { .. } | Projection::Spherical { .. } | Projection::Cylindrical { .. }).then_some(Self::Volume)
    }

    pub(crate) fn settings(self, app: &mut TextureCraftApp) -> &mut WarpToolbarSettings {
        match self {
            Self::Warp(_) => &mut app.ui.warp_toolbar,
            Self::Planar | Self::Volume => &mut app.ui.projection_toolbar,
        }
    }

    pub(crate) fn supports(self, mode: GizmoMode) -> bool {
        !matches!(self, Self::Volume) || mode != GizmoMode::PlaceOnSurface
    }

    pub(crate) fn mode(self, mode: GizmoMode) -> GizmoMode {
        if self.supports(mode) { mode } else { GizmoMode::Move }
    }
}
