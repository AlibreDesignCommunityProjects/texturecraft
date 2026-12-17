//! A fill's whole material: set every channel of a fill layer or content fill effect from one built-in material at once

use std::collections::BTreeMap;

use serde_json::{Value, json};
use texturecraft_core::{Channel, Effect, EffectKind, Fill, Layer, LayerId, LayerKind, Mask, MaskBackground, Project, Source};

use crate::commands::{CommandSpec, bad, has_layer, strp};
use crate::layer_cmds::{FillTarget, fill_mut, fill_target};
use crate::materials::{Builder, MATERIALS, SmartMaterial, build, find};
use crate::{EngineError, Result, Session, cmd};

/// The command [`set_material`] runs as
const CMD: &str = "layer.fill.material";
pub(crate) const BLEND_LABEL: &str = "Blend two materials";

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "layer.fill.enableAll",
            "Enable all fill channels",
            [],
            None,
            "{layer? | effect?: content fill effect id} - enable all channels of the fill's texture set in one undo step",
            has_layer,
            enable_all
        ),
        cmd!(
            "material.blend",
            "Blend two materials",
            [],
            None,
            "{base, overlay: two plain built-in material IDs} — add two layers to the active set and select the overlay mask. Paint white to reveal it. Separate maps exports the weight in blendingMask",
            crate::commands::always,
            blend_materials
        ),
        cmd!(
            "layer.fill.material",
            "Set fill material",
            [],
            None,
            "{layer? | effect?: content fill effect id, material: built-in material id (not a smart material) | null (back to the channels' defaults)} — sets every channel the material writes, turns those channels on and the others off; the projection stays; linked fills are rejected",
            has_layer,
            set_material
        ),
    ]
}

/// As when enabling each channel in the strip, preserve existing values and fill missing sources with their defaults
fn enable_all(session: &mut Session, params: &Value) -> Result<Value> {
    const COMMAND: &str = "layer.fill.enableAll";
    let target = fill_target(session, params, COMMAND)?;
    let set = target_set(session, target, COMMAND)?;
    let channels = session.doc.project.texture_set(set)?.channel_list();
    let fill = fill_mut(session, target)?;
    let complete = match target {
        FillTarget::Layer(id) => {
            let layer = session.doc.project.layer(id)?;
            channels.iter().all(|ch| layer.channels.contains_key(ch))
        }
        FillTarget::Effect(_) => channels.iter().all(|ch| fill.sources.contains_key(ch)),
        FillTarget::Mask(_) => return Err(bad(COMMAND, "a mask fill has no channels")),
    };
    if !complete {
        session.edit("Enable all fill channels", |session| {
            if let FillTarget::Layer(id) = target {
                let layer = session.doc.project.layer_mut(id)?;
                for channel in channels {
                    layer.channels.entry(channel).or_default();
                }
            } else {
                let fill = fill_mut(session, target)?;
                for channel in channels {
                    fill.sources.entry(channel).or_insert_with(|| Source::uniform_of(channel));
                }
            }
            Ok(())
        })?;
    }
    Ok(Value::Null)
}

/// The built-in materials a fill can hold whole: the plain ones (smart materials are folders of layers)
pub fn whole_materials() -> impl Iterator<Item = &'static SmartMaterial> {
    MATERIALS.iter().filter(|material| !material.smart)
}

/// The layer supplies defaults for channels missing from either recipe. The material
/// effect writes only its own channels, leaving the export weight under the same mask
fn blend_layer(project: &mut Project, ts: usize, channels: &[Channel], material: &SmartMaterial, mut surface: Fill, overlay: bool) -> Result<LayerId> {
    let value = if overlay { 1.0 } else { 0.0 };
    let sources = BTreeMap::from([(Channel::BlendingMask, Source::Uniform([value; 3]))]);
    let defaults = Fill { sources, ..Fill::default() };
    let name = if overlay { "Overlay material" } else { "Base material" };
    let mut layer = Layer::new(project.alloc_id(), name, LayerKind::Fill(defaults), channels);
    if overlay {
        layer.mask = Some(Mask::new(MaskBackground::Black));
    }

    surface.material = Some(material.id.to_owned());
    layer.content_effects.push(Effect::new(project.alloc_id(), EffectKind::Material(surface)));
    Ok(project.insert_layer(ts, layer, None, false)?)
}

fn blend_materials(session: &mut Session, params: &Value) -> Result<Value> {
    const BLEND: &str = "material.blend";
    if session.stroke_active() || session.quick_mask.editing {
        return Err(bad(BLEND, "finish the stroke or quick mask before blending materials"));
    }
    let plain = |key| strp(params, key).and_then(find).filter(|m| !m.smart).ok_or_else(|| bad(BLEND, format!("`{key}` must name a plain built-in material")));
    let (base, overlay) = (plain("base")?, plain("overlay")?);
    let ts = session.ts();
    let (lower, upper) = session.edit(BLEND_LABEL, |s| {
        let project = &mut s.doc.project;
        let channels = project.texture_set(ts)?.channel_list();
        let lower_fill = whole_fill(project, base, &channels)?;
        let upper_fill = whole_fill(project, overlay, &channels)?;
        let set = project.texture_set_mut(ts)?;
        set.add_channel(Channel::BlendingMask);
        for channel in Channel::LOBES {
            if lower_fill.sources.contains_key(&channel) || upper_fill.sources.contains_key(&channel) {
                set.add_channel(channel);
            }
        }
        let mut enabled = set.channel_list();
        enabled.retain(|c| *c == Channel::BlendingMask || lower_fill.sources.contains_key(c) || upper_fill.sources.contains_key(c));
        let lower = blend_layer(project, ts, &enabled, base, lower_fill, false)?;
        let upper = blend_layer(project, ts, &enabled, overlay, upper_fill, true)?;
        Ok((lower, upper))
    })?;
    session.select_one(ts, upper);
    session.target = crate::StackTarget::Mask;
    Ok(json!({"base": lower.0, "overlay": upper.0}))
}

fn set_material(session: &mut Session, params: &Value) -> Result<Value> {
    let target = fill_target(session, params, CMD)?;
    let material = material_param(params)?;
    let set = target_set(session, target, CMD)?;
    if holds(session, target, set, material)? {
        return Ok(Value::Null);
    }

    let Some(found) = material else {
        session.edit("Clear fill material", |session| {
            let edited = fill_mut(session, target)?;
            edited.material = None;
            match target {
                // A fill effect changes a channel while it has a source: its channels stay on, at their defaults
                FillTarget::Effect(_) => edited.sources.iter_mut().for_each(|(channel, source)| *source = Source::uniform_of(*channel)),
                FillTarget::Layer(_) | FillTarget::Mask(_) => edited.sources.clear(),
            }
            Ok(())
        })?;
        return Ok(Value::Null);
    };

    session.edit(&format!("Set fill material {}", found.label), |session| {
        let channels = session.doc.project.texture_set(set)?.channel_list();
        let sources = material_sources(&mut session.doc.project, &channels, found)?;
        let edited = fill_mut(session, target)?;
        edited.sources = sources;
        edited.material = Some(found.id.to_string());

        let written: Vec<Channel> = edited.sources.keys().copied().collect();
        if let FillTarget::Layer(id) = target {
            let layer = session.doc.project.layer_mut(id)?;
            layer.channels.retain(|channel, _| written.contains(channel));
            for channel in written {
                layer.channels.entry(channel).or_default();
            }
        }
        Ok(())
    })?;
    Ok(Value::Null)
}

/// The `material` param: a plain built-in material, or `None` for null
fn material_param(params: &Value) -> Result<Option<&'static SmartMaterial>> {
    match params.get("material") {
        Some(Value::Null) => Ok(None),
        Some(_) => {
            let id = strp(params, "material").ok_or_else(|| bad(CMD, "`material` is a material id or null"))?;
            let found = find(id).ok_or_else(|| bad(CMD, format!("unknown material `{id}`")))?;
            if found.smart {
                return Err(bad(CMD, format!("`{}` is a smart material (a folder of layers): add it from the shelf with material.apply", found.id)));
            }

            Ok(Some(found))
        }
        None => Err(bad(CMD, "`material` is required: a material id or null")),
    }
}

/// Whether the fill at `target` (in texture set `set`) already holds `material` whole (or, for `None`, no material and its channels' defaults), so setting it changes nothing
fn holds(session: &Session, target: FillTarget, set: usize, material: Option<&SmartMaterial>) -> Result<bool> {
    let (fill, layer_channels) = match target {
        FillTarget::Layer(id) => {
            let layer = session.doc.project.layer(id)?;
            let LayerKind::Fill(fill) = &layer.kind else { return Err(bad(CMD, "not a fill layer")) };
            (fill, Some(&layer.channels))
        }
        FillTarget::Effect(id) => match session.doc.project.effect(id).map(|(_, found)| &found.kind) {
            Some(EffectKind::Material(fill)) => (fill, None),
            _ => return Err(bad(CMD, "not a content fill effect")),
        },
        FillTarget::Mask(_) => return Err(bad(CMD, "a mask fill has one grayscale source and no channels or material")),
    };
    if fill.link.is_some() {
        return Err(bad(CMD, "a linked material cannot be replaced with this command"));
    }

    if fill.material.as_deref() != material.map(|found| found.id) {
        return Ok(false);
    }

    // Turning a channel off keeps the material name, so compare every source on content effects
    Ok(match (material, layer_channels) {
        (Some(_), Some(channels)) => channels.len() == fill.sources.len() && fill.sources.keys().all(|channel| channels.contains_key(channel)),
        (Some(found), None) => {
            let channels = session.doc.project.texture_set(set)?.channel_list();

            // The recipe allocates a layer ID, but comparing its sources must leave the project alone
            let mut scratch = Project::new("", "");
            fill.sources == material_sources(&mut scratch, &channels, found)?
        }
        (None, Some(_)) => fill.sources.is_empty(),
        (None, None) => fill.sources.iter().all(|(channel, source)| *source == Source::uniform_of(*channel)),
    })
}

/// The texture set the fill `target` paints in, whichever set is selected
fn target_set(session: &Session, target: FillTarget, cmd: &str) -> Result<usize> {
    let owner = match target {
        FillTarget::Layer(id) => id,
        FillTarget::Effect(id) | FillTarget::Mask(id) => {
            session.doc.project.effect(id).map(|(owner, _)| owner).ok_or_else(|| bad(cmd, format!("no effect {}", id.0)))?
        }
    };
    session.doc.project.locate(owner).map(|(set, ..)| set).ok_or_else(|| bad(cmd, format!("layer {} is in no texture set", owner.0)))
}

/// The material's sources for the enabled channels. The recipe allocates layer IDs in `project`.
fn material_sources(project: &mut Project, channels: &[Channel], material: &SmartMaterial) -> Result<BTreeMap<Channel, Source>> {
    let fill = whole_fill(project, material, channels)?;
    Ok(fill.sources.into_iter().filter(|(channel, _)| channels.contains(channel)).collect())
}

/// The one unmasked fill a plain material is made of
fn whole_fill(project: &mut Project, material: &SmartMaterial, channels: &[Channel]) -> Result<Fill> {
    let layers = build(&mut Builder { p: project, channels: channels.to_vec() }, material.id)?;
    match <[_; 1]>::try_from(layers) {
        Ok([layer]) if layer.mask.is_none() => match layer.kind {
            LayerKind::Fill(fill) => Ok(fill),
            _ => Err(EngineError::Other(format!("material `{}` is not a fill", material.id))),
        },
        _ => Err(EngineError::Other(format!("material `{}` is more than one fill", material.id))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_whole_material_is_one_unmasked_fill() {
        let mut session = Session::new_project("t", texturecraft_geom::primitives::sphere(1.0, 16, 8), "builtin:sphere", None, 128).unwrap();
        let channels = session.doc.project.texture_set(session.ts()).map(|set| set.channel_list()).unwrap_or_default();
        for material in whole_materials() {
            assert!(whole_fill(&mut session.doc.project, material, &channels).is_ok(), "{}", material.id);
        }
    }
}
