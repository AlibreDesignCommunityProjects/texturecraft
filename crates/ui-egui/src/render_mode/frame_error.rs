use texturecraft_render::trace::TraceEffects;

pub(super) enum FrameError {
    Render(String),
    Effects(TraceEffects, String),
}

impl FrameError {
    pub(super) fn resolving(effects: TraceEffects, error: String) -> Self {
        if effects == TraceEffects::default() { Self::Render(error) } else { Self::Effects(effects, error) }
    }
}
