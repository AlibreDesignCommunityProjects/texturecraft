//! Edit > Project Configuration...: the project's settings in sections. 3D MESH picks another mesh
//! file for the project or reads the current one again; PROJECT SETTINGS sets the project name and
//! normal map format and shows the UV tiles. Unsupported options such as physical size and
//! OpenColorIO are shown disabled; tangent space per fragment is shown disabled and ticked.

use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering};

use egui::{Key, Modifiers};
use serde_json::{Value, json};
use texturecraft_engine::core::NormalFormat;
use texturecraft_engine::project_cmds::{MAX_PROJECT_NAME_CHARS, validate_project_name};

use crate::TextureCraftApp;
use crate::dock::info_icon;
use crate::file_dialogs::{Bound, FileDialog};
use crate::i18n::{tr, trf};
use crate::project_form::{
    FIELD_WIDTH_POINTS, ROW_INDENT_POINTS, auto_unwrap_row, check_row, color_management, note, physical_size, row, sub_title, tangent_space_row, unavailable,
    uv_tile_radios,
};
use crate::state::ProjectConfig;
use crate::theme::{Tokens, caption};
use crate::widgets::primary_button;

/// Room for the Select... button and its info icon beside the path.
const SELECT_BUTTON_WIDTH_POINTS: f32 = 190.0;
/// Room for the title bar, the note and the button row below the scrolling form.
const DIALOG_CHROME_HEIGHT_POINTS: f32 = 120.0;
/// Width of the Cancel and OK buttons.
const BUTTON_WIDTH_POINTS: f32 = 90.0;
/// Keep a usable field when the dialog is narrowed.
const MIN_FIELD_WIDTH_POINTS: f32 = 60.0;
/// Initial width of the configuration dialog.
const DEFAULT_DIALOG_WIDTH_POINTS: f32 = 560.0;
/// Leave space around the centered dialog on short viewports.
const DIALOG_VIEWPORT_MARGIN_POINTS: f32 = 32.0;
const PROJECT_NAME_FIELD_ID: &str = "project_config_name";

/// Opens the window on the current project, with nothing chosen yet.
pub(crate) fn open(app: &mut TextureCraftApp) {
    // Layout resets must not reuse an identity held by a pending file picker
    static NEXT_OPENING_ID: AtomicU64 = AtomicU64::new(1);

    app.ui.windows.import_resources = None;
    app.ui.windows.project_config = Some(ProjectConfig {
        mesh: None,
        reimport: false,
        preserve: true,
        draft_name: None,
        normal_format: None,
        color_management: crate::project_form::ColorManagement::Legacy,
        confirm: false,
        project: app.session.project_id,
        opening_id: NEXT_OPENING_ID.fetch_add(1, Ordering::Relaxed),
    });
}

/// `text` with its beginning replaced by an ellipsis until `fits` accepts it (the end of a path
/// is the part that tells files apart).
fn elide_start(text: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(text) {
        return text.to_string();
    }

    let chars: Vec<char> = text.chars().collect();
    let shown = |from: usize| format!("…{}", chars[from..].iter().collect::<String>());

    // Bisection finds the longest tail that fits because each shorter tail also fits
    let (mut low, mut high) = (1, chars.len());
    while low < high {
        let mid = low + (high - low) / 2;
        if fits(&shown(mid)) {
            high = mid;
        } else {
            low = mid + 1;
        }
    }

    shown(low)
}

/// The keys of the open window, read in `menus::shortcuts` before any panel draws: Escape closes
/// it (and goes no further, so it doesn't cancel a stroke), Enter confirms it unless a text field
/// or button had the keyboard (`nothing_focused`), whose Enter belongs to it. An open dropdown
/// (`popup_open`) takes both keys first: Escape closes only it, Enter doesn't press OK behind it.
pub(crate) fn keys_in(app: &mut TextureCraftApp, input: &mut egui::InputState, nothing_focused: bool, popup_open: bool) {
    if popup_open {
        return;
    }

    let escape = input.consume_key(Modifiers::NONE, Key::Escape);
    let enter = input.consume_key(Modifiers::NONE, Key::Enter);

    if escape {
        app.ui.windows.project_config = None;
    } else if enter
        && nothing_focused
        && let Some(config) = app.ui.windows.project_config.as_mut()
    {
        config.confirm = true;
    }
}

/// The command OK runs for the mesh: the project moves to `chosen`, or `reimport` (the project's
/// own file, when Reimport mesh is ticked) is read again. `preserve` is the Import settings box.
fn mesh_command(chosen: Option<&str>, reimport: Option<&str>, preserve: bool) -> Option<(&'static str, Value)> {
    match (chosen, reimport) {
        (Some(path), _) => Some(("file.changeMesh", json!({"path": path, "preserveStrokes": preserve}))),
        (None, Some(path)) => Some(("file.reimportMesh", json!({"path": path, "preserveStrokes": preserve}))),
        (None, None) => None,
    }
}

fn format_name(format: NormalFormat) -> &'static str {
    match format {
        NormalFormat::OpenGl => "OpenGL",
        NormalFormat::DirectX => "DirectX",
    }
}

fn sync_name_editor(app: &mut TextureCraftApp, ctx: &egui::Context, opening: Option<u64>) {
    if app.project_name_editor_opening == opening {
        return;
    }

    // Egui keeps widget undo data after the dialog closes
    app.project_name_editor_opening = opening;
    ctx.data_mut(|data| data.remove::<egui::text_edit::TextEditState>(egui::Id::unique(PROJECT_NAME_FIELD_ID)));
}

pub(crate) fn show(app: &mut TextureCraftApp, ctx: &egui::Context) {
    // Choices for another project cannot be applied here
    let config = app.ui.windows.project_config.take().filter(|config| config.project == app.session.project_id);
    sync_name_editor(app, ctx, config.as_ref().map(|config| config.opening_id));

    let Some(mut config) = config else { return };

    let project = &app.session.doc.project;
    let current_mesh_path = &project.mesh_path;

    // Show the imported name when there is no file path
    let mesh_label = if current_mesh_path.is_empty() { &project.mesh_file } else { current_mesh_path };
    let source_file_available = app.session.remembered_mesh_path().is_some();
    let current_normal_format = project.normal_format;

    // Re-selecting the current path cancels an earlier choice
    let chosen_mesh = config.mesh.as_deref().filter(|chosen| *chosen != current_mesh_path);

    let mut open = true;
    let (mut ok, mut cancel, mut select) = (std::mem::take(&mut config.confirm), false, false);

    // Fit the first frame to the viewport and follow the user's resize after that
    let form_height = (ctx.content_rect().height() - DIALOG_VIEWPORT_MARGIN_POINTS - DIALOG_CHROME_HEIGHT_POINTS)
        .clamp(crate::project_form::MIN_FORM_HEIGHT_POINTS, crate::project_form::FORM_HEIGHT_POINTS);
    let dialog = crate::windows::dialog(ctx, crate::windows::PROJECT_CONFIG_DIALOG_ID, tr("Project Configuration"), &mut open)
        .configure(|window| window.default_size(egui::vec2(DEFAULT_DIALOG_WIDTH_POINTS, form_height + DIALOG_CHROME_HEIGHT_POINTS)));

    dialog.show(ctx, |ui| {
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ok |= ui.add(primary_button(ui, tr("OK")).min_size(egui::vec2(BUTTON_WIDTH_POINTS, 0.0))).clicked();
                    cancel = ui.add(egui::Button::new(tr("Cancel")).min_size(egui::vec2(BUTTON_WIDTH_POINTS, 0.0))).clicked();
                });
            });
            ui.add_space(4.0);
            ui.label(egui::RichText::new(tr("Changing the mesh or normal format can recalculate texture channels.")).color(Tokens::get(ui.ctx()).warning));
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                let form_height = ui.available_height().max(0.0);
                let scroll = egui::ScrollArea::both()
                    .id_salt("project_config_form")
                    .content_margin(crate::windows::dialog_scroll_margin(ui))
                    .min_scrolled_width(0.0)
                    .min_scrolled_height(0.0)
                    .max_height(form_height)
                    .auto_shrink([false, false]);
                scroll.show(ui, |ui| {
                    // Keep the project sections in the order users expect
                    ui.label(caption(tr("3D MESH")));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_space(ROW_INDENT_POINTS);
                        ui.label(tr("3D mesh"));

                        let display_path = chosen_mesh.unwrap_or(mesh_label);
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        let path_width_points = (ui.available_width() - SELECT_BUTTON_WIDTH_POINTS).max(MIN_FIELD_WIDTH_POINTS);
                        let painter = ui.painter().clone();
                        let measure = |text: &str| painter.layout_no_wrap(text.to_string(), font.clone(), egui::Color32::WHITE).rect.width() <= path_width_points;

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            info_icon(ui, tr("The mesh file the project is built on. Select... chooses another one, read when you press OK."));
                            select = ui.button(tr("Select...")).clicked();
                            if display_path.is_empty() {
                                ui.weak(tr("Built-in mesh"));
                            } else {
                                ui.label(elide_start(display_path, measure)).on_hover_text(display_path);
                            }
                        });
                    });
                    if chosen_mesh.is_none() && !current_mesh_path.is_empty() && !source_file_available {
                        ui.colored_label(ui.visuals().error_fg_color, tr("File not found"));
                    }

                    // A selected replacement always reads the mesh again
                    // A missing source file cannot be reimported
                    let mut reimport = config.reimport || chosen_mesh.is_some();
                    let can_reimport_source = chosen_mesh.is_none() && source_file_available;
                    let reimport_checkbox = check_row(
                        ui,
                        Some(tr("Read the mesh file again, keeping the layers and painted strokes")),
                        |ui| ui.add_enabled(can_reimport_source, egui::Checkbox::new(&mut reimport, tr("Reimport mesh"))),
                        |_| {},
                    );

                    if can_reimport_source {
                        config.reimport = reimport;
                    } else if chosen_mesh.is_none() {
                        reimport_checkbox.on_disabled_hover_text(tr("There is no mesh file to read again. Select one."));
                    }

                    ui.add_space(12.0);
                    ui.label(caption(tr("PROJECT SETTINGS")));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_space(ROW_INDENT_POINTS);
                        let label = ui.label(tr("Project name")).id;
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            info_icon(ui, tr("The name $project stands for in export file names. The project file keeps its own name."));
                            let was_edited = config.draft_name.is_some();
                            let mut name = config.draft_name.take().map_or(Cow::Borrowed(project.name.as_str()), Cow::Owned);
                            let field = egui::TextEdit::singleline(&mut name).id(egui::Id::unique(PROJECT_NAME_FIELD_ID)).desired_width(FIELD_WIDTH_POINTS);
                            if ui.add(field).labelled_by(label).changed() || was_edited {
                                config.draft_name = Some(name.into_owned());
                            }
                        });
                    });

                    let shown_format = config.normal_format.unwrap_or(current_normal_format);
                    row(
                        ui,
                        tr("Normal map format"),
                        Some(tr("Green channel convention of normal maps: OpenGL (Y+) or DirectX (Y-). Imported and exported normal maps follow it.")),
                        |ui| {
                            egui::ComboBox::from_id_salt(tr("Normal map format"))
                                .width(FIELD_WIDTH_POINTS)
                                .wrap_mode(egui::TextWrapMode::Truncate)
                                .selected_text(format_name(shown_format))
                                .show_ui(ui, |ui| {
                                    for format in [NormalFormat::OpenGl, NormalFormat::DirectX] {
                                        if ui.selectable_label(format == shown_format, format_name(format)).clicked() {
                                            config.normal_format = (format != current_normal_format).then_some(format);
                                        }
                                    }
                                })
                                .response
                                .on_hover_text(tr(
                                    "For the whole project: how normal map images set as mesh maps are read (set them again after a change), and the default for export",
                                ));
                        },
                    );
                    tangent_space_row(ui);

                    // Texture Set Settings owns UV tile changes
                    ui.add_space(4.0);
                    sub_title(ui, tr("UV Tile settings (UDIMs)"), Some(tr("View the UV tiles assigned to each texture set")));
                    let tiles_hint = tr("Change the UV tiles of a texture set in Texture Set Settings");
                    note(ui, tiles_hint);
                    let mut has_tiles = project.texture_sets.iter().any(|set| !set.uv_tiles.is_empty());

                    check_row(ui, None, |ui| ui.add_enabled(false, egui::Checkbox::new(&mut has_tiles, tr("Use UV Tile workflow"))), |_| {})
                        .on_disabled_hover_ui(|ui| {
                            ui.set_max_width(ui.spacing().tooltip_width);
                            if !has_tiles {
                                ui.label(tr("No UV tiles"));
                            }

                            for set in project.texture_sets.iter().filter(|set| !set.uv_tiles.is_empty()) {
                                let tiles = set.uv_tiles.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
                                if project.texture_sets.len() > 1 {
                                    ui.label(trf("{set}: {tiles}", &[("set", &set.name), ("tiles", &tiles)]));
                                } else {
                                    ui.label(tiles);
                                }
                            }
                        });
                    uv_tile_radios(ui, false, tiles_hint);

                    ui.add_space(4.0);
                    sub_title(ui, tr("Import settings"), None);
                    check_row(
                        ui,
                        Some(tr("Keep the cameras stored in the mesh file")),
                        |ui| unavailable(ui.add_enabled(false, egui::Checkbox::new(&mut false, tr("Import cameras")))),
                        |_| {},
                    );

                    // Import settings matter only when a mesh will be read
                    let importing = chosen_mesh.is_some() || (config.reimport && source_file_available);
                    check_row(
                        ui,
                        Some(tr("Painted strokes follow the surface when the new mesh's UVs differ")),
                        |ui| ui.add_enabled(importing, egui::Checkbox::new(&mut config.preserve, tr("Preserve stroke positions on mesh"))),
                        |_| {},
                    );
                    auto_unwrap_row(ui);

                    ui.add_space(4.0);
                    physical_size(ui, "project_config_physical_size", false);
                    color_management(ui, "project_config_color_management", &mut config.color_management);
                });
            });
        });
    });

    if select {
        let dialog = FileDialog::open().filter(tr("3D meshes"), &texturecraft_engine::formats::mesh_import::MESH_EXTENSIONS);
        let opening_id = config.opening_id;
        app.ask_file(dialog, Bound::Project, move |app, paths| {
            let Some(path) = paths.first().map(|p| p.display().to_string()) else { return };

            let current_mesh_path = &app.session.doc.project.mesh_path;
            if let Some(config) = app.ui.windows.project_config.as_mut().filter(|config| config.opening_id == opening_id) {
                // Re-selecting the source file drops an earlier choice
                config.mesh = (path != *current_mesh_path).then_some(path);
            }
        });
    }

    let confirming = ok && !cancel && open;

    // Reject invalid drafts before applying mesh or format changes
    if confirming && config.draft_name.as_deref().is_some_and(|name| validate_project_name(name).is_err()) {
        app.toast(trf("Project name must be 1 to {max} characters after trimming, without control characters.", &[("max", &MAX_PROJECT_NAME_CHARS)]), true);
        app.announce_latest_toast();
        app.ui.windows.project_config = Some(config);
        return;
    }

    // Apply the mesh first so a failed mesh change leaves the remaining settings untouched
    let mut mesh_applied = false;
    let done = confirming && {
        let reimport = config.reimport.then(|| app.session.remembered_mesh_path().map(str::to_string)).flatten();
        mesh_applied = if config.reimport && chosen_mesh.is_none() && reimport.is_none() {
            // Drop a stale reimport tick so the user can retry the remaining settings
            app.toast(tr("File not found"), true);
            config.reimport = false;
            false
        } else {
            match mesh_command(chosen_mesh, reimport.as_deref(), config.preserve) {
                Some((command, params)) => app.run(command, params).is_some(),
                None => true,
            }
        };

        // Another panel may have set the same format while this dialog was open
        let format = config.normal_format.filter(|format| *format != app.session.doc.project.normal_format);
        mesh_applied
            && match format {
                Some(format) => {
                    app.run("textureSet.settings", json!({"normalFormat": if format == NormalFormat::DirectX { "directX" } else { "openGl" }})).is_some()
                }
                None => true,
            }
            && match config.draft_name.as_deref() {
                Some(name) => app.run("project.rename", json!({"name": name})).is_some(),
                None => true,
            }
    };

    if !done && !cancel && open {
        // A retry must not reimport an already changed mesh
        if ok && mesh_applied {
            (config.mesh, config.reimport) = (None, false);
        }

        app.ui.windows.project_config = Some(config);
    } else {
        sync_name_editor(app, ctx, None);
    }
}

#[cfg(test)]
mod tests {
    use super::{elide_start, mesh_command};

    #[test]
    fn a_path_that_fits_is_unchanged() {
        assert_eq!(elide_start("/a/b.obj", |s| s.chars().count() <= 20), "/a/b.obj");
    }

    #[test]
    fn a_long_path_loses_its_beginning() {
        let shown = elide_start("/home/me/projects/models/hero.obj", |s| s.chars().count() <= 12);

        assert_eq!(shown, "…ls/hero.obj", "the longest tail that fits, not a shorter one");
    }

    #[test]
    fn the_import_setting_goes_to_the_command() {
        for preserve in [true, false] {
            let (command, params) = mesh_command(Some("/a/b.obj"), None, preserve).unwrap();

            assert_eq!((command, params["preserveStrokes"].as_bool()), ("file.changeMesh", Some(preserve)));

            let (command, params) = mesh_command(None, Some("/a/c.obj"), preserve).unwrap();

            assert_eq!((command, params["preserveStrokes"].as_bool(), params["path"].as_str()), ("file.reimportMesh", Some(preserve), Some("/a/c.obj")));
        }

        assert!(mesh_command(None, None, true).is_none(), "nothing to read");
    }
}
