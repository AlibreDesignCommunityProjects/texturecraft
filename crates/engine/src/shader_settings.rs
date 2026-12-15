//! The built-in shader's undo steps contain only the fields edited in Shader Settings.

use serde::Serialize;
use texturecraft_core::project::DisplaySettings;

use crate::{EngineError, Result, Session};

/// The shader subset of `display.set`, independent of lighting, camera and post effects.
#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShaderSettings {
    pub ao_intensity: f32,
    pub spec_gloss: bool,
    pub ior: f32,
    pub ior_specular: bool,
    pub scatter_color: [f32; 3],
    pub scatter_radius: f32,
    pub displacement: bool,
    pub parallax: bool,
}

impl From<&DisplaySettings> for ShaderSettings {
    fn from(display: &DisplaySettings) -> Self {
        Self {
            ao_intensity: display.ao_intensity,
            spec_gloss: display.spec_gloss,
            ior: display.ior,
            ior_specular: display.ior_specular,
            scatter_color: display.scatter_color,
            scatter_radius: display.scatter_radius,
            displacement: display.displacement,
            parallax: display.parallax,
        }
    }
}

impl ShaderSettings {
    fn apply(self, display: &mut DisplaySettings) {
        display.ao_intensity = self.ao_intensity;
        display.spec_gloss = self.spec_gloss;
        display.ior = self.ior;
        display.ior_specular = self.ior_specular;
        display.scatter_color = self.scatter_color;
        display.scatter_radius = self.scatter_radius;
        display.displacement = self.displacement;
        display.parallax = self.parallax;
    }
}

impl Session {
    pub(crate) fn record_shader_edit(&mut self, before: ShaderSettings) {
        if !self.merge_edits || self.shader_undo.is_empty() || !self.shader_redo.is_empty() {
            self.shader_undo.push_back(before);
            let excess = crate::history_limit::excess_steps(self.shader_undo.len());
            self.shader_undo.drain(..excess);
        }
        self.shader_redo.clear();
        self.mark_modified();
    }

    pub(crate) fn undo_shader(&mut self) -> Result<()> {
        let previous = self.shader_undo.pop_back().ok_or_else(|| EngineError::Other("nothing to undo".into()))?;
        self.shader_redo.push(ShaderSettings::from(&self.doc.project.display));
        previous.apply(&mut self.doc.project.display);
        self.mark_modified();
        Ok(())
    }

    pub(crate) fn redo_shader(&mut self) -> Result<()> {
        let next = self.shader_redo.pop().ok_or_else(|| EngineError::Other("nothing to redo".into()))?;
        self.shader_undo.push_back(ShaderSettings::from(&self.doc.project.display));
        next.apply(&mut self.doc.project.display);
        self.mark_modified();
        Ok(())
    }
}
