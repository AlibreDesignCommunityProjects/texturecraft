use texturecraft_render::trace::TraceEffects;

pub(super) enum FrameError {
    Render(String),
    Resolve(TraceEffects, String),
}

impl FrameError {
    pub(super) fn resolving(effects: TraceEffects, error: String) -> Self {
        Self::Resolve(effects, error)
    }
}
