use std::ops::RangeInclusive;

use serde::Serialize;
use serde_json::{Value, json};

use texturecraft_engine::bake::BakeDistanceLimits;

use crate::property_sheet::PropertySheet;

use super::bake_setting_edits::BakeSettingEdits;
use super::controls;

/// Compares a panel's displayed fields and records their paths in the settings patch
pub(super) struct BakeFields<'a> {
    edits: &'a mut BakeSettingEdits,
    patch_prefix: String,
}

impl<'a> BakeFields<'a> {
    pub(super) fn new(edits: &'a mut BakeSettingEdits, patch_prefix: String) -> Self {
        Self { edits, patch_prefix }
    }

    /// How far the panel's distances may reach on the loaded mesh
    pub(super) fn distance_limits(&self) -> BakeDistanceLimits {
        self.edits.distance_limits
    }

    pub(super) fn edits_range(&self) -> bool {
        !self.edits.others.is_empty()
    }

    fn patch_path<'field>(&'field self, field: &'field str) -> impl Iterator<Item = &'field str> {
        self.patch_prefix.split('.').filter(|part| !part.is_empty()).chain(field.split('.'))
    }

    pub(super) fn is_mixed(&self, field: &str, value: impl Serialize) -> bool {
        if self.edits.others.is_empty() {
            return false;
        }

        let value = json!(value);
        self.any_other(field, |other| other != &value)
    }

    pub(super) fn any_other(&self, field: &str, differs: impl Fn(&Value) -> bool) -> bool {
        self.edits.others.iter().any(|other| field.split('.').try_fold(other, |model, key| model.get(key)).is_none_or(&differs))
    }

    pub(super) fn set_position_mode(&mut self, one_axis: bool) {
        self.edits.position_one_axis = Some(one_axis);
    }

    pub(super) fn set_output_size_linked(&mut self, linked: bool) {
        self.edits.output_size_linked = Some(linked);
    }

    /// Explicitly applying the same value still needs a patch when another selected set differs
    pub(super) fn set(&mut self, field: &str, value: impl Serialize) {
        if self.edits.others.is_empty() {
            return;
        }

        let parts: Vec<_> = self.patch_path(field).map(str::to_owned).collect();
        let Some((leaf, parents)) = parts.split_last() else { return };

        let mut group = &mut self.edits.patch;
        for parent in parents {
            let Some(nested) = group.entry(parent.clone()).or_insert_with(|| json!({})).as_object_mut() else { return };

            group = nested;
        }
        group.insert(leaf.clone(), json!(value));
    }

    pub(super) fn check(&mut self, sheet: &mut PropertySheet<'_>, field: &str, label: &str, value: &mut bool) -> bool {
        if self.edits.others.is_empty() {
            return sheet.check(label, value);
        }

        let uniform = !self.is_mixed(field, *value);
        let response = sheet.check_mixed(label, uniform.then_some(*value));
        if !uniform {
            response.ctx.accesskit_node_builder(response.id, |node| node.set_toggled(egui::accesskit::Toggled::Mixed));
        }

        if response.clicked() {
            *value = !uniform || !*value;
            self.set(field, *value);
            return true;
        }

        false
    }

    pub(super) fn choice<T: Copy + PartialEq + Serialize>(
        &mut self,
        sheet: &mut PropertySheet<'_>,
        field: &str,
        label: &str,
        value: &mut T,
        options: &[(T, &str)],
    ) {
        if controls::choice(sheet, label, value, options, self.is_mixed(field, *value)) {
            self.set(field, *value);
        }
    }

    pub(super) fn integer(&mut self, sheet: &mut PropertySheet<'_>, field: &str, label: &str, value: &mut u32, range: RangeInclusive<u32>) {
        if controls::integer(sheet, label, value, range, self.is_mixed(field, *value)) {
            self.set(field, *value);
        }
    }

    pub(super) fn number(&mut self, sheet: &mut PropertySheet<'_>, field: &str, label: &str, value: &mut f32, range: RangeInclusive<f32>, decimals: usize) {
        if controls::number(sheet, label, value, range, decimals, self.is_mixed(field, *value)) {
            self.set(field, *value);
        }
    }

    pub(super) fn text_input(&mut self, sheet: &mut PropertySheet<'_>, field: &str, label: &str, value: &mut String) {
        if sheet.text_field_above(label, value) {
            self.set(field, value);
        }
    }
}
