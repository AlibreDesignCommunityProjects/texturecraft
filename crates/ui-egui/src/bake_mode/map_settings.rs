use super::bake_fields::BakeFields;
use super::bake_setting_edits::BakeSettingEdits;
use super::controls::choice;
use crate::i18n::tr;
use crate::property_sheet::PropertySheet;
use serde::Serialize;
use serde_json::{Value, json};
use texturecraft_engine::core::{
    AmbientOcclusionAttenuation, AmbientOcclusionSettings, BackfaceMode, BakedMap, BentNormalSettings, CurvatureMethod, CurvatureSettings, HeightNormalization,
    HeightSettings, IdColorGenerator, IdColorSource, IdSettings, MeshMapSettings, PositionAxis, PositionMode, PositionNormalizationScale, PositionSettings,
    RayDistribution, RaySettings, SelfOcclusion, ThicknessNormalization, ThicknessSettings,
};

/// Most secondary rays a slider offers, as the reference's does (the bake settings command accepts the same)
const MAX_SECONDARY_RAYS: u32 = 256;

/// Smallest distance, radius or divisor a slider offers: the bake settings command's lower limit
const SHORTEST_DISTANCE: f32 = 0.00001;

/// Largest Min Occluder Distance a slider offers (the bake settings command's limit)
const MAX_MIN_OCCLUDER_DISTANCE: f32 = 1.0;

/// Widest ray spread a slider offers, in degrees: a hemisphere
const MAX_SPREAD_DEGREES: f32 = 180.0;

/// Mesh curvature's value bounds a slider offers, plus or minus (the bake settings command's limit)
const CURVATURE_VALUE_BOUND: f32 = 10.0;

/// Whether `map` has parameters (and so a Restore Defaults)
pub(super) fn has_parameters(map: BakedMap) -> bool {
    !matches!(map, BakedMap::Normal | BakedMap::WorldNormal | BakedMap::Opacity)
}

/// Draw `map`'s parameters; `restore` sets them back to the defaults. Maps without parameters say so
pub(super) fn show(sheet: &mut PropertySheet<'_>, map: BakedMap, settings: &mut MeshMapSettings, restore: bool, edits: &mut BakeSettingEdits) -> Option<Value> {
    match map {
        BakedMap::Normal | BakedMap::WorldNormal | BakedMap::Opacity => {
            sheet.dim_line(tr("No Parameters"));
            None
        }
        BakedMap::Id => parameters(sheet, "id", &mut settings.id.parameters, restore, edits, id),
        BakedMap::AmbientOcclusion => parameters(sheet, "ao", &mut settings.ao.parameters, restore, edits, ambient_occlusion),
        BakedMap::Curvature => parameters(sheet, "curvature", &mut settings.curvature.parameters, restore, edits, curvature),
        BakedMap::Position => parameters(sheet, "position", &mut settings.position.parameters, restore, edits, position),
        BakedMap::Thickness => parameters(sheet, "thickness", &mut settings.thickness.parameters, restore, edits, thickness),
        BakedMap::Height => parameters(sheet, "height", &mut settings.height.parameters, restore, edits, height),
        BakedMap::BentNormal => parameters(sheet, "bent_normal", &mut settings.bent_normal.parameters, restore, edits, bent_normal),
    }
}

/// A map's controls; on `restore` only its parameters go back to the defaults
fn parameters<T: Default + Serialize>(
    sheet: &mut PropertySheet<'_>,
    map_key: &str,
    parameters: &mut T,
    restore: bool,
    edits: &mut BakeSettingEdits,
    controls: impl FnOnce(&mut PropertySheet<'_>, &mut T, &mut BakeFields<'_>),
) -> Option<Value> {
    controls(sheet, parameters, &mut edits.fields(format!("maps.{map_key}.parameters")));
    if restore {
        *parameters = T::default();
        return Some(json!({"maps": {map_key: {"parameters": parameters}}}));
    }

    None
}

/// Settings that belong to the one above: indented under it, greyed while it rules them out
fn dependent(sheet: &mut PropertySheet<'_>, applies: bool, body: impl FnOnce(&mut PropertySheet<'_>)) {
    sheet.greyed(applies, None, |sheet| sheet.indented(body));
}

fn id(sheet: &mut PropertySheet<'_>, settings: &mut IdSettings, fields: &mut BakeFields<'_>) {
    fields.choice(
        sheet,
        "source",
        tr("Color Source"),
        &mut settings.source,
        &[
            (IdColorSource::VertexColor, tr("Vertex Color")),
            (IdColorSource::MaterialColor, tr("Material Color")),
            (IdColorSource::FileId, tr("File ID")),
            (IdColorSource::MeshId, tr("Mesh ID / Polygroup")),
            (IdColorSource::Submesh, tr("Submesh")),
        ],
    );

    // Keep dependent controls visible when disabled
    let generates_colors = matches!(settings.source, IdColorSource::FileId | IdColorSource::MeshId | IdColorSource::Submesh);
    dependent(sheet, generates_colors, |sheet| {
        fields.choice(
            sheet,
            "generator",
            tr("Color Generator"),
            &mut settings.generator,
            &[(IdColorGenerator::Random, tr("Random")), (IdColorGenerator::HueShift, tr("Hue Shift")), (IdColorGenerator::Grayscale, tr("Grayscale"))],
        );
    });
}

fn rays(sheet: &mut PropertySheet<'_>, settings: &mut RaySettings, fields: &mut BakeFields<'_>) {
    fields.integer(sheet, "rays.rays", tr("Secondary Rays"), &mut settings.rays, 1..=MAX_SECONDARY_RAYS);
    fields.number(sheet, "rays.min_distance", tr("Min Occluder Distance"), &mut settings.min_distance, SHORTEST_DISTANCE..=MAX_MIN_OCCLUDER_DISTANCE, 5);
    fields.number(
        sheet,
        "rays.max_distance",
        tr("Max Occluder Distance"),
        &mut settings.max_distance,
        SHORTEST_DISTANCE..=fields.distance_limits().occluder(settings.relative_to_bounding_box),
        5,
    );
    if fields.check(sheet, "rays.relative_to_bounding_box", tr("Relative to Bounding Box"), &mut settings.relative_to_bounding_box)
        && settings.relative_to_bounding_box
        && !fields.edits_range()
    {
        settings.max_distance = settings.max_distance.min(fields.distance_limits().occluder(true));
    }
    fields.number(sheet, "rays.spread", tr("Spread Angle"), &mut settings.spread, 0.0..=MAX_SPREAD_DEGREES, 0);
    fields.choice(
        sheet,
        "rays.distribution",
        tr("Distribution"),
        &mut settings.distribution,
        &[(RayDistribution::Uniform, tr("Uniform")), (RayDistribution::Cosine, tr("Cosine"))],
    );
}

fn backface(sheet: &mut PropertySheet<'_>, settings: &mut BackfaceMode, fields: &mut BakeFields<'_>) {
    fields.choice(
        sheet,
        "ignore_backface",
        tr("Ignore Backface"),
        settings,
        &[(BackfaceMode::Never, tr("Never")), (BackfaceMode::Always, tr("Always")), (BackfaceMode::ByMeshName, tr("By Mesh Name"))],
    );
}

fn occlusion(sheet: &mut PropertySheet<'_>, label: &str, settings: &mut SelfOcclusion, fields: &mut BakeFields<'_>, field: &str) {
    fields.choice(sheet, field, label, settings, &[(SelfOcclusion::Always, tr("Always")), (SelfOcclusion::SameMeshName, tr("Only Same Mesh Name"))]);
}

fn ambient_occlusion(sheet: &mut PropertySheet<'_>, settings: &mut AmbientOcclusionSettings, fields: &mut BakeFields<'_>) {
    rays(sheet, &mut settings.rays, fields);
    backface(sheet, &mut settings.ignore_backface, fields);
    occlusion(sheet, tr("Self Occlusion"), &mut settings.self_occlusion, fields, "self_occlusion");
    fields.choice(
        sheet,
        "attenuation",
        tr("Attenuation"),
        &mut settings.attenuation,
        &[
            (AmbientOcclusionAttenuation::None, tr("None")),
            (AmbientOcclusionAttenuation::Smooth, tr("Smooth")),
            (AmbientOcclusionAttenuation::Linear, tr("Linear")),
        ],
    );
    fields.check(sheet, "ground_plane.enabled", tr("Ground Plane"), &mut settings.ground_plane.enabled);
    dependent(sheet, settings.ground_plane.enabled, |sheet| {
        fields.number(sheet, "ground_plane.offset", tr("Ground Plane Offset"), &mut settings.ground_plane.offset, 0.0..=100.0, 2);
    });
}

fn curvature(sheet: &mut PropertySheet<'_>, settings: &mut CurvatureSettings, fields: &mut BakeFields<'_>) {
    fields.choice(
        sheet,
        "method",
        tr("Method"),
        &mut settings.method,
        &[(CurvatureMethod::Mesh, tr("Generate from Mesh")), (CurvatureMethod::NormalMap, tr("Generate from Normal Map"))],
    );
    match settings.method {
        CurvatureMethod::NormalMap => {
            fields.number(sheet, "normal_map.details", tr("Details"), &mut settings.normal_map.details, 0.0..=1.0, 2);
            fields.check(sheet, "normal_map.enable_seams", tr("Enable Seams"), &mut settings.normal_map.enable_seams);
            let seams = settings.normal_map.enable_seams;
            dependent(sheet, seams, |sheet| {
                fields.number(sheet, "normal_map.seams_intensity", tr("Seams Intensity"), &mut settings.normal_map.seams_intensity, 0.0..=1.0, 2)
            });
        }
        CurvatureMethod::Mesh => {
            let mesh = &mut settings.mesh;
            fields.integer(sheet, "mesh.rays", tr("Secondary Rays"), &mut mesh.rays, 1..=MAX_SECONDARY_RAYS);
            fields.number(
                sheet,
                "mesh.sampling_radius",
                tr("Sampling Radius"),
                &mut mesh.sampling_radius,
                SHORTEST_DISTANCE..=fields.distance_limits().sampling_radius(mesh.relative_to_bounding_box),
                5,
            );
            if fields.check(sheet, "mesh.relative_to_bounding_box", tr("Relative to Bounding Box"), &mut mesh.relative_to_bounding_box)
                && !mesh.relative_to_bounding_box
                && !fields.edits_range()
            {
                mesh.sampling_radius = mesh.sampling_radius.min(fields.distance_limits().sampling_radius(false));
            }
            occlusion(sheet, tr("Self Intersection"), &mut mesh.self_intersection, fields, "mesh.self_intersection");
            fields.check(sheet, "mesh.auto_tonemapping", tr("Auto Tonemapping (per UV Tile)"), &mut mesh.auto_tonemapping);
            dependent(sheet, !mesh.auto_tonemapping, |sheet| {
                fields.number(sheet, "mesh.value_min", tr("Value Bounds Min"), &mut mesh.value_min, -CURVATURE_VALUE_BOUND..=CURVATURE_VALUE_BOUND, 2);
                fields.number(sheet, "mesh.value_max", tr("Value Bounds Max"), &mut mesh.value_max, -CURVATURE_VALUE_BOUND..=CURVATURE_VALUE_BOUND, 2);
            });
        }
    }
}

fn position(sheet: &mut PropertySheet<'_>, settings: &mut PositionSettings, fields: &mut BakeFields<'_>) {
    // Axis selection applies only in One Axis mode
    let mut one_axis = settings.axis != PositionAxis::All;
    let all = json!(PositionAxis::All);
    let mixed_mode = fields.any_other("axis", |axis| (axis != &all) != one_axis);
    if choice(sheet, tr("Mode"), &mut one_axis, &[(false, tr("All Axis")), (true, tr("One Axis"))], mixed_mode) {
        fields.set_position_mode(one_axis);
    }
    dependent(sheet, one_axis, |sheet| {
        let mut axis = if settings.axis == PositionAxis::All { PositionAxis::X } else { settings.axis };
        let mixed_axis = fields.is_mixed("axis", axis);
        if choice(sheet, tr("Axis"), &mut axis, &[(PositionAxis::X, "X"), (PositionAxis::Y, "Y"), (PositionAxis::Z, "Z")], mixed_axis) {
            settings.axis = axis;
            fields.set("axis", axis);
        }
    });
    fields.choice(
        sheet,
        "normalization",
        tr("Normalization Type"),
        &mut settings.normalization,
        &[(PositionMode::BoundingBox, tr("BBox")), (PositionMode::BoundingSphere, tr("BSphere")), (PositionMode::None, tr("None"))],
    );
    fields.choice(
        sheet,
        "scale",
        tr("Normalization Scale"),
        &mut settings.scale,
        &[(PositionNormalizationScale::PerMaterial, tr("Per Material")), (PositionNormalizationScale::FullScene, tr("Full Scene"))],
    );
}

fn thickness(sheet: &mut PropertySheet<'_>, settings: &mut ThicknessSettings, fields: &mut BakeFields<'_>) {
    rays(sheet, &mut settings.rays, fields);
    occlusion(sheet, tr("Self Occlusion"), &mut settings.self_occlusion, fields, "self_occlusion");
    fields.choice(
        sheet,
        "normalization",
        tr("Normalization"),
        &mut settings.normalization,
        &[
            (ThicknessNormalization::RelativeToRayDistances, tr("Relative to Ray Distances")),
            (ThicknessNormalization::RelativeToMinMax, tr("Relative to Min/Max (per UV Tile)")),
            (ThicknessNormalization::None, tr("None")),
        ],
    );
}

fn height(sheet: &mut PropertySheet<'_>, settings: &mut HeightSettings, fields: &mut BakeFields<'_>) {
    fields.choice(
        sheet,
        "normalization",
        tr("Normalization"),
        &mut settings.normalization,
        &[
            (HeightNormalization::RelativeToRayDistances, tr("Relative to Ray Distances")),
            (HeightNormalization::RelativeToLowMesh, tr("Relative to Low Mesh (per UV Tile)")),
            (HeightNormalization::RelativeToMinMax, tr("Relative to Min/Max (per UV Tile)")),
            (HeightNormalization::Manual, tr("Manual")),
        ],
    );
    let manual = settings.normalization == HeightNormalization::Manual;
    dependent(sheet, manual, |sheet| {
        fields.number(sheet, "scaling_divisor", tr("Scaling Divisor"), &mut settings.scaling_divisor, SHORTEST_DISTANCE..=100.0, 5)
    });
}

fn bent_normal(sheet: &mut PropertySheet<'_>, settings: &mut BentNormalSettings, fields: &mut BakeFields<'_>) {
    rays(sheet, &mut settings.rays, fields);
    backface(sheet, &mut settings.ignore_backface, fields);
    occlusion(sheet, tr("Self Occlusion"), &mut settings.self_occlusion, fields, "self_occlusion");
}
