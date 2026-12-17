use std::ops::RangeInclusive;

use serde_json::{Map, Value};
use texturecraft_engine::Session;
use texturecraft_engine::bake::BakeDistanceLimits;
use texturecraft_engine::core::BakeSettings;

use super::bake_fields::BakeFields;

/// Explicit edits in a range, including choices that already match the active texture set
pub(super) struct BakeSettingEdits {
    pub(super) distance_limits: BakeDistanceLimits,
    pub(super) others: Vec<Value>,
    pub(super) patch: Map<String, Value>,
    pub(super) position_one_axis: Option<bool>,
    pub(super) output_size_linked: Option<bool>,
}

impl BakeSettingEdits {
    pub(super) fn new(session: &Session) -> Self {
        Self { distance_limits: session.bake_distance_limits(), others: Vec::new(), patch: Map::new(), position_one_axis: None, output_size_linked: None }
    }

    /// Capture only the settings that the panel will compare
    pub(super) fn capture_other_sets(&mut self, session: &Session, range: Option<&RangeInclusive<usize>>, model: impl FnMut(&BakeSettings) -> Value) {
        let active = session.ts();
        self.others = range
            .into_iter()
            .flat_map(|range| range.clone())
            .filter(|&index| index != active)
            .filter_map(|index| session.doc.project.texture_sets.get(index))
            .map(|texture_set| &texture_set.bake)
            .map(model)
            .collect();
    }

    pub(super) fn fields(&mut self, prefix: String) -> BakeFields<'_> {
        BakeFields::new(self, prefix)
    }

    pub(super) fn has_edits(&self) -> bool {
        !self.patch.is_empty() || self.position_one_axis.is_some() || self.output_size_linked.is_some()
    }

    pub(super) fn apply(self, patch: &mut Value) {
        if let Some(fields) = patch.as_object_mut() {
            merge_fields(fields, self.patch);
        }
    }
}

fn merge_fields(base: &mut Map<String, Value>, patch: Map<String, Value>) {
    for (name, value) in patch {
        match (base.get_mut(&name), value) {
            (Some(Value::Object(base)), Value::Object(patch)) => merge_fields(base, patch),
            (_, value) => {
                base.insert(name, value);
            }
        }
    }
}
